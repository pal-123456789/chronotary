//! JSON output documents shared by the CLI, the engine and the wasm crate.
//!
//! These types only shape serialization; they never read a clock or perform I/O.

use serde::Serialize;

use crate::decide::{Certification, EqVerdict, Evidence, NeverVerdict, Witness};
use crate::dialect::{Dialect, Runtime};
use crate::diff::{DiffPiece, DiffVerdict, Synthesis};
use crate::error::{Diagnostic, Diagnostics, Severity};
use crate::explain::Explanation;
use crate::ir::Schedule;
use crate::lint::{LintFinding, rules};
use crate::occur::Occurrence;
use crate::span::{char_col, utf16_col};
use crate::synth::{Blocked, NoLine, NoLinePart};
use crate::translate::{RefusalReason, TranslateOutcome};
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

    /// Build one side from the effective labels of a parsed schedule.
    pub fn new(expr: &str, dialect: Dialect, runtime: Runtime, zone: &ZoneSpec) -> Self {
        Self {
            expr: expr.to_string(),
            dialect: dialect_label(dialect),
            runtime: runtime_label(runtime),
            zone: zone_label(zone),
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

    /// Build one witness object from already-formatted parts.
    pub fn new(
        utc: String,
        left_fires: bool,
        right_fires: bool,
        certified_by: Option<&'static str>,
        certified_from: Option<&'static str>,
    ) -> Self {
        Self {
            utc,
            left_fires,
            right_fires,
            certified_by,
            certified_from,
        }
    }
}

/// Firings per 400-year cycle for the two sides of an audit.
#[derive(Serialize)]
pub struct AuditFiringsOut {
    /// Firings of the left or single schedule.
    pub left: u64,
    /// Firings of the right schedule, or zero for a single schedule.
    pub right: u64,
}

/// The `chronotary/audit/v1` object embedded in a decision document.
#[derive(Serialize)]
pub struct AuditOut {
    /// The schema id.
    pub schema: &'static str,
    /// The audit mode.
    pub mode: &'static str,
    /// The number of days in the audited cycle.
    pub days: u32,
    /// The number of cycle days on which the firing sets differ.
    pub differing_days: u32,
    /// The first differing cycle day at or after the domain start.
    pub first_differing_day: Option<u32>,
    /// Firings per 400-year cycle per side.
    pub firings_per_400y: AuditFiringsOut,
    /// The oracle's relation label for the question.
    pub relation_oracle: &'static str,
    /// The independent oracle's name and pinned versions.
    pub oracle: &'static str,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The assumptions the audit shares with the decider.
    pub shared_assumptions: Vec<&'static str>,
}

impl AuditOut {
    /// Build one audit/v1 object from a completed full-cycle relation.
    pub fn new(
        differing_days: u32,
        first_differing_day: Option<u32>,
        firings_per_400y: (u64, u64),
        relation_oracle: &'static str,
        oracle: &'static str,
    ) -> Self {
        Self {
            schema: "chronotary/audit/v1",
            mode: "cycle",
            days: 146_097,
            differing_days,
            first_differing_day,
            firings_per_400y: AuditFiringsOut {
                left: firings_per_400y.0,
                right: firings_per_400y.1,
            },
            relation_oracle,
            oracle,
            tzdata: tzdata_version(),
            shared_assumptions: vec!["400-year Gregorian period"],
        }
    }
}

/// The additive `audit` key of a `chronotary/decide/v1` document.
#[derive(Serialize)]
#[serde(untagged)]
pub enum AuditFieldOut {
    /// A completed full-cycle audit.
    Applicable(AuditOut),
    /// The question was outside the audited scope.
    NotApplicable {
        /// Why the audit was skipped.
        not_applicable: &'static str,
    },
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

/// The `chronotary/decide/v1` document for a two-schedule question.
#[derive(Serialize)]
pub struct PairDecisionOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The question name: `eq`, `overlap` or `subset`.
    pub question: &'static str,
    /// The left-hand side.
    pub left: SideOut,
    /// The right-hand side.
    pub right: SideOut,
    /// The answer bit.
    pub result: bool,
    /// Why the answer is exact or undecided.
    pub evidence: EvidenceOut,
    /// The witness, if any.
    pub witness: Option<WitnessOut>,
    /// The audit object when `--audit` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<AuditFieldOut>,
}

impl PairDecisionOut {
    /// Build a decide/v1 document for a two-schedule question.
    pub fn new(
        question: &'static str,
        left: SideOut,
        right: SideOut,
        result: bool,
        evidence: &Evidence,
        witness: Option<WitnessOut>,
        chronotary: &str,
    ) -> Self {
        Self {
            schema: "chronotary/decide/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            question,
            left,
            right,
            result,
            evidence: EvidenceOut::from_evidence(evidence),
            witness,
            audit: None,
        }
    }

    /// Attach the audit object when `--audit` was requested.
    #[must_use]
    pub fn with_audit(mut self, audit: Option<AuditFieldOut>) -> Self {
        self.audit = audit;
        self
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
    /// The audit object when `--audit` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<AuditFieldOut>,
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
            audit: None,
        }
    }

    /// Build the decide/v1 document from a decided single-schedule answer.
    pub fn new(
        subject: SideOut,
        result: bool,
        evidence: &Evidence,
        first: Option<String>,
        chronotary: &str,
    ) -> Self {
        Self {
            schema: "chronotary/decide/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            question: "never",
            subject,
            result,
            evidence: EvidenceOut::from_evidence(evidence),
            first,
            audit: None,
        }
    }

    /// Attach the audit object when `--audit` was requested.
    #[must_use]
    pub fn with_audit(mut self, audit: Option<AuditFieldOut>) -> Self {
        self.audit = audit;
        self
    }
}

/// The `chronotary/decide/v1` document for a rare-fires question.
#[derive(Serialize)]
pub struct RareOut {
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
    /// Whether the schedule is rare.
    pub result: bool,
    /// Why the answer is exact or undecided.
    pub evidence: EvidenceOut,
    /// The next firing, if one exists.
    pub next: Option<String>,
    /// Firings per 400-year cycle.
    pub firings_per_400y: Option<u64>,
    /// Longest firing-to-firing distance in days.
    pub longest_gap_days: Option<u32>,
    /// The audit object when `--audit` was requested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<AuditFieldOut>,
}

impl RareOut {
    /// Build the decide/v1 document for a rare-fires answer.
    pub fn new(
        subject: SideOut,
        result: bool,
        evidence: &Evidence,
        next: Option<String>,
        firings_per_400y: Option<u64>,
        longest_gap_days: Option<u32>,
        chronotary: &str,
    ) -> Self {
        Self {
            schema: "chronotary/decide/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            question: "rare",
            subject,
            result,
            evidence: EvidenceOut::from_evidence(evidence),
            next,
            firings_per_400y,
            longest_gap_days,
            audit: None,
        }
    }

    /// Attach the audit object when `--audit` was requested.
    #[must_use]
    pub fn with_audit(mut self, audit: Option<AuditFieldOut>) -> Self {
        self.audit = audit;
        self
    }
}

/// One `chronotary/decide/v1` document in the shape of its question.
#[derive(Serialize)]
#[serde(untagged)]
pub enum DecisionOut {
    /// A two-schedule question.
    Pair(PairDecisionOut),
    /// A never-fires question.
    Never(NeverOut),
    /// A rare-fires question.
    Rare(RareOut),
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

/// The `chronotary/occurrences/v1` document for a list of firings.
#[derive(Serialize)]
pub struct OccurrencesOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The effective dialect label.
    pub dialect: &'static str,
    /// The effective runtime label.
    pub runtime: &'static str,
    /// The effective zone label.
    pub zone: String,
    /// The DST policy row id.
    pub policy_row: &'static str,
    /// The firings in ascending order.
    pub occurrences: Vec<OccurrenceOut>,
    /// Whether more firings exist after the last returned one.
    pub truncated: bool,
}

impl OccurrencesOut {
    /// Build an occurrences/v1 document.
    pub fn new(
        dialect: &'static str,
        runtime: &'static str,
        zone: &str,
        policy_row: &'static str,
        occurrences: &[Occurrence],
        truncated: bool,
        chronotary: &str,
    ) -> Self {
        Self {
            schema: "chronotary/occurrences/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            dialect,
            runtime,
            zone: zone.to_string(),
            policy_row,
            occurrences: occurrences
                .iter()
                .map(OccurrenceOut::from_occurrence)
                .collect(),
            truncated,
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

/// The span of one lint finding in JSON, including its text columns.
#[derive(Serialize)]
pub struct LintSpanOut {
    /// Byte start.
    pub start: u32,
    /// Byte end.
    pub end: u32,
    /// One-based UTF-16 column of the start.
    pub col_utf16: u32,
    /// One-based character column of the start.
    pub col_char: u32,
}

/// One lint finding in the `chronotary/lint/v1` document.
#[derive(Serialize)]
pub struct LintFindingOut {
    /// The rule id, such as `CP028`.
    pub rule: String,
    /// The kebab-case rule name.
    pub slug: &'static str,
    /// The default severity.
    pub severity: &'static str,
    /// The default confidence.
    pub confidence: &'static str,
    /// The escaped finding message.
    pub message: String,
    /// The escaped help text, when present.
    pub help: Option<String>,
    /// The source span, when known.
    pub span: Option<LintSpanOut>,
    /// Why the finding is exact or runtime-dependent, when known.
    pub evidence: Option<EvidenceOut>,
}

impl LintFindingOut {
    /// Convert one lint finding into its JSON object for the given source text.
    pub fn from_finding(finding: &LintFinding, source: &str) -> Self {
        Self {
            rule: finding.rule.to_string(),
            slug: rule_slug(finding.rule),
            severity: severity_name(finding.severity),
            confidence: finding.confidence.as_str(),
            message: finding.message.clone(),
            help: finding.help.clone(),
            span: finding.span.map(|span| LintSpanOut {
                start: span.start,
                end: span.end,
                col_utf16: utf16_col(source, span.start),
                col_char: char_col(source, span.start),
            }),
            evidence: finding.evidence.as_ref().map(EvidenceOut::from_evidence),
        }
    }
}

/// The `chronotary/lint/v1` document.
#[derive(Serialize)]
pub struct LintOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The findings in rule and span order.
    pub findings: Vec<LintFindingOut>,
}

impl LintOut {
    /// Build a lint/v1 document from lint findings and the source expression.
    pub fn from_findings(findings: &[LintFinding], source: &str, chronotary: &str) -> Self {
        Self {
            schema: "chronotary/lint/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            findings: findings
                .iter()
                .map(|finding| LintFindingOut::from_finding(finding, source))
                .collect(),
        }
    }
}

fn rule_slug(rule: crate::ir::LintId) -> &'static str {
    let text = rule.to_string();
    rules()
        .iter()
        .find(|meta| meta.id == text.as_str())
        .map_or("", |meta| meta.name)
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

/// One blocked atom inside a translation refusal.
#[derive(Serialize)]
pub struct NoLineBlockedOut {
    /// The day-field atom.
    pub atom: String,
    /// `adds` or `misses`.
    pub effect: &'static str,
    /// The UTC date where the atom differs.
    pub date: String,
}

/// One candidate day form inside a translation refusal.
#[derive(Serialize)]
pub struct NoLinePartOut {
    /// The form name.
    pub form: &'static str,
    /// The UTC date on which the schedule runs.
    pub runs_on: String,
    /// Every atom that reaches that day and why it fails.
    pub blocked: Vec<NoLineBlockedOut>,
}

/// The `no_line` explanation of a refusal.
#[derive(Serialize)]
pub struct NoLineOut {
    /// `days` or `times`.
    pub kind: &'static str,
    /// The candidate parts for a day refusal.
    pub parts: Vec<NoLinePartOut>,
}

/// The refusal object of a translate/v1 document.
#[derive(Serialize)]
pub struct RefusalOut {
    /// The stable refusal reason label.
    pub reason: &'static str,
    /// The certified or uncertified difference, when one exists.
    pub witness: Option<WitnessOut>,
    /// The day or time proof, when the refusal is a no-line proof.
    pub no_line: Option<NoLineOut>,
}

/// The `chronotary/translate/v1` document.
#[derive(Serialize)]
pub struct TranslateOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The source dialect label.
    pub from: &'static str,
    /// The target dialect label.
    pub to: &'static str,
    /// The source expression as written.
    pub input: String,
    /// `translated` or `refused`.
    pub outcome: &'static str,
    /// The translated line, when one was proved.
    pub output: Option<String>,
    /// Notes about runtime quirks in the rendered line.
    pub notes: Vec<String>,
    /// The equality proof, when translated.
    pub evidence: Option<EvidenceOut>,
    /// The refusal details, when refused.
    pub refusal: Option<RefusalOut>,
}

impl TranslateOut {
    /// Build a translate/v1 document from a core translation result.
    pub fn from_outcome(
        outcome: &TranslateOutcome,
        from: Dialect,
        to: Dialect,
        input: &str,
        chronotary: &str,
    ) -> Self {
        let (label, output, notes, evidence, refusal) = match outcome {
            TranslateOutcome::Translated {
                text,
                evidence,
                notes,
            } => (
                "translated",
                Some(text.clone()),
                notes.clone(),
                Some(EvidenceOut::from_evidence(evidence)),
                None,
            ),
            TranslateOutcome::Refused { reason, witness } => (
                "refused",
                None,
                Vec::new(),
                None,
                Some(RefusalOut {
                    reason: refusal_reason_label(reason),
                    witness: witness.as_ref().map(witness_json),
                    no_line: match reason {
                        RefusalReason::NoLine(no_line) => Some(no_line_json(no_line)),
                        _ => None,
                    },
                }),
            ),
        };
        Self {
            schema: "chronotary/translate/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            from: dialect_label(from),
            to: dialect_label(to),
            input: input.to_string(),
            outcome: label,
            output,
            notes,
            evidence,
            refusal,
        }
    }
}

/// How one difference piece was synthesised, in a `diff/v1` document.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum DiffSynthOut {
    /// One target line whose day set and time set equal the piece.
    Expressed {
        /// The rendered target line.
        line: String,
        /// The target dialect label.
        dialect: &'static str,
    },
    /// No single line of the target dialect can express the piece.
    NotSingleLine {
        /// The target-scoped statement with its dates.
        scope: String,
    },
    /// The piece's times are not a product of hours, minutes and seconds.
    TimeNotProduct {
        /// Two firing instants and the missing corner of the rectangle.
        rect: Vec<WitnessOut>,
    },
}

/// One difference piece in a `diff/v1` document.
#[derive(Serialize)]
pub struct DiffPieceOut {
    /// Firings of this piece in one 400-year cycle.
    pub firings_per_400y: u64,
    /// How the piece was synthesised.
    pub synth: DiffSynthOut,
}

/// The `chronotary/diff/v1` document.
#[derive(Serialize)]
pub struct DiffOut {
    /// The schema id.
    pub schema: &'static str,
    /// The build version.
    pub chronotary: String,
    /// The tzdata release.
    pub tzdata: &'static str,
    /// The left-hand schedule.
    pub left: SideOut,
    /// The right-hand schedule.
    pub right: SideOut,
    /// Instants where only the left schedule fires.
    pub left_only: Vec<DiffPieceOut>,
    /// Instants where only the right schedule fires.
    pub right_only: Vec<DiffPieceOut>,
    /// The first difference at or after the domain start.
    pub first: Option<WitnessOut>,
    /// The exactness proof.
    pub evidence: EvidenceOut,
}

impl DiffOut {
    /// Build a `diff/v1` document from a core verdict and both sides.
    pub fn from_verdict(
        verdict: &DiffVerdict,
        left: SideOut,
        right: SideOut,
        chronotary: &str,
        all_text: bool,
    ) -> Self {
        Self {
            schema: "chronotary/diff/v1",
            chronotary: chronotary.to_string(),
            tzdata: tzdata_version(),
            left,
            right,
            left_only: verdict
                .left_only
                .iter()
                .map(|piece| diff_piece_out(piece, all_text))
                .collect(),
            right_only: verdict
                .right_only
                .iter()
                .map(|piece| diff_piece_out(piece, all_text))
                .collect(),
            first: verdict
                .first
                .as_ref()
                .map(|witness| witness_json_from(witness, all_text)),
            evidence: EvidenceOut::from_evidence(&verdict.evidence),
        }
    }
}

fn diff_piece_out(piece: &DiffPiece, all_text: bool) -> DiffPieceOut {
    let synth = match &piece.synth {
        Synthesis::Expressed { line, dialect } => DiffSynthOut::Expressed {
            line: line.clone(),
            dialect: dialect_label(*dialect),
        },
        Synthesis::NotSingleLine { scope } => DiffSynthOut::NotSingleLine {
            scope: scope.clone(),
        },
        Synthesis::TimeNotProduct { rect } => DiffSynthOut::TimeNotProduct {
            rect: rect
                .iter()
                .map(|witness| witness_json_from(witness, all_text))
                .collect(),
        },
    };
    DiffPieceOut {
        firings_per_400y: piece.firings_per_400y,
        synth,
    }
}

fn refusal_reason_label(reason: &RefusalReason) -> &'static str {
    match reason {
        RefusalReason::TargetNotEnabled => "target_not_enabled",
        RefusalReason::NoLine(_) => "no_line",
        RefusalReason::Unsupported { .. } => "unsupported",
        RefusalReason::Inexpressible { .. } => "inexpressible",
        RefusalReason::NotEqual { .. } => "not_equal",
    }
}

fn witness_json(witness: &Witness) -> WitnessOut {
    witness_json_from(witness, false)
}

fn witness_json_from(witness: &Witness, all_text: bool) -> WitnessOut {
    let (certified_by, certified_from) = match &witness.certified {
        Certification::Certified { oracle } => {
            (Some(*oracle), Some(if all_text { "text" } else { "ir" }))
        }
        Certification::NotCertified => (None, None),
    };
    WitnessOut::new(
        witness.instant.to_string(),
        witness.left_fires,
        witness.right_fires,
        certified_by,
        certified_from,
    )
}

fn no_line_json(no_line: &NoLine) -> NoLineOut {
    match no_line {
        NoLine::Days { parts } => NoLineOut {
            kind: "days",
            parts: parts.iter().map(no_line_part_json).collect(),
        },
        NoLine::Times { .. } => NoLineOut {
            kind: "times",
            parts: Vec::new(),
        },
    }
}

fn no_line_part_json(part: &NoLinePart) -> NoLinePartOut {
    NoLinePartOut {
        form: part.form,
        runs_on: date_text(part.runs_on),
        blocked: part.blocked.iter().map(no_line_blocked_json).collect(),
    }
}

fn no_line_blocked_json((atom, blocked): &(String, Blocked)) -> NoLineBlockedOut {
    let (effect, date) = match blocked {
        Blocked::Adds(day) => ("adds", *day),
        Blocked::Misses(day) => ("misses", *day),
    };
    NoLineBlockedOut {
        atom: atom.clone(),
        effect,
        date: date_text(date),
    }
}

fn date_text(unix_day: i64) -> String {
    let Some(seconds) = unix_day.checked_mul(86_400) else {
        return unix_day.to_string();
    };
    let Ok(instant) = jiff::Timestamp::from_second(seconds) else {
        return unix_day.to_string();
    };
    let zoned = instant.to_zoned_datetime(jiff::tz::TimeZone::UTC);
    format!(
        "{:04}-{:02}-{:02}",
        zoned.year(),
        zoned.month(),
        zoned.day()
    )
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
