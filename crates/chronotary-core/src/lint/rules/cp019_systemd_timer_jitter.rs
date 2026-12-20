//! CP019: a systemd timer adds randomized delay or accuracy slack.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, SourceKind, whole_span};

/// Check CP019 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let meta = cx.meta();
    if meta.kind != SourceKind::Timer {
        return Ok(Vec::new());
    }
    let active: Vec<&str> = meta
        .timer_options
        .iter()
        .filter(|(key, value)| is_active(key, value))
        .map(|(key, _)| key.as_str())
        .collect();
    if active.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP019,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: format!(
            "timer sets {}: systemd fires in a window, not at the exact wall time.",
            active.join(", ")
        ),
        help: None,
        evidence: None,
    }])
}

fn is_active(key: &str, value: &str) -> bool {
    let value = value.trim();
    match key.to_ascii_lowercase().as_str() {
        "randomizeddelaysec" | "randomizedoffsetsec" | "accuracysec" => !is_zero(value),
        "fixedrandomdelay" => matches!(
            value.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        ),
        _ => false,
    }
}

fn is_zero(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    let lowered = value.to_ascii_lowercase();
    let digits: String = lowered.chars().take_while(char::is_ascii_digit).collect();
    if let Ok(number) = digits.parse::<u64>() {
        let rest = lowered.get(digits.len()..).unwrap_or("");
        return number == 0 && rest.chars().all(|ch| ch.is_ascii_alphabetic() || ch == ' ');
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{SourceKind, SourceMeta};

    fn meta(options: &[(&str, &str)]) -> SourceMeta {
        SourceMeta {
            kind: SourceKind::Timer,
            timer_options: options
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect(),
            ..SourceMeta::default()
        }
    }

    /// T-14-019 / EC-LINT-019 and EC-LINT-119: a timer with jitter fires CP019;
    /// the same timer without jitter options is silent.
    #[test]
    fn t_14_019_cp019_fires_on_a_timer_with_jitter_and_is_silent_without() {
        let firing = schedule(
            "Mon *-*-* 09:00:00",
            Dialect::Systemd,
            Runtime::Systemd,
            None,
        );
        assert_eq!(
            rules_of(&lint_with(
                &firing,
                &meta(&[("RandomizedDelaySec", "1h")]),
                NOW
            )),
            vec!["CP019"]
        );
        assert!(lint_with(&firing, &meta(&[]), NOW).is_empty());
    }

    /// A zero duration or a false `FixedRandomDelay` does not move a firing.
    #[test]
    fn cp019_is_silent_for_zero_delays_and_false_fixed_random_delay() {
        let firing = schedule(
            "Mon *-*-* 09:00:00",
            Dialect::Systemd,
            Runtime::Systemd,
            None,
        );
        let options = meta(&[
            ("RandomizedDelaySec", "0"),
            ("RandomizedOffsetSec", "0s"),
            ("AccuracySec", "0min"),
            ("FixedRandomDelay", "false"),
        ]);
        assert!(lint_with(&firing, &options, NOW).is_empty());
    }
}
