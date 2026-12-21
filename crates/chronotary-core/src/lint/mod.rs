//! The lint engine: a data registry of rules, one function per rule, and the
//! shared context and helpers they use.

pub mod fix;
mod min_gap;
mod registry;
mod rules;
mod transition_days;

pub(crate) use registry::{RULES, RuleSpec};
pub use registry::{RuleKind, RuleMeta, rules};
pub(crate) use transition_days::{day_matches, first_hit};

use std::sync::Arc;

use jiff::Timestamp;

use crate::cal::{DaySet, DaySetCache, civil_from_days, days_from_civil, floor_div, floor_mod};
use crate::certify::Certifier;
use crate::decide::Evidence;
use crate::dialect::{Dialect, Runtime, dialect_name, runtime_name};
use crate::error::{Diagnostics, Severity};
use crate::ir::{CalendarSpec, DayRule, FieldOrigin, LintId, Schedule, Trigger, YearSpec};
use crate::span::Span;
use crate::tz::{PolicyRow, TransitionCache, ZoneRef, default_row};

/// How sure a rule is about a finding; maps to SARIF precision.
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

impl SourceKind {
    /// The kebab-case name used in the scan JSON inventory.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expression => "expression",
            Self::Crontab => "crontab",
            Self::CronD => "cron-d",
            Self::GhaWorkflow => "gha-workflow",
            Self::K8sCronJob => "k8s-cron-job",
            Self::Terraform => "terraform",
            Self::Sam => "sam",
            Self::Serverless => "serverless",
            Self::Timer => "timer",
        }
    }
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
    /// Timer-unit options from a systemd `.timer` file, as key/value pairs.
    pub timer_options: Vec<(String, String)>,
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
            timer_options: Vec::new(),
            line_ending: LineEnding::Lf,
            final_newline: true,
            file_name: None,
            command: None,
        }
    }
}

/// One earlier schedule in the same file, for cross-schedule rules such as CP013.
#[derive(Clone, Copy, Debug)]
pub struct ScheduleRef<'a> {
    /// The parsed schedule.
    pub schedule: &'a Schedule,
    /// The job or workflow name, when the file gives one.
    pub name: Option<&'a str>,
    /// The one-based line of the schedule in its file.
    pub line: Option<u32>,
    /// The DST policy row in effect for this schedule.
    pub policy: Option<&'a PolicyRow>,
}

/// The context every lint rule reads and the shared caches it uses.
pub struct LintCtx<'r> {
    zone: ZoneRef,
    row: &'r PolicyRow,
    now: Timestamp,
    meta: &'r SourceMeta,
    peers: &'r [ScheduleRef<'r>],
    certifier: Option<&'r dyn Certifier>,
    daysets: DaySetCache,
    transitions: TransitionCache,
}

impl<'r> LintCtx<'r> {
    /// Build the lint context for a schedule.
    ///
    /// The zone comes from the schedule, the row is `policy` or the runtime's
    /// default row, and `meta` supplies the manifest facts.
    pub fn for_schedule(
        schedule: &Schedule,
        policy: Option<&'r PolicyRow>,
        now: Timestamp,
        meta: &'r SourceMeta,
    ) -> Result<Self, Diagnostics> {
        let zone = match &schedule.zone {
            Some(spec) => ZoneRef::from_spec(spec).map_err(Diagnostics::one)?,
            None => ZoneRef::utc(),
        };
        let row = match policy {
            Some(row) => row,
            None => default_row(schedule.runtime, &zone).map_err(Diagnostics::one)?,
        };
        let transitions = TransitionCache::new(&zone);
        Ok(Self {
            zone,
            row,
            now,
            meta,
            peers: &[],
            certifier: None,
            daysets: DaySetCache::new(),
            transitions,
        })
    }

    /// Attach the earlier schedules of the same file for CP013.
    #[must_use]
    pub fn with_peers(mut self, peers: &'r [ScheduleRef<'r>]) -> Self {
        self.peers = peers;
        self
    }

    /// Attach the independent certifier used for collision witnesses.
    #[must_use]
    pub fn with_certifier(mut self, certifier: Option<&'r dyn Certifier>) -> Self {
        self.certifier = certifier;
        self
    }

    /// The earlier schedules of the same file.
    pub(crate) fn peers(&self) -> &'r [ScheduleRef<'r>] {
        self.peers
    }

    /// The certifier, when the caller supplied one.
    pub(crate) fn certifier(&self) -> Option<&'r dyn Certifier> {
        self.certifier
    }

    /// The resolved zone.
    pub(crate) fn zone(&self) -> &ZoneRef {
        &self.zone
    }

    /// The borrowed DST policy row.
    pub(crate) fn row(&self) -> &'r PolicyRow {
        self.row
    }

    /// The demo or caller clock used by rules that look ahead.
    pub(crate) fn now(&self) -> Timestamp {
        self.now
    }

    /// The manifest or file facts.
    pub(crate) fn meta(&self) -> &'r SourceMeta {
        self.meta
    }

    /// Build or reuse the `DaySet` for a day rule and month set.
    pub(crate) fn dayset(&mut self, rule: &DayRule, months: crate::ir::Bits12) -> Arc<DaySet> {
        self.daysets.get_or_build(rule, months)
    }

    /// The single transition cache shared by the DST rules.
    pub(crate) fn transitions(&mut self) -> &mut TransitionCache {
        &mut self.transitions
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

/// The time-of-day set of a calendar schedule.
pub(crate) fn time_set(calendar: &CalendarSpec) -> crate::occur::TimeSet {
    crate::occur::TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    }
}

/// The source text a field's byte span covers.
pub(crate) fn field_text<'a>(schedule: &'a Schedule, origin: &FieldOrigin) -> &'a str {
    let start = usize::try_from(origin.text.start).unwrap_or(usize::MAX);
    let end = usize::try_from(origin.text.end).unwrap_or(usize::MAX);
    schedule.source.get(start..end).unwrap_or("")
}

/// The source text a byte span covers.
pub(crate) fn span_text(schedule: &Schedule, span: Span) -> &str {
    let start = usize::try_from(span.start).unwrap_or(usize::MAX);
    let end = usize::try_from(span.end).unwrap_or(usize::MAX);
    schedule.source.get(start..end).unwrap_or("")
}

/// The whole expression's byte span, or `None` when the source is synthetic.
pub(crate) fn whole_span(schedule: &Schedule) -> Option<Span> {
    if schedule.source.is_empty() {
        return None;
    }
    Some(Span {
        start: 0,
        end: u32::try_from(schedule.source.len()).unwrap_or(u32::MAX),
    })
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

/// The wall date of a wall second as `YYYY-MM-DD`.
pub(crate) fn wall_date(wall_secs: i64) -> String {
    let day = floor_div(wall_secs, 86_400);
    let (year, month, day_of_month) = civil_from_days(day);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// The wall time of a wall second as `HH:MM` or `HH:MM:SS`.
pub(crate) fn wall_time(wall_secs: i64) -> String {
    let sod = floor_mod(wall_secs, 86_400);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    if second == 0 {
        format!("{hour:02}:{minute:02}")
    } else {
        format!("{hour:02}:{minute:02}:{second:02}")
    }
}

/// A UTC instant as `YYYY-MM-DDTHH:MM:SSZ`.
pub(crate) fn format_utc(seconds: i64) -> String {
    let day = floor_div(seconds, 86_400);
    let sod = floor_mod(seconds, 86_400);
    let (year, month, day_of_month) = civil_from_days(day);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    format!("{year:04}-{month:02}-{day_of_month:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// A local wall instant as `YYYY-MM-DDTHH:MM:SS`.
pub(crate) fn format_local(seconds: i64) -> String {
    format_utc(seconds).trim_end_matches('Z').to_string()
}

/// The runtime name used in messages.
pub(crate) fn runtime_text(runtime: Runtime) -> &'static str {
    runtime_name(runtime)
}

/// The dialect name used in messages.
pub(crate) fn dialect_text(dialect: Dialect) -> &'static str {
    dialect_name(dialect)
}

/// The civil year of a unix day.
pub(crate) fn year_of_day(day: i64) -> i32 {
    civil_from_days(day).0
}

/// The first full calendar year after `now`.
pub(crate) fn next_full_year(now: Timestamp) -> i32 {
    let seconds = now.as_second();
    let day = floor_div(seconds, 86_400);
    let year = year_of_day(day);
    let new_year = days_from_civil(year, 1, 1).saturating_mul(86_400);
    if seconds == new_year {
        year
    } else {
        year.saturating_add(1)
    }
}

/// The evidence class of a decided calendar rule over its year span.
pub(crate) fn period_evidence(calendar: &CalendarSpec, now: Timestamp) -> Evidence {
    match &calendar.years {
        YearSpec::Any => Evidence::ExactPeriodProof {
            tzdata: crate::tz::TZDATA,
            from: now,
        },
        YearSpec::Set(years) => match (years.first(), years.last()) {
            (Some(first), Some(last)) => Evidence::ExactFiniteSpan {
                first_year: *first,
                last_year: *last,
                tzdata: crate::tz::TZDATA,
            },
            _ => Evidence::ExactPeriodProof {
                tzdata: crate::tz::TZDATA,
                from: now,
            },
        },
    }
}

#[cfg(test)]
pub(crate) mod test_support {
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

    /// A metadata record of one kind with no manifest fields.
    pub(crate) fn meta(kind: SourceKind) -> SourceMeta {
        SourceMeta {
            kind,
            ..SourceMeta::default()
        }
    }

    /// Lint one schedule with an explicit metadata record.
    pub(crate) fn lint_with(schedule: &Schedule, meta: &SourceMeta, now: &str) -> Vec<LintFinding> {
        let now = now.parse::<Timestamp>().expect("test clock parses");
        let mut ctx = LintCtx::for_schedule(schedule, None, now, meta).expect("context builds");
        super::lint(schedule, &mut ctx).expect("lint succeeds")
    }

    /// Lint one schedule with default expression metadata at the demo clock.
    pub(crate) fn lint_once(schedule: &Schedule) -> Vec<LintFinding> {
        let meta = meta(SourceKind::Expression);
        lint_with(schedule, &meta, NOW)
    }

    /// The sorted rule ids a finding set covers.
    pub(crate) fn rules_of(findings: &[LintFinding]) -> Vec<String> {
        findings
            .iter()
            .map(|finding| finding.rule.to_string())
            .collect()
    }
}
