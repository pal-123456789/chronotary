//! AWS `EventBridge` extraction from Terraform, CloudFormation/SAM and Serverless files.

use chronotary_core::{Dialect, Runtime, ZoneSource, ZoneSpec, escape_for_display, lookup};
use serde_saphyr::Spanned;

use crate::YamlBudget;
use crate::extract::{
    Extracted, Extraction, YamlFailureKind, YamlNode, first_template_position, parse_many,
    scalar_loc, yaml_meta,
};
use crate::finding::FindingDraft;
use crate::meta::SourceKind;

/// Extract AWS `EventBridge` schedules from one Terraform file.
pub(crate) fn extract_terraform(bytes: &str, rel: &str) -> Extraction {
    let mut extraction = Extraction::default();
    let mut current: Option<TerraformBlock> = None;
    let mut line_number = 1u32;
    for line in bytes.split_inclusive('\n') {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let text = text.strip_suffix('\r').unwrap_or(text);
        let trimmed = text.trim_start();
        if current.is_none() {
            current = terraform_resource_start(text);
        }
        if let Some(block) = current.as_mut() {
            let indent = text.len().saturating_sub(trimmed.len());
            let content = text.trim();
            if content.starts_with("schedule_expression_timezone") {
                if let Some((value, col)) = hcl_value(text, indent, "schedule_expression_timezone")
                {
                    block.timezone = Some(TerraformValue {
                        text: value,
                        line: line_number,
                        col,
                    });
                }
            } else if content.starts_with("schedule_expression") {
                if let Some((value, col)) = hcl_value(text, indent, "schedule_expression") {
                    block.expression = Some(TerraformValue {
                        text: value,
                        line: line_number,
                        col,
                    });
                }
            } else if content.starts_with("maximum_window_in_minutes")
                && let Some((value, col)) = hcl_value(text, indent, "maximum_window_in_minutes")
            {
                block.window = Some(TerraformValue {
                    text: value,
                    line: line_number,
                    col,
                });
            }
            block.depth = block.depth.saturating_add(brace_delta(text));
            if block.depth == 0
                && let Some(block) = current.take()
            {
                finish_terraform(block, rel, bytes, &mut extraction);
            }
        }
        line_number = line_number.saturating_add(1);
    }
    if let Some(block) = current {
        finish_terraform(block, rel, bytes, &mut extraction);
    }
    extraction
}

struct TerraformBlock {
    runtime: Runtime,
    kind: SourceKind,
    name: Option<String>,
    depth: i32,
    expression: Option<TerraformValue>,
    timezone: Option<TerraformValue>,
    window: Option<TerraformValue>,
}

struct TerraformValue {
    text: String,
    line: u32,
    col: u32,
}

fn terraform_resource_start(text: &str) -> Option<TerraformBlock> {
    let trimmed = text.trim_start();
    let rest = trimmed.strip_prefix("resource")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let quotes = quoted_segments(rest);
    let kind = match quotes.first().map(String::as_str) {
        Some("aws_cloudwatch_event_rule") => Runtime::EventbridgeRule,
        Some("aws_scheduler_schedule") => Runtime::EventbridgeScheduler,
        _ => return None,
    };
    let source_kind = SourceKind::Terraform;
    Some(TerraformBlock {
        runtime: kind,
        kind: source_kind,
        name: quotes.get(1).cloned(),
        depth: brace_delta(text),
        expression: None,
        timezone: None,
        window: None,
    })
}

fn hcl_value(text: &str, indent: usize, key: &str) -> Option<(String, u32)> {
    let rest = text.get(indent..)?.strip_prefix(key)?;
    if !rest.starts_with(char::is_whitespace) && !rest.starts_with('=') {
        return None;
    }
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('=')?.trim_start();
    let value_offset = text.len().saturating_sub(rest.len());
    if let Some(inner) = rest.strip_prefix('"') {
        let end = inner.find('"').unwrap_or(inner.len());
        let value = inner.get(..end)?.to_string();
        let col = utf16_col(text, value_offset.saturating_add(1));
        Some((value, col))
    } else {
        let end = rest
            .find(|ch: char| ch.is_whitespace() || ch == '#')
            .unwrap_or(rest.len());
        let value = rest.get(..end)?.to_string();
        let col = utf16_col(text, value_offset);
        Some((value, col))
    }
}

fn finish_terraform(
    block: TerraformBlock,
    rel: &str,
    file_text: &str,
    extraction: &mut Extraction,
) {
    if let Some(window) = &block.window
        && match window.text.parse::<i64>() {
            Ok(value) => !(1..=1440).contains(&value),
            Err(_) => true,
        }
    {
        extraction.findings.push(aws_finding(
            window.line,
            window.col,
            window.text.len(),
            "MaximumWindowInMinutes must be 1-1440",
        ));
    }
    let Some(expression) = &block.expression else {
        return;
    };
    if expression.text.contains("${") {
        extraction.findings.push(aws_finding(
            expression.line,
            expression.col,
            expression.text.len(),
            "schedule_expression is not statically known: contains interpolation",
        ));
        return;
    }
    let Some((zone, zone_source)) =
        terraform_zone(block.runtime, block.timezone.as_ref(), extraction)
    else {
        return;
    };
    let mut meta = yaml_meta(block.kind, rel, file_text);
    meta.kind = block.kind;
    extraction.schedules.push(Extracted {
        expr: expression.text.clone(),
        dialect: Dialect::Aws,
        runtime: block.runtime,
        zone,
        zone_source,
        line: expression.line,
        col_utf16: expression.col,
        meta,
        notes: Vec::new(),
        name: block.name,
        command: None,
        raw: None,
    });
}

fn terraform_zone(
    runtime: Runtime,
    timezone: Option<&TerraformValue>,
    extraction: &mut Extraction,
) -> Option<(Option<ZoneSpec>, ZoneSource)> {
    if runtime == Runtime::EventbridgeRule {
        return Some((None, ZoneSource::None));
    }
    let Some(value) = timezone else {
        return Some((None, ZoneSource::None));
    };
    match validate_zone(&value.text) {
        Ok(zone) => Some((Some(zone), ZoneSource::YamlKey)),
        Err(message) => {
            extraction.findings.push(aws_finding(
                value.line,
                value.col,
                value.text.len(),
                &message,
            ));
            None
        }
    }
}

fn validate_zone(text: &str) -> Result<ZoneSpec, String> {
    if text.is_empty() {
        return Err("timezone must not be empty".to_string());
    }
    match lookup(text) {
        Ok((zone, _)) => match zone.spec() {
            ZoneSpec::Fixed { .. } => Err(format!(
                "invalid timezone `{}`: use an IANA name",
                escape_for_display(text)
            )),
            ZoneSpec::Utc | ZoneSpec::Iana(_) => Ok(zone.spec().clone()),
        },
        Err(_) => Err(format!(
            "invalid timezone `{}`: use an IANA name",
            escape_for_display(text)
        )),
    }
}

fn aws_finding(line: u32, col: u32, width: usize, message: &str) -> FindingDraft {
    let end = col
        .saturating_add(u32::try_from(width).unwrap_or(1))
        .max(col.saturating_add(1));
    let mut draft = FindingDraft::at("SC008", line, col, line, end, message.to_string());
    draft.dialect = Some(Dialect::Aws);
    draft.runtime.get_or_insert(Runtime::EventbridgeScheduler);
    draft
}

fn utf16_col(line: &str, byte: usize) -> u32 {
    let mut index = byte.min(line.len());
    while index > 0 && !line.is_char_boundary(index) {
        index = index.saturating_sub(1);
    }
    u32::try_from(
        line.get(..index)
            .map_or(0, |prefix| prefix.encode_utf16().count()),
    )
    .unwrap_or(0)
    .saturating_add(1)
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut quote = false;
    let mut escaped = false;
    for ch in line.chars() {
        if quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                quote = false;
            }
            continue;
        }
        match ch {
            '"' => quote = true,
            '{' => delta = delta.saturating_add(1),
            '}' => delta = delta.saturating_sub(1),
            '#' => break,
            _ => {}
        }
    }
    delta
}

fn quoted_segments(text: &str) -> Vec<String> {
    let mut segments = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '"' {
            continue;
        }
        let mut value = String::new();
        while let Some(next) = chars.next() {
            if next == '\\' {
                if let Some(escaped) = chars.next() {
                    value.push(escaped);
                }
            } else if next == '"' {
                break;
            } else {
                value.push(next);
            }
        }
        segments.push(value);
    }
    segments
}

/// Extract AWS `EventBridge` schedules from a `CloudFormation` or `SAM` YAML file.
pub(crate) fn extract_sam(bytes: &str, rel: &str, budget: &YamlBudget) -> Extraction {
    let mut extraction = Extraction::default();
    match parse_many(bytes, budget) {
        Ok(documents) => {
            for document in documents {
                process_template_document(&document, bytes, 0, bytes, rel, &mut extraction);
            }
        }
        Err(failure) => {
            if matches!(
                failure.kind,
                YamlFailureKind::Budget | YamlFailureKind::Duplicate
            ) {
                extraction.findings.push(FindingDraft::at(
                    match failure.kind {
                        YamlFailureKind::Budget => "SC005",
                        YamlFailureKind::Duplicate => "SC011",
                        YamlFailureKind::Parse => "SC004",
                    },
                    failure.line,
                    failure.col,
                    failure.line,
                    failure.col.saturating_add(1),
                    failure.message,
                ));
            } else if first_template_position(bytes).is_none() {
                fallback_cloudformation(bytes, rel, &mut extraction);
            }
        }
    }
    extraction
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the template walker handles Events, Scheduler and SAM resources in one pass"
)]
fn process_template_document(
    node: &Spanned<YamlNode>,
    source: &str,
    line_offset: u32,
    file_text: &str,
    rel: &str,
    extraction: &mut Extraction,
) {
    let Some(root) = node.value.as_map() else {
        return;
    };
    let Some(resources) = map_get(root, "Resources").and_then(|value| value.value.as_map()) else {
        return;
    };
    for (name, resource) in resources {
        let Some(entries) = resource.value.as_map() else {
            continue;
        };
        let resource_type = map_text(entries, "Type").unwrap_or_default();
        let Some(properties) =
            map_get(entries, "Properties").and_then(|value| value.value.as_map())
        else {
            continue;
        };
        let name_text = name.value.key_text();
        match resource_type {
            "AWS::Events::Rule" => {
                emit_property_schedule(
                    source,
                    line_offset,
                    file_text,
                    rel,
                    properties,
                    "ScheduleExpression",
                    Runtime::EventbridgeRule,
                    name_text.as_deref(),
                    extraction,
                );
            }
            "AWS::Scheduler::Schedule" => {
                emit_scheduler_properties(
                    source,
                    line_offset,
                    file_text,
                    rel,
                    properties,
                    name_text.as_deref(),
                    extraction,
                );
            }
            "AWS::Serverless::Function" => {
                let Some(events) =
                    map_get(properties, "Events").and_then(|value| value.value.as_map())
                else {
                    continue;
                };
                for (_, event) in events {
                    let Some(event_entries) = event.value.as_map() else {
                        continue;
                    };
                    if map_text(event_entries, "Type") != Some("Schedule") {
                        continue;
                    }
                    let Some(event_props) =
                        map_get(event_entries, "Properties").and_then(|value| value.value.as_map())
                    else {
                        continue;
                    };
                    let key = if map_get(event_props, "ScheduleExpression").is_some() {
                        "ScheduleExpression"
                    } else {
                        "Schedule"
                    };
                    emit_property_schedule(
                        source,
                        line_offset,
                        file_text,
                        rel,
                        event_props,
                        key,
                        Runtime::EventbridgeRule,
                        name_text.as_deref(),
                        extraction,
                    );
                }
            }
            _ => {}
        }
    }
}

fn emit_scheduler_properties(
    source: &str,
    line_offset: u32,
    file_text: &str,
    rel: &str,
    properties: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    emit_property_schedule(
        source,
        line_offset,
        file_text,
        rel,
        properties,
        "ScheduleExpression",
        Runtime::EventbridgeScheduler,
        name,
        extraction,
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: one extractor call names source, properties, runtime, name and output"
)]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one property emitter handles value, zone, window and metadata together"
)]
fn emit_property_schedule(
    source: &str,
    line_offset: u32,
    file_text: &str,
    rel: &str,
    properties: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    key: &str,
    runtime: Runtime,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let Some(value_node) = map_get(properties, key) else {
        return;
    };
    let loc = scalar_loc(source, value_node, line_offset);
    let Some(value) = value_node.value.as_text() else {
        extraction.findings.push(aws_finding(
            loc.line,
            loc.col,
            1,
            "schedule expression is not a string",
        ));
        return;
    };
    if value.contains("${") || value.starts_with("!Sub") || value.starts_with("!Ref") {
        extraction.findings.push(aws_finding(
            loc.line,
            loc.col,
            value.len(),
            "schedule expression is not statically known",
        ));
        return;
    }
    let Some((zone, zone_source)) = yaml_zone(
        source,
        line_offset,
        properties,
        "ScheduleExpressionTimezone",
        runtime,
        extraction,
    ) else {
        return;
    };
    if runtime == Runtime::EventbridgeScheduler {
        inspect_yaml_window(source, line_offset, properties, extraction);
    }
    let mut notes = Vec::new();
    let expr = if loc.block {
        notes.push(crate::ScanNote::new(
            rel,
            loc.line,
            loc.col,
            "position approximate",
        ));
        value
            .strip_suffix("\r\n")
            .or_else(|| value.strip_suffix('\n'))
            .unwrap_or(value)
            .to_string()
    } else {
        value.to_string()
    };
    let mut meta = yaml_meta(SourceKind::Sam, rel, file_text);
    meta.kind = SourceKind::Sam;
    extraction.schedules.push(Extracted {
        expr,
        dialect: Dialect::Aws,
        runtime,
        zone,
        zone_source,
        line: loc.line,
        col_utf16: loc.col,
        meta,
        notes,
        name: name.map(str::to_string),
        command: None,
        raw: None,
    });
}

fn yaml_zone(
    source: &str,
    line_offset: u32,
    properties: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    key: &str,
    runtime: Runtime,
    extraction: &mut Extraction,
) -> Option<(Option<ZoneSpec>, ZoneSource)> {
    let Some(node) = map_get(properties, key) else {
        return Some((None, ZoneSource::None));
    };
    if runtime == Runtime::EventbridgeRule {
        return Some((None, ZoneSource::None));
    }
    let loc = scalar_loc(source, node, line_offset);
    let Some(text) = node.value.as_text() else {
        extraction.findings.push(aws_finding(
            loc.line,
            loc.col,
            1,
            "ScheduleExpressionTimezone must be a string",
        ));
        return None;
    };
    match validate_zone(text) {
        Ok(zone) => Some((Some(zone), ZoneSource::YamlKey)),
        Err(message) => {
            extraction
                .findings
                .push(aws_finding(loc.line, loc.col, text.len(), &message));
            None
        }
    }
}

fn inspect_yaml_window(
    source: &str,
    line_offset: u32,
    properties: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    extraction: &mut Extraction,
) {
    let Some(window) =
        map_get(properties, "FlexibleTimeWindow").and_then(|value| value.value.as_map())
    else {
        return;
    };
    let Some(node) = map_get(window, "MaximumWindowInMinutes") else {
        return;
    };
    let loc = scalar_loc(source, node, line_offset);
    let text = match &node.value {
        YamlNode::Number(number) | YamlNode::Text(number) => number.clone(),
        _ => return,
    };
    let valid = text
        .parse::<i64>()
        .is_ok_and(|value| (1..=1440).contains(&value));
    if !valid {
        extraction.findings.push(aws_finding(
            loc.line,
            loc.col,
            text.len(),
            "MaximumWindowInMinutes must be 1-1440",
        ));
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the line fallback reads intrinsic-tagged templates that the YAML parser rejects"
)]
fn fallback_cloudformation(bytes: &str, rel: &str, extraction: &mut Extraction) {
    let mut runtime = Runtime::EventbridgeRule;
    let mut zone: Option<ZoneSpec> = None;
    let mut line_number = 1u32;
    for line in bytes.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Type:") {
            let value = rest.trim();
            runtime = if value.contains("AWS::Scheduler::Schedule") {
                Runtime::EventbridgeScheduler
            } else {
                Runtime::EventbridgeRule
            };
            zone = None;
        }
        if let Some(rest) = trimmed.strip_prefix("ScheduleExpressionTimezone:")
            && runtime == Runtime::EventbridgeScheduler
            && let Ok(spec) = validate_zone(unquote(rest.trim()).as_deref().unwrap_or(""))
        {
            zone = Some(spec);
        }
        if let Some(rest) = trimmed.strip_prefix("ScheduleExpression:") {
            let value = rest.trim();
            let col = utf16_col(line, line.find("ScheduleExpression:").unwrap_or(0));
            if value.starts_with('!') || value.contains("${") {
                extraction.findings.push(aws_finding(
                    line_number,
                    col,
                    value.len(),
                    "schedule expression is not statically known",
                ));
            } else if let Some(expr) = unquote(value) {
                let mut meta = yaml_meta(SourceKind::Sam, rel, bytes);
                meta.kind = SourceKind::Sam;
                extraction.schedules.push(Extracted {
                    expr,
                    dialect: Dialect::Aws,
                    runtime,
                    zone: if runtime == Runtime::EventbridgeScheduler {
                        zone.clone()
                    } else {
                        None
                    },
                    zone_source: if runtime == Runtime::EventbridgeScheduler && zone.is_some() {
                        ZoneSource::YamlKey
                    } else {
                        ZoneSource::None
                    },
                    line: line_number,
                    col_utf16: col.saturating_add(1),
                    meta,
                    notes: Vec::new(),
                    name: None,
                    command: None,
                    raw: None,
                });
            }
        }
        if let Some(rest) = trimmed.strip_prefix("MaximumWindowInMinutes:") {
            let value = rest.trim();
            let col = utf16_col(line, line.find("MaximumWindowInMinutes:").unwrap_or(0));
            let valid = value
                .parse::<i64>()
                .is_ok_and(|number| (1..=1440).contains(&number));
            if !valid {
                extraction.findings.push(aws_finding(
                    line_number,
                    col,
                    value.len(),
                    "MaximumWindowInMinutes must be 1-1440",
                ));
            }
        }
        line_number = line_number.saturating_add(1);
    }
}

fn unquote(text: &str) -> Option<String> {
    let text = text.trim();
    if let Some(inner) = text
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
    {
        Some(inner.to_string())
    } else if let Some(inner) = text
        .strip_prefix('\'')
        .and_then(|value| value.strip_suffix('\''))
    {
        Some(inner.to_string())
    } else if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Extract AWS `EventBridge` schedules from a `serverless.yml` file.
pub(crate) fn extract_serverless(bytes: &str, rel: &str, budget: &YamlBudget) -> Extraction {
    let mut extraction = Extraction::default();
    let root = match parse_many(bytes, budget) {
        Ok(documents) => documents.into_iter().next(),
        Err(failure) => {
            if matches!(
                failure.kind,
                YamlFailureKind::Budget | YamlFailureKind::Duplicate
            ) {
                extraction.findings.push(FindingDraft::at(
                    match failure.kind {
                        YamlFailureKind::Budget => "SC005",
                        YamlFailureKind::Duplicate => "SC011",
                        YamlFailureKind::Parse => "SC004",
                    },
                    failure.line,
                    failure.col,
                    failure.line,
                    failure.col.saturating_add(1),
                    failure.message,
                ));
            }
            None
        }
    };
    let Some(root) = root else {
        return extraction;
    };
    let Some(entries) = root.value.as_map() else {
        return extraction;
    };
    let Some(functions) = map_get(entries, "functions").and_then(|value| value.value.as_map())
    else {
        return extraction;
    };
    for (function_name, function) in functions {
        let Some(function_entries) = function.value.as_map() else {
            continue;
        };
        let name = function_name.value.key_text();
        let Some(events) =
            map_get(function_entries, "events").and_then(|value| value.value.as_seq())
        else {
            continue;
        };
        for event in events {
            let Some(event_entries) = event.value.as_map() else {
                continue;
            };
            let Some(schedule) = map_get(event_entries, "schedule") else {
                continue;
            };
            process_serverless_schedule(bytes, rel, schedule, 0, name.as_deref(), &mut extraction);
        }
    }
    extraction
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one serverless schedule walker handles string and object forms, method and timezone"
)]
fn process_serverless_schedule(
    bytes: &str,
    rel: &str,
    schedule: &Spanned<YamlNode>,
    line_offset: u32,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let Some(entries) = schedule.value.as_map() else {
        if let Some(text) = schedule.value.as_text() {
            emit_serverless_value(
                bytes,
                rel,
                schedule,
                text,
                Runtime::EventbridgeRule,
                None,
                ZoneSource::None,
                line_offset,
                name,
                extraction,
            );
        }
        return;
    };
    let method = map_text(entries, "method").unwrap_or("eventBus");
    let runtime = if method.eq_ignore_ascii_case("scheduler") {
        Runtime::EventbridgeScheduler
    } else {
        Runtime::EventbridgeRule
    };
    let mut zone = None;
    let mut zone_source = ZoneSource::None;
    if let Some(timezone) = map_get(entries, "timezone").and_then(|value| value.value.as_text()) {
        if runtime == Runtime::EventbridgeScheduler {
            match validate_zone(timezone) {
                Ok(spec) => {
                    zone = Some(spec);
                    zone_source = ZoneSource::YamlKey;
                }
                Err(message) => {
                    let loc = scalar_loc(
                        bytes,
                        map_get(entries, "timezone").expect("just read"),
                        line_offset,
                    );
                    extraction.findings.push(aws_finding(
                        loc.line,
                        loc.col,
                        timezone.len(),
                        &message,
                    ));
                    return;
                }
            }
        } else {
            let loc = scalar_loc(
                bytes,
                map_get(entries, "timezone").expect("just read"),
                line_offset,
            );
            extraction.findings.push(aws_finding(
                loc.line,
                loc.col,
                timezone.len(),
                "timezone is only valid with method: scheduler",
            ));
        }
    }
    for key in ["rate", "cron", "schedule", "scheduleExpression"] {
        let Some(value) = map_get(entries, key) else {
            continue;
        };
        if let Some(text) = value.value.as_text() {
            emit_serverless_value(
                bytes,
                rel,
                value,
                text,
                runtime,
                zone.clone(),
                zone_source,
                line_offset,
                name,
                extraction,
            );
        } else if let Some(items) = value.value.as_seq() {
            for item in items {
                if let Some(text) = item.value.as_text() {
                    emit_serverless_value(
                        bytes,
                        rel,
                        item,
                        text,
                        runtime,
                        zone.clone(),
                        zone_source,
                        line_offset,
                        name,
                        extraction,
                    );
                }
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: one serverless schedule call names its source, runtime, zone and output"
)]
fn emit_serverless_value(
    bytes: &str,
    rel: &str,
    node: &Spanned<YamlNode>,
    text: &str,
    runtime: Runtime,
    zone: Option<ZoneSpec>,
    zone_source: ZoneSource,
    line_offset: u32,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let loc = scalar_loc(bytes, node, line_offset);
    if text.contains("  ") {
        extraction.findings.push(aws_finding(
            loc.line,
            loc.col,
            text.len(),
            "Serverless will reject: schedule expressions need single spaces",
        ));
    }
    let mut meta = yaml_meta(SourceKind::Serverless, rel, bytes);
    meta.kind = SourceKind::Serverless;
    extraction.schedules.push(Extracted {
        expr: text.to_string(),
        dialect: Dialect::Aws,
        runtime,
        zone,
        zone_source,
        line: loc.line,
        col_utf16: loc.col,
        meta,
        notes: Vec::new(),
        name: name.map(str::to_string),
        command: None,
        raw: None,
    });
}

fn map_get<'a>(
    entries: &'a [(Spanned<YamlNode>, Spanned<YamlNode>)],
    key: &str,
) -> Option<&'a Spanned<YamlNode>> {
    entries
        .iter()
        .find(|(candidate, _)| candidate.value.key_text().as_deref() == Some(key))
        .map(|(_, value)| value)
}

fn map_text<'a>(
    entries: &'a [(Spanned<YamlNode>, Spanned<YamlNode>)],
    key: &str,
) -> Option<&'a str> {
    map_get(entries, key).and_then(|value| value.value.as_text())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terraform_scheduler_schedule_is_extracted_with_zone() {
        let tf = "resource \"aws_scheduler_schedule\" \"nightly\" {\n  schedule_expression = \"cron(0 9 ? * 2-6 *)\"\n  schedule_expression_timezone = \"Europe/Berlin\"\n  flexible_time_window { mode = \"OFF\" }\n}\n";
        let extraction = extract_terraform(tf, "main.tf");
        assert_eq!(extraction.schedules.len(), 1);
        assert_eq!(
            extraction.schedules[0].runtime,
            Runtime::EventbridgeScheduler
        );
        assert_eq!(extraction.schedules[0].expr, "cron(0 9 ? * 2-6 *)");
        assert!(extraction.schedules[0].zone.is_some());
    }

    #[test]
    fn terraform_interpolation_is_not_guessed() {
        let tf = "resource \"aws_cloudwatch_event_rule\" \"r\" {\n  schedule_expression = \"${var.cron}\"\n}\n";
        let extraction = extract_terraform(tf, "main.tf");
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings[0].rule, "SC008");
    }

    #[test]
    fn serverless_rule_and_scheduler_are_extracted() {
        let yaml = "functions:\n  a:\n    events:\n      - schedule: rate(5 minutes)\n      - schedule:\n          rate: cron(0 9 ? * 2-6 *)\n          method: scheduler\n          timezone: America/New_York\n";
        let extraction = extract_serverless(yaml, "serverless.yml", &YamlBudget::default());
        assert_eq!(extraction.schedules.len(), 2);
        assert_eq!(extraction.schedules[0].runtime, Runtime::EventbridgeRule);
        assert_eq!(
            extraction.schedules[1].runtime,
            Runtime::EventbridgeScheduler
        );
        assert!(extraction.schedules[1].zone.is_some());
    }

    #[test]
    fn cloudformation_rule_and_scheduler_are_extracted() {
        let yaml = "AWSTemplateFormatVersion: '2010-09-09'\nResources:\n  Rule:\n    Type: AWS::Events::Rule\n    Properties:\n      ScheduleExpression: \"cron(0 12 * * ? *)\"\n  Sched:\n    Type: AWS::Scheduler::Schedule\n    Properties:\n      ScheduleExpression: \"cron(0 9 ? * 2-6 *)\"\n      ScheduleExpressionTimezone: \"Europe/Berlin\"\n      FlexibleTimeWindow:\n        Mode: FLEXIBLE\n        MaximumWindowInMinutes: 15\n";
        let extraction = extract_sam(yaml, "template.yaml", &YamlBudget::default());
        assert_eq!(extraction.schedules.len(), 2);
        assert_eq!(extraction.schedules[0].runtime, Runtime::EventbridgeRule);
        assert_eq!(
            extraction.schedules[1].runtime,
            Runtime::EventbridgeScheduler
        );
        assert!(extraction.schedules[1].zone.is_some());
        assert!(extraction.findings.is_empty());
    }

    #[test]
    fn flexible_window_out_of_range_is_a_finding() {
        let yaml = "Resources:\n  Sched:\n    Type: AWS::Scheduler::Schedule\n    Properties:\n      ScheduleExpression: \"cron(0 9 ? * 2-6 *)\"\n      FlexibleTimeWindow:\n        Mode: FLEXIBLE\n        MaximumWindowInMinutes: 1441\n";
        let extraction = extract_sam(yaml, "template.yaml", &YamlBudget::default());
        assert_eq!(extraction.schedules.len(), 1);
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC008");
    }
}
