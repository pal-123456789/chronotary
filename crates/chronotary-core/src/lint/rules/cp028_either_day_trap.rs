//! CP028: a short day-of-month run under OR is not "the Nth weekday".

use crate::cal::days_in_span;
use crate::error::Diagnostics;
use crate::ir::{DayCombine, DayRule, DomItem, LintId, Schedule};
use crate::lint::{
    LintCtx, LintFinding, calendar, day_fields_span, next_full_year, period_evidence,
};

/// Check CP028 for one schedule.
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
    if calendar.day.combine != DayCombine::Or {
        return Ok(Vec::new());
    }
    let Some(days) = dom_run(&calendar.day.dom) else {
        return Ok(Vec::new());
    };
    if days.len() > 7 {
        return Ok(Vec::new());
    }
    let months = calendar.months;
    let monthday_rule = DayRule {
        combine: DayCombine::DomOnly,
        dom: calendar.day.dom.clone(),
        dow: Vec::new(),
    };
    let weekday_rule = DayRule {
        combine: DayCombine::DowOnly,
        dom: Vec::new(),
        dow: calendar.day.dow.clone(),
    };
    let monthday_set = cx.dayset(&monthday_rule, months);
    let weekday_set = cx.dayset(&weekday_rule, months);
    if weekday_set.and_not(&monthday_set).is_empty()
        || monthday_set.and_not(&weekday_set).is_empty()
    {
        return Ok(Vec::new());
    }
    let year = next_full_year(cx.now());
    let Ok(year) = u16::try_from(year) else {
        return Ok(Vec::new());
    };
    let actual = days_in_span(&calendar.day, months, &[year]).len();
    let both_rule = DayRule {
        combine: DayCombine::And,
        dom: calendar.day.dom.clone(),
        dow: calendar.day.dow.clone(),
    };
    let both = days_in_span(&both_rule, months, &[year]).len();
    Ok(vec![LintFinding {
        rule: LintId::CP028,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: Some(day_fields_span(schedule)),
        message: format!(
            "runs on {actual} days in {year}, not {both}: cron runs this when the day of month OR the weekday matches."
        ),
        help: None,
        evidence: Some(period_evidence(calendar, cx.now())),
    }])
}

/// The rule's suggestion: the line that says what the author meant, the And
/// form (for example cronie `0 9 */31,2-7 * 1`). Kubernetes has no single line
/// for it, so this returns `None` there.
pub(crate) fn suggestion(schedule: &Schedule) -> Option<String> {
    let calendar = calendar(schedule)?;
    let rule = DayRule {
        combine: DayCombine::And,
        dom: calendar.day.dom.clone(),
        dow: calendar.day.dow.clone(),
    };
    let days = crate::cal::DaySet::build(&rule, calendar.months);
    let times = crate::occur::TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let sod = crate::occur::SodSet::from_times(&times);
    let line = crate::synth::find_line(&days, &sod, schedule.dialect, schedule.runtime, 0).ok()?;
    (line.text != schedule.source).then_some(line.text)
}

fn dom_run(items: &[DomItem]) -> Option<Vec<u8>> {
    let mut bits = crate::ir::Bits31::empty();
    for item in items {
        let DomItem::Days(days) = item else {
            return None;
        };
        bits = bits.union(*days);
    }
    let values: Vec<u8> = bits.iter().collect();
    let first = *values.first()?;
    let last = *values.last()?;
    let span = u32::from(last).checked_sub(u32::from(first))?;
    let expected = usize::try_from(span).ok()?.checked_add(1)?;
    if expected != values.len() {
        return None;
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-042: the first-Monday trap fires; 1,15 and the star-step companion stay silent.
    #[test]
    fn t_14_042_cp028_fires_on_the_two_traps_and_is_silent_on_1_15_and_the_star_step() {
        let firing = schedule("0 9 1-7 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP028"]);
        let friday = schedule("0 0 13 * 5", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&friday)), vec!["CP028"]);
        let silent = schedule("0 0 1,15 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
        let star_step = schedule("0 9 */31,2-7 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&star_step)), vec!["CP004", "CP014"]);
    }

    /// T-14-043: 1-7 OR Monday is 84+52-12=124 days in 2027, not 12.
    #[test]
    fn t_14_043_cp028_reports_124_days_in_2027() {
        let schedule = schedule("0 9 1-7 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&schedule);
        assert!(
            found[0]
                .message
                .contains("runs on 124 days in 2027, not 12: cron runs this when the day of month OR the weekday matches.")
        );
        let help = found[0].help.as_deref().expect("help");
        assert!(help.contains("Check the date inside the job."));
    }

    /// T-14-044: Friday the 13th is 52+12-1=63? The 2027 count is 64 days, not 1.
    #[test]
    fn t_14_044_cp028_reports_64_days_for_friday_the_thirteenth() {
        let schedule = schedule("0 0 13 * 5", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&schedule);
        assert!(
            found[0]
                .message
                .contains("runs on 64 days in 2027, not 1: cron runs this when the day of month OR the weekday matches.")
        );
    }
}
