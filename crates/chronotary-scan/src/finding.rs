//! Findings, their stable fingerprints and confidence levels.

use chronotary_core::{Dialect, Runtime, Severity, ZoneSpec};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// How sure a rule is about a finding. Maps to SARIF precision.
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

/// One reported finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// A readable, deterministic finding id.
    pub id: String,
    /// Rule id, such as `CP001`.
    pub rule: String,
    /// Percent-encoded root-relative (or PATH-prefixed) URI.
    pub file: String,
    /// One-based start line.
    pub line: u32,
    /// One-based UTF-16 start column.
    pub col: u32,
    /// One-based end line.
    pub end_line: u32,
    /// One-based UTF-16 end column (exclusive).
    pub end_col: u32,
    /// Severity.
    pub severity: Severity,
    /// Escaped display message.
    pub message: String,
    /// Raw schedule text this finding is about, when there is one.
    pub expr: String,
    /// Schedule dialect, when known.
    pub dialect: Option<Dialect>,
    /// Schedule runtime, when known.
    pub runtime: Option<Runtime>,
    /// Canonical zone name, when known.
    pub zone: Option<String>,
    /// Stable SHA-256 fingerprint.
    pub fingerprint: String,
    /// Confidence used by SARIF.
    pub confidence: Confidence,
    /// Evidence label used by SARIF.
    pub evidence: Option<String>,
}

/// A finding before the scanner knows its file URI and fingerprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FindingDraft {
    /// Rule id.
    pub rule: &'static str,
    /// One-based start line.
    pub line: u32,
    /// One-based UTF-16 start column.
    pub col: u32,
    /// One-based end line.
    pub end_line: u32,
    /// One-based UTF-16 end column (exclusive).
    pub end_col: u32,
    /// Escaped display message.
    pub message: String,
    /// Raw schedule text, when there is one.
    pub expr: String,
    /// Schedule dialect, when known.
    pub dialect: Option<Dialect>,
    /// Schedule runtime, when known.
    pub runtime: Option<Runtime>,
    /// Canonical zone name, when known.
    pub zone: Option<String>,
    /// Evidence label.
    pub evidence: Option<&'static str>,
}

impl FindingDraft {
    /// Build a draft at one position.
    pub(crate) fn at(
        rule: &'static str,
        line: u32,
        col: u32,
        end_line: u32,
        end_col: u32,
        message: String,
    ) -> Self {
        Self {
            rule,
            line,
            col,
            end_line,
            end_col,
            message,
            expr: String::new(),
            dialect: None,
            runtime: None,
            zone: None,
            evidence: Some("spec"),
        }
    }
}

/// Collapse internal whitespace to one space and trim.
pub(crate) fn collapse_ws(text: &str) -> String {
    let mut result = String::new();
    let mut pending_space = false;
    for ch in text.trim().chars() {
        if ch.is_whitespace() {
            pending_space = true;
        } else {
            if pending_space && !result.is_empty() {
                result.push(' ');
            }
            result.push(ch);
            pending_space = false;
        }
    }
    result
}

/// The canonical expression used in a fingerprint.
pub(crate) fn canonical_expr(
    dialect: Option<Dialect>,
    runtime: Option<Runtime>,
    expr: &str,
) -> String {
    let dialect = dialect.map_or("", dialect_name);
    let runtime = runtime.map_or("", runtime_name);
    format!("{dialect}|{runtime}|{}", collapse_ws(expr))
}

/// Canonical zone text for a fingerprint.
pub(crate) fn zone_name(zone: &ZoneSpec) -> String {
    match zone {
        ZoneSpec::Utc => "UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => fixed_offset_name(*offset_seconds),
        ZoneSpec::Iana(name) => name.clone(),
    }
}

fn fixed_offset_name(offset_seconds: i32) -> String {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let absolute = offset_seconds.unsigned_abs();
    let hours = absolute / 3600;
    let minutes = (absolute % 3600) / 60;
    format!("{sign}{hours:02}:{minutes:02}")
}

pub(crate) fn dialect_name(dialect: Dialect) -> &'static str {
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

pub(crate) fn runtime_name(runtime: Runtime) -> &'static str {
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

/// Lowercase hex SHA-256 of `rule \0 uri \0 canonical_expr \0 zone`.
pub(crate) fn fingerprint(rule: &str, uri: &str, canonical_expr: &str, zone: &str) -> String {
    // WHY: the fingerprint has no line number, so alerts survive edits above the schedule.
    // EC-SCAN-028: the field order and NUL separators are the worked vector of MOD-15 18.5.
    let mut hasher = Sha256::new();
    hasher.update(rule.as_bytes());
    hasher.update([0]);
    hasher.update(uri.as_bytes());
    hasher.update([0]);
    hasher.update(canonical_expr.as_bytes());
    hasher.update([0]);
    hasher.update(zone.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The published fingerprint vector must match the exact field order.
    #[test]
    /// T-15-034 EC-SCAN-028
    fn t_15_034_fingerprint_matches_worked_vector() {
        assert_eq!(
            fingerprint(
                "CP001",
                ".github/workflows/nightly.yml",
                "vixie|cronie|30 2 * * *",
                "America/New_York"
            ),
            "d6f9f0f9d5b947fec2948055adb093240037d2b7aee32d58ff4a518a5824096c"
        );
    }
}
