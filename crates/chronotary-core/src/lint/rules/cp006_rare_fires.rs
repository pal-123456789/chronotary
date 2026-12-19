//! CP006: fewer than 12 runs per 400 years, or a gap longer than a year.

use crate::cal::days_in_span;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule, YearSpec};
use crate::limits::Limits;
use crate::lint::{
    LintCtx, LintFinding, calendar, format_utc, period_evidence, time_set, whole_span,
};
use crate::occur::EvalCtx;

/// Check CP006 for one schedule.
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
    if times.count_per_day() == 0 {
        return Ok(Vec::new());
    }
    let months = calendar.months;
    let (count, gap) = match &calendar.years {
        YearSpec::Any => {
            let dayset = cx.dayset(&calendar.day, months);
            if dayset.is_empty() {
                return Ok(Vec::new());
            }
            let count = u64::from(dayset.count()).saturating_mul(u64::from(times.count_per_day()));
            let gap = dayset
                .longest_gap()
                .map_or(1, |(_, length)| u64::from(length).saturating_add(1));
            (count, gap)
        }
        YearSpec::Set(years) => {
            let days = days_in_span(&calendar.day, months, years);
            if days.is_empty() {
                return Ok(Vec::new());
            }
            let count = u64::try_from(days.len())
                .unwrap_or(u64::MAX)
                .saturating_mul(u64::from(times.count_per_day()));
            let mut gap = 0u64;
            for pair in days.windows(2) {
                if let (Some(left), Some(right)) = (pair.first(), pair.get(1)) {
                    gap = gap.max(
                        u64::try_from(right.saturating_sub(*left)).unwrap_or(u64::MAX),
                    );
                }
            }
            (count, gap)
        }
    };
    if count >= 12 && gap <= 366 {
        return Ok(Vec::new());
    }
    let Ok(eval) = EvalCtx::for_schedule(schedule, Some(cx.row()), None, Limits::default()) else {
        return Ok(Vec::new());
    };
    let next = crate::occur::next(schedule, cx.now(), &eval)?.map_or_else(
        || "never".to_string(),
        |occurrence| format_utc(occurrence.instant.as_second()),
    );
    let message = format!("rare: {count} runs per 400 years; next {next}; longest gap {gap} days.");
    Ok(vec![LintFinding {
        rule: LintId::CP006,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(period_evidence(calendar, cx.now())),
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-006: February 29 is rare; a daily run is not.
    #[test]
    fn t_14_006_cp006_fires_on_february_29_and_is_silent_for_a_daily_run() {
        let firing = schedule("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        let rules = rules_of(&found);
        assert!(rules.contains(&"CP006".to_string()));
        let cp006 = found
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP006)
            .expect("CP006 finding");
        assert!(cp006.message.contains("97 runs per 400 years"));
        assert!(cp006.message.contains("next 2028-02-29T00:00:00Z"));
        let silent = schedule("0 0 1 * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }
}
