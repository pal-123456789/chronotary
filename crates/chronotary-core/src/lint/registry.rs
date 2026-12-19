//! The lint rule registry: one row of data plus one check function per rule.

use std::sync::LazyLock;

use crate::error::{Diagnostics, Severity};
use crate::ir::{LintId, Schedule};

use super::rules::{
    cp001_dst_gap, cp002_dst_fold, cp003_dom_dow_or_trap, cp004_star_step_quirk, cp005_never_fires,
    cp006_rare_fires, cp007_gha_min_interval, cp008_gha_top_of_hour, cp009_k8s_no_timezone,
    cp010_k8s_tz_in_schedule, cp011_month_end_skip, cp012_weekday_numbering_paste,
    cp016_robfig_quirk_accepted, cp021_dst_runtime_dependent, cp028_either_day_trap,
};
use super::{Confidence, LintCtx, LintFinding};

/// How a rule reaches its verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// Uses the decider, occurrence engine or `DaySet`.
    Decided,
    /// A documented runtime fact.
    Cited,
    /// A heuristic about likely intent.
    Heuristic,
}

/// One registered rule: its metadata and its check function.
pub(crate) struct RuleSpec {
    pub id: LintId,
    pub slug: &'static str,
    pub kind: RuleKind,
    pub severity: Severity,
    pub confidence: Confidence,
    pub summary: &'static str,
    pub full: &'static str,
    pub help: &'static str,
    pub area: &'static str,
    pub check: fn(&Schedule, &mut LintCtx<'_>) -> Result<Vec<LintFinding>, Diagnostics>,
}

/// Public rule metadata for SARIF and generated docs.
#[derive(Clone, Copy, Debug)]
pub struct RuleMeta {
    /// Rule id, such as `CP001`.
    pub id: &'static str,
    /// Kebab-case rule name.
    pub name: &'static str,
    /// Default severity.
    pub severity: Severity,
    /// Default confidence.
    pub confidence: Confidence,
    /// How the rule reaches its verdict.
    pub kind: RuleKind,
    /// Short description for SARIF.
    pub short: &'static str,
    /// Full description for SARIF.
    pub full: &'static str,
    /// One-line help text.
    pub help: &'static str,
    /// Rule area used in the SARIF tags.
    pub area: &'static str,
}

impl RuleMeta {
    fn from_spec(spec: &RuleSpec) -> Self {
        Self {
            id: id_text(spec.id),
            name: spec.slug,
            severity: spec.severity,
            confidence: spec.confidence,
            kind: spec.kind,
            short: spec.summary,
            full: spec.full,
            help: spec.help,
            area: spec.area,
        }
    }
}

/// Every shipped rule, in id order; an unshipped rule is absent.
pub(crate) const RULES: &[RuleSpec] = &[
    RuleSpec {
        id: LintId::CP001,
        slug: "dst-gap",
        kind: RuleKind::Decided,
        severity: Severity::Warning,
        confidence: Confidence::High,
        summary: "Schedule has a run time that falls in a DST gap",
        full: "The local time does not exist on the spring-forward day. What happens depends on the runtime: cronie runs it at the transition, Kubernetes skips it, and GitHub Actions moves it to the next valid time.",
        help: "Move the job outside 01:00-03:59 local, or schedule in UTC. The finding names the first affected date and the runtime row.",
        area: "dst",
        check: cp001_dst_gap::check,
    },
    RuleSpec {
        id: LintId::CP002,
        slug: "dst-fold",
        kind: RuleKind::Decided,
        severity: Severity::Warning,
        confidence: Confidence::High,
        summary: "Schedule has a run time inside a repeated (fall-back) hour",
        full: "The local time happens twice. Some runtimes run once, some twice, and some do not document it.",
        help: "Move the job outside the repeated hour, or schedule in UTC.",
        area: "dst",
        check: cp002_dst_fold::check,
    },
    RuleSpec {
        id: LintId::CP003,
        slug: "dom-dow-or-trap",
        kind: RuleKind::Decided,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        summary: "Day-of-month and day-of-week are combined with OR",
        full: "When both day fields are restricted, Vixie cron runs on days matching either field, not both. Here one side makes the other redundant, or the schedule runs far more often than it looks.",
        help: "Restrict only one day field, or check `chronotary explain`.",
        area: "semantics",
        check: cp003_dom_dow_or_trap::check,
    },
    RuleSpec {
        id: LintId::CP004,
        slug: "star-step-quirk",
        kind: RuleKind::Cited,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        summary: "`*/n` in a day field means AND in cronie but OR in Kubernetes",
        full: "cronie sets its star flag from the first character `*`. robfig clears the star bit when the step is > 1. So `0 0 */2 * 1` runs on odd-dated Mondays under cronie, and on odd dates or Mondays under Kubernetes.",
        help: "Write `1-31/2` for OR everywhere, or drop one day field.",
        area: "portability",
        check: cp004_star_step_quirk::check,
    },
    RuleSpec {
        id: LintId::CP005,
        slug: "never-fires",
        kind: RuleKind::Decided,
        severity: Severity::Error,
        confidence: Confidence::Certain,
        summary: "Schedule never fires",
        full: "Proved over the 400-year Gregorian cycle (and the zone's transitions): no instant matches.",
        help: "Fix the day/month combination (e.g. `30 2` does not exist).",
        area: "semantics",
        check: cp005_never_fires::check,
    },
    RuleSpec {
        id: LintId::CP006,
        slug: "rare-fires",
        kind: RuleKind::Decided,
        severity: Severity::Note,
        confidence: Confidence::Certain,
        summary: "Schedule fires very rarely",
        full: "Fewer than 12 runs per 400 years, or a gap longer than one year between runs.",
        help: "Check this is intended. The finding shows the density and the next run.",
        area: "semantics",
        check: cp006_rare_fires::check,
    },
    RuleSpec {
        id: LintId::CP007,
        slug: "gha-min-interval",
        kind: RuleKind::Decided,
        severity: Severity::Error,
        confidence: Confidence::Certain,
        summary: "GitHub Actions schedule runs more often than every 5 minutes",
        full: "GitHub runs scheduled workflows at most every 5 minutes. The true minimum gap between consecutive runs was computed over the whole period.",
        help: "Use an interval of 5 minutes or more.",
        area: "github-actions",
        check: cp007_gha_min_interval::check,
    },
    RuleSpec {
        id: LintId::CP008,
        slug: "gha-top-of-hour",
        kind: RuleKind::Cited,
        severity: Severity::Note,
        confidence: Confidence::High,
        summary: "GitHub Actions schedule at minute 0 (high-load time)",
        full: "GitHub documents that high load at the start of every hour can delay or drop scheduled runs.",
        help: "Pick an off-peak minute such as 7 or 23.",
        area: "github-actions",
        check: cp008_gha_top_of_hour::check,
    },
    RuleSpec {
        id: LintId::CP009,
        slug: "k8s-no-timezone",
        kind: RuleKind::Cited,
        severity: Severity::Warning,
        confidence: Confidence::High,
        summary: "CronJob without spec.timeZone",
        full: "The schedule is interpreted in kube-controller-manager's local time zone, which is unknown from the manifest. Fires only for scanned CronJob manifests; a bare `lint --dialect k8s` expression gets W007 instead.",
        help: "Set `spec.timeZone` (e.g. `Etc/UTC`). spec.timeZone needs Kubernetes 1.25+ (beta, on by default; GA in 1.27); on 1.24 only with the alpha CronJobTimeZone gate, and older API servers drop the field. There, write the schedule in the controller's zone or convert it to UTC.",
        area: "kubernetes",
        check: cp009_k8s_no_timezone::check,
    },
    RuleSpec {
        id: LintId::CP010,
        slug: "k8s-tz-in-schedule",
        kind: RuleKind::Cited,
        severity: Severity::Error,
        confidence: Confidence::Certain,
        summary: "TZ= or CRON_TZ= inside spec.schedule",
        full: "The Kubernetes API server rejects TZ/CRON_TZ in spec.schedule on create (>= 1.29).",
        help: "Move the zone to `spec.timeZone`.",
        area: "kubernetes",
        check: cp010_k8s_tz_in_schedule::check,
    },
    RuleSpec {
        id: LintId::CP011,
        slug: "month-end-skip",
        kind: RuleKind::Decided,
        severity: Severity::Note,
        confidence: Confidence::Certain,
        summary: "Day 29/30/31 skips months that lack it",
        full: "Months without that day get no run, and no `L` (last day) is used.",
        help: "Use `L` (Quartz) or a different day if a run every month is needed.",
        area: "semantics",
        check: cp011_month_end_skip::check,
    },
    RuleSpec {
        id: LintId::CP012,
        slug: "weekday-numbering-paste",
        kind: RuleKind::Heuristic,
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        summary: "Weekday numbers may use another dialect's numbering",
        full: "Quartz and AWS number weekdays 1-7 with SUN=1. Vixie numbers them 0-6 with SUN=0. `1-5` means SUN-THU in Quartz.",
        help: "Use names (`MON-FRI`).",
        area: "quartz",
        check: cp012_weekday_numbering_paste::check,
    },
    RuleSpec {
        id: LintId::CP016,
        slug: "robfig-quirk-accepted",
        kind: RuleKind::Cited,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        summary: "Kubernetes accepts non-portable cron syntax here",
        full: "robfig/cron accepts `*-5`, `+5`, empty list items, and `?` anywhere. Other crons reject them.",
        help: "Write the standard form shown.",
        area: "kubernetes",
        check: cp016_robfig_quirk_accepted::check,
    },
    RuleSpec {
        id: LintId::CP021,
        slug: "dst-runtime-dependent",
        kind: RuleKind::Decided,
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        summary: "DST behaviour of this runtime is undocumented here",
        full: "The schedule meets a gap or fold whose behaviour the runtime does not document (e.g. GitHub Actions fall-back).",
        help: "Avoid local times in DST transition hours.",
        area: "dst",
        check: cp021_dst_runtime_dependent::check,
    },
    RuleSpec {
        id: LintId::CP028,
        slug: "either-day-trap",
        kind: RuleKind::Decided,
        severity: Severity::Warning,
        confidence: Confidence::High,
        summary: "Runs when the day of month or the weekday matches, not both",
        full: "`0 9 1-7 * 1` looks like the first Monday but runs on days 1 to 7 and on every Monday. Standard cron joins the two day fields with OR when both are restricted.",
        help: "Restrict one day field. Check the date inside the job.",
        area: "semantics",
        check: cp028_either_day_trap::check,
    },
];

/// The public metadata view of every registered rule, in id order.
pub fn rules() -> &'static [RuleMeta] {
    static METAS: LazyLock<Vec<RuleMeta>> =
        LazyLock::new(|| RULES.iter().map(RuleMeta::from_spec).collect());
    &METAS
}

fn id_text(id: LintId) -> &'static str {
    const IDS: [&str; 31] = [
        "", "CP001", "CP002", "CP003", "CP004", "CP005", "CP006", "CP007", "CP008", "CP009",
        "CP010", "CP011", "CP012", "CP013", "CP014", "CP015", "CP016", "CP017", "CP018", "CP019",
        "CP020", "CP021", "CP022", "CP023", "CP024", "CP025", "CP026", "CP027", "CP028", "CP029",
        "CP030",
    ];
    IDS.get(usize::from(id.number()))
        .copied()
        .unwrap_or("CP000")
}
