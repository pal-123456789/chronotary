//! Source metadata carried from extraction to linting and reporters.

use std::sync::LazyLock;

use chronotary_core::Severity;
pub use chronotary_core::{LineEnding, SourceKind, SourceMeta};

use crate::finding::Confidence;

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
///
/// CP rules come from core's registry so the scanner and `lint` share one
/// metadata table; SC rules are scanner-local.
pub(crate) fn rules() -> &'static [RuleMeta] {
    static ALL: LazyLock<Vec<RuleMeta>> = LazyLock::new(|| {
        chronotary_core::rules()
            .iter()
            .map(from_core)
            .chain(RULES.iter().copied())
            .collect()
    });
    &ALL
}

fn from_core(rule: &chronotary_core::RuleMeta) -> RuleMeta {
    RuleMeta {
        id: rule.id,
        name: rule.name,
        severity: rule.severity,
        confidence: rule.confidence,
        short: rule.short,
        full: rule.full,
        help: rule.help,
        area: rule.area,
    }
}

const RULES: &[RuleMeta] = &[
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
    rules().iter().find(|meta| meta.id == id)
}
