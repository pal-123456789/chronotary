//! CP020: `@every` and `rate()` count from their start time.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule, Trigger};
use crate::lint::{LintCtx, LintFinding, whole_span};

/// Check CP020 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Trigger::Anchored { period_seconds } = &schedule.trigger else {
        return Ok(Vec::new());
    };
    Ok(vec![LintFinding {
        rule: LintId::CP020,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message: format!(
            "uses an interval schedule (every {period_seconds} s) that counts from its start time, so the exact times are not in the expression."
        ),
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-020: k8s `@every 1h` is anchored; `@hourly` is a fixed calendar schedule.
    #[test]
    fn t_14_020_cp020_fires_on_every_and_is_silent_on_hourly() {
        let firing = schedule("@every 1h", Dialect::K8s, Runtime::K8s, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP020"]);
        let silent = schedule("@hourly", Dialect::K8s, Runtime::K8s, None);
        assert!(lint_once(&silent).is_empty());
    }
}
