//! JSON output documents shared by the CLI, the engine and the wasm crate.
//!
//! These types only shape serialization; they never read a clock or perform I/O.

use serde::Serialize;

use crate::decide::{Certification, EqVerdict, Evidence, NeverVerdict, Witness};
use crate::dialect::{Dialect, Runtime};
use crate::error::{Diagnostic, Diagnostics, Severity};
use crate::explain::Explanation;
use crate::ir::Schedule;
use crate::lint::LintFinding;
use crate::occur::Occurrence;
use crate::span::{char_col, utf16_col};
use crate::tz::{DstNote, ZoneSpec, tzdata_version};

/// The side object of a two-schedule document.
#[derive(Serialize)]
pub struct SideOut {
    /// The expression as written.
    pub expr: String,
    /// The dialect label.
    pub dialect: &'static str,
    /// The runtime label.
    pub runtime: &'static str,
    /// The effective zone label.
    pub zone: String,
}

impl SideOut {
    /// Build one side from a parsed schedule.
    pub fn from_schedule(schedule: &Schedule) -> Self {
        Self {
            expr: schedule.source.clone(),
            dialect: dialect_label(schedule.dialect),
            runtime: runtime_label(schedule.runtime),
            zone: zone_label(&schedule_zone(schedule)),
        }
    }
}

/// The evidence object of every decision document.
#[derive(Serialize)]
pub struct EvidenceOut {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tzdata: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    policy_row: Option<&'static str>,
    text: String,
}

impl EvidenceOut {
    /// Convert one evidence value into its JSON object.
    pub fn from_evidence(evidence: &Evidence) -> Self {
        let text = evidence.text();
        match evidence {
            Evidence::ExactPeriodProof { tzdata, from } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: Some(from.to_string()),
                first_year: None,
                last_year: None,
                window_start: None,
                window_end: None,
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::ExactFiniteSpan {
                first_year,
                last_year,
                tzdata,
            } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: None,
                first_year: Some(*first_year),
                last_year: Some(*last_year),
                window_start: None,
                window_end: None,
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::Checked {
                window_start,
                window_end,
                tzdata,
            } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: None,
                first_year: None,
                last_year: None,
                window_start: Some(window_start.to_string()),
                window_end: Some(window_end.to_string()),
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::RuntimeDependent { reason, policy_row } => Self {
                kind: evidence.kind(),
                tzdata: None,
                from: None,
                first_year: None,
                last_year: None,
                window_start: None,
                window_end: None,
                reason: Some(reason.clone()),
                policy_row: *policy_row,
                text,
            },
        }
    }
}

/// The witness object of a decision document.
#[derive(Serialize)]
pub struct WitnessOut {
    utc: String,
    left_fires: bool,
    right_fires: bool,
    certified_by: Option<&'static str>,
    certified_from: Option<&'static str>,
}

impl WitnessOut {
    /// Convert one witness into its JSON object.
    pub fn from_witness(witness: &Witness) -> Self {
        let (certified_by, certified_from) = match &witness.certified {
            Certification::Certified { oracle } => (Some(*oracle), Some("ir")),
            Certification::NotCertified => (None, None),
        };
        Self {
            utc: witness.instant.to_string(),
            left_fires: witness.left_fires,
            right_fires: witness.right_fires,
            certified_by,
            certified_from,
        }
    }
}

/// The `chronotary/decide/v1` document for an equality question.
#[derive(Serialize)]
pub struct EqOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The question name.
    pub question: &'static str,
    /// The left-hand side.
    pub left: SideOut,
    /// The right-hand side.
    pub right: SideOut,
    /// Whether the schedules are equal.
    pub result: bool,
    /// Why the answer is exact or undecided.
    pub evidence: EvidenceOut,
    /// The witness, if any.
    pub witness: Option<WitnessOut>,
}

impl EqOut {
    /// Build the decide/v1 document for an equality verdict.
    pub fn from_verdict(
        left: &Schedule,
        right: &Schedule,
        verdict: &EqVerdict,
        chronotary: &str,
    ) -> Self {
        Self {
            schema: "chronotary/decide/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            question: "eq",
            left: SideOut::from_schedule(left),
            right: SideOut::from_schedule(right),
            result: verdict.equal,
            evidence: EvidenceOut::from_evidence(&verdict.evidence),
            witness: verdict.witness.as_ref().map(WitnessOut::from_witness),
        }
    }
}

/// The `chronotary/decide/v1` document for a never-fires question.
#[derive(Serialize)]
pub struct NeverOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The question name.
    pub question: &'static str,
    /// The single schedule.
    pub subject: SideOut,
    /// Whether the schedule never fires.
    pub result: bool,
    /// Why the answer is exact or undecided.
    pub evidence: EvidenceOut,
    /// The first firing, if one exists.
    pub first: Option<String>,
}

impl NeverOut {
    /// Build the decide/v1 document for a never-fires verdict.
    pub fn from_verdict(subject: &Schedule, verdict: &NeverVerdict, chronotary: &str) -> Self {
        Self {
            schema: "chronotary/decide/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            question: "never",
            subject: SideOut::from_schedule(subject),
            result: verdict.never,
            evidence: EvidenceOut::from_evidence(&verdict.evidence),
            first: verdict.first.map(|instant| instant.to_string()),
        }
    }
}

/// The `chronotary/version/v1` document.
#[derive(Serialize)]
pub struct VersionOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The pinned jiff version.
    pub jiff: String,
    /// The pinned tz-rs version.
    pub tz_rs: String,
    /// The `tzdb_data` release.
    pub tzdb_data: String,
    /// The short build commit, or `dev`.
    pub commit: String,
}

impl VersionOut {
    /// Build the version document from the caller's pinned versions.
    pub fn new(chronotary: &str, jiff: &str, tz_rs: &str, tzdb_data: &str, commit: &str) -> Self {
        Self {
            schema: "chronotary/version/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            jiff: jiff.to_string(),
            tz_rs: tz_rs.to_string(),
            tzdb_data: tzdb_data.to_string(),
            commit: commit.to_string(),
        }
    }
}

/// The span object inside an error document.
#[derive(Serialize)]
struct SpanOut {
    start: u32,
    end: u32,
    col_utf16: u32,
    col_char: u32,
}

/// The diagnostic object inside an error document.
#[derive(Serialize)]
struct DiagnosticOut<'a> {
    code: &'a str,
    name: &'a str,
    severity: &'a str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    hint: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<SpanOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    echo: Option<&'a str>,
}

impl<'a> DiagnosticOut<'a> {
    fn from_diagnostic(diagnostic: &'a Diagnostic) -> Self {
        let span = diagnostic.span.map(|span| {
            let echo = diagnostic.echo.as_deref().unwrap_or("");
            SpanOut {
                start: span.start,
                end: span.end,
                col_utf16: utf16_col(echo, span.start),
                col_char: char_col(echo, span.start),
            }
        });
        Self {
            code: diagnostic.code.as_str(),
            name: diagnostic.code.name(),
            severity: severity_name(diagnostic.severity),
            message: diagnostic.message.as_str(),
            hint: diagnostic.hint.as_deref(),
            span,
            echo: diagnostic.echo.as_deref(),
        }
    }
}

/// The error document written for a failed command or request.
#[derive(Serialize)]
pub struct ErrorDocument<'a> {
    error: DiagnosticOut<'a>,
}

impl<'a> ErrorDocument<'a> {
    /// Build an error document from the first diagnostic.
    pub fn from_diagnostics(diagnostics: &'a Diagnostics) -> Option<Self> {
        diagnostics.0.first().map(|diagnostic| Self {
            error: DiagnosticOut::from_diagnostic(diagnostic),
        })
    }
}

/// The DST note of one occurrence in JSON.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DstNoteOut {
    /// A gap firing moved by the new offset.
    ShiftedFromGap {
        /// The original wall time.
        wall: String,
        /// The policy row that moved it.
        row: &'static str,
    },
    /// The first occurrence of a repeated wall time.
    FoldFirst {
        /// The policy row that chose it.
        row: &'static str,
    },
    /// The second occurrence of a repeated wall time.
    FoldSecond {
        /// The policy row that chose it.
        row: &'static str,
    },
    /// A gap firing placed at the transition instant.
    AtTransition {
        /// The policy row that placed it.
        row: &'static str,
    },
    /// The policy row does not cite this cell.
    RuntimeDependent {
        /// Why the answer is not documented.
        reason: String,
    },
}

impl DstNoteOut {
    /// Convert one DST note into its JSON object.
    pub fn from_note(note: &DstNote) -> Self {
        match note {
            DstNote::ShiftedFromGap { wall, row } => Self::ShiftedFromGap {
                wall: wall.to_string(),
                row,
            },
            DstNote::FoldFirst { row } => Self::FoldFirst { row },
            DstNote::FoldSecond { row } => Self::FoldSecond { row },
            DstNote::AtTransition { row } => Self::AtTransition { row },
            DstNote::RuntimeDependent { reason } => Self::RuntimeDependent {
                reason: reason.clone(),
            },
        }
    }
}

/// One occurrence in JSON.
#[derive(Serialize)]
pub struct OccurrenceOut {
    /// The firing instant in UTC.
    pub utc: String,
    /// The local time with its offset.
    pub local: String,
    /// The UTC offset east of UTC in seconds.
    pub offset: i32,
    /// Why a policy moved or duplicated this firing.
    pub dst_note: Option<DstNoteOut>,
}

impl OccurrenceOut {
    /// Convert one occurrence into its JSON object.
    pub fn from_occurrence(occurrence: &Occurrence) -> Self {
        Self {
            utc: occurrence.instant.to_string(),
            local: format!(
                "{}{}",
                occurrence.local,
                format_offset(occurrence.offset_seconds)
            ),
            offset: occurrence.offset_seconds,
            dst_note: occurrence.dst_note.as_ref().map(DstNoteOut::from_note),
        }
    }
}

/// The span of one trap in JSON.
#[derive(Serialize)]
pub struct TrapSpanOut {
    /// Byte start.
    pub start: u32,
    /// Byte end.
    pub end: u32,
}

/// One explain trap in JSON.
#[derive(Serialize)]
pub struct TrapOut {
    /// The rule id, such as `CP003`.
    pub rule: String,
    /// The default severity.
    pub severity: &'static str,
    /// The default confidence.
    pub confidence: &'static str,
    /// The escaped message.
    pub message: String,
    /// The escaped help text, when present.
    pub help: Option<String>,
    /// The source span, when known.
    pub span: Option<TrapSpanOut>,
}

impl TrapOut {
    /// Convert one lint finding into its JSON object.
    pub fn from_finding(finding: &LintFinding) -> Self {
        Self {
            rule: finding.rule.to_string(),
            severity: severity_name(finding.severity),
            confidence: finding.confidence.as_str(),
            message: finding.message.clone(),
            help: finding.help.clone(),
            span: finding.span.map(|span| TrapSpanOut {
                start: span.start,
                end: span.end,
            }),
        }
    }
}

/// The `chronotary/explain/v1` document.
#[derive(Serialize)]
pub struct ExplainOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The deterministic English sentence.
    pub text: String,
    /// Notes about DST class, horizons and suggestions.
    pub notes: Vec<String>,
    /// The next N firings.
    pub next: Vec<OccurrenceOut>,
    /// The first lints the explainer prints.
    pub traps: Vec<TrapOut>,
}

impl ExplainOut {
    /// Build the explain/v1 document from a core explanation.
    pub fn from_explanation(explanation: &Explanation, chronotary: &str) -> Self {
        Self {
            schema: "chronotary/explain/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            text: explanation.sentence.clone(),
            notes: explanation.notes.clone(),
            next: explanation
                .next
                .iter()
                .map(OccurrenceOut::from_occurrence)
                .collect(),
            traps: explanation
                .traps
                .iter()
                .map(TrapOut::from_finding)
                .collect(),
        }
    }
}

fn severity_name(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

/// The dialect label used in JSON output and errors.
pub fn dialect_label(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Vixie => "vixie",
        Dialect::Posix => "posix",
        Dialect::Gha => "gha",
        Dialect::K8s => "k8s",
        Dialect::Quartz => "quartz",
        Dialect::Aws => "aws",
        Dialect::Spring => "spring",
        Dialect::Systemd => "systemd",
    }
}

/// The runtime label used in JSON output and errors.
pub fn runtime_label(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Cronie => "cronie",
        Runtime::Debian => "debian",
        Runtime::Vixie4 => "vixie4",
        Runtime::Posix => "posix",
        Runtime::Gha => "gha",
        Runtime::Robfig => "robfig",
        Runtime::K8s => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeRule => "eventbridge-rule",
        Runtime::EventbridgeScheduler => "eventbridge-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    }
}

/// The effective zone of a schedule for display and JSON: absent means UTC.
pub fn schedule_zone(schedule: &Schedule) -> ZoneSpec {
    schedule.zone.clone().unwrap_or(ZoneSpec::Utc)
}

/// The zone label used in JSON output and display.
pub fn zone_label(zone: &ZoneSpec) -> String {
    match zone {
        ZoneSpec::Utc => "UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => format_offset(*offset_seconds),
        ZoneSpec::Iana(name) => name.clone(),
    }
}

fn format_offset(offset_seconds: i32) -> String {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let total = offset_seconds.unsigned_abs();
    let hours = total / 3_600;
    let minutes = (total % 3_600) / 60;
    let seconds = total % 60;
    if seconds == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{seconds:02}")
    }
}
