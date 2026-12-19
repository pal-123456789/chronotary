//! CP008: GitHub Actions schedules that run at minute 0 hit the high-load time.

use crate::dialect::Dialect;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, calendar};

/// Check CP008 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if schedule.dialect != Dialect::Gha {
        return Ok(Vec::new());
    }
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    if !calendar.minutes.contains(0) {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP008,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::High,
        span: Some(schedule.flags.min.text),
        message: "runs at minute 0; GitHub documents high load at the start of every hour."
            .to_string(),
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-008: a top-of-hour interval fires CP008; minute 7 does not.
    #[test]
    fn t_14_008_cp008_fires_at_minute_zero_and_is_silent_at_minute_seven() {
        let firing = schedule("0 * * * *", Dialect::Gha, Runtime::Gha, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP008"]);
        let silent = schedule("7 * * * *", Dialect::Gha, Runtime::Gha, None);
        assert!(lint_once(&silent).is_empty());
    }
}
