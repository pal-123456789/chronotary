//! GitHub workflow-command annotations.

use std::fmt::Write as _;

use chronotary_core::{LintFinding, Severity, escape_for_display};

use crate::{Finding, ScanReport, meta};

/// Escape a GitHub annotation data value.
pub(crate) fn escape_data(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            other => out.push(other),
        }
    }
    out
}

/// Escape a GitHub annotation property value.
pub(crate) fn escape_property(text: &str) -> String {
    let mut out = String::new();
    for ch in escape_data(text).chars() {
        match ch {
            ':' => out.push_str("%3A"),
            ',' => out.push_str("%2C"),
            other => out.push(other),
        }
    }
    out
}

fn command(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "notice",
    }
}

fn severity_rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
        Severity::Note => 0,
    }
}

fn rule_name(rule: &str) -> String {
    meta::rule(rule).map_or_else(|| rule.to_string(), |m| format!("{} {}", m.id, m.name))
}

fn rule_help(rule: &str) -> Option<&'static str> {
    meta::rule(rule).map(|m| m.help)
}

/// Render scan findings as GitHub workflow commands, then the text summary.
pub fn render_github(report: &ScanReport) -> String {
    let mut findings: Vec<&Finding> = report.findings().collect();
    findings.sort_by(|left, right| {
        (
            std::cmp::Reverse(severity_rank(left.severity)),
            left.file.as_str(),
            left.line,
            left.col,
            left.rule.as_str(),
        )
            .cmp(&(
                std::cmp::Reverse(severity_rank(right.severity)),
                right.file.as_str(),
                right.line,
                right.col,
                right.rule.as_str(),
            ))
    });
    let mut out = String::new();
    for finding in &findings {
        let mut properties = vec![format!("file={}", escape_property(&finding.file))];
        if finding.line > 0 {
            properties.push(format!("line={}", finding.line));
            properties.push(format!("endLine={}", finding.end_line.max(finding.line)));
            properties.push(format!("col={}", finding.col));
            properties.push(format!("endColumn={}", finding.end_col));
        }
        properties.push(format!(
            "title={}",
            escape_property(&rule_name(&finding.rule))
        ));
        let mut message = escape_data(&escape_for_display(&finding.message));
        if let Some(help) = rule_help(&finding.rule) {
            let _ = write!(message, " (help: {})", escape_data(help));
        }
        let _ = writeln!(
            out,
            "::{} {}::{}",
            command(finding.severity),
            properties.join(","),
            message
        );
    }
    let text = crate::render_text(report);
    let mut summary = text.lines().last().unwrap_or("").to_string();
    if report.stats.errors > 10 || report.stats.warnings > 10 || report.stats.notes > 10 {
        summary.push_str("; GitHub shows at most 10 annotations of each level per step: run with --format text for all");
    }
    out.push_str(&summary);
    out.push('\n');
    out
}

fn lint_sentence(finding: &LintFinding) -> String {
    match finding.help.as_deref() {
        Some(help) => finding.message.strip_suffix(help).map_or_else(
            || finding.message.clone(),
            |text| text.trim_end().to_string(),
        ),
        None => finding.message.clone(),
    }
}

/// Render lint findings as GitHub workflow commands with no file/position.
pub fn render_lint_github(findings: &[LintFinding]) -> String {
    let mut sorted: Vec<&LintFinding> = findings.iter().collect();
    sorted.sort_by(|left, right| {
        (
            std::cmp::Reverse(severity_rank(left.severity)),
            left.rule.to_string(),
        )
            .cmp(&(
                std::cmp::Reverse(severity_rank(right.severity)),
                right.rule.to_string(),
            ))
    });
    let mut out = String::new();
    for finding in &sorted {
        let rule = finding.rule.to_string();
        let mut message = escape_data(&escape_for_display(&lint_sentence(finding)));
        if let Some(help) = &finding.help {
            let _ = write!(message, " (help: {})", escape_data(help));
        }
        let _ = writeln!(
            out,
            "::{} title={}::{}",
            command(finding.severity),
            escape_property(&rule_name(&rule)),
            message
        );
    }
    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings
        .iter()
        .filter(|f| f.severity == Severity::Warning)
        .count();
    let notes = findings
        .iter()
        .filter(|f| f.severity == Severity::Note)
        .count();
    if findings.is_empty() {
        out.push_str("0 findings\n");
    } else {
        let _ = writeln!(
            out,
            "{} findings ({errors} errors, {warnings} warnings, {notes} notes)",
            findings.len()
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_od_07_escape_data_and_property() {
        assert_eq!(escape_data("50%\r\n"), "50%25%0D%0A");
        assert_eq!(escape_property("a,b:c%"), "a%2Cb%3Ac%25");
    }

    #[test]
    fn t_od_07_render_github_lines_and_summary() {
        let finding = Finding {
            id: "f".to_string(),
            rule: "CP001".to_string(),
            file: "a,b:c.yml".to_string(),
            line: 5,
            col: 15,
            end_line: 5,
            end_col: 25,
            severity: Severity::Warning,
            message: "50% gap".to_string(),
            expr: String::new(),
            dialect: None,
            runtime: None,
            zone: None,
            fingerprint: "x".to_string(),
            confidence: crate::Confidence::High,
            evidence: None,
        };
        let report = ScanReport {
            root: ".".to_string(),
            roots: vec![],
            files: vec![crate::FileReport {
                path: "a,b:c.yml".to_string(),
                uri: "a,b:c.yml".to_string(),
                kind: None,
                findings: vec![finding],
                schedules: vec![],
            }],
            notes: vec![],
            stats: crate::ScanStats {
                files_scanned: 1,
                schedules_found: 0,
                errors: 0,
                warnings: 1,
                notes: 0,
            },
            max_results: 5000,
            fixes: vec![],
            fix_refusals: vec![],
        };
        let text = render_github(&report);
        let first = text.lines().next().unwrap();
        assert!(first.starts_with("::warning file=a%2Cb%3Ac.yml,line=5,endLine=5,col=15,endColumn=25,title=CP001 dst-gap::50%25 gap"));
        assert!(text.contains("(help: "));
        assert!(text.ends_with("0 schedules found in 1 files\n"));
    }
}
