//! CP003: an OR day rule whose day-of-month side makes the weekday side redundant.

use crate::error::Diagnostics;
use crate::ir::{DayCombine, DayRule, DomItem, LintId, Schedule, Trigger};
use crate::lint::{LintCtx, LintFinding, calendar};

/// Check CP003 for one schedule.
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
    let (part, span) = if dom_full(&calendar.day.dom) {
        (
            "day-of-month 1-31 makes this every day".to_string(),
            Some(schedule.flags.dom.text),
        )
    } else if weekday_set.and_not(&monthday_set).is_empty() {
        (
            "the day-of-week part never adds days".to_string(),
            Some(schedule.flags.dow.text),
        )
    } else if monthday_set.and_not(&weekday_set).is_empty() {
        (
            "the day-of-month part never adds days".to_string(),
            Some(schedule.flags.dom.text),
        )
    } else {
        return Ok(Vec::new());
    };
    Ok(vec![LintFinding {
        rule: LintId::CP003,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::Certain,
        span,
        message: format!("{part}: cron ORs the two day fields when both are restricted."),
        help: None,
        evidence: None,
    }])
}

/// The rule's own suggestion: the And form with the redundant side starred.
///
/// Shared by `chronotary explain` and `fix_candidates`.
pub(crate) fn suggestion(schedule: &Schedule, finding: &LintFinding) -> Option<String> {
    if finding.rule != LintId::CP003 {
        return None;
    }
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return None;
    };
    if calendar.day.combine != DayCombine::Or {
        return None;
    }
    let star_dow = !dom_full(&calendar.day.dom) && finding.message.contains("day-of-week part");
    let span = if star_dow {
        schedule.flags.dow.text
    } else {
        schedule.flags.dom.text
    };
    crate::lint::fix::replace_source(schedule, span, "*")
}

fn dom_full(items: &[DomItem]) -> bool {
    let mut union = crate::ir::Bits31::empty();
    for item in items {
        let DomItem::Days(bits) = item else {
            return false;
        };
        union = union.union(*bits);
    }
    union == crate::ir::Bits31::full()
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-003: a full DOM side with an OR weekday fires CP003; a lone weekday does not.
    #[test]
    fn t_14_003_cp003_fires_on_full_dom_and_is_silent_on_a_lone_weekday() {
        let firing = schedule("0 0 1-31 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP003"]);
        assert!(
            found[0]
                .message
                .contains("day-of-month 1-31 makes this every day")
        );
        let silent = schedule("0 0 * * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// T-14-040: weekdays add days to 1,15, so CP003 must stay silent.
    #[test]
    fn t_14_040_cp003_is_silent_when_mondays_add_days() {
        let firing = schedule("0 0 1,15 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&firing).is_empty());
        let plain = schedule("0 0 1,15 * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&plain).is_empty());
    }
}
