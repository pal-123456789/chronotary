//! Human-readable text report.

use std::fmt::Write as _;

use chronotary_core::{Severity, escape_for_display};

use crate::{ScanReport, meta};

/// Render the grouped text report.
pub fn render_text(report: &ScanReport) -> String {
    let mut out = String::new();
    for file in &report.files {
        if file.findings.is_empty() {
            continue;
        }
        let path = escape_for_display(&file.path);
        for finding in &file.findings {
            let _ = writeln!(
                out,
                "{}:{}:{}  {}  {}  {}",
                path,
                finding.line,
                finding.col,
                severity_word(finding.severity),
                finding.rule,
                finding.message
            );
            if let Some(rule) = meta::rule(&finding.rule) {
                out.push_str("    help: ");
                out.push_str(rule.help);
                out.push('\n');
            }
        }
    }
    if report.stats.schedules_found == 0 {
        let _ = writeln!(
            out,
            "0 schedules found in {} files",
            report.stats.files_scanned
        );
    } else {
        let total = report
            .stats
            .errors
            .saturating_add(report.stats.warnings)
            .saturating_add(report.stats.notes);
        let _ = writeln!(
            out,
            "{} files, {} schedules, {} findings ({} errors, {} warnings, {} notes); tzdata {}",
            report.stats.files_scanned,
            report.stats.schedules_found,
            total,
            report.stats.errors,
            report.stats.warnings,
            report.stats.notes,
            chronotary_core::tzdata_version()
        );
    }
    out
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}
