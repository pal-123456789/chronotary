//! Kubernetes `CronJob` extraction.

use chronotary_core::{Dialect, Runtime, ZoneSource, ZoneSpec, escape_for_display, lookup};
use serde_saphyr::Spanned;

use crate::YamlBudget;
use crate::extract::{
    Extracted, Extraction, RawSpan, YamlFailure, YamlFailureKind, YamlNode, classify_error,
    first_template_position, parse_many, scalar_loc, scalar_raw, split_documents, utf16_width,
    yaml_meta, yaml_options,
};
use crate::finding::FindingDraft;
use crate::meta::SourceKind;

/// Extract schedules from one Kubernetes file with the default budgets.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "INVARIANT: the extraction signature is exercised by unit tests"
    )
)]
pub(crate) fn extract_k8s(bytes: &str, rel: &str) -> Vec<Extracted> {
    extract_k8s_with_budget(bytes, rel, &YamlBudget::default()).schedules
}

/// Extract schedules and findings from one Kubernetes file.
pub(crate) fn extract_k8s_with_budget(bytes: &str, rel: &str, budget: &YamlBudget) -> Extraction {
    let mut extraction = Extraction::default();
    match parse_many(bytes, budget) {
        Ok(documents) => {
            for document in documents {
                process_document(&document, bytes, 0, 0, bytes, rel, &mut extraction);
            }
        }
        Err(failure) => recover_failure(&failure, bytes, rel, budget, &mut extraction),
    }
    extraction
}

fn recover_failure(
    failure: &YamlFailure,
    bytes: &str,
    rel: &str,
    budget: &YamlBudget,
    extraction: &mut Extraction,
) {
    if matches!(
        failure.kind,
        YamlFailureKind::Budget | YamlFailureKind::Duplicate
    ) {
        extraction.findings.push(failure_draft(failure));
        return;
    }
    if let Some((line, col)) = first_template_position(bytes) {
        push_template(extraction, line, col);
        return;
    }
    for document in split_documents(bytes) {
        let parsed = serde_saphyr::from_str_with_options::<Spanned<YamlNode>>(
            document.text,
            yaml_options(budget),
        );
        match parsed {
            Ok(node) => process_document(
                &node,
                document.text,
                document.line_offset,
                document.start_byte,
                bytes,
                rel,
                extraction,
            ),
            Err(error) => {
                let failure = classify_error(&error, document.text, document.line_offset);
                if matches!(
                    failure.kind,
                    YamlFailureKind::Budget | YamlFailureKind::Duplicate
                ) {
                    extraction.findings.push(failure_draft(&failure));
                } else if let Some((line, col)) = first_template_position(bytes) {
                    push_template(extraction, line, col);
                } else {
                    extraction.findings.push(failure_draft(&failure));
                }
            }
        }
    }
}

fn push_template(extraction: &mut Extraction, line: u32, col: u32) {
    // WHY: a file that fails to parse and contains {{ is a template; rendering it is
    // the user's job, so it is a note, not an error (EC-SCAN-026).
    extraction.findings.push(FindingDraft::at(
        "SC012",
        line,
        col,
        line,
        col.saturating_add(2),
        "Go/Helm template: render first (`helm template . > out.yaml`) and scan the output"
            .to_string(),
    ));
}

fn process_document(
    node: &Spanned<YamlNode>,
    source: &str,
    line_offset: u32,
    source_base: usize,
    file_text: &str,
    rel: &str,
    extraction: &mut Extraction,
) {
    let Some(entries) = node.value.as_map() else {
        return;
    };
    let Some(kind) = map_text(entries, "kind") else {
        return;
    };
    match kind {
        "List" => {
            if let Some(items) = map_get(entries, "items").and_then(|item| item.value.as_seq()) {
                for item in items {
                    process_cronjob(
                        item,
                        source,
                        line_offset,
                        source_base,
                        file_text,
                        rel,
                        extraction,
                    );
                }
            }
        }
        "CronJob" => {
            process_cronjob(
                node,
                source,
                line_offset,
                source_base,
                file_text,
                rel,
                extraction,
            );
        }
        _ => {}
    }
}

fn process_cronjob(
    node: &Spanned<YamlNode>,
    source: &str,
    line_offset: u32,
    source_base: usize,
    file_text: &str,
    rel: &str,
    extraction: &mut Extraction,
) {
    let Some(entries) = node.value.as_map() else {
        return;
    };
    if map_text(entries, "kind") != Some("CronJob") {
        return;
    }
    let Some(spec) = map_get(entries, "spec").and_then(|spec| spec.value.as_map()) else {
        return;
    };
    let Some(schedule_node) = map_get(spec, "schedule") else {
        return;
    };
    let Some((expr, loc, mut notes, raw)) = schedule_expression(
        source,
        line_offset,
        source_base,
        schedule_node,
        rel,
        extraction,
    ) else {
        return;
    };
    let Some((zone, zone_source, raw_time_zone)) =
        resolve_zone(source, line_offset, spec, extraction)
    else {
        return;
    };
    if matches!(map_text(entries, "apiVersion"), Some("batch/v1beta1")) {
        notes.push(crate::ScanNote::new(
            rel,
            loc.line,
            loc.col,
            "removed in Kubernetes 1.25",
        ));
    }
    let name = map_get(entries, "metadata")
        .and_then(|metadata| metadata.value.as_map())
        .and_then(|metadata| map_text(metadata, "name"))
        .map(str::to_string);
    let meta = build_meta(spec, rel, file_text, raw_time_zone);
    extraction.schedules.push(Extracted {
        expr,
        dialect: Dialect::K8s,
        runtime: Runtime::K8s,
        zone,
        zone_source,
        line: loc.line,
        col_utf16: loc.col,
        meta,
        notes,
        name,
        command: None,
        raw,
    });
}

fn schedule_expression(
    source: &str,
    line_offset: u32,
    source_base: usize,
    schedule_node: &Spanned<YamlNode>,
    rel: &str,
    extraction: &mut Extraction,
) -> Option<(
    String,
    crate::extract::ScalarLoc,
    Vec<crate::ScanNote>,
    Option<RawSpan>,
)> {
    let Some(schedule_text) = schedule_node.value.as_text() else {
        let loc = scalar_loc(source, schedule_node, line_offset);
        extraction.findings.push(FindingDraft::at(
            "SC004",
            loc.line,
            loc.col,
            loc.line,
            loc.col.saturating_add(1),
            "schedule value is not a string; quote the schedule".to_string(),
        ));
        return None;
    };
    let loc = scalar_loc(source, schedule_node, line_offset);
    if let Some((line, col)) = first_template_position(schedule_text) {
        let (line, col) = value_position(loc, line, col);
        push_template(extraction, line, col);
        return None;
    }
    if loc.block {
        return Some((
            strip_block_ending(schedule_text).to_string(),
            loc,
            vec![crate::ScanNote::new(
                rel,
                loc.line,
                loc.col,
                "position approximate",
            )],
            None,
        ));
    }
    let raw = scalar_raw(source, source_base, schedule_node, loc);
    Some((schedule_text.to_string(), loc, Vec::new(), raw))
}

fn resolve_zone(
    source: &str,
    line_offset: u32,
    spec: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    extraction: &mut Extraction,
) -> Option<(Option<ZoneSpec>, ZoneSource, Option<String>)> {
    let Some(timezone_node) = map_get(spec, "timeZone") else {
        return Some((None, ZoneSource::None, None));
    };
    let tz_loc = scalar_loc(source, timezone_node, line_offset);
    let Some(text) = timezone_node.value.as_text() else {
        extraction.findings.push(FindingDraft::at(
            "SC010",
            tz_loc.line,
            tz_loc.col,
            tz_loc.line,
            tz_loc.col.saturating_add(1),
            "timeZone must be a string".to_string(),
        ));
        return None;
    };
    match validate_k8s_zone(text) {
        Ok(zone) => Some((Some(zone), ZoneSource::YamlKey, Some(text.to_string()))),
        Err(hint) => {
            extraction.findings.push(FindingDraft::at(
                "SC010",
                tz_loc.line,
                tz_loc.col,
                tz_loc.line,
                tz_loc.col.saturating_add(utf16_width(text)),
                format!("invalid timeZone `{}`: {}", escape_for_display(text), hint),
            ));
            None
        }
    }
}

fn build_meta(
    spec: &[(Spanned<YamlNode>, Spanned<YamlNode>)],
    rel: &str,
    file_text: &str,
    raw_time_zone: Option<String>,
) -> crate::meta::SourceMeta {
    let mut meta = yaml_meta(SourceKind::K8sCronJob, rel, file_text);
    meta.k8s_time_zone = raw_time_zone;
    meta.k8s_deadline =
        map_get(spec, "startingDeadlineSeconds").and_then(|value| match &value.value {
            YamlNode::Number(number) => number.parse::<i64>().ok(),
            YamlNode::Text(text) => text.parse::<i64>().ok(),
            _ => None,
        });
    meta.k8s_concurrency_policy = map_text(spec, "concurrencyPolicy").map(str::to_string);
    meta
}

fn strip_block_ending(text: &str) -> &str {
    if let Some(stripped) = text.strip_suffix("\r\n") {
        stripped
    } else {
        text.strip_suffix('\n').unwrap_or(text)
    }
}

fn validate_k8s_zone(text: &str) -> Result<ZoneSpec, String> {
    if text.is_empty() {
        return Err("hint: use an IANA name such as `Etc/UTC`".to_string());
    }
    if text.eq_ignore_ascii_case("local") {
        return Err("hint: Kubernetes rejects Local; use an IANA name".to_string());
    }
    match lookup(text) {
        Ok((zone, _)) => match zone.spec() {
            ZoneSpec::Fixed { .. } => {
                Err("hint: Kubernetes needs an IANA name, not a fixed offset".to_string())
            }
            ZoneSpec::Utc | ZoneSpec::Iana(_) => Ok(zone.spec().clone()),
        },
        Err(diagnostic) => Err(match diagnostic.hint {
            Some(hint) => format!("hint: {hint}"),
            None => "hint: use an IANA name such as `Etc/UTC`".to_string(),
        }),
    }
}

fn value_position(loc: crate::extract::ScalarLoc, line: u32, col: u32) -> (u32, u32) {
    if line == 1 {
        (loc.line, loc.col.saturating_add(col.saturating_sub(1)))
    } else {
        (loc.line.saturating_add(line.saturating_sub(1)), col)
    }
}

fn failure_draft(failure: &YamlFailure) -> FindingDraft {
    let message = match failure.kind {
        YamlFailureKind::Budget => "YAML exceeds alias/depth/node limits".to_string(),
        YamlFailureKind::Duplicate => match &failure.key {
            Some(key) => format!(
                "duplicate key `{}` in this YAML mapping",
                escape_for_display(key)
            ),
            None => "duplicate key in this YAML mapping".to_string(),
        },
        YamlFailureKind::Parse => {
            format!(
                "YAML could not be parsed: {}",
                escape_for_display(&failure.message)
            )
        }
    };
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
    draft.dialect = Some(Dialect::K8s);
    draft.runtime = Some(Runtime::K8s);
    draft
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

    // Test ids covered here: T-15-007 T-15-008 T-15-009 T-15-010 T-15-037.

    #[test]
    /// A malformed middle document must not hide the `CronJobs` on either side of it.
    fn t_15_007_multi_document_cronjobs_survive_a_malformed_document() {
        let yaml = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: a\nspec:\n  schedule: \"10 1 * * *\"\n  timeZone: Etc/UTC\n---\nspec: [unclosed\n---\napiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: c\nspec:\n  schedule: \"40 1 * * *\"\n  timeZone: Etc/UTC\n";
        let extraction = extract_k8s_with_budget(yaml, "multi.yaml", &YamlBudget::default());
        assert_eq!(extraction.schedules.len(), 2);
        assert_eq!(extraction.schedules[0].name.as_deref(), Some("a"));
        assert_eq!(extraction.schedules[1].name.as_deref(), Some("c"));
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC004");
    }

    #[test]
    /// A TZ prefix stays in the extracted expression for the core parser to flag.
    fn t_15_008_tz_prefix_is_kept_in_the_schedule_expression() {
        let yaml = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: rotate\nspec:\n  schedule: \"TZ=UTC 15 2 * * *\"\n  timeZone: Etc/UTC\n";
        let extracted = extract_k8s(yaml, "tz-in-schedule.yaml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].expr, "TZ=UTC 15 2 * * *");
        assert!(extracted[0].zone.is_some());
    }

    #[test]
    /// A `CronJob` without timeZone keeps the metadata field empty and leaves the zone unset.
    fn t_15_009_cronjob_without_timezone_has_no_zone() {
        let yaml = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: cleanup\nspec:\n  schedule: \"10 3 * * *\"\n";
        let extracted = extract_k8s(yaml, "cleanup-cronjob.yaml");
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].zone.is_none());
        assert!(extracted[0].meta.k8s_time_zone.is_none());
        assert_eq!(extracted[0].name.as_deref(), Some("cleanup"));
    }

    #[test]
    /// Kubernetes rejects Local as spec.timeZone, so the scanner reports SC010.
    fn t_15_010_local_timezone_is_sc010() {
        let yaml = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: local\nspec:\n  schedule: \"15 2 * * *\"\n  timeZone: Local\n";
        let extraction = extract_k8s_with_budget(yaml, "local.yaml", &YamlBudget::default());
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC010");
    }

    #[test]
    /// A removed batch/v1beta1 `CronJob` still extracts and carries the Kubernetes 1.25 note.
    fn t_15_037_v1beta1_cronjob_adds_removal_note() {
        let yaml = "apiVersion: batch/v1beta1\nkind: CronJob\nmetadata:\n  name: old\nspec:\n  schedule: \"5 5 * * *\"\n  timeZone: Etc/UTC\n";
        let extracted = extract_k8s(yaml, "old.yaml");
        assert_eq!(extracted.len(), 1);
        assert!(
            extracted[0]
                .notes
                .iter()
                .any(|note| note.message.contains("removed in Kubernetes 1.25"))
        );
    }

    #[test]
    /// An unparsable Kubernetes file containing Go template braces is one SC012 note.
    fn templated_kubernetes_file_is_sc012() {
        let yaml = "{{- if .Values.cron.enabled }}\napiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: {{ include \"app.fullname\" . }}-cron\nspec:\n  schedule: {{ .Values.cron.schedule | quote }}\n{{- end }}\n";
        let extraction = extract_k8s_with_budget(
            yaml,
            "charts/app/templates/cronjob.yaml",
            &YamlBudget::default(),
        );
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC012");
        assert_eq!(extraction.findings[0].line, 1);
        assert_eq!(extraction.findings[0].col, 1);
    }

    #[test]
    /// A kubectl List extracts each `CronJob` item and reads its name and concurrency policy.
    fn list_items_and_concurrency_policy_are_extracted() {
        let yaml = "apiVersion: v1\nkind: List\nitems:\n- apiVersion: batch/v1\n  kind: CronJob\n  metadata:\n    name: listed\n  spec:\n    schedule: \"50 5 * * *\"\n    timeZone: Etc/UTC\n    startingDeadlineSeconds: 60\n    concurrencyPolicy: Forbid\n";
        let extracted = extract_k8s(yaml, "kubectl-list.yaml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(extracted[0].name.as_deref(), Some("listed"));
        assert_eq!(extracted[0].meta.k8s_deadline, Some(60));
        assert_eq!(
            extracted[0].meta.k8s_concurrency_policy.as_deref(),
            Some("Forbid")
        );
        assert_eq!(extracted[0].expr, "50 5 * * *");
    }

    #[test]
    /// The template note points at the first `{{` in the file, not at the document start.
    fn template_position_is_the_first_braces_in_the_file() {
        let yaml = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: {{ include \"app.fullname\" . }}-cron\nspec:\n  schedule: \"5 5 * * *\"\n";
        let extraction = extract_k8s_with_budget(
            yaml,
            "charts/app/templates/cronjob.yaml",
            &YamlBudget::default(),
        );
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC012");
        assert_eq!(extraction.findings[0].line, 4);
        assert_eq!(extraction.findings[0].col, 9);
    }

    #[test]
    /// Four thousand ninety-six documents parse, and one more is SC005, never a crash.
    fn document_cap_is_4096_and_4097_is_sc005() {
        let mut at_cap = String::new();
        for _ in 0..4_095 {
            at_cap.push_str("apiVersion: v1\nkind: ConfigMap\nmetadata:\n  name: cm\n---\n");
        }
        at_cap.push_str("apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: last\nspec:\n  schedule: \"5 5 * * *\"\n  timeZone: Etc/UTC\n");
        let ok = extract_k8s_with_budget(&at_cap, "cap.yaml", &YamlBudget::default());
        assert_eq!(ok.schedules.len(), 1);
        assert_eq!(ok.schedules[0].name.as_deref(), Some("last"));
        assert!(ok.findings.is_empty());
        let mut over = at_cap;
        over.push_str("---\napiVersion: v1\nkind: ConfigMap\n");
        let extraction = extract_k8s_with_budget(&over, "over.yaml", &YamlBudget::default());
        assert!(extraction.schedules.is_empty());
        assert_eq!(extraction.findings.len(), 1);
        assert_eq!(extraction.findings[0].rule, "SC005");
    }

    #[test]
    /// A top-level `spec.concurrencyPolicy` is kept as written; absence stays None.
    fn top_level_concurrency_policy_is_read_into_meta() {
        let allow = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: allow\nspec:\n  schedule: \"5 5 * * *\"\n  timeZone: Etc/UTC\n  concurrencyPolicy: Allow\n";
        let extracted = extract_k8s(allow, "allow.yaml");
        assert_eq!(extracted.len(), 1);
        assert_eq!(
            extracted[0].meta.k8s_concurrency_policy.as_deref(),
            Some("Allow")
        );
        let absent = "apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: absent\nspec:\n  schedule: \"5 5 * * *\"\n  timeZone: Etc/UTC\n";
        let extracted = extract_k8s(absent, "absent.yaml");
        assert_eq!(extracted.len(), 1);
        assert!(extracted[0].meta.k8s_concurrency_policy.is_none());
    }
}
