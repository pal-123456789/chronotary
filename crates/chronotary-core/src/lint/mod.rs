//! The lint engine: a data registry of rules, one function per rule, and the
//! shared context and helpers they use.
//!
//! This lane carries the four rules that `explain` prints (CP003, CP004, CP011
//! and CP012). The full registry and the other P0 rules are owned by P-030.

mod registry;
mod rules;

pub use registry::RuleKind;
pub(crate) use registry::{RULES, RuleSpec};

use std::sync::Arc;

use jiff::Timestamp;

use crate::cal::{DaySet, DaySetCache};
use crate::decide::Evidence;
use crate::error::{Diagnostics, Severity};
use crate::ir::{CalendarSpec, DayRule, LintId, Schedule, Trigger};
use crate::span::Span;
use crate::tz::{PolicyRow, ZoneRef, default_row};

pub(crate) use crate::english::field_text;

/// How sure a rule is about a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    /// Certain.
    Certain,
    /// High.
    High,
    /// Medium.
    Medium,
    /// Low.
    Low,
}

impl Confidence {
    /// The SARIF `properties.confidence` spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Certain => "Certain",
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }

    /// The SARIF precision spelling.
    pub fn precision(self) -> &'static str {
        match self {
            Self::Certain => "very-high",
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

/// One lint finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LintFinding {
    /// The rule that produced it.
    pub rule: LintId,
    /// The rule's default severity.
    pub severity: Severity,
    /// The rule's default confidence.
    pub confidence: Confidence,
    /// The byte span in the schedule source, when one is known.
    pub span: Option<Span>,
    /// The first sentence plus the rule help, escaped for display.
    pub message: String,
    /// The rule help, escaped for display.
    pub help: Option<String>,
    /// Why the rule is exact or runtime-dependent.
    pub evidence: Option<Evidence>,
}

/// The kind of file or expression a schedule came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    /// A bare expression (not produced by the scanner).
    Expression,
    /// A user crontab.
    Crontab,
    /// A system cron.d file.
    CronD,
    /// A GitHub Actions workflow.
    GhaWorkflow,
    /// A Kubernetes `CronJob` manifest.
    K8sCronJob,
    /// An `EventBridge` Terraform resource (STRETCH ST-3).
    Terraform,
    /// A SAM or `CloudFormation` template (STRETCH ST-3).
    Sam,
    /// A serverless.yml file (STRETCH ST-3).
    Serverless,
    /// A systemd timer (STRETCH ST-7).
    Timer,
}

/// The line endings observed in a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LineEnding {
    /// Unix LF only.
    Lf,
    /// Windows CRLF only.
    Crlf,
    /// Both LF and CRLF.
    Mixed,
    /// No line break at all.
    None,
}

/// File and manifest facts a lint rule may inspect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceMeta {
    /// The file kind.
    pub kind: SourceKind,
    /// `spec.timeZone` as written, when present.
    pub k8s_time_zone: Option<String>,
    /// `spec.startingDeadlineSeconds`, when present.
    pub k8s_deadline: Option<i64>,
    /// `spec.concurrencyPolicy` as written, when present.
    pub k8s_concurrency_policy: Option<String>,
    /// Environment assignments in effect at this entry.
    pub crontab_env: Vec<(String, String)>,
    /// The file's line endings.
    pub line_ending: LineEnding,
    /// Whether the file ends with a newline.
    pub final_newline: bool,
    /// The file's base name.
    pub file_name: Option<String>,
    /// The crontab command line, when one is present.
    pub command: Option<String>,
}

impl Default for SourceMeta {
    fn default() -> Self {
        Self {
            kind: SourceKind::Expression,
            k8s_time_zone: None,
            k8s_deadline: None,
            k8s_concurrency_policy: None,
            crontab_env: Vec::new(),
            line_ending: LineEnding::Lf,
            final_newline: true,
            file_name: None,
            command: None,
        }
    }
}

/// The context every lint rule reads and the shared caches it uses.
pub struct LintCtx<'r> {
    daysets: DaySetCache,
    _marker: std::marker::PhantomData<&'r PolicyRow>,
}

impl<'r> LintCtx<'r> {
    /// Build the lint context for a schedule.
    ///
    /// The zone comes from the schedule, the row is `policy` or the runtime's
    /// default row, and `meta` supplies the manifest facts.
    pub fn for_schedule(
        schedule: &Schedule,
        policy: Option<&'r PolicyRow>,
        _now: Timestamp,
        _meta: &'r SourceMeta,
    ) -> Result<Self, Diagnostics> {
        let zone = match &schedule.zone {
            Some(spec) => ZoneRef::from_spec(spec).map_err(Diagnostics::one)?,
            None => ZoneRef::utc(),
        };
        let _row = match policy {
            Some(row) => row,
            None => default_row(schedule.runtime, &zone).map_err(Diagnostics::one)?,
        };
        Ok(Self {
            daysets: DaySetCache::new(),
            _marker: std::marker::PhantomData,
        })
    }

    /// Build or reuse the `DaySet` for a day rule and month set.
    pub(crate) fn dayset(&mut self, rule: &DayRule, months: crate::ir::Bits12) -> Arc<DaySet> {
        self.daysets.get_or_build(rule, months)
    }
}

/// Run every registered rule, apply the precedence table and sort the findings.
pub fn lint(schedule: &Schedule, cx: &mut LintCtx<'_>) -> Result<Vec<LintFinding>, Diagnostics> {
    let mut findings = Vec::new();
    for spec in RULES {
        let mut produced = (spec.check)(schedule, cx)?;
        attach_metadata(&mut produced, spec);
        findings.extend(produced);
    }
    apply_precedence(&mut findings);
    sort_findings(&mut findings);
    Ok(findings)
}

fn attach_metadata(findings: &mut [LintFinding], spec: &RuleSpec) {
    for finding in findings {
        finding.rule = spec.id;
        finding.severity = spec.severity;
        finding.confidence = spec.confidence;
        if !finding.message.ends_with(spec.help) {
            if !finding.message.is_empty() {
                finding.message.push(' ');
            }
            finding.message.push_str(spec.help);
        }
        if finding.help.is_none() {
            finding.help = Some(spec.help.to_string());
        }
    }
}

fn apply_precedence(findings: &mut Vec<LintFinding>) {
    if findings.iter().any(|finding| finding.rule == LintId::CP005) {
        findings.retain(|finding| {
            !matches!(
                finding.rule,
                LintId::CP006
                    | LintId::CP011
                    | LintId::CP001
                    | LintId::CP002
                    | LintId::CP021
                    | LintId::CP027
            )
        });
    }
    if findings.iter().any(|finding| finding.rule == LintId::CP003) {
        findings.retain(|finding| finding.rule != LintId::CP028);
    }
}

fn sort_findings(findings: &mut [LintFinding]) {
    findings.sort_by_key(|finding| {
        (
            finding.rule.number(),
            finding.span.map(|span| span.start),
            finding.span.map(|span| span.end),
        )
    });
}

/// The calendar part of a schedule, when it has one.
pub(crate) fn calendar(schedule: &Schedule) -> Option<&CalendarSpec> {
    match &schedule.trigger {
        Trigger::Calendar(calendar) => Some(calendar),
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => None,
    }
}

/// The span covering both day fields.
pub(crate) fn day_fields_span(schedule: &Schedule) -> Span {
    let dom = schedule.flags.dom.text;
    let dow = schedule.flags.dow.text;
    Span {
        start: dom.start.min(dow.start),
        end: dom.end.max(dow.end),
    }
}

#[cfg(test)]
mod test_support {
    use jiff::Timestamp;

    use super::{LintCtx, LintFinding, SourceKind, SourceMeta};
    use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
    use crate::ir::Schedule;
    use crate::limits::Limits;
    use crate::tz::ZoneSpec;

    /// The demo clock every test uses.
    pub(crate) const NOW: &str = "2026-12-18T18:00:00Z";

    /// Parse a schedule with the given dialect, runtime and optional zone.
    pub(crate) fn schedule(
        expr: &str,
        dialect: Dialect,
        runtime: Runtime,
        zone: Option<ZoneSpec>,
    ) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    /// Lint one schedule at the demo clock with expression metadata.
    pub(crate) fn lint_once(schedule: &Schedule) -> Vec<LintFinding> {
        let now = NOW.parse::<Timestamp>().expect("test clock parses");
        let meta = SourceMeta {
            kind: SourceKind::Expression,
            ..SourceMeta::default()
        };
        let mut ctx = LintCtx::for_schedule(schedule, None, now, &meta).expect("context builds");
        super::lint(schedule, &mut ctx).expect("lint succeeds")
    }

    /// The sorted rule ids a finding set covers.
    pub(crate) fn rules_of(findings: &[LintFinding]) -> Vec<String> {
        findings
            .iter()
            .map(|finding| finding.rule.to_string())
            .collect()
    }
}
