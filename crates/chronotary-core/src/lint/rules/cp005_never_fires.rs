//! CP005: the schedule has no matching day or time at all.

use crate::cal::days_in_span;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule, YearSpec};
use crate::lint::{LintCtx, LintFinding, calendar, period_evidence, time_set, whole_span};

/// Check CP005 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    if calendar.nondeterministic {
        return Ok(Vec::new());
    }
    let times = time_set(calendar);
    let months = calendar.months;
    let empty = if times.count_per_day() == 0 {
        true
    } else {
        match &calendar.years {
            YearSpec::Any => cx.dayset(&calendar.day, months).is_empty(),
            YearSpec::Set(years) => days_in_span(&calendar.day, months, years).is_empty(),
        }
    };
    if !empty {
        return Ok(Vec::new());
    }
    let evidence = period_evidence(calendar, cx.now());
    let message = format!("never fires: {}.", evidence.text());
    Ok(vec![LintFinding {
        rule: LintId::CP005,
        severity: crate::error::Severity::Error,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(evidence),
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-005: February 30 never exists, while February 28 is a real day.
    #[test]
    fn t_14_005_cp005_fires_on_february_thirtieth_and_is_silent_on_28() {
        let firing = schedule("0 0 30 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP005"]);
        assert!(found[0].message.starts_with(
            "never fires: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)."
        ));
        let silent = schedule("0 0 28 2 *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }
}
