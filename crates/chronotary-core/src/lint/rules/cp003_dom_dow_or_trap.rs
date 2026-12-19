//! CP003: both day fields restricted, combined with OR, one side redundant.

use crate::error::{Diagnostics, Severity};
use crate::ir::{DayCombine, DayRule, LintId, Schedule};

use super::super::{Confidence, LintCtx, LintFinding, calendar, day_fields_span};

/// Report the CP003 day-of-month/day-of-week OR trap.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: the RuleSpec check signature returns Result for rules that can spend a search budget"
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
    let dom_rule = DayRule {
        combine: DayCombine::DomOnly,
        dom: calendar.day.dom.clone(),
        dow: Vec::new(),
    };
    let weekday_rule = DayRule {
        combine: DayCombine::DowOnly,
        dom: Vec::new(),
        dow: calendar.day.dow.clone(),
    };
    let dom_set = cx.dayset(&dom_rule, calendar.months);
    let dow_set = cx.dayset(&weekday_rule, calendar.months);
    let weekday_redundant =
        dom_set.count() == crate::cal::CYCLE_DAYS || dow_set.and_not(&dom_set).is_empty();
    let part = if weekday_redundant {
        "the day-of-week part never adds days"
    } else if dom_set.and_not(&dow_set).is_empty() {
        "the day-of-month part never adds days"
    } else {
        return Ok(Vec::new());
    };
    let message = format!("{part}: cron ORs the two day fields when both are restricted.");
    Ok(vec![LintFinding {
        rule: LintId::CP003,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        span: Some(day_fields_span(schedule)),
        message,
        help: None,
        evidence: None,
    }])
}

// Test ids covered here: T-13-002 T-14-003.
#[cfg(test)]
mod tests {
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{lint_once, rules_of, schedule};

    /// EC-EXP-002: `0 0 1-31 * 1` is the OR trap and must produce CP003.
    #[test]
    fn t_13_002_dom_full_makes_the_weekday_field_redundant() {
        let s = schedule("0 0 1-31 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let findings = lint_once(&s);
        assert!(rules_of(&findings).contains(&"CP003".to_string()));
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP003)
            .expect("CP003 finding");
        assert!(
            finding.message.contains("never adds days"),
            "{}",
            finding.message
        );
        assert_eq!(finding.severity, crate::error::Severity::Warning);
        let span = finding.span.expect("span");
        assert_eq!(
            &s.source[span.start as usize..span.end as usize],
            "1-31 * 1"
        );
    }

    /// A single weekday field keeps its star, so CP003 stays silent.
    #[test]
    fn t_14_003_full_dom_is_silent_while_a_plain_weekday_schedule_is_silent() {
        let s = schedule("0 0 * * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&s).is_empty());
    }

    /// EC-LINT-034: Mondays add days when the day set is 1,15, so CP003 is silent.
    #[test]
    fn t_14_040_mondays_add_days_for_day_list() {
        let s = schedule("0 0 1,15 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&s).is_empty());
    }
}
