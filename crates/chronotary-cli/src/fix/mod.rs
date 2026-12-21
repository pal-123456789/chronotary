//! `chronotary lint --fix` orchestration (OD-01).
//!
//! The pure candidate generator lives in `chronotary-core`; the proof gate in
//! `chronotary-engine`; the raw spans in `chronotary-scan`. This module joins
//! them: it plans per-schedule proofs, checks quoting and addressability,
//! splices files right to left, re-extracts, and only then writes atomically.

mod splice;

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write;
use std::path::{Component, Path};

use chronotary_core::json::{AuditOut, EvidenceOut};
use chronotary_core::{
    Certification, Diagnostic, Diagnostics, Dialect, ErrorCode, Evidence, FixCandidate, FixKind,
    Limits, LintCtx, LintId, ParseOptions, Runtime, Schedule, ScheduleRef, Severity, SourceMeta,
    ZoneSpec, escape_for_display, fix_candidates, lint, parse, tzdata_version,
};
use chronotary_engine::fix::{ProofOutcome, ProveReq, RuntimeProof, prove_fix};
use chronotary_engine::{CrossParse, OracleCertifier, cross_parse, oracle_dialect};
use chronotary_scan::{
    Extracted, Format as ScanFormat, QuoteStyle, RawFile, RawSpan, Recheck, SarifFix,
    SarifFixRefusal, SarifWitness, ScanLimits, ScanOptions, ScanReport, SourceKind,
    extract_in_memory_kind, extract_raw, scan,
};
use jiff::Timestamp;
use serde::Serialize;

use crate::render::{WriteError, write_atomic};

#[allow(unused_imports)]
pub(crate) use splice::SpliceError;
pub(crate) use splice::splice;

/// The oracle's name and pinned versions, as printed and serialized.
const ORACLE_NAME: &str = "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)";

/// What happened to one candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FixOutcome {
    /// The rewrite was written to disk.
    Fixed,
    /// The rewrite was proved and would be written (`--dry-run` or expression mode).
    WouldFix,
    /// A refusal or refusal-shaped proof outcome.
    Proof(ProofOutcome),
    /// The proven text cannot be spelled in the original quoting style.
    Quoting {
        /// The original style.
        style: QuoteStyle,
        /// The proven replacement text.
        text: String,
    },
    /// The source value is not byte-addressable, or the raw bytes disagree with it.
    NotAddressable {
        /// A short reason.
        reason: &'static str,
    },
    /// The path is a symbolic link; nothing was read for writing or changed.
    SkippedSymlink,
    /// The file changed between analysis and write (E304).
    FileChanged,
    /// A write failed (E303), with the operating system's reason or `read-only`.
    WriteFailed {
        /// The reason shown to the user.
        os: String,
    },
}

impl FixOutcome {
    /// The `chronotary/lint-fix/v1` outcome word.
    pub(crate) fn word(&self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::WouldFix | Self::Proof(ProofOutcome::Proved { .. }) => "would-fix",
            Self::Proof(ProofOutcome::NotEqual { .. }) => "not-equal",
            Self::Proof(ProofOutcome::NotExact { .. }) => "not-exact",
            Self::Proof(ProofOutcome::NoCandidate { .. }) => "no-candidate",
            Self::Proof(ProofOutcome::ChangesFindings { .. }) => "changes-findings",
            Self::Proof(ProofOutcome::SuggestionEqual { .. }) => "suggestion-equal",
            Self::Quoting { .. } => "quoting",
            Self::NotAddressable { .. } => "not-addressable",
            Self::SkippedSymlink => "skipped-symlink",
            Self::FileChanged => "file-changed",
            Self::WriteFailed { .. } => "write-failed",
        }
    }

    /// Every non-written outcome that the summary counts as skipped.
    fn skipped(&self) -> bool {
        matches!(
            self,
            Self::Proof(
                ProofOutcome::NotExact { .. }
                    | ProofOutcome::NoCandidate { .. }
                    | ProofOutcome::ChangesFindings { .. }
                    | ProofOutcome::SuggestionEqual { .. }
            ) | Self::Quoting { .. }
                | Self::NotAddressable { .. }
                | Self::SkippedSymlink
        )
    }
}

/// One proof in JSON form.
#[derive(Clone, Debug)]
pub(crate) struct ProofRecord {
    /// Dialect name.
    pub(crate) dialect: &'static str,
    /// Runtime name.
    pub(crate) runtime: &'static str,
    /// Policy row id.
    pub(crate) policy_row: &'static str,
    /// Whether the two sides are equal under this reading.
    pub(crate) equal: bool,
    /// The evidence class.
    pub(crate) evidence: Evidence,
}

/// One witness in JSON form.
#[derive(Clone, Debug)]
pub(crate) struct WitnessRecord {
    /// UTC instant.
    pub(crate) utc: String,
    /// Whether the left side fires.
    pub(crate) left_fires: bool,
    /// Whether the right side fires.
    pub(crate) right_fires: bool,
    /// Certifying oracle, when certified.
    pub(crate) certified_by: Option<&'static str>,
    /// Whether the reading came from the text parser or the bridge IR.
    pub(crate) certified_from: Option<&'static str>,
}

/// One fix record: candidate, outcome and proof data.
pub(crate) struct FixEntry {
    /// Artifact URI for JSON and SARIF.
    pub(crate) file: String,
    /// Display path for text output.
    pub(crate) display: String,
    /// One-based line of the schedule.
    pub(crate) line: u32,
    /// One-based UTF-16 column of the schedule.
    pub(crate) col: u32,
    /// Rule id.
    pub(crate) rule: String,
    /// `portable` or `suggestion`.
    pub(crate) kind: &'static str,
    /// Original expression text.
    pub(crate) from: String,
    /// Candidate expression text.
    pub(crate) to: String,
    /// What happened.
    pub(crate) outcome: FixOutcome,
    /// Proofs for this candidate.
    pub(crate) proofs: Vec<ProofRecord>,
    /// Audit relation, when it applies.
    pub(crate) audit: Option<AuditOut>,
    /// Witness, when the candidate is not equal.
    pub(crate) witness: Option<WitnessRecord>,
    /// Earlier findings the rewrite clears.
    pub(crate) also_cleared: Vec<String>,
    /// A short reason for refusals and skips.
    pub(crate) reason: Option<String>,
}

/// A JSON-ready view of one fix entry.
#[derive(Serialize)]
pub(crate) struct FixJson<'a> {
    file: &'a str,
    line: u32,
    col: u32,
    rule: &'a str,
    kind: &'a str,
    from: &'a str,
    to: &'a str,
    outcome: &'static str,
    proofs: Vec<ProofJson<'a>>,
    audit: Option<&'a AuditOut>,
    witness: Option<WitnessJson<'a>>,
    also_cleared: Vec<&'a str>,
    reason: Option<&'a str>,
}

#[derive(Serialize)]
struct ProofJson<'a> {
    dialect: &'a str,
    runtime: &'a str,
    policy_row: &'a str,
    equal: bool,
    evidence: EvidenceOut,
}

#[derive(Serialize)]
struct WitnessJson<'a> {
    utc: &'a str,
    left_fires: bool,
    right_fires: bool,
    certified_by: Option<&'a str>,
    certified_from: Option<&'a str>,
}

/// One remaining finding in `chronotary/lint-fix/v1`.
#[derive(Serialize)]
pub(crate) struct RemainingJson {
    file: String,
    line: u32,
    col: u32,
    rule: String,
    severity: &'static str,
    message: String,
}

/// One file's unified diff for `--dry-run`.
#[derive(Clone, Debug)]
pub(crate) struct FileDiff {
    /// Display path.
    pub(crate) display: String,
    /// Original content.
    pub(crate) old: String,
    /// New content.
    pub(crate) new: String,
}

/// The result of one path-mode run.
pub(crate) struct PathRun {
    /// Root path as supplied.
    pub(crate) root: String,
    /// Whether this was a dry run.
    pub(crate) dry_run: bool,
    /// Whether the portability set was required.
    pub(crate) portable: bool,
    /// All fix records.
    pub(crate) entries: Vec<FixEntry>,
    /// Unified diffs for `--dry-run`.
    pub(crate) diffs: Vec<FileDiff>,
    /// Files actually written.
    pub(crate) files_changed: Vec<String>,
    /// Final scan report, with SARIF fix data in dry-run mode.
    pub(crate) report: ScanReport,
    /// E303/E304 diagnostics from the write phase.
    pub(crate) write_diagnostics: Vec<Diagnostic>,
    /// Whether any write failed.
    pub(crate) write_failed: bool,
    /// Whether a remaining finding is at or above `--fail-on`.
    pub(crate) failing: bool,
}

/// The path-mode request after argument parsing.
pub(crate) struct PathRequest<'a> {
    /// The path as supplied.
    pub(crate) path: &'a str,
    /// Prove everything, print diffs, write nothing.
    pub(crate) dry_run: bool,
    /// Require the portability runtimes too.
    pub(crate) portable: bool,
    /// Runtime for crontab files.
    pub(crate) runtime_crontab: Runtime,
    /// Default zone for crontab files.
    pub(crate) tz_crontab: Option<ZoneSpec>,
    /// Default zone for Kubernetes `CronJobs`.
    pub(crate) assume_k8s_zone: Option<ZoneSpec>,
    /// Glob excludes.
    pub(crate) exclude: Vec<String>,
    /// `--rules` filter.
    pub(crate) rules: &'a [String],
    /// `--disable` filter.
    pub(crate) disable: &'a [String],
    /// Lowest failing severity; `None` means never fail on findings.
    pub(crate) fail_on: Option<Severity>,
    /// The fixed clock.
    pub(crate) now: Timestamp,
}

fn dialect_word(dialect: Dialect) -> &'static str {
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

fn runtime_word(runtime: Runtime) -> &'static str {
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

fn proof_record(proof: &RuntimeProof) -> ProofRecord {
    ProofRecord {
        dialect: dialect_word(proof.dialect),
        runtime: runtime_word(proof.runtime),
        policy_row: proof.policy_row,
        equal: true,
        evidence: proof.evidence.clone(),
    }
}

fn witness_record(witness: &chronotary_core::Witness) -> WitnessRecord {
    let (certified_by, certified_from) = match &witness.certified {
        Certification::Certified { oracle } => (Some(*oracle), Some("text")),
        Certification::NotCertified => (None, None),
    };
    WitnessRecord {
        utc: witness.instant.to_string(),
        left_fires: witness.left_fires,
        right_fires: witness.right_fires,
        certified_by,
        certified_from,
    }
}

fn audit_json(relation: &chronotary_oracle::AuditRelation) -> AuditOut {
    AuditOut::new(
        relation.differing_days,
        relation.first_differing_day,
        relation.firings_per_400y,
        "equal",
        ORACLE_NAME,
    )
}

fn rule_list(rules: &[LintId]) -> Vec<String> {
    rules.iter().map(ToString::to_string).collect()
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "INVARIANT: one converter keeps the candidate, its file position and every proof outcome in one place"
)]
fn entry_from_proof(
    rule: LintId,
    kind: &'static str,
    file: &str,
    display: &str,
    line: u32,
    col: u32,
    from: &str,
    to: &str,
    outcome: ProofOutcome,
    dry_run: bool,
) -> FixEntry {
    let mut entry = FixEntry {
        file: file.to_string(),
        display: display.to_string(),
        line,
        col,
        rule: rule.to_string(),
        kind,
        from: from.to_string(),
        to: to.to_string(),
        outcome: FixOutcome::Proof(ProofOutcome::Proved {
            proofs: Vec::new(),
            audit: None,
            also_cleared: Vec::new(),
        }),
        proofs: Vec::new(),
        audit: None,
        witness: None,
        also_cleared: Vec::new(),
        reason: None,
    };
    match outcome {
        ProofOutcome::Proved {
            proofs,
            audit,
            also_cleared,
        } => {
            entry.outcome = if dry_run {
                FixOutcome::WouldFix
            } else {
                FixOutcome::Fixed
            };
            entry.proofs = proofs.iter().map(proof_record).collect();
            entry.audit = audit.as_ref().map(audit_json);
            entry.also_cleared = rule_list(&also_cleared);
        }
        ProofOutcome::NotEqual { runtime, witness } => {
            entry.witness = Some(witness_record(&witness));
            entry.reason = Some(format!("NOT EQUAL under {}", runtime_word(runtime)));
            entry.outcome = FixOutcome::Proof(ProofOutcome::NotEqual { runtime, witness });
        }
        ProofOutcome::NotExact { runtime, evidence } => {
            entry.reason = Some(format!(
                "equal under {} but not by a period proof: {}",
                runtime_word(runtime),
                evidence.text()
            ));
            entry.outcome = FixOutcome::Proof(ProofOutcome::NotExact { runtime, evidence });
        }
        ProofOutcome::NoCandidate { reason } => {
            entry.reason = Some(reason.to_string());
            entry.outcome = FixOutcome::Proof(ProofOutcome::NoCandidate { reason });
        }
        ProofOutcome::ChangesFindings { added, hidden } => {
            entry.reason = Some(format!(
                "would add [{}] and hide [{}]",
                rule_list(&added).join(", "),
                rule_list(&hidden).join(", ")
            ));
            entry.outcome = FixOutcome::Proof(ProofOutcome::ChangesFindings { added, hidden });
        }
        ProofOutcome::SuggestionEqual { proofs } => {
            entry.proofs = proofs.iter().map(proof_record).collect();
            entry.reason = Some(
                "the suggested text means the same; edit by hand if you prefer it".to_string(),
            );
            entry.outcome = FixOutcome::Proof(ProofOutcome::SuggestionEqual { proofs });
        }
    }
    entry
}

fn lint_full(
    schedule: &Schedule,
    now: Timestamp,
    meta: &SourceMeta,
) -> Result<Vec<chronotary_core::LintFinding>, Diagnostics> {
    let mut ctx = LintCtx::for_schedule(schedule, None, now, meta)?;
    lint(schedule, &mut ctx)
}

struct AppliedFix {
    entry: usize,
    text: String,
}

struct SchedulePlan {
    entries: Vec<FixEntry>,
    applied: Option<AppliedFix>,
}

/// Plan one schedule: suggestions are proved once against the original;
/// portable candidates run in rule-id order for at most three rounds; the
/// final text is proved once more directly against the original.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "INVARIANT: a plan names the file position, the source text and IR, its findings, the proof runtimes, clock and metadata"
)]
fn plan_schedule(
    file: &str,
    display: &str,
    line: u32,
    col: u32,
    original_text: &str,
    original: &Schedule,
    findings: &[chronotary_core::LintFinding],
    runtimes: &[(Dialect, Runtime)],
    now: Timestamp,
    meta: &SourceMeta,
    dry_run: bool,
) -> Result<SchedulePlan, Diagnostics> {
    let mut entries = Vec::new();
    let candidates = fix_candidates(original, findings);
    for candidate in candidates
        .iter()
        .filter(|candidate| candidate.kind == FixKind::Suggestion)
    {
        let req = ProveReq {
            original_text,
            original,
            candidate,
            runtimes,
            now,
            meta,
        };
        let outcome = prove_fix(&req)?;
        entries.push(entry_from_proof(
            candidate.rule,
            "suggestion",
            file,
            display,
            line,
            col,
            original_text,
            &candidate.text,
            outcome,
            dry_run,
        ));
    }

    let mut current_text = original_text.to_string();
    let mut current = original.clone();
    let mut last_rule = None;
    let mut recorded: HashSet<(String, String)> = HashSet::new();
    for _round in 0..3 {
        let current_findings = lint_full(&current, now, meta)?;
        let portable: Vec<FixCandidate> = fix_candidates(&current, &current_findings)
            .into_iter()
            .filter(|candidate| candidate.kind == FixKind::Portable)
            .collect();
        let mut accepted = None;
        for candidate in portable {
            let req = ProveReq {
                original_text: &current_text,
                original: &current,
                candidate: &candidate,
                runtimes,
                now,
                meta,
            };
            let outcome = prove_fix(&req)?;
            match outcome {
                ProofOutcome::Proved { .. } => {
                    accepted = Some(candidate);
                    break;
                }
                ProofOutcome::SuggestionEqual { .. } => {}
                other => {
                    let key = (candidate.rule.to_string(), candidate.text.clone());
                    if recorded.insert(key) {
                        entries.push(entry_from_proof(
                            candidate.rule,
                            "portable",
                            file,
                            display,
                            line,
                            col,
                            &current_text,
                            &candidate.text,
                            other,
                            dry_run,
                        ));
                    }
                }
            }
        }
        let Some(candidate) = accepted else {
            break;
        };
        let Ok(next) = parse(
            &candidate.text,
            &ParseOptions {
                dialect: original.dialect,
                runtime: Some(original.runtime),
                zone: original.zone.clone(),
                limits: Limits::default(),
            },
        ) else {
            break;
        };
        current_text = candidate.text;
        current = next;
        last_rule = Some(candidate.rule);
    }

    if let Some(rule) = last_rule {
        let final_candidate = FixCandidate {
            rule,
            text: current_text.clone(),
            kind: FixKind::Portable,
        };
        let req = ProveReq {
            original_text,
            original,
            candidate: &final_candidate,
            runtimes,
            now,
            meta,
        };
        let outcome = prove_fix(&req)?;
        let entry = entry_from_proof(
            rule,
            "portable",
            file,
            display,
            line,
            col,
            original_text,
            &current_text,
            outcome,
            dry_run,
        );
        let applied = (entry.outcome.word() == if dry_run { "would-fix" } else { "fixed" })
            .then_some(AppliedFix {
                entry: entries.len(),
                text: current_text,
            });
        entries.push(entry);
        return Ok(SchedulePlan { entries, applied });
    }
    Ok(SchedulePlan {
        entries,
        applied: None,
    })
}

/// Plan expression mode: the same proof gate, no file to write.
pub(crate) fn expression_entries(
    schedule: &Schedule,
    findings: &[chronotary_core::LintFinding],
    runtimes: &[(Dialect, Runtime)],
    now: Timestamp,
    meta: &SourceMeta,
) -> Result<Vec<FixEntry>, Diagnostics> {
    let plan = plan_schedule(
        "chronotary:lint",
        "chronotary:lint",
        1,
        1,
        &schedule.source,
        schedule,
        findings,
        runtimes,
        now,
        meta,
        true,
    )?;
    Ok(plan.entries)
}

fn parse_schedule(extracted: &Extracted) -> Option<Schedule> {
    parse(
        &extracted.expr,
        &ParseOptions {
            dialect: extracted.dialect,
            runtime: Some(extracted.runtime),
            zone: extracted.zone.clone(),
            limits: Limits::default(),
        },
    )
    .ok()
}

fn schedule_runtimes(
    kind: SourceKind,
    extracted: &Extracted,
    portable: bool,
) -> Vec<(Dialect, Runtime)> {
    let mut runtimes = vec![(extracted.dialect, extracted.runtime)];
    if !portable {
        return runtimes;
    }
    match kind {
        SourceKind::K8sCronJob => {
            runtimes.push((Dialect::K8s, Runtime::Robfig));
            runtimes.push((Dialect::Vixie, Runtime::Cronie));
        }
        SourceKind::Crontab | SourceKind::CronD => {
            runtimes.push((Dialect::K8s, Runtime::K8s));
        }
        _ => {}
    }
    runtimes
}

fn selected(rule: &str, rules: &[String], disable: &[String]) -> bool {
    if !rule.starts_with("CP") {
        return true;
    }
    let wanted = rules.is_empty()
        || rules
            .iter()
            .any(|candidate| candidate.trim().eq_ignore_ascii_case(rule));
    let disabled = disable
        .iter()
        .any(|candidate| candidate.trim().eq_ignore_ascii_case(rule));
    wanted && !disabled
}

fn display_prefix(root: &Path, root_is_file: bool) -> String {
    if root.is_absolute() {
        return String::new();
    }
    let mut parts = Vec::new();
    for component in root.components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return String::new();
            }
        }
    }
    if root_is_file {
        parts.pop();
    }
    parts.join("/")
}

fn display_path(prefix: &str, rel: &str) -> String {
    if prefix.is_empty() {
        rel.to_string()
    } else {
        format!("{prefix}/{rel}")
    }
}

fn decode_raw(content: &str, raw: &RawSpan) -> Option<String> {
    let slice = content.get(raw.start..raw.end)?;
    match raw.style {
        QuoteStyle::Plain | QuoteStyle::CrontabFields => Some(slice.to_string()),
        QuoteStyle::Single => {
            let mut decoded = String::new();
            let mut chars = slice.chars().peekable();
            while let Some(ch) = chars.next() {
                if ch == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                        decoded.push('\'');
                    } else {
                        return None;
                    }
                } else {
                    decoded.push(ch);
                }
            }
            Some(decoded)
        }
        QuoteStyle::Double => decode_double(slice),
    }
}

fn decode_double(slice: &str) -> Option<String> {
    let mut decoded = String::new();
    let mut chars = slice.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            decoded.push(ch);
            continue;
        }
        let escaped = chars.next()?;
        match escaped {
            '0' => decoded.push('\0'),
            'a' => decoded.push('\u{7}'),
            'b' => decoded.push('\u{8}'),
            't' | '\t' => decoded.push('\t'),
            'n' => decoded.push('\n'),
            'v' => decoded.push('\u{b}'),
            'f' => decoded.push('\u{c}'),
            'r' => decoded.push('\r'),
            'e' => decoded.push('\u{1b}'),
            ' ' => decoded.push(' '),
            '"' => decoded.push('"'),
            '/' => decoded.push('/'),
            '\\' => decoded.push('\\'),
            'N' => decoded.push('\u{85}'),
            '_' => decoded.push('\u{a0}'),
            'L' => decoded.push('\u{2028}'),
            'P' => decoded.push('\u{2029}'),
            'x' => decoded.push(hex_char(&mut chars, 2)?),
            'u' => decoded.push(hex_char(&mut chars, 4)?),
            'U' => decoded.push(hex_char(&mut chars, 8)?),
            _ => return None,
        }
    }
    Some(decoded)
}

fn hex_char(chars: &mut std::str::Chars<'_>, digits: usize) -> Option<char> {
    let mut value = 0u32;
    for _ in 0..digits {
        let digit = chars.next()?.to_digit(16)?;
        value = value.checked_mul(16)?.checked_add(digit)?;
    }
    char::from_u32(value)
}

fn plain_safe(text: &str) -> bool {
    if text.is_empty()
        || text.starts_with(' ')
        || text.ends_with(' ')
        || text.contains(": ")
        || text.contains(" #")
    {
        return false;
    }
    let first = text.chars().next().unwrap_or(' ');
    !matches!(
        first,
        '-' | '?'
            | ':'
            | ','
            | '['
            | ']'
            | '{'
            | '}'
            | '#'
            | '&'
            | '*'
            | '!'
            | '|'
            | '>'
            | '\''
            | '"'
            | '%'
            | '@'
            | '`'
    )
}

fn quoting_reason(style: QuoteStyle, text: &str) -> String {
    match style {
        QuoteStyle::Plain if text.starts_with('*') => {
            format!("`{text}` starts with `*` (a YAML alias in a plain scalar); quote it by hand")
        }
        QuoteStyle::Plain => {
            format!("`{text}` cannot be written as a plain YAML scalar; quote it by hand")
        }
        QuoteStyle::Single => {
            "the text contains a single quote; use another quoting style by hand".to_string()
        }
        QuoteStyle::Double => {
            "the text contains a double quote or backslash; use another quoting style by hand"
                .to_string()
        }
        QuoteStyle::CrontabFields => {
            "the candidate has a different number of fields; edit by hand".to_string()
        }
    }
}

fn field_edits(
    content: &str,
    raw: &RawSpan,
    new_text: &str,
) -> Result<Vec<(RawSpan, String)>, String> {
    let new_fields: Vec<&str> = new_text.split_ascii_whitespace().collect();
    if new_fields.len() != raw.fields.len() {
        return Err(format!(
            "the candidate has {} fields, the original {}; edit by hand",
            new_fields.len(),
            raw.fields.len()
        ));
    }
    let mut edits = Vec::new();
    for (index, (start, end)) in raw.fields.iter().enumerate() {
        let old = content.get(*start..*end).unwrap_or("");
        let new = new_fields.get(index).copied().unwrap_or("");
        if old != new {
            edits.push((
                RawSpan {
                    start: *start,
                    end: *end,
                    style: QuoteStyle::CrontabFields,
                    fields: Vec::new(),
                },
                new.to_string(),
            ));
        }
    }
    Ok(edits)
}

fn encoding_edits(
    content: &str,
    raw: &RawSpan,
    new_text: &str,
) -> Result<Vec<(RawSpan, String)>, String> {
    match raw.style {
        QuoteStyle::CrontabFields => field_edits(content, raw, new_text),
        QuoteStyle::Plain => {
            if plain_safe(new_text) {
                Ok(vec![(raw.clone(), new_text.to_string())])
            } else {
                Err(quoting_reason(raw.style, new_text))
            }
        }
        QuoteStyle::Single => {
            if new_text.contains('\'') {
                Err(quoting_reason(raw.style, new_text))
            } else {
                Ok(vec![(raw.clone(), new_text.to_string())])
            }
        }
        QuoteStyle::Double => {
            if new_text.contains('"') || new_text.contains('\\') {
                Err(quoting_reason(raw.style, new_text))
            } else {
                Ok(vec![(raw.clone(), new_text.to_string())])
            }
        }
    }
}

fn line_col_utf16(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let mut line = 1u32;
    let mut line_start = 0usize;
    for (index, ch) in text.char_indices() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line = line.saturating_add(1);
            line_start = index.saturating_add(1);
        }
    }
    let col = text
        .get(line_start..offset)
        .map_or(1, |prefix| {
            u32::try_from(prefix.encode_utf16().count()).unwrap_or(u32::MAX)
        })
        .saturating_add(1);
    (line, col)
}

/// Render a unified diff for one changed file (text mode `--dry-run`).
pub(crate) fn render_diff(diff: &FileDiff) -> String {
    let old_lines: Vec<&str> = diff.old.split('\n').collect();
    let new_lines: Vec<&str> = diff.new.split('\n').collect();
    let mut out = format!("--- a/{}\n+++ b/{}\n", diff.display, diff.display);
    let shared = old_lines.len().min(new_lines.len());
    for index in 0..shared {
        let (Some(old), Some(new)) = (old_lines.get(index), new_lines.get(index)) else {
            continue;
        };
        if old == new {
            continue;
        }
        let old = old.strip_suffix('\r').unwrap_or(old);
        let new = new.strip_suffix('\r').unwrap_or(new);
        let _ = write!(
            out,
            "@@ -{line},1 +{line},1 @@\n-{}\n+{}\n",
            escape_for_display(old),
            escape_for_display(new),
            line = index.saturating_add(1)
        );
    }
    out
}

/// The summary line pinned by OD-01.
pub(crate) fn summary_line(entries: &[FixEntry], files_changed: usize) -> String {
    let applied = entries
        .iter()
        .filter(|entry| entry.outcome == FixOutcome::Fixed)
        .count();
    let would = entries
        .iter()
        .filter(|entry| entry.outcome == FixOutcome::WouldFix)
        .count();
    let not_equal = entries
        .iter()
        .filter(|entry| {
            matches!(
                entry.outcome,
                FixOutcome::Proof(ProofOutcome::NotEqual { .. })
            )
        })
        .count();
    let skipped = entries
        .iter()
        .filter(|entry| entry.outcome.skipped())
        .count();
    format!(
        "fixes: {applied} applied, {would} would apply, {not_equal} refused (not equal), {skipped} skipped; {files_changed} files changed; tzdata {}",
        tzdata_version()
    )
}

fn witness_phrase(left_fires: bool, right_fires: bool) -> &'static str {
    match (left_fires, right_fires) {
        (true, false) => "left fires, right does not",
        (false, true) => "left does not fire, right fires",
        (true, true) => "both sides fire",
        (false, false) => "neither side fires",
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one renderer handles every outcome word and its proof/witness/reason lines in one fixed order"
)]
fn render_entry(entry: &FixEntry, out: &mut dyn Write) {
    let label = match entry.outcome {
        FixOutcome::Fixed => "fixed",
        FixOutcome::WouldFix => "would fix",
        _ => "not fixed",
    };
    let mut suffix = String::new();
    if let FixOutcome::Proof(ProofOutcome::NotEqual { runtime, .. }) = &entry.outcome {
        suffix = format!(" is NOT EQUAL under {}", runtime_word(*runtime));
    }
    let _ = writeln!(
        out,
        "{}:{}:{}  {label:<11}{}  \"{}\" -> \"{}\"{}",
        escape_for_display(&entry.display),
        entry.line,
        entry.col,
        entry.rule,
        escape_for_display(&entry.from),
        escape_for_display(&entry.to),
        suffix
    );
    match &entry.outcome {
        FixOutcome::Fixed
        | FixOutcome::WouldFix
        | FixOutcome::Proof(ProofOutcome::Proved { .. }) => {
            for proof in &entry.proofs {
                let mut line = format!(
                    "    proof: EQUAL under {}; evidence: {}",
                    proof.runtime,
                    proof.evidence.text()
                );
                if entry.audit.is_some() {
                    line.push_str("; audit: agreed (146097 days)");
                }
                let _ = writeln!(out, "{line}");
            }
            if !entry.also_cleared.is_empty() {
                let mut line = format!("    also_cleared: [{}]", entry.also_cleared.join(", "));
                if entry.also_cleared.iter().any(|rule| rule == "CP027") {
                    line.push_str(" CP027 reads the literal `*/2`; the 31 -> 1 gap is unchanged");
                }
                let _ = writeln!(out, "{line}");
            }
        }
        FixOutcome::Proof(ProofOutcome::NotEqual { .. }) => {
            if let Some(witness) = &entry.witness {
                let oracle = witness.certified_by.unwrap_or("unverified");
                let _ = writeln!(
                    out,
                    "    witness: {}  {}; certified by {oracle}",
                    witness.utc,
                    witness_phrase(witness.left_fires, witness.right_fires)
                );
            }
        }
        FixOutcome::Proof(ProofOutcome::NotExact { .. }) => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    not-exact: {}", escape_for_display(reason));
            }
        }
        FixOutcome::Proof(ProofOutcome::NoCandidate { .. }) => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    no-candidate: {}", escape_for_display(reason));
            }
        }
        FixOutcome::Proof(ProofOutcome::ChangesFindings { .. }) => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    changes-findings: {}", escape_for_display(reason));
            }
        }
        FixOutcome::Proof(ProofOutcome::SuggestionEqual { .. }) => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    suggestion-equal: {}", escape_for_display(reason));
            }
        }
        FixOutcome::Quoting { .. } => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    quoting: {}", escape_for_display(reason));
            }
        }
        FixOutcome::NotAddressable { .. } => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    not-addressable: {}", escape_for_display(reason));
            }
        }
        FixOutcome::SkippedSymlink => {
            let _ = writeln!(out, "    skipped-symlink: symlink not followed");
        }
        FixOutcome::FileChanged => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    file-changed: {}", escape_for_display(reason));
            }
        }
        FixOutcome::WriteFailed { .. } => {
            if let Some(reason) = &entry.reason {
                let _ = writeln!(out, "    write-failed: {}", escape_for_display(reason));
            }
        }
    }
}

/// Render the text fix blocks; the caller appends diffs, summary and diagnostics.
pub(crate) fn render_text(entries: &[FixEntry], out: &mut dyn Write) {
    let mut sorted: Vec<&FixEntry> = entries.iter().collect();
    sorted.sort_by(|left, right| {
        (
            left.display.as_str(),
            left.line,
            left.col,
            left.rule.as_str(),
            left.from.as_str(),
            left.to.as_str(),
        )
            .cmp(&(
                right.display.as_str(),
                right.line,
                right.col,
                right.rule.as_str(),
                right.from.as_str(),
                right.to.as_str(),
            ))
    });
    for entry in sorted {
        render_entry(entry, out);
    }
}

/// The JSON view of one fix entry.
pub(crate) fn fix_json(entry: &FixEntry) -> FixJson<'_> {
    FixJson {
        file: &entry.file,
        line: entry.line,
        col: entry.col,
        rule: &entry.rule,
        kind: entry.kind,
        from: &entry.from,
        to: &entry.to,
        outcome: entry.outcome.word(),
        proofs: entry
            .proofs
            .iter()
            .map(|proof| ProofJson {
                dialect: proof.dialect,
                runtime: proof.runtime,
                policy_row: proof.policy_row,
                equal: proof.equal,
                evidence: EvidenceOut::from_evidence(&proof.evidence),
            })
            .collect(),
        audit: entry.audit.as_ref(),
        witness: entry.witness.as_ref().map(|witness| WitnessJson {
            utc: &witness.utc,
            left_fires: witness.left_fires,
            right_fires: witness.right_fires,
            certified_by: witness.certified_by,
            certified_from: witness.certified_from,
        }),
        also_cleared: entry.also_cleared.iter().map(String::as_str).collect(),
        reason: entry.reason.as_deref(),
    }
}

#[derive(Serialize)]
struct FixDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    root: String,
    dry_run: bool,
    portable: bool,
    files_scanned: usize,
    schedules: usize,
    fixes: Vec<FixJson<'a>>,
    files_changed: Vec<String>,
    remaining: Vec<RemainingJson>,
}

fn remaining_json(report: &ScanReport) -> Vec<RemainingJson> {
    report
        .files
        .iter()
        .flat_map(|file| file.findings.iter())
        .map(|finding| RemainingJson {
            file: finding.file.clone(),
            line: finding.line,
            col: finding.col,
            rule: finding.rule.clone(),
            severity: match finding.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                Severity::Note => "note",
            },
            message: finding.message.clone(),
        })
        .collect()
}

/// Render `chronotary/lint-fix/v1` JSON for a path run.
pub(crate) fn render_path_json(run: &PathRun) -> String {
    let mut entries: Vec<&FixEntry> = run.entries.iter().collect();
    entries.sort_by(|left, right| {
        (
            left.file.as_str(),
            left.line,
            left.col,
            left.rule.as_str(),
            left.from.as_str(),
            left.to.as_str(),
        )
            .cmp(&(
                right.file.as_str(),
                right.line,
                right.col,
                right.rule.as_str(),
                right.from.as_str(),
                right.to.as_str(),
            ))
    });
    let document = FixDocument {
        schema: "chronotary/lint-fix/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: tzdata_version(),
        root: run.root.clone(),
        dry_run: run.dry_run,
        portable: run.portable,
        files_scanned: run.report.stats.files_scanned,
        schedules: run.report.stats.schedules_found,
        fixes: entries.into_iter().map(fix_json).collect(),
        files_changed: run.files_changed.clone(),
        remaining: remaining_json(&run.report),
    };
    let mut text = serde_json::to_string(&document).unwrap_or_else(|_| "{}".to_string());
    text.push('\n');
    text
}

struct FixRecheck {
    certifier: OracleCertifier,
}

impl Recheck for FixRecheck {
    fn certifier(&self) -> &dyn chronotary_core::Certifier {
        &self.certifier
    }

    fn cross_parse(&self, text: &str, schedule: &Schedule) -> Result<(), String> {
        let Some(dialect) = oracle_dialect(schedule.dialect, schedule.runtime) else {
            return Ok(());
        };
        match cross_parse(text, dialect, schedule) {
            CrossParse::Agree | CrossParse::OracleRejected(_) => Ok(()),
            CrossParse::Mismatch {
                bridge,
                text: parsed,
            } => Err(format!(
                "text parser disagrees on `{}` (bridge IR {bridge:?} != text IR {parsed:?})",
                escape_for_display(text)
            )),
        }
    }
}

fn scan_options(req: &PathRequest<'_>) -> ScanOptions {
    ScanOptions {
        format: ScanFormat::Text,
        fail_on: req.fail_on.unwrap_or(Severity::Warning),
        runtime_crontab: req.runtime_crontab,
        tz_crontab: req.tz_crontab.clone(),
        assume_k8s_zone: req.assume_k8s_zone.clone(),
        collision_limit: 200,
        exclude: req.exclude.clone(),
        limits: ScanLimits::default(),
        now: req.now.as_second(),
    }
}

struct PendingWrite {
    path: std::path::PathBuf,
    new_bytes: Vec<u8>,
    old_bytes: Vec<u8>,
    display: String,
    entries: Vec<usize>,
}

/// The one write-phase guard: when any proof failed, no writer is called.
fn write_plan<F>(
    proofs_ok: bool,
    writes: &[PendingWrite],
    mut apply: F,
) -> Vec<Result<(), WriteError>>
where
    F: FnMut(&Path, &[u8], Option<&[u8]>) -> Result<(), WriteError>,
{
    if !proofs_ok {
        return Vec::new();
    }
    writes
        .iter()
        .map(|write| apply(&write.path, &write.new_bytes, Some(&write.old_bytes)))
        .collect()
}

struct FilePlan {
    raw: RawFile,
    entries: Vec<FixEntry>,
    applied: Vec<(usize, usize, String)>,
    edits: Vec<(RawSpan, String)>,
    expected: Vec<Option<String>>,
}

/// Run `lint --fix` in path mode. Proof machinery errors (`Err`) mean E900/E902/
/// E903 and no file was written.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the per-file plan, splice, re-extract, write and final scan steps run in one auditable order"
)]
pub(crate) fn run_path(req: &PathRequest<'_>) -> Result<PathRun, Diagnostics> {
    let opts = scan_options(req);
    let metadata = std::fs::metadata(req.path)
        .map_err(|_| Diagnostics::one(Diagnostic::new(ErrorCode::NoInput)))?;
    let root_is_file = metadata.is_file();
    let prefix = display_prefix(Path::new(req.path), root_is_file);
    let raw_files = extract_raw(Path::new(req.path), &opts).map_err(scan_diagnostics)?;

    let certifier = OracleCertifier;
    let mut global_entries: Vec<FixEntry> = Vec::new();
    let mut pending: Vec<PendingWrite> = Vec::new();
    let mut diffs: Vec<FileDiff> = Vec::new();
    let mut sarif_fixes: Vec<SarifFix> = Vec::new();
    let mut sarif_refusals: Vec<SarifFixRefusal> = Vec::new();

    for raw in raw_files {
        let display = display_path(&prefix, &raw.rel);
        let parsed: Vec<Option<Schedule>> = raw.schedules.iter().map(parse_schedule).collect();
        let mut file = FilePlan {
            applied: Vec::new(),
            edits: Vec::new(),
            expected: vec![None; raw.schedules.len()],
            entries: Vec::new(),
            raw,
        };
        for index in 0..file.raw.schedules.len() {
            let Some(schedule) = parsed.get(index).and_then(Option::as_ref) else {
                continue;
            };
            let extracted = &file.raw.schedules[index];
            let peers: Vec<ScheduleRef<'_>> = parsed
                .iter()
                .enumerate()
                .take(index)
                .filter_map(|(earlier, parsed)| {
                    parsed.as_ref().map(|schedule| ScheduleRef {
                        schedule,
                        name: file.raw.schedules[earlier].name.as_deref(),
                        line: Some(file.raw.schedules[earlier].line),
                        policy: None,
                    })
                })
                .collect();
            let mut cx = LintCtx::for_schedule(schedule, None, req.now, &extracted.meta)?
                .with_peers(&peers)
                .with_certifier(Some(&certifier));
            let findings: Vec<chronotary_core::LintFinding> = lint(schedule, &mut cx)?
                .into_iter()
                .filter(|finding| selected(&finding.rule.to_string(), req.rules, req.disable))
                .collect();
            let runtimes = schedule_runtimes(file.raw.kind, extracted, req.portable);
            let mut plan = plan_schedule(
                &file.raw.uri,
                &display,
                extracted.line,
                extracted.col_utf16,
                &extracted.expr,
                schedule,
                &findings,
                &runtimes,
                req.now,
                &extracted.meta,
                req.dry_run,
            )?;
            if file.raw.symlink {
                for entry in &mut plan.entries {
                    entry.outcome = FixOutcome::SkippedSymlink;
                    entry.reason = Some("symlink not followed".to_string());
                    entry.proofs.clear();
                    entry.audit = None;
                }
                plan.applied = None;
            }
            if let Some(applied) = plan.applied {
                let entry = plan
                    .entries
                    .get_mut(applied.entry)
                    .ok_or_else(|| invariant("a planned fix has no entry"))?;
                match addressability(extracted, &file.raw.content, &applied.text) {
                    Ok(edits) => {
                        let local_index = file.entries.len().saturating_add(applied.entry);
                        file.applied
                            .push((local_index, index, applied.text.clone()));
                        file.expected[index] = Some(applied.text.clone());
                        file.edits.extend(edits);
                    }
                    Err(outcome) => {
                        if let FixOutcome::Quoting { style, text } = &outcome {
                            entry.reason = Some(quoting_reason(*style, text));
                        }
                        if let FixOutcome::NotAddressable { reason } = &outcome {
                            entry.reason = Some((*reason).to_string());
                        }
                        entry.outcome = outcome;
                    }
                }
            }
            file.entries.extend(plan.entries);
        }

        if !file.edits.is_empty() {
            match splice(file.raw.content.as_bytes(), &file.edits) {
                Ok(bytes) => {
                    let new_content = String::from_utf8(bytes).ok();
                    let valid = new_content
                        .as_ref()
                        .is_some_and(|new_content| reextract_matches(&file, new_content, &opts));
                    if valid {
                        let new_content = new_content.unwrap_or_default();
                        if req.dry_run {
                            diffs.push(FileDiff {
                                display: display.clone(),
                                old: file.raw.content.clone(),
                                new: new_content.clone(),
                            });
                            for (entry_index, schedule_index, final_text) in &file.applied {
                                let Some(entry) = file.entries.get(*entry_index) else {
                                    continue;
                                };
                                let Some(raw_span) = file
                                    .raw
                                    .schedules
                                    .get(*schedule_index)
                                    .and_then(|extracted| extracted.raw.as_ref())
                                else {
                                    continue;
                                };
                                let (start_line, start_column) =
                                    line_col_utf16(&file.raw.content, raw_span.start);
                                let (end_line, end_column) =
                                    line_col_utf16(&file.raw.content, raw_span.end);
                                let description = entry.proofs.first().map_or_else(
                                    || "Proved equal".to_string(),
                                    |proof| {
                                        format!(
                                            "Proved equal under {}: {}",
                                            proof.runtime,
                                            proof.evidence.text()
                                        )
                                    },
                                );
                                sarif_fixes.push(SarifFix {
                                    file: entry.file.clone(),
                                    rule: entry.rule.clone(),
                                    line: entry.line,
                                    col: entry.col,
                                    description,
                                    start_line,
                                    start_column,
                                    end_line,
                                    end_column,
                                    inserted_text: final_text.clone(),
                                });
                            }
                        } else {
                            let base = global_entries.len();
                            let old_bytes = file.raw.bytes.clone();
                            let new_bytes = if file.raw.bom {
                                let mut bytes = vec![0xEF, 0xBB, 0xBF];
                                bytes.extend_from_slice(new_content.as_bytes());
                                bytes
                            } else {
                                new_content.into_bytes()
                            };
                            pending.push(PendingWrite {
                                path: file.raw.path.clone(),
                                new_bytes,
                                old_bytes,
                                display: display.clone(),
                                entries: file
                                    .applied
                                    .iter()
                                    .map(|(entry_index, _, _)| base.saturating_add(*entry_index))
                                    .collect(),
                            });
                        }
                    } else {
                        mark_not_reextractable(&mut file.entries, &file.applied);
                    }
                }
                Err(_) => mark_not_reextractable(&mut file.entries, &file.applied),
            }
        }
        for entry in &file.entries {
            if matches!(
                entry.outcome,
                FixOutcome::Proof(ProofOutcome::NotEqual { .. })
            ) {
                sarif_refusals.push(refusal_from_entry(entry));
            }
        }
        global_entries.extend(file.entries);
    }

    let mut write_diagnostics = Vec::new();
    let mut write_failed = false;
    let mut files_changed = Vec::new();
    let results = write_plan(true, &pending, write_atomic);
    for (write, result) in pending.into_iter().zip(results) {
        match result {
            Ok(()) => files_changed.push(write.display),
            Err(error) => {
                let (outcome, diagnostic) = write_failure(&error, &write.display);
                if diagnostic.is_some() {
                    write_failed = true;
                }
                for index in &write.entries {
                    if let Some(entry) = global_entries.get_mut(*index) {
                        entry.outcome = outcome.clone();
                        entry.reason = match &outcome {
                            FixOutcome::WriteFailed { os } => Some(os.clone()),
                            FixOutcome::SkippedSymlink => Some("symlink not followed".to_string()),
                            FixOutcome::FileChanged => {
                                Some("file changed while chronotary was fixing it".to_string())
                            }
                            _ => None,
                        };
                    }
                }
                if let Some(diagnostic) = diagnostic {
                    write_diagnostics.push(diagnostic);
                }
            }
        }
    }

    let mut report = scan(Path::new(req.path), &opts, Some(&FixRecheck { certifier }))
        .map_err(scan_diagnostics)?;
    if req.dry_run {
        report.fixes = sarif_fixes;
    }
    report.fix_refusals = sarif_refusals;
    for file in &mut report.files {
        file.findings
            .retain(|finding| selected(&finding.rule, req.rules, req.disable));
    }
    let failing = req.fail_on.is_some_and(|threshold| report.fails(threshold));
    Ok(PathRun {
        root: req.path.replace('\\', "/"),
        dry_run: req.dry_run,
        portable: req.portable,
        entries: global_entries,
        diffs,
        files_changed,
        report,
        write_diagnostics,
        write_failed,
        failing,
    })
}

fn scan_diagnostics(error: chronotary_scan::ScanError) -> Diagnostics {
    match error {
        chronotary_scan::ScanError::NoInput => {
            Diagnostics::one(Diagnostic::new(ErrorCode::NoInput))
        }
        chronotary_scan::ScanError::Mismatch(detail) => {
            let mut diagnostic = Diagnostic::new(ErrorCode::ParseModelMismatch);
            diagnostic.message = format!("parse model mismatch: {detail}");
            Diagnostics::one(diagnostic)
        }
        chronotary_scan::ScanError::Diagnostics(diagnostics) => diagnostics,
    }
}

fn refusal_from_entry(entry: &FixEntry) -> SarifFixRefusal {
    SarifFixRefusal {
        file: entry.file.clone(),
        rule: entry.rule.clone(),
        line: entry.line,
        col: entry.col,
        outcome: entry.outcome.word().to_string(),
        reason: entry.reason.clone(),
        witness: entry.witness.as_ref().map(|witness| SarifWitness {
            utc: witness.utc.clone(),
            left_fires: witness.left_fires,
            right_fires: witness.right_fires,
            certified_by: witness.certified_by.map(str::to_string),
        }),
    }
}

fn write_failure(error: &WriteError, display: &str) -> (FixOutcome, Option<Diagnostic>) {
    match error {
        WriteError::Symlink => (FixOutcome::SkippedSymlink, None),
        WriteError::ReadOnly => {
            let mut diagnostic = Diagnostic::new(ErrorCode::OutputFailed);
            diagnostic.message = format!("cannot write to {display}: read-only");
            (
                FixOutcome::WriteFailed {
                    os: "read-only".to_string(),
                },
                Some(diagnostic),
            )
        }
        WriteError::FileChanged => {
            let mut diagnostic = Diagnostic::new(ErrorCode::FixSourceChanged);
            diagnostic.message = format!(
                "`{display}` changed while chronotary was fixing it; nothing was written to it"
            );
            diagnostic.hint = Some("run `chronotary lint --fix` again".to_string());
            (FixOutcome::FileChanged, Some(diagnostic))
        }
        WriteError::Io(os) => {
            let mut diagnostic = Diagnostic::new(ErrorCode::OutputFailed);
            diagnostic.message = format!("cannot write to {display}: {os}");
            (FixOutcome::WriteFailed { os: os.clone() }, Some(diagnostic))
        }
    }
}

fn invariant(why: &str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why))
}

fn addressability(
    extracted: &Extracted,
    content: &str,
    new_text: &str,
) -> Result<Vec<(RawSpan, String)>, FixOutcome> {
    let Some(raw) = extracted.raw.as_ref() else {
        return Err(FixOutcome::NotAddressable {
            reason: "block scalar: position approximate",
        });
    };
    if decode_raw(content, raw).as_deref() != Some(extracted.expr.as_str()) {
        return Err(FixOutcome::NotAddressable {
            reason: "raw text differs from the value",
        });
    }
    encoding_edits(content, raw, new_text).map_err(|_reason| FixOutcome::Quoting {
        style: raw.style,
        text: new_text.to_string(),
    })
}

fn mark_not_reextractable(entries: &mut [FixEntry], applied: &[(usize, usize, String)]) {
    for (index, _, _) in applied {
        if let Some(entry) = entries.get_mut(*index) {
            entry.outcome = FixOutcome::NotAddressable {
                reason: "re-extraction differs",
            };
            entry.reason = Some("re-extraction differs".to_string());
        }
    }
}

fn reextract_matches(file: &FilePlan, new_content: &str, opts: &ScanOptions) -> bool {
    let extracted = extract_in_memory_kind(
        file.raw.kind,
        file.raw.system_tab,
        &file.raw.rel,
        new_content,
        opts,
    );
    if extracted.len() != file.raw.schedules.len() {
        return false;
    }
    for (index, original) in file.raw.schedules.iter().enumerate() {
        let Some(new) = extracted.get(index) else {
            return false;
        };
        let expected = file
            .expected
            .get(index)
            .and_then(Option::as_deref)
            .unwrap_or(original.expr.as_str());
        if new.expr != expected {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t_01_011_proof_failure_prevents_every_write() {
        let pending = vec![PendingWrite {
            path: std::path::PathBuf::from("a.yaml"),
            new_bytes: b"new".to_vec(),
            old_bytes: b"old".to_vec(),
            display: "a.yaml".to_string(),
            entries: Vec::new(),
        }];
        let mut calls = 0usize;
        let results = write_plan(false, &pending, |_path, _new, _old| {
            calls = calls.saturating_add(1);
            Ok(())
        });
        assert!(results.is_empty());
        assert_eq!(calls, 0, "a failed proof must call no writer");
        let results = write_plan(true, &pending, |_path, _new, _old| {
            calls = calls.saturating_add(1);
            Ok(())
        });
        assert_eq!(results.len(), 1);
        assert_eq!(calls, 1);
    }

    #[test]
    fn t_01_011_a_suggestion_equal_is_never_written() {
        let outcome = FixOutcome::Proof(ProofOutcome::SuggestionEqual { proofs: Vec::new() });
        assert!(!matches!(outcome, FixOutcome::Fixed | FixOutcome::WouldFix));
        assert_eq!(outcome.word(), "suggestion-equal");
        assert!(outcome.skipped());
    }

    #[test]
    fn t_01_007_plain_alias_start_needs_quotes() {
        assert!(!plain_safe("* * * * *"));
        assert_eq!(
            quoting_reason(QuoteStyle::Plain, "* * * * *"),
            "`* * * * *` starts with `*` (a YAML alias in a plain scalar); quote it by hand"
        );
        assert!(plain_safe("0 0 * * 1"));
        assert!(plain_safe("1,2 * * * *"));
    }

    #[test]
    fn t_01_007_decode_rejects_escaped_double_quotes_that_differ() {
        let raw = RawSpan {
            start: 0,
            end: 4,
            style: QuoteStyle::Double,
            fields: Vec::new(),
        };
        assert_eq!(decode_raw("a\\nb", &raw), Some("a\nb".to_string()));
        assert_eq!(
            decode_raw(
                "a\\q",
                &RawSpan {
                    start: 0,
                    end: 3,
                    style: QuoteStyle::Double,
                    fields: Vec::new()
                }
            ),
            None
        );
        assert_eq!(
            decode_raw(
                "a''b",
                &RawSpan {
                    start: 0,
                    end: 4,
                    style: QuoteStyle::Single,
                    fields: Vec::new()
                }
            ),
            Some("a'b".to_string())
        );
    }

    #[test]
    fn t_01_007_utf16_columns_count_astral_characters_twice() {
        let text = "x\u{1F600}abc";
        assert_eq!(line_col_utf16(text, 1), (1, 2));
        assert_eq!(line_col_utf16(text, 5), (1, 4));
        assert_eq!(line_col_utf16("a\nb", 2), (2, 1));
    }
}
