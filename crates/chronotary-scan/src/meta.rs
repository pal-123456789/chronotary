//! Source metadata carried from extraction to linting and reporters.

use chronotary_core::Severity;

use crate::finding::Confidence;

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
    /// The file's line endings.
    pub line_ending: LineEnding,
    /// Whether the file ends with a newline.
    pub final_newline: bool,
    /// The file's base name.
    pub file_name: Option<String>,
    /// The crontab command line, when one is present.
    pub command: Option<String>,
}

impl SourceMeta {
    /// Build the metadata for a non-crontab source.
    pub(crate) fn plain(kind: SourceKind, file_name: Option<String>) -> Self {
        Self {
            kind,
            k8s_time_zone: None,
            k8s_deadline: None,
            k8s_concurrency_policy: None,
            crontab_env: Vec::new(),
            line_ending: LineEnding::Lf,
            final_newline: true,
            file_name,
            command: None,
        }
    }
}

impl From<&SourceMeta> for chronotary_core::SourceMeta {
    fn from(meta: &SourceMeta) -> Self {
        Self {
            kind: match meta.kind {
                SourceKind::Expression => chronotary_core::SourceKind::Expression,
                SourceKind::Crontab => chronotary_core::SourceKind::Crontab,
                SourceKind::CronD => chronotary_core::SourceKind::CronD,
                SourceKind::GhaWorkflow => chronotary_core::SourceKind::GhaWorkflow,
                SourceKind::K8sCronJob => chronotary_core::SourceKind::K8sCronJob,
                SourceKind::Terraform => chronotary_core::SourceKind::Terraform,
                SourceKind::Sam => chronotary_core::SourceKind::Sam,
                SourceKind::Serverless => chronotary_core::SourceKind::Serverless,
                SourceKind::Timer => chronotary_core::SourceKind::Timer,
            },
            k8s_time_zone: meta.k8s_time_zone.clone(),
            k8s_deadline: meta.k8s_deadline,
            k8s_concurrency_policy: meta.k8s_concurrency_policy.clone(),
            crontab_env: meta.crontab_env.clone(),
            line_ending: match meta.line_ending {
                LineEnding::Lf => chronotary_core::LineEnding::Lf,
                LineEnding::Crlf => chronotary_core::LineEnding::Crlf,
                LineEnding::Mixed => chronotary_core::LineEnding::Mixed,
                LineEnding::None => chronotary_core::LineEnding::None,
            },
            final_newline: meta.final_newline,
            file_name: meta.file_name.clone(),
            command: meta.command.clone(),
        }
    }
}

/// The default severity, confidence and prose of one registered rule.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleMeta {
    /// Rule id, such as `CP001` or `SC012`.
    pub id: &'static str,
    /// Kebab-case rule name.
    pub name: &'static str,
    /// Default severity.
    pub severity: Severity,
    /// Default confidence.
    pub confidence: Confidence,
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
    /// The SARIF precision string derived from the confidence.
    pub(crate) fn precision(&self) -> &'static str {
        self.confidence.precision()
    }

    /// The SARIF help URL for one release tag.
    pub(crate) fn help_uri(&self, version: &str) -> String {
        format!(
            "https://github.com/pal-123456789/chronotary/blob/v{version}/docs/LINT_RULES.md#{}-{}",
            self.id.to_ascii_lowercase(),
            self.name
        )
    }
}

/// All shipped rules in id order, used by SARIF so `ruleIndex` is stable.
pub(crate) fn rules() -> &'static [RuleMeta] {
    RULES
}

const RULES: &[RuleMeta] = &[
    RuleMeta {
        id: "CP001",
        name: "dst-gap",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "Schedule has a run time that falls in a DST gap",
        full: "The local time does not exist on the spring-forward day. What happens depends on the runtime: cronie runs it at the transition, Kubernetes skips it, and GitHub Actions moves it to the next valid time.",
        help: "Move the job outside 01:00-03:59 local, or schedule in UTC. The finding names the first affected date and the runtime row.",
        area: "dst",
    },
    RuleMeta {
        id: "CP002",
        name: "dst-fold",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "Schedule has a run time inside a repeated (fall-back) hour",
        full: "The local time happens twice. Some runtimes run once, some twice, and some do not document it.",
        help: "Move the job outside the repeated hour, or schedule in UTC.",
        area: "dst",
    },
    RuleMeta {
        id: "CP003",
        name: "dom-dow-or-trap",
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        short: "Day-of-month and day-of-week are combined with OR",
        full: "When both day fields are restricted, Vixie cron runs on days matching either field, not both. Here one side makes the other redundant, or the schedule runs far more often than it looks.",
        help: "Restrict only one day field, or check `chronotary explain`.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP004",
        name: "star-step-quirk",
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        short: "`*/n` in a day field means AND in cronie but OR in Kubernetes",
        full: "cronie sets its star flag from the first character `*`. robfig clears the star bit when the step is > 1. So `0 0 */2 * 1` runs on odd-dated Mondays under cronie, and on odd dates or Mondays under Kubernetes.",
        help: "Write `1-31/2` for OR everywhere, or drop one day field.",
        area: "portability",
    },
    RuleMeta {
        id: "CP005",
        name: "never-fires",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "Schedule never fires",
        full: "Proved over the 400-year Gregorian cycle (and the zone's transitions): no instant matches.",
        help: "Fix the day/month combination (e.g. `30 2` does not exist).",
        area: "semantics",
    },
    RuleMeta {
        id: "CP006",
        name: "rare-fires",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Schedule fires very rarely",
        full: "Fewer than 12 runs per 400 years, or a gap longer than one year between runs.",
        help: "Check this is intended. The finding shows the density and the next run.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP007",
        name: "gha-min-interval",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "GitHub Actions schedule runs more often than every 5 minutes",
        full: "GitHub runs scheduled workflows at most every 5 minutes. The true minimum gap between consecutive runs was computed over the whole period.",
        help: "Use an interval of 5 minutes or more.",
        area: "github-actions",
    },
    RuleMeta {
        id: "CP008",
        name: "gha-top-of-hour",
        severity: Severity::Note,
        confidence: Confidence::High,
        short: "GitHub Actions schedule at minute 0 (high-load time)",
        full: "GitHub documents that high load at the start of every hour can delay or drop scheduled runs.",
        help: "Pick an off-peak minute such as 7 or 23.",
        area: "github-actions",
    },
    RuleMeta {
        id: "CP009",
        name: "k8s-no-timezone",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "CronJob without spec.timeZone",
        full: "The schedule is interpreted in kube-controller-manager's local time zone, which is unknown from the manifest. Fires only for scanned CronJob manifests; a bare `lint --dialect k8s` expression gets W007 instead.",
        help: "Set `spec.timeZone` (e.g. `Etc/UTC`). spec.timeZone needs Kubernetes 1.25+ (beta, on by default; GA in 1.27); on 1.24 only with the alpha CronJobTimeZone gate, and older API servers drop the field.",
        area: "kubernetes",
    },
    RuleMeta {
        id: "CP010",
        name: "k8s-tz-in-schedule",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "TZ= or CRON_TZ= inside spec.schedule",
        full: "The Kubernetes API server rejects TZ/CRON_TZ in spec.schedule on create (>= 1.29).",
        help: "Move the zone to `spec.timeZone`.",
        area: "kubernetes",
    },
    RuleMeta {
        id: "CP011",
        name: "month-end-skip",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Day 29/30/31 skips months that lack it",
        full: "Months without that day get no run, and no `L` (last day) is used.",
        help: "Use `L` (Quartz) or a different day if a run every month is needed.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP012",
        name: "weekday-numbering-paste",
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        short: "Weekday numbers may use another dialect's numbering",
        full: "Quartz and AWS number weekdays 1-7 with SUN=1. Vixie numbers them 0-6 with SUN=0. `1-5` means SUN-THU in Quartz.",
        help: "Use names (`MON-FRI`).",
        area: "quartz",
    },
    RuleMeta {
        id: "CP013",
        name: "collision",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Two schedules fire at the same instant",
        full: "Proved overlap: the finding gives the first common instant (certified).",
        help: "Offset one job if they compete for resources.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP016",
        name: "robfig-quirk-accepted",
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        short: "Kubernetes accepts non-portable cron syntax here",
        full: "robfig/cron accepts `*-5`, `+5`, empty list items, and `?` anywhere. Other crons reject them.",
        help: "Write the standard form shown.",
        area: "kubernetes",
    },
    RuleMeta {
        id: "CP017",
        name: "quartz-year-horizon",
        severity: Severity::Note,
        confidence: Confidence::High,
        short: "Quartz will not compute runs this far ahead",
        full: "Quartz stops searching at the JVM load year + 100.",
        help: "Use explicit near years, or accept that the run will not be scheduled.",
        area: "quartz",
    },
    RuleMeta {
        id: "CP018",
        name: "nondeterministic-field",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Schedule includes random delay or a random value",
        full: "cronie `~` or RANDOM_DELAY makes exact times unknowable. Time questions are refused.",
        help: "Remove the randomness if exact times matter.",
        area: "crontab",
    },
    RuleMeta {
        id: "CP020",
        name: "anchor-dependent",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Interval schedule depends on its start time",
        full: "`@every` and `rate()` count from creation or start time, so the exact times are not in the expression.",
        help: "Use a calendar expression if fixed times are needed.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP021",
        name: "dst-runtime-dependent",
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        short: "DST behaviour of this runtime is undocumented here",
        full: "The schedule meets a gap or fold whose behaviour the runtime does not document (e.g. GitHub Actions fall-back).",
        help: "Avoid local times in DST transition hours.",
        area: "dst",
    },
    RuleMeta {
        id: "CP022",
        name: "crontab-format",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "Crontab file format problem",
        full: "CRLF line endings, a missing final newline (cronie drops the last line; Debian ignores the file), or a cron.d filename Debian ignores.",
        help: "Convert to LF, add a final newline, and rename without dots.",
        area: "crontab",
    },
    RuleMeta {
        id: "CP023",
        name: "percent-in-command",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "Unescaped % in the crontab command",
        full: "In crontab, `%` becomes a newline and the rest becomes stdin.",
        help: "Escape it as `\\%`.",
        area: "crontab",
    },
    RuleMeta {
        id: "CP024",
        name: "k8s-starting-deadline",
        severity: Severity::Note,
        confidence: Confidence::High,
        short: "startingDeadlineSeconds below 10",
        full: "The CronJob controller checks every 10 s. A deadline below 10 can cause missed runs.",
        help: "Use 10 or more.",
        area: "kubernetes",
    },
    RuleMeta {
        id: "CP026",
        name: "hours-not-minutes",
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        short: "Runs every minute for a whole hour",
        full: "`* 3 * * *` runs 60 times between 03:00 and 03:59, which is rarely intended.",
        help: "Use `0 3 * * *` for once at 03:00.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP027",
        name: "uneven-step",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Step does not divide the field, so the last gap is uneven",
        full: "`*/7` minutes runs at :56 and then :00, a gap of 4 minutes.",
        help: "Use a divisor of the field span (e.g. 5, 10, 15).",
        area: "semantics",
    },
    RuleMeta {
        id: "CP028",
        name: "either-day-trap",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "Runs when the day of month or the weekday matches, not both",
        full: "`0 9 1-7 * 1` looks like the first Monday but runs on days 1 to 7 and on every Monday. Standard cron joins the two day fields with OR when both are restricted.",
        help: "Restrict one day field. `chronotary translate` finds an exact line for your scheduler or proves that none exists.",
        area: "semantics",
    },
    RuleMeta {
        id: "CP029",
        name: "k8s-concurrency-allow",
        severity: Severity::Note,
        confidence: Confidence::High,
        short: "CronJob may start a second copy while the previous run is still going",
        full: "The CronJob has no `spec.concurrencyPolicy` or sets `Allow`, and its shortest gap between consecutive runs (computed exactly, as for CP007, in `spec.timeZone` when set) is 15 minutes or less.",
        help: "Set `concurrencyPolicy: Forbid` (or `Replace`) if two runs must not overlap.",
        area: "kubernetes",
    },
    RuleMeta {
        id: "SC001",
        name: "file-unreadable",
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        short: "File could not be read",
        full: "The scanner could not read this file.",
        help: "Check permissions.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC002",
        name: "file-too-large",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "File skipped: larger than 1 MiB",
        full: "The file is larger than the scanner limit and was not read.",
        help: "Exclude it, or split the file.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC003",
        name: "scan-truncated",
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        short: "Scan stopped at 10,000 files",
        full: "The scan reached the file-count cap and was truncated.",
        help: "Narrow the path or use `--exclude`.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC004",
        name: "yaml-parse-error",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "YAML could not be parsed",
        full: "The YAML parser rejected this file.",
        help: "Fix the YAML at the given line. Quote cron strings (`'* * * * *'`).",
        area: "scanner",
    },
    RuleMeta {
        id: "SC005",
        name: "yaml-budget",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "YAML exceeds alias/depth/node limits",
        full: "The YAML alias, depth, node, event or document budget was exceeded.",
        help: "YAML exceeds alias/depth/node limits (aliases > 64, depth > 64, nodes > 100,000, events > 200,000, documents > 4,096).",
        area: "scanner",
    },
    RuleMeta {
        id: "SC006",
        name: "symlink-skipped",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Symlink not followed",
        full: "The scanner does not follow symbolic links.",
        help: "Scan its target directly if needed.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC007",
        name: "encoding",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Not UTF-8, or has a byte-order mark",
        full: "The file is not valid UTF-8 or starts with a byte-order mark.",
        help: "Save as UTF-8 without BOM.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC008",
        name: "schedule-parse-error",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "Schedule string is not valid in this dialect",
        full: "The schedule string failed to parse in the dialect and runtime selected for the file.",
        help: "The message carries the E-code and a caret.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC009",
        name: "systemd-oncalendar-invalid",
        severity: Severity::Warning,
        confidence: Confidence::High,
        short: "systemd will ignore this OnCalendar line",
        full: "The OnCalendar line is not valid systemd syntax.",
        help: "Fix the syntax.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC010",
        name: "invalid-timezone",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "Invalid time zone value",
        full: "A timezone field, timeZone field or CRON_TZ assignment is not a valid IANA zone.",
        help: "Use an IANA name. GitHub rejects UTC/Local spellings, Kubernetes rejects Local, and cronie silently uses UTC for an unknown CRON_TZ.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC011",
        name: "duplicate-or-ambiguous-key",
        severity: Severity::Error,
        confidence: Confidence::Certain,
        short: "Duplicate schedule key",
        full: "A YAML mapping repeats a key, or an ambiguous on/true key is present.",
        help: "Remove the duplicate key.",
        area: "scanner",
    },
    RuleMeta {
        id: "SC012",
        name: "templated-yaml",
        severity: Severity::Note,
        confidence: Confidence::Certain,
        short: "Go/Helm template: render first and scan the output",
        full: "A file classified as Kubernetes failed to parse and contains `{{`, so it is a template, not a manifest: render it first (`helm template . > out.yaml`) and scan the output.",
        help: "A file classified as Kubernetes failed to parse and contains `{{`, so it is a template: render it first (`helm template . > out.yaml`) and scan the output.",
        area: "scanner",
    },
];

/// Look up one rule's metadata by id.
pub(crate) fn rule(id: &str) -> Option<&'static RuleMeta> {
    RULES.iter().find(|meta| meta.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The core metadata view keeps the CP029 policy cell and the CP023 command.
    #[test]
    fn core_meta_conversion_keeps_the_lint_only_fields() {
        let meta = SourceMeta {
            kind: SourceKind::K8sCronJob,
            k8s_concurrency_policy: Some("Allow".to_string()),
            command: Some("date +%Y".to_string()),
            ..SourceMeta::plain(SourceKind::K8sCronJob, Some("job.yaml".to_string()))
        };
        let core = chronotary_core::SourceMeta::from(&meta);
        assert_eq!(core.kind, chronotary_core::SourceKind::K8sCronJob);
        assert_eq!(core.k8s_concurrency_policy.as_deref(), Some("Allow"));
        assert_eq!(core.command.as_deref(), Some("date +%Y"));
        assert_eq!(core.file_name.as_deref(), Some("job.yaml"));
    }
}
