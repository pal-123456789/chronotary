//! SARIF 2.1.0 output for GitHub code scanning.

use chronotary_core::{LintFinding, Severity, utf16_col};
use serde::Serialize;

use crate::ScanReport;
use crate::finding::{Finding, collapse_ws, fingerprint};
use crate::meta::{self, RuleMeta};

/// The synthetic artifact URI `lint --format sarif` reports on.
pub const LINT_URI: &str = "chronotary:lint";

#[derive(Serialize)]
struct Sarif {
    #[serde(rename = "$schema")]
    schema: &'static str,
    version: &'static str,
    runs: Vec<Run>,
}

#[derive(Serialize)]
struct Run {
    tool: Tool,
    #[serde(rename = "columnKind")]
    column_kind: &'static str,
    invocations: Vec<Invocation>,
    results: Vec<ResultJson>,
}

#[derive(Serialize)]
struct Tool {
    driver: Driver,
}

#[derive(Serialize)]
struct Driver {
    name: &'static str,
    #[serde(rename = "semanticVersion")]
    semantic_version: String,
    #[serde(rename = "informationUri")]
    information_uri: &'static str,
    rules: Vec<RuleJson>,
}

#[derive(Serialize)]
struct RuleJson {
    id: &'static str,
    name: &'static str,
    #[serde(rename = "shortDescription")]
    short_description: Message,
    #[serde(rename = "fullDescription")]
    full_description: Message,
    help: Help,
    #[serde(rename = "helpUri")]
    help_uri: String,
    #[serde(rename = "defaultConfiguration")]
    default_configuration: DefaultConfiguration,
    properties: RuleProperties,
}

#[derive(Serialize)]
struct Message {
    text: String,
}

#[derive(Serialize)]
struct Help {
    text: &'static str,
    markdown: &'static str,
}

#[derive(Serialize)]
struct DefaultConfiguration {
    level: &'static str,
}

#[derive(Serialize)]
struct RuleProperties {
    tags: Vec<&'static str>,
    precision: &'static str,
}

#[derive(Serialize)]
struct Invocation {
    #[serde(rename = "executionSuccessful")]
    execution_successful: bool,
    #[serde(rename = "toolExecutionNotifications")]
    tool_execution_notifications: Vec<Notification>,
}

#[derive(Serialize)]
struct Notification {
    level: &'static str,
    message: Message,
}

#[derive(Serialize)]
struct ResultJson {
    #[serde(rename = "ruleId")]
    rule_id: String,
    #[serde(rename = "ruleIndex")]
    rule_index: usize,
    level: &'static str,
    message: Message,
    locations: Vec<Location>,
    #[serde(rename = "partialFingerprints")]
    partial_fingerprints: PartialFingerprints,
    properties: ResultProperties,
}

#[derive(Serialize)]
struct Location {
    #[serde(rename = "physicalLocation")]
    physical_location: PhysicalLocation,
}

#[derive(Serialize)]
struct PhysicalLocation {
    #[serde(rename = "artifactLocation")]
    artifact_location: ArtifactLocation,
    region: Region,
}

#[derive(Serialize)]
struct ArtifactLocation {
    uri: String,
}

#[derive(Serialize)]
struct Region {
    #[serde(rename = "startLine")]
    start_line: u32,
    #[serde(rename = "startColumn")]
    start_column: u32,
    #[serde(rename = "endLine")]
    end_line: u32,
    #[serde(rename = "endColumn")]
    end_column: u32,
}

#[derive(Serialize)]
struct PartialFingerprints {
    #[serde(rename = "chronotary/v1")]
    chronotary_v1: String,
}

#[derive(Serialize)]
struct ResultProperties {
    evidence: String,
    confidence: String,
}

/// Render a SARIF 2.1.0 document with one run.
pub fn render_sarif(report: &ScanReport, tool_version: &str) -> String {
    // WHY: SARIF columns are UTF-16 code units (columnKind utf16CodeUnits); astral
    // characters count as two. EC-SCAN-027 asserts the worked 25 column.
    // EC-SCAN-043: one run, no timestamps, results sorted by (uri, line, column, ruleId).
    let rules = meta::rules();
    let rule_json = rules
        .iter()
        .map(|rule| rule_json(rule, tool_version))
        .collect();
    let mut findings: Vec<&Finding> = report.findings().collect();
    sort_findings(&mut findings);
    let total = findings.len();
    let limit = result_limit(report);
    let results = findings
        .into_iter()
        .take(limit)
        .map(|finding| result_json(finding, rules))
        .collect();
    let document = Sarif {
        schema: "https://json.schemastore.org/sarif-2.1.0.json",
        version: "2.1.0",
        runs: vec![Run {
            tool: Tool {
                driver: Driver {
                    name: "Chronotary",
                    semantic_version: tool_version.to_string(),
                    information_uri: "https://github.com/pal-123456789/chronotary",
                    rules: rule_json,
                },
            },
            column_kind: "utf16CodeUnits",
            invocations: vec![Invocation {
                execution_successful: true,
                tool_execution_notifications: notifications(report, limit, total),
            }],
            results,
        }],
    };
    let mut text = serde_json::to_string(&document).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

/// Render a SARIF 2.1.0 document for the findings of one `lint` expression.
///
/// The expression has no file, so every result points at the synthetic
/// `LINT_URI` artifact and columns are UTF-16 code units into the expression.
pub fn render_lint_sarif(findings: &[LintFinding], source: &str, tool_version: &str) -> String {
    let rules = meta::rules();
    let rule_json = rules
        .iter()
        .map(|rule| rule_json(rule, tool_version))
        .collect();
    let results = findings
        .iter()
        .map(|finding| lint_result_json(finding, source, rules))
        .collect();
    let document = Sarif {
        schema: "https://json.schemastore.org/sarif-2.1.0.json",
        version: "2.1.0",
        runs: vec![Run {
            tool: Tool {
                driver: Driver {
                    name: "Chronotary",
                    semantic_version: tool_version.to_string(),
                    information_uri: "https://github.com/pal-123456789/chronotary",
                    rules: rule_json,
                },
            },
            column_kind: "utf16CodeUnits",
            invocations: vec![Invocation {
                execution_successful: true,
                tool_execution_notifications: Vec::new(),
            }],
            results,
        }],
    };
    let mut text = serde_json::to_string(&document).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

fn lint_result_json(finding: &LintFinding, source: &str, rules: &[RuleMeta]) -> ResultJson {
    let rule_id = finding.rule.to_string();
    let rule_index = rules
        .iter()
        .position(|rule| rule.id == rule_id)
        .unwrap_or(0);
    let (start_column, end_column) = match finding.span {
        Some(span) => (
            utf16_col(source, span.start),
            utf16_col(source, span.end).max(utf16_col(source, span.start).saturating_add(1)),
        ),
        None => (
            1,
            utf16_col(source, u32::try_from(source.len()).unwrap_or(u32::MAX)),
        ),
    };
    let canonical = format!("lint|{}", collapse_ws(source));
    let fingerprint = fingerprint(&rule_id, LINT_URI, &canonical, "");
    ResultJson {
        rule_id,
        rule_index,
        level: severity_word(finding.severity),
        message: Message {
            text: finding.message.clone(),
        },
        locations: vec![Location {
            physical_location: PhysicalLocation {
                artifact_location: ArtifactLocation {
                    uri: LINT_URI.to_string(),
                },
                region: Region {
                    start_line: 1,
                    start_column,
                    end_line: 1,
                    end_column,
                },
            },
        }],
        partial_fingerprints: PartialFingerprints {
            chronotary_v1: fingerprint,
        },
        properties: ResultProperties {
            evidence: finding
                .evidence
                .as_ref()
                .map_or_else(|| "spec".to_string(), chronotary_core::Evidence::text),
            confidence: finding.confidence.as_str().to_string(),
        },
    }
}

fn sort_findings(findings: &mut [&Finding]) {
    findings.sort_by(|left, right| {
        (left.file.as_str(), left.line, left.col, left.rule.as_str()).cmp(&(
            right.file.as_str(),
            right.line,
            right.col,
            right.rule.as_str(),
        ))
    });
}

fn result_limit(report: &ScanReport) -> usize {
    if report.max_results == 0 {
        5_000
    } else {
        usize::try_from(report.max_results).unwrap_or(usize::MAX)
    }
}

fn notifications(report: &ScanReport, limit: usize, total: usize) -> Vec<Notification> {
    let mut notifications = report
        .notes
        .iter()
        .map(|note| Notification {
            level: "note",
            message: Message {
                text: note.message.clone(),
            },
        })
        .collect::<Vec<_>>();
    if total > limit {
        notifications.push(Notification {
            level: "warning",
            message: Message {
                text: format!("results truncated at {limit} of {total} findings"),
            },
        });
    }
    notifications
}

fn rule_json(rule: &RuleMeta, tool_version: &str) -> RuleJson {
    RuleJson {
        id: rule.id,
        name: rule.name,
        short_description: Message {
            text: rule.short.to_string(),
        },
        full_description: Message {
            text: rule.full.to_string(),
        },
        help: Help {
            text: rule.help,
            markdown: rule.help,
        },
        help_uri: rule.help_uri(tool_version),
        default_configuration: DefaultConfiguration {
            level: severity_word(rule.severity),
        },
        properties: RuleProperties {
            tags: vec!["chronotary", "cron", rule.area],
            precision: rule.precision(),
        },
    }
}

fn result_json(finding: &Finding, rules: &[RuleMeta]) -> ResultJson {
    let rule_index = rules
        .iter()
        .position(|rule| rule.id == finding.rule)
        .unwrap_or(0);
    let start_line = finding.line.max(1);
    let start_column = finding.col.max(1);
    let end_line = finding.end_line.max(start_line);
    let end_column = if end_line == start_line {
        finding.end_col.max(start_column.saturating_add(1))
    } else {
        finding.end_col.max(1)
    };
    ResultJson {
        rule_id: finding.rule.clone(),
        rule_index,
        level: severity_word(finding.severity),
        message: Message {
            text: finding.message.clone(),
        },
        locations: vec![Location {
            physical_location: PhysicalLocation {
                artifact_location: ArtifactLocation {
                    uri: finding.file.clone(),
                },
                region: Region {
                    start_line,
                    start_column,
                    end_line,
                    end_column,
                },
            },
        }],
        partial_fingerprints: PartialFingerprints {
            chronotary_v1: finding.fingerprint.clone(),
        },
        properties: ResultProperties {
            evidence: finding
                .evidence
                .clone()
                .unwrap_or_else(|| "spec".to_string()),
            confidence: finding.confidence.as_str().to_string(),
        },
    }
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}
