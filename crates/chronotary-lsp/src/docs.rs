//! Diagnostics, hover and proved code actions for one buffer.

use std::collections::HashMap;

use chronotary_core::{
    DecideCtx, Dialect, DomItem, EvalCtx, Evidence, Explanation, Limits, LintCtx, LintFinding,
    LintId, Occurrence, Pair, ParseOptions, Runtime, Schedule, Severity, Span, Trigger, ZoneSource,
    ZoneSpec, decide_eq, explain, json::runtime_label, lint, parse, tzdata_version, utf16_col,
};
use chronotary_scan::{Extracted, Finding, ScanOptions, SourceKind};
use jiff::Timestamp;
use lsp_types::{
    CodeAction, CodeActionKind, CodeDescription, Diagnostic, DiagnosticSeverity, Hover,
    HoverContents, MarkupContent, MarkupKind, NumberOrString, Position, Range, TextEdit, Uri,
    WorkspaceEdit,
};

use crate::server::{MAX_DOCUMENT_BYTES, Settings};

/// Map scanner findings of one in-memory document to LSP diagnostics.
pub(crate) fn diagnostics(uri: &str, text: &str, settings: &Settings, now: i64) -> Vec<Diagnostic> {
    if text.len() > MAX_DOCUMENT_BYTES {
        return vec![oversized_diagnostic()];
    }
    let options = scan_options(settings, now);
    let Ok(report) = chronotary_scan::scan_document(uri, &path_hint(uri), text, &options, None)
    else {
        return Vec::new();
    };
    report
        .findings
        .iter()
        .map(diagnostic_from_finding)
        .collect()
}

/// Explain the cron value under the cursor and list its next five runs.
pub(crate) fn hover(
    uri: &str,
    text: &str,
    position: Position,
    settings: &Settings,
    now: i64,
) -> Option<Hover> {
    let now_ts = Timestamp::from_second(now).ok()?;
    let extracted = extract_document(uri, text, settings);
    for item in &extracted {
        let range = range_of(item);
        if !inside(position, range) {
            continue;
        }
        let schedule = parse_extracted(item)?;
        let context = EvalCtx::for_schedule(&schedule, None, None, Limits::default()).ok()?;
        let explanation = explain(&schedule, &context, now_ts, 5).ok()?;
        let value = hover_markdown(&schedule, &context, &explanation, item, settings, now_ts);
        let contents = HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        });
        return Some(Hover {
            contents,
            range: Some(range),
        });
    }
    None
}

/// Offer only the quick fixes whose equality proof is exact.
pub(crate) fn code_actions(
    uri: &str,
    text: &str,
    _range: Range,
    settings: &Settings,
    now: i64,
) -> Vec<CodeAction> {
    let Ok(now_ts) = Timestamp::from_second(now) else {
        return Vec::new();
    };
    let mut actions = Vec::new();
    let extracted = extract_document(uri, text, settings);
    for item in &extracted {
        let Some(schedule) = parse_extracted(item) else {
            continue;
        };
        let Ok(mut context) = LintCtx::for_schedule(&schedule, None, now_ts, &item.meta) else {
            continue;
        };
        let Ok(findings) = lint(&schedule, &mut context) else {
            continue;
        };
        let cp004 = findings.iter().any(|finding| {
            finding.rule == LintId::CP004 && finding.span == Some(schedule.flags.dom.text)
        });
        if cp004
            && matches!(item.runtime, Runtime::K8s | Runtime::Robfig)
            && let Some(action) = cp004_action(uri, item, &schedule, now_ts)
        {
            actions.push(action);
        }
        if findings.iter().any(|finding| finding.rule == LintId::CP003)
            && let Some(action) = cp003_action(uri, item, &schedule, now_ts)
        {
            actions.push(action);
        }
    }
    actions.extend(quote_actions(uri, text, settings, now));
    actions
}

fn extract_document(uri: &str, text: &str, settings: &Settings) -> Vec<Extracted> {
    let mut extracted = chronotary_scan::extract_in_memory(&path_hint(uri), text);
    for item in &mut extracted {
        if matches!(item.meta.kind, SourceKind::Crontab | SourceKind::CronD) {
            item.runtime = settings.runtime_crontab;
        }
        if item.zone.is_none()
            && item.meta.kind == SourceKind::K8sCronJob
            && let Some(zone) = &settings.assume_k8s_zone
        {
            item.zone = Some(zone.clone());
            item.zone_source = ZoneSource::Flag;
        }
    }
    extracted
}

fn scan_options(settings: &Settings, now: i64) -> ScanOptions {
    ScanOptions {
        fail_on: settings.fail_on,
        runtime_crontab: settings.runtime_crontab,
        assume_k8s_zone: settings.assume_k8s_zone.clone(),
        now,
        ..ScanOptions::default()
    }
}

fn path_hint(uri: &str) -> String {
    let raw = uri.strip_prefix("file://").unwrap_or(uri);
    let normalized = raw.replace('\\', "/");
    if let Some(index) = normalized.find(".github/workflows/") {
        return normalized.get(index..).unwrap_or(&normalized).to_string();
    }
    let trimmed = normalized.trim_start_matches('/');
    if trimmed.is_empty() {
        normalized
    } else {
        trimmed.to_string()
    }
}

fn parse_extracted(item: &Extracted) -> Option<Schedule> {
    parse(
        &item.expr,
        &ParseOptions {
            dialect: item.dialect,
            runtime: Some(item.runtime),
            zone: item.zone.clone(),
            limits: Limits::default(),
        },
    )
    .ok()
}

fn range_of(item: &Extracted) -> Range {
    let start_line = item.line.saturating_sub(1);
    let start_character = item.col_utf16.saturating_sub(1);
    let newline_count = item.expr.matches('\n').count();
    let end = if newline_count == 0 {
        Position {
            line: start_line,
            character: start_character.saturating_add(utf16_len(&item.expr)),
        }
    } else {
        let last = item.expr.rsplit('\n').next().unwrap_or("");
        Position {
            line: start_line.saturating_add(u32::try_from(newline_count).unwrap_or(u32::MAX)),
            character: utf16_len(last),
        }
    };
    Range {
        start: Position {
            line: start_line,
            character: start_character,
        },
        end,
    }
}

fn inside(position: Position, range: Range) -> bool {
    let after_start = position.line > range.start.line
        || (position.line == range.start.line && position.character >= range.start.character);
    let before_end = position.line < range.end.line
        || (position.line == range.end.line && position.character <= range.end.character);
    after_start && before_end
}

fn hover_markdown(
    schedule: &Schedule,
    context: &EvalCtx<'_>,
    explanation: &Explanation,
    item: &Extracted,
    settings: &Settings,
    now: Timestamp,
) -> String {
    let mut blocks = Vec::new();
    blocks.push(format!(
        "**{}**",
        header_text(schedule, context, &explanation.sentence)
    ));
    blocks.push(format!("Next 5: {}", next_rows(explanation, context)));
    let evidence = Evidence::ExactPeriodProof {
        tzdata: tzdata_version(),
        from: now,
    }
    .text();
    blocks.push(format!("Evidence: {evidence}"));
    let notes = lint_notes(schedule, item, settings, now);
    if !notes.is_empty() {
        blocks.push(format!("⚠ {}", notes.join("\n⚠ ")));
    }
    if !explanation.notes.is_empty() {
        blocks.push(explanation.notes.join("\n"));
    }
    blocks.join("\n\n")
}

fn header_text(schedule: &Schedule, context: &EvalCtx<'_>, sentence: &str) -> String {
    if sentence.contains("(runtime ") {
        sentence.to_string()
    } else {
        format!(
            "{sentence} (runtime {}, DST rule {})",
            runtime_label(schedule.runtime),
            context.row().id
        )
    }
}

fn next_rows(explanation: &Explanation, context: &EvalCtx<'_>) -> String {
    if explanation.next.is_empty() {
        return "none".to_string();
    }
    explanation
        .next
        .iter()
        .map(|occurrence| next_row(occurrence, context))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn next_row(occurrence: &Occurrence, context: &EvalCtx<'_>) -> String {
    let local = occurrence.local;
    let stamp = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.year(),
        local.month(),
        local.day(),
        local.hour(),
        local.minute()
    );
    let abbreviation = context.zone().abbreviation_at(occurrence.instant);
    let utc = utc_time(occurrence.instant);
    format!("{stamp} {abbreviation} ({utc})")
}

fn utc_time(instant: Timestamp) -> String {
    let text = instant.to_string();
    let Some((_, rest)) = text.split_once('T') else {
        return text;
    };
    match rest.get(..5) {
        Some(hours_minutes) => format!("{hours_minutes}Z"),
        None => text,
    }
}

fn lint_notes(
    schedule: &Schedule,
    item: &Extracted,
    settings: &Settings,
    now: Timestamp,
) -> Vec<String> {
    let Ok(mut context) = LintCtx::for_schedule(schedule, None, now, &item.meta) else {
        return Vec::new();
    };
    let findings = lint(schedule, &mut context).unwrap_or_default();
    findings
        .iter()
        .filter(|finding| severity_rank(finding.severity) >= severity_rank(settings.fail_on))
        .map(|finding| format!("{}: {}", finding.rule, finding_text(finding)))
        .collect()
}

fn finding_text(finding: &LintFinding) -> String {
    match finding.help.as_deref() {
        Some(help) => finding.message.strip_suffix(help).map_or_else(
            || finding.message.clone(),
            |text| text.trim_end().to_string(),
        ),
        None => finding.message.clone(),
    }
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
        Severity::Note => 0,
    }
}

fn exact_equal(left: &Schedule, right: &Schedule, now: Timestamp) -> bool {
    let context = DecideCtx {
        from: now,
        certifier: None,
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    match decide_eq(left, right, &context) {
        Ok(verdict) => {
            verdict.equal
                && matches!(
                    verdict.evidence,
                    Evidence::ExactPeriodProof { .. } | Evidence::ExactFiniteSpan { .. }
                )
        }
        Err(_) => false,
    }
}

fn cp004_action(
    uri: &str,
    item: &Extracted,
    schedule: &Schedule,
    now: Timestamp,
) -> Option<CodeAction> {
    let field = slice_span(&item.expr, schedule.flags.dom.text)?;
    let digits: String = field
        .strip_prefix("*/")?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let step = digits.parse::<u32>().ok()?;
    if step <= 1 {
        return None;
    }
    let replacement = format!("1-31/{step}");
    let edited_expr = replace_span(&item.expr, schedule.flags.dom.text, &replacement)?;
    let edited_doc = parse_with(&edited_expr, item.dialect, item.runtime, item.zone.clone())?;
    if !exact_equal(schedule, &edited_doc, now) {
        return None;
    }
    let edited_k8s = parse_with(&edited_expr, Dialect::K8s, Runtime::K8s, item.zone.clone())?;
    let edited_cronie = parse_with(
        &edited_expr,
        Dialect::Vixie,
        Runtime::Cronie,
        item.zone.clone(),
    )?;
    if !exact_equal(&edited_k8s, &edited_cronie, now) {
        return None;
    }
    let title = format!("Make the OR portable: {replacement}");
    let edit = edit_for_span(item, schedule.flags.dom.text, replacement);
    code_action(title, uri, edit)
}

fn cp003_action(
    uri: &str,
    item: &Extracted,
    schedule: &Schedule,
    now: Timestamp,
) -> Option<CodeAction> {
    if !dom_is_full(schedule) {
        return None;
    }
    let edited_expr = replace_span(&item.expr, schedule.flags.dom.text, "*")?;
    let edited = parse_with(&edited_expr, item.dialect, item.runtime, item.zone.clone())?;
    if !exact_equal(schedule, &edited, now) {
        return None;
    }
    let edit = edit_for_span(item, schedule.flags.dom.text, "*".to_string());
    code_action("Remove the redundant day-of-month".to_string(), uri, edit)
}

fn dom_is_full(schedule: &Schedule) -> bool {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return false;
    };
    if calendar
        .day
        .dom
        .iter()
        .any(|item| !matches!(item, DomItem::Days(_)))
    {
        return false;
    }
    (1..=31u8).all(|day| {
        calendar
            .day
            .dom
            .iter()
            .any(|item| matches!(item, DomItem::Days(bits) if bits.contains(day)))
    })
}

fn parse_with(
    expression: &str,
    dialect: Dialect,
    runtime: Runtime,
    zone: Option<ZoneSpec>,
) -> Option<Schedule> {
    parse(
        expression,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .ok()
}

fn slice_span(source: &str, span: Span) -> Option<&str> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    source.get(start..end)
}

fn replace_span(source: &str, span: Span, replacement: &str) -> Option<String> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    let before = source.get(..start)?;
    let after = source.get(end..)?;
    Some(format!("{before}{replacement}{after}"))
}

fn edit_for_span(item: &Extracted, span: Span, new_text: String) -> TextEdit {
    let line = item.line.saturating_sub(1);
    let base = item.col_utf16.saturating_sub(1);
    let start = base.saturating_add(utf16_col(&item.expr, span.start).saturating_sub(1));
    let end = base.saturating_add(utf16_col(&item.expr, span.end).saturating_sub(1));
    TextEdit::new(
        Range {
            start: Position {
                line,
                character: start,
            },
            end: Position {
                line,
                character: end,
            },
        },
        new_text,
    )
}

#[expect(
    clippy::mutable_key_type,
    reason = "INVARIANT: the single URI key is cloned from an immutable string and never mutated"
)]
fn code_action(title: String, uri: &str, edit: TextEdit) -> Option<CodeAction> {
    let uri = uri.parse::<Uri>().ok()?;
    let mut changes = HashMap::new();
    changes.insert(uri, vec![edit]);
    let edit = WorkspaceEdit {
        changes: Some(changes),
        ..WorkspaceEdit::default()
    };
    Some(CodeAction {
        title,
        kind: Some(CodeActionKind::QUICKFIX),
        diagnostics: None,
        edit: Some(edit),
        command: None,
        is_preferred: None,
        disabled: None,
        data: None,
    })
}

fn quote_actions(uri: &str, text: &str, settings: &Settings, now: i64) -> Vec<CodeAction> {
    let options = scan_options(settings, now);
    let Ok(report) = chronotary_scan::scan_document(uri, &path_hint(uri), text, &options, None)
    else {
        return Vec::new();
    };
    report
        .findings
        .iter()
        .filter(|finding| {
            finding.rule == "SC004" && finding.message.contains("quote the cron string")
        })
        .filter_map(|finding| quote_action(uri, text, finding))
        .collect()
}

fn quote_action(uri: &str, text: &str, finding: &Finding) -> Option<CodeAction> {
    let line_index = usize::try_from(finding.line.saturating_sub(1)).ok()?;
    let raw = text.split('\n').nth(line_index)?;
    let line = raw.strip_suffix('\r').unwrap_or(raw);
    let colon = line.find("cron:")?;
    let after = line.get(colon.saturating_add(5)..)?;
    let leading = after.len().saturating_sub(after.trim_start().len());
    let value_start = colon.saturating_add(5).saturating_add(leading);
    let value_end = line.trim_end().len();
    if value_end <= value_start {
        return None;
    }
    let value = line.get(value_start..value_end)?;
    if value.starts_with('\'') || value.starts_with('"') {
        return None;
    }
    let new_text = format!("'{value}'");
    let start = utf16_len(line.get(..value_start)?);
    let end = utf16_len(line.get(..value_end)?);
    let edit = TextEdit::new(
        Range {
            start: Position {
                line: finding.line.saturating_sub(1),
                character: start,
            },
            end: Position {
                line: finding.line.saturating_sub(1),
                character: end,
            },
        },
        new_text,
    );
    code_action("Quote the cron string".to_string(), uri, edit)
}

fn diagnostic_from_finding(finding: &Finding) -> Diagnostic {
    let range = Range {
        start: Position {
            line: finding.line.saturating_sub(1),
            character: finding.col.saturating_sub(1),
        },
        end: Position {
            line: finding.end_line.saturating_sub(1),
            character: finding.end_col.saturating_sub(1),
        },
    };
    let severity = match finding.severity {
        Severity::Error => DiagnosticSeverity::ERROR,
        Severity::Warning => DiagnosticSeverity::WARNING,
        Severity::Note => DiagnosticSeverity::INFORMATION,
    };
    let code = NumberOrString::String(finding.rule.clone());
    let mut diagnostic = Diagnostic::new(
        range,
        Some(severity),
        Some(code),
        Some("chronotary".to_string()),
        finding.message.clone(),
        None,
        None,
    );
    diagnostic.code_description = code_description(&finding.rule);
    diagnostic
}

fn oversized_diagnostic() -> Diagnostic {
    let mut diagnostic = Diagnostic::new(
        Range::default(),
        Some(DiagnosticSeverity::INFORMATION),
        Some(NumberOrString::String("SC002".to_string())),
        Some("chronotary".to_string()),
        format!("file too large: larger than {MAX_DOCUMENT_BYTES} bytes"),
        None,
        None,
    );
    diagnostic.code_description = code_description("SC002");
    diagnostic
}

fn code_description(rule: &str) -> Option<CodeDescription> {
    let href = chronotary_scan::rule_help_uri(rule, env!("CARGO_PKG_VERSION"))?;
    let href = href.parse::<Uri>().ok()?;
    Some(CodeDescription { href })
}

fn utf16_len(text: &str) -> u32 {
    u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX)
}
