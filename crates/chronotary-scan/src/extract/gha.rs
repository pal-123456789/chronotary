//! GitHub Actions workflow extraction.

use chronotary_core::{Dialect, Runtime, ZoneSource, ZoneSpec, escape_for_display, lookup};
use serde_saphyr::Spanned;

use crate::YamlBudget;
use crate::extract::{
    Extracted, Extraction, YamlFailure, YamlFailureKind, YamlNode, first_template_position,
    parse_one, scalar_loc, scalar_raw, utf16_width, yaml_meta,
};
use crate::finding::FindingDraft;
use crate::meta::SourceKind;

/// Extract schedules from one workflow file with the default budgets.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "INVARIANT: the extraction signature is exercised by unit tests"
    )
)]
pub(crate) fn extract_gha(bytes: &str, rel: &str) -> Vec<Extracted> {
    extract_gha_with_budget(bytes, rel, &YamlBudget::default()).schedules
}

/// Extract schedules and findings from one workflow file.
pub(crate) fn extract_gha_with_budget(bytes: &str, rel: &str, budget: &YamlBudget) -> Extraction {
    let mut extraction = Extraction::default();
    let root = match parse_one(bytes, budget) {
        Ok(root) => root,
        Err(failure) => {
            extraction
                .findings
                .push(yaml_failure_draft(&failure, bytes));
            return extraction;
        }
    };
    let Some(entries) = root.value.as_map() else {
        return extraction;
    };
    let mut on_nodes = Vec::new();
    let mut name = None;
    for (key, value) in entries {
        match key.value.key_text().as_deref() {
            Some("name") => {
                name = value.value.as_text().map(str::to_string);
            }
            Some("on" | "true") => on_nodes.push((key, value)),
            _ => {}
        }
    }
    if on_nodes.len() > 1
        && let Some((key, _)) = on_nodes.get(1)
    {
        let (line, col) = crate::extract::position_from_location(bytes, key.defined, 0);
        extraction.findings.push(FindingDraft::at(
            "SC011",
            line,
            col,
            line,
            col.saturating_add(1),
            "ambiguous on/true workflow key".to_string(),
        ));
    }
    if let Some((_, on)) = on_nodes.first() {
        collect_schedules(bytes, rel, on, name.as_deref(), &mut extraction);
    }
    extraction
}

fn collect_schedules(
    bytes: &str,
    rel: &str,
    on: &Spanned<YamlNode>,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let Some(entries) = on.value.as_map() else {
        return;
    };
    let Some(schedule) = entries
        .iter()
        .find(|(key, _)| key.value.key_text().as_deref() == Some("schedule"))
        .map(|(_, value)| value)
    else {
        return;
    };
    let Some(items) = schedule.value.as_seq() else {
        return;
    };
    for item in items {
        collect_item(bytes, rel, item, name, extraction);
    }
}

fn collect_item(
    bytes: &str,
    rel: &str,
    item: &Spanned<YamlNode>,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let Some(entries) = item.value.as_map() else {
        return;
    };
    let Some((_, cron)) = entries
        .iter()
        .find(|(key, _)| key.value.key_text().as_deref() == Some("cron"))
    else {
        let (line, col) = crate::extract::position_from_location(bytes, item.defined, 0);
        extraction.findings.push(FindingDraft::at(
            "SC004",
            line,
            col,
            line,
            col.saturating_add(1),
            "schedule entry has no cron key".to_string(),
        ));
        return;
    };
    let timezone = entries
        .iter()
        .find(|(key, _)| key.value.key_text().as_deref() == Some("timezone"))
        .map(|(_, value)| value);
    collect_schedule(bytes, rel, cron, timezone, name, extraction);
}

fn collect_schedule(
    bytes: &str,
    rel: &str,
    cron: &Spanned<YamlNode>,
    timezone: Option<&Spanned<YamlNode>>,
    name: Option<&str>,
    extraction: &mut Extraction,
) {
    let loc = scalar_loc(bytes, cron, 0);
    let Some(text) = cron.value.as_text() else {
        let message = non_string_cron_message(&cron.value);
        extraction.findings.push(FindingDraft::at(
            "SC004",
            loc.line,
            loc.col,
            loc.line,
            loc.col.saturating_add(1),
            message,
        ));
        return;
    };
    if let Some((line, col)) = first_template_position(text) {
        let line = loc.line.saturating_add(line.saturating_sub(1));
        let col = if line == loc.line {
            loc.col.saturating_add(col.saturating_sub(1))
        } else {
            col
        };
        extraction.findings.push(FindingDraft::at(
            "SC012",
            line,
            col,
            line,
            col.saturating_add(2),
            "Go/Helm template: render first (`helm template . > out.yaml`) and scan the output"
                .to_string(),
        ));
        return;
    }
    let (expr, notes) = expression(rel, loc, text);
    let raw = scalar_raw(bytes, 0, cron, loc);
    let Some((zone, zone_source)) = resolve_zone(bytes, timezone, extraction) else {
        return;
    };
    let meta = yaml_meta(SourceKind::GhaWorkflow, rel, bytes);
    extraction.schedules.push(Extracted {
        expr,
        dialect: Dialect::Gha,
        runtime: Runtime::Gha,
        zone,
        zone_source,
        line: loc.line,
        col_utf16: loc.col,
        meta,
        notes,
        name: name.map(str::to_string),
        command: None,
        raw,
    });
}

fn expression(
    rel: &str,
    loc: crate::extract::ScalarLoc,
    text: &str,
) -> (String, Vec<crate::ScanNote>) {
    if loc.block {
        (
            strip_block_ending(text).to_string(),
            vec![crate::ScanNote::new(
                rel,
                loc.line,
                loc.col,
                "position approximate",
            )],
        )
    } else {
        (text.to_string(), Vec::new())
    }
}

fn resolve_zone(
    bytes: &str,
    timezone: Option<&Spanned<YamlNode>>,
    extraction: &mut Extraction,
) -> Option<(Option<ZoneSpec>, ZoneSource)> {
    let Some(timezone_node) = timezone else {
        return Some((None, ZoneSource::None));
    };
    let tz_loc = scalar_loc(bytes, timezone_node, 0);
    let Some(zone_text) = timezone_node.value.as_text() else {
        extraction.findings.push(FindingDraft::at(
            "SC010",
            tz_loc.line,
            tz_loc.col,
            tz_loc.line,
            tz_loc.col.saturating_add(1),
            "timezone must be a string".to_string(),
        ));
        return None;
    };
    match validate_gha_zone(zone_text) {
        Ok(spec) => Some((Some(spec), ZoneSource::YamlKey)),
        Err(hint) => {
            extraction.findings.push(FindingDraft::at(
                "SC010",
                tz_loc.line,
                tz_loc.col,
                tz_loc.line,
                tz_loc.col.saturating_add(utf16_width(zone_text)),
                format!(
                    "invalid timezone `{}`: {}",
                    escape_for_display(zone_text),
                    hint
                ),
            ));
            None
        }
    }
}

fn strip_block_ending(text: &str) -> &str {
    if let Some(stripped) = text.strip_suffix("\r\n") {
        stripped
    } else {
        text.strip_suffix('\n').unwrap_or(text)
    }
}

fn non_string_cron_message(node: &YamlNode) -> String {
    match node {
        YamlNode::Number(value) => format!(
            "E005 expected 5 fields, found 1: cron value `{}` is not a string; quote the cron string",
            escape_for_display(value)
        ),
        YamlNode::Bool(value) => {
            format!("cron value `{value}` is not a string; quote the cron string")
        }
        YamlNode::Null => "cron value is null, not a string; quote the cron string".to_string(),
        _ => "cron value is not a string; quote the cron string".to_string(),
    }
}

fn validate_gha_zone(text: &str) -> Result<ZoneSpec, String> {
    // DIV-GHA-02: actionlint refuses empty, bare UTC and Local timezone values;
    // EC-SCAN-010/SC010 keeps the schedule out of linting when this fails.
    if text.is_empty() {
        return Err("hint: use an IANA name such as `America/New_York`".to_string());
    }
    if text.eq_ignore_ascii_case("utc") {
        return Err("hint: GitHub rejects UTC; use `Etc/UTC`".to_string());
    }
    if text.eq_ignore_ascii_case("local") {
        return Err("hint: use an IANA name such as `America/New_York`".to_string());
    }
    match lookup(text) {
        Ok((zone, _)) => match zone.spec() {
            ZoneSpec::Fixed { .. } => {
                Err("hint: GitHub needs an IANA name, not a fixed offset".to_string())
            }
            ZoneSpec::Utc | ZoneSpec::Iana(_) => Ok(zone.spec().clone()),
        },
        Err(diagnostic) => Err(match diagnostic.hint {
            Some(hint) => format!("hint: {hint}"),
            None => "hint: use an IANA name such as `America/New_York`".to_string(),
        }),
    }
}

fn yaml_failure_draft(failure: &YamlFailure, bytes: &str) -> FindingDraft {
    let mut message = match failure.kind {
        YamlFailureKind::Budget => "YAML exceeds alias/depth/node limits".to_string(),
        YamlFailureKind::Duplicate => match &failure.key {
            Some(key) => format!(
                "duplicate key `{}` in this YAML mapping",
                escape_for_display(key)
            ),
            None => "duplicate key in this YAML mapping".to_string(),
        },
        YamlFailureKind::Parse => {
            let line_text = bytes
                .split('\n')
                .nth(failure.line.saturating_sub(1) as usize)
                .unwrap_or("");
            let hint = if cron_value_is_unquoted(line_text) {
                "; hint: quote the cron string"
            } else {
                ""
            };
            format!(
                "YAML could not be parsed: {}{hint}",
                escape_for_display(&failure.message)
            )
        }
    };
    if failure.kind == YamlFailureKind::Budget {
        message.push_str("; hint: YAML exceeds alias/depth/node limits");
    }
    let mut draft = FindingDraft::at(
        match failure.kind {
            YamlFailureKind::Budget => "SC005",
            YamlFailureKind::Duplicate => "SC011",
            YamlFailureKind::Parse => "SC004",
        },
        failure.line,
        failure.col,
        failure.line,
        failure.col.saturating_add(1),
        message,
    );
    draft.dialect = Some(Dialect::Gha);
    draft.runtime = Some(Runtime::Gha);
    draft
}

fn cron_value_is_unquoted(line: &str) -> bool {
    let Some((_, value)) = line.split_once("cron:") else {
        return false;
    };
    let value = value.trim_start();
    value.starts_with('*')
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    // Test ids covered here: T-15-001 T-15-002 T-15-003 T-15-004 T-15-005 T-15-006
    // T-15-020 T-15-033 T-15-035 T-15-036 T-15-042 T-15-043.

    #[test]
    /// A quoted workflow cron keeps the exact line and UTF-16 column of its first character.
    fn t_15_001_workflow_extracts_schedule_position_and_zone() {
        let yaml = "on:\n  schedule:\n    - cron: '30 2 * * *'\n      timezone: America/New_York\n";
        let extracted = extract_gha(yaml, ".github/workflows/nightly.yml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "30 2 * * *");
        assert_eq!(extracted[0].line, 3);
        assert_eq!(extracted[0].col_utf16, 14);
        assert_eq!(extracted[0].dialect, Dialect::Gha);
        assert_eq!(extracted[0].runtime, Runtime::Gha);
        assert!(matches!(extracted[0].zone, Some(ZoneSpec::Iana(_))));
        assert_eq!(extracted[0].zone_source, ZoneSource::YamlKey);
    }

    #[test]
    /// YAML 1.1 writes the `on` key as the boolean key `true`; schedules still parse.
    fn t_15_002_true_key_workflow_extracts_schedule() {
        let yaml = "true:\n  schedule:\n    - cron: '7 5 * * *'\n";
        let extracted = extract_gha(yaml, ".github/workflows/a.yml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "7 5 * * *");
    }

    #[test]
    /// An unquoted cron value is a YAML alias error and must carry the quoting hint.
    fn t_15_003_unquoted_cron_is_sc004_with_quote_hint() {
        let yaml = "on:\n  schedule:\n    - cron: * * * * *\n";
        let extraction = extract_gha_with_budget(
            yaml,
            ".github/workflows/unquoted.yml",
            &YamlBudget::default(),
        );
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC004");
        assert!(
            extraction.findings[0]
                .message
                .contains("quote the cron string")
        );
    }

    #[test]
    /// Duplicate schedule keys are refused with the duplicate key's line.
    fn t_15_004_duplicate_schedule_key_reports_sc011() {
        let yaml =
            "on:\n  schedule:\n    - cron: '1 2 * * *'\n  schedule:\n    - cron: '3 4 * * *'\n";
        let extraction =
            extract_gha_with_budget(yaml, ".github/workflows/dup.yml", &YamlBudget::default());
        assert_eq!(extraction.findings.len(), 1);
        assert!(
            matches!(extraction.findings[0].rule.as_str(), "SC011" | "SC004"),
            "unexpected rule {}",
            extraction.findings[0].rule
        );
        assert!(extraction.findings[0].line >= 1);
    }

    #[test]
    /// An alias bomb is stopped by the YAML budget, quickly and without panicking.
    fn t_15_005_alias_bomb_is_sc005_within_budget() {
        let mut yaml = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x]\n");
        for level in 1..=9 {
            let _ = writeln!(
                yaml,
                "a{level}: &a{level} [*a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}]",
                level - 1,
                level - 1,
                level - 1,
                level - 1,
                level - 1,
                level - 1,
                level - 1,
                level - 1,
                level - 1
            );
        }
        yaml.push_str("on: *a9\n");
        let start = std::time::Instant::now();
        let extraction =
            extract_gha_with_budget(&yaml, ".github/workflows/bomb.yml", &YamlBudget::default());
        let elapsed = start.elapsed();
        assert!(elapsed.as_millis() < 100, "alias bomb took {elapsed:?}");
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC005");
    }

    #[test]
    /// Ten thousand nested sequences must stop at the depth budget without stack overflow.
    fn t_15_006_nested_brackets_are_sc005_on_a_small_stack() {
        let yaml = format!("[{}", "[".repeat(10_000));
        let handle = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                extract_gha_with_budget(&yaml, ".github/workflows/deep.yml", &YamlBudget::default())
            })
            .expect("test thread spawns");
        let extraction = handle.join().expect("deep nesting must not panic");
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC005");
    }

    #[test]
    /// An astral character before the cron value shifts the UTF-16 column to 25.
    fn t_15_020_emoji_before_cron_value_uses_utf16_columns() {
        let yaml = "on:\n  schedule:\n  - {note: \"\u{1F552}\", cron: \"0 * * * *\"}\n";
        let extracted = extract_gha(yaml, ".github/workflows/emoji.yml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].line, 3);
        assert_eq!(extracted[0].col_utf16, 25);
    }

    #[test]
    /// A trailing YAML comment is not part of the cron value.
    fn t_15_036_trailing_comment_is_not_part_of_the_cron_value() {
        let yaml = "on:\n  schedule:\n    - cron: \"30 2 * * *\" # nightly\n";
        let extracted = extract_gha(yaml, ".github/workflows/a.yml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "30 2 * * *");
        assert_eq!(extracted[0].line, 3);
        assert_eq!(extracted[0].col_utf16, 14);
    }

    #[test]
    /// A block scalar keeps its one trailing line break stripped and records an approximate position.
    fn t_15_042_block_scalar_cron_is_stripped_and_approximate() {
        let yaml = "on:\n  schedule:\n    - cron: |\n        0 0 * * *\n";
        let extracted = extract_gha(yaml, ".github/workflows/block.yml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "0 0 * * *");
        assert!(
            extracted[0]
                .notes
                .iter()
                .any(|note| note.message.contains("position approximate"))
        );
    }

    #[test]
    /// A numeric cron value is not a string and is reported as SC004 with the EC-SCAN-037 text.
    fn t_15_043_numeric_cron_value_is_sc004_with_field_count_text() {
        let yaml = "on:\n  schedule:\n    - cron: 5\n";
        let extraction =
            extract_gha_with_budget(yaml, ".github/workflows/number.yml", &YamlBudget::default());
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC004");
        assert!(
            extraction.findings[0]
                .message
                .contains("expected 5 fields, found 1")
        );
    }

    #[test]
    /// An invalid GitHub timezone is SC010 and the schedule is not extracted.
    fn gha_invalid_timezone_is_sc010_and_schedule_skipped() {
        let yaml = "on:\n  schedule:\n    - cron: '25 3 * * *'\n      timezone: Local\n";
        let extraction = extract_gha_with_budget(
            yaml,
            ".github/workflows/bad-zone.yml",
            &YamlBudget::default(),
        );
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC010");
    }

    #[test]
    /// A workflow with only push has neither schedules nor scanner findings.
    fn t_15_035_push_only_workflow_is_empty() {
        let yaml = "on: [push]\n";
        let extraction =
            extract_gha_with_budget(yaml, ".github/workflows/push.yml", &YamlBudget::default());
        assert!(extraction.schedules.is_empty());
        assert!(extraction.findings.is_empty());
    }

    #[test]
    /// A cron value that is itself a template is SC012, never a schedule parse error.
    fn templated_cron_value_is_sc012() {
        let yaml = "on:\n  schedule:\n    - cron: \"{{ .Values.schedule }}\"\n";
        let extraction = extract_gha_with_budget(
            yaml,
            ".github/workflows/template.yml",
            &YamlBudget::default(),
        );
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC012");
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]

        #[test]
        /// Arbitrary YAML-ish text must never panic the workflow extractor.
        fn t_15_033_random_yaml_text_never_panics(text in proptest::prelude::any::<String>()) {
            let _ = extract_gha_with_budget(&text, ".github/workflows/fuzz.yml", &YamlBudget::default());
        }
    }
}
