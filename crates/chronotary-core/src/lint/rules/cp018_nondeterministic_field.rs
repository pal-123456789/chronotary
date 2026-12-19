//! CP018: cronie `~` or `RANDOM_DELAY` makes the start time unknowable.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule, Trigger};
use crate::lint::{LintCtx, LintFinding, whole_span};

/// Check CP018 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let random_range = matches!(
        &schedule.trigger,
        Trigger::Calendar(calendar) if calendar.nondeterministic
    );
    let random_delay = cx
        .meta()
        .crontab_env
        .iter()
        .any(|(name, _)| name == "RANDOM_DELAY");
    if !random_range && !random_delay {
        return Ok(Vec::new());
    }
    let message = match (random_range, random_delay) {
        (true, true) => {
            "uses cronie \"~\" random ranges and sets RANDOM_DELAY: exact times are unknowable."
                .to_string()
        }
        (true, false) => {
            "uses cronie \"~\" random ranges: exact times are fixed only when crond loads the file."
                .to_string()
        }
        (false, true) => "sets RANDOM_DELAY: the start time is randomized.".to_string(),
        (false, false) => return Ok(Vec::new()),
    };
    Ok(vec![LintFinding {
        rule: LintId::CP018,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_once, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{SourceKind, SourceMeta};

    /// T-14-018: cronie `6~15` fires CP018 and a plain `6` is silent.
    #[test]
    fn t_14_018_cp018_fires_on_the_random_range_and_is_silent_on_a_fixed_minute() {
        let firing = schedule("0 6~15 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP018"]);
        let silent = schedule("0 6 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// `RANDOM_DELAY` in the crontab environment also fires CP018.
    #[test]
    fn cp018_fires_on_random_delay_in_the_crontab_environment() {
        let schedule = schedule("0 6 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let meta = SourceMeta {
            kind: SourceKind::Crontab,
            crontab_env: vec![("RANDOM_DELAY".to_string(), "15".to_string())],
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&schedule, &meta, NOW)), vec!["CP018"]);
    }
}
