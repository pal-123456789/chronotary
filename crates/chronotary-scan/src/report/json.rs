//! `chronotary/scan/v1` JSON report.

use chronotary_core::{Severity, escape_for_display};
use serde::Serialize;

use crate::finding::{dialect_name, runtime_name};
use crate::{ScanNote, ScanReport};

#[derive(Serialize)]
struct ScanJson {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    root: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    roots: Vec<String>,
    files_scanned: usize,
    schedules_found: usize,
    findings: Vec<FindingJson>,
    notes: Vec<NoteJson>,
    schedules: Vec<ScheduleJson>,
}

#[derive(Serialize)]
struct FindingJson {
    id: String,
    rule: String,
    file: String,
    line: u32,
    col: u32,
    end_line: u32,
    end_col: u32,
    severity: &'static str,
    message: String,
    expr: String,
    dialect: Option<&'static str>,
    runtime: Option<&'static str>,
    fingerprint: String,
}

#[derive(Serialize)]
struct NoteJson {
    file: String,
    line: u32,
    col: u32,
    message: String,
}

#[derive(Serialize)]
struct ScheduleJson {
    file: String,
    line: u32,
    col: u32,
    kind: &'static str,
    name: Option<String>,
    expr: String,
    dialect: &'static str,
    runtime: &'static str,
    zone: Option<String>,
    zone_source: String,
}

/// Render the `chronotary/scan/v1` JSON report.
pub fn render_json(report: &ScanReport) -> String {
    let findings = report
        .files
        .iter()
        .flat_map(|file| file.findings.iter())
        .map(|finding| FindingJson {
            id: finding.id.clone(),
            rule: finding.rule.clone(),
            file: finding.file.clone(),
            line: finding.line,
            col: finding.col,
            end_line: finding.end_line,
            end_col: finding.end_col,
            severity: severity_word(finding.severity),
            message: finding.message.clone(),
            expr: escape_for_display(&finding.expr).into_owned(),
            dialect: finding.dialect.map(dialect_name),
            runtime: finding.runtime.map(runtime_name),
            fingerprint: finding.fingerprint.clone(),
        })
        .collect();
    let notes = report.notes.iter().map(note_json).collect::<Vec<_>>();
    let schedules = report
        .files
        .iter()
        .flat_map(|file| file.schedules.iter())
        .map(|schedule| ScheduleJson {
            file: schedule.file.clone(),
            line: schedule.line,
            col: schedule.col,
            kind: schedule.kind.as_str(),
            name: schedule.name.clone(),
            expr: escape_for_display(&schedule.expr).into_owned(),
            dialect: dialect_name(schedule.dialect),
            runtime: runtime_name(schedule.runtime),
            zone: schedule.zone.clone(),
            zone_source: schedule.zone_source.clone(),
        })
        .collect();
    let output = ScanJson {
        schema: "chronotary/scan/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: chronotary_core::tzdata_version(),
        root: report.root.clone(),
        roots: report.roots.clone(),
        files_scanned: report.stats.files_scanned,
        schedules_found: report.stats.schedules_found,
        findings,
        notes,
        schedules,
    };
    let mut text = serde_json::to_string(&output).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

fn note_json(note: &ScanNote) -> NoteJson {
    NoteJson {
        file: note.file.clone(),
        line: note.line,
        col: note.col,
        message: note.message.clone(),
    }
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}
