//! CP004: `*/n` in a day field means AND in cronie but OR in robfig.

use crate::error::Diagnostics;
use crate::ir::{DayCombine, DayRule, LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, calendar, field_text};

/// Check CP004 for one schedule.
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
    let monthday_text = field_text(schedule, &schedule.flags.dom);
    let weekday_text = field_text(schedule, &schedule.flags.dow);
    let (field, text, span) = if star_step(monthday_text).is_some() && !other_open(weekday_text) {
        ("DOM", monthday_text, schedule.flags.dom.text)
    } else if star_step(weekday_text).is_some() && !other_open(monthday_text) {
        ("DOW", weekday_text, schedule.flags.dow.text)
    } else {
        return Ok(Vec::new());
    };
    let and_rule = DayRule {
        combine: DayCombine::And,
        dom: calendar.day.dom.clone(),
        dow: calendar.day.dow.clone(),
    };
    let or_rule = DayRule {
        combine: DayCombine::Or,
        dom: calendar.day.dom.clone(),
        dow: calendar.day.dow.clone(),
    };
    let months = calendar.months;
    let and_set = cx.dayset(&and_rule, months);
    let or_set = cx.dayset(&or_rule, months);
    if and_set.xor(&or_set).is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP004,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::Certain,
        span: Some(span),
        message: format!(
            "{field} field \"{text}\" starts with \"*\": cronie uses AND for the day fields, Kubernetes/robfig uses OR."
        ),
        help: None,
        evidence: None,
    }])
}

/// The portability candidate: replace only the star-headed day field by an
/// explicit range with the same step (`*/2` becomes `1-31/2` or `0-6/2`).
pub(crate) fn suggestion(schedule: &Schedule) -> Option<String> {
    let monthday_text = field_text(schedule, &schedule.flags.dom);
    let weekday_text = field_text(schedule, &schedule.flags.dow);
    let (dom, text, span) = if star_step(monthday_text).is_some() && !other_open(weekday_text) {
        (true, monthday_text, schedule.flags.dom.text)
    } else if star_step(weekday_text).is_some() && !other_open(monthday_text) {
        (false, weekday_text, schedule.flags.dow.text)
    } else {
        return None;
    };
    let rest = text.strip_prefix("*/")?;
    if rest.is_empty() || rest.bytes().any(|byte| !byte.is_ascii_digit()) {
        return None;
    }
    let quartz_weekdays = !dom
        && matches!(
            schedule.dialect,
            crate::dialect::Dialect::Quartz | crate::dialect::Dialect::Aws
        );
    let (start, end) = if dom {
        (1, 31)
    } else if quartz_weekdays {
        (1, 7)
    } else {
        (0, 6)
    };
    let replacement = format!("{start}-{end}/{rest}");
    crate::lint::fix::replace_source(schedule, span, &replacement)
}

fn star_step(text: &str) -> Option<u32> {
    let rest = text.strip_prefix("*/")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let step = digits.parse::<u32>().ok()?;
    (step > 1).then_some(step)
}

fn other_open(text: &str) -> bool {
    text.starts_with('*') || text.starts_with('?')
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::tz::ZoneSpec;

    /// T-14-004: `*/2` in DOM with a restricted weekday fires; the open forms are silent.
    #[test]
    fn t_14_004_cp004_fires_on_star_step_and_is_silent_when_one_day_field_is_open() {
        let firing = schedule("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP004", "CP027"]);
        assert!(
            found[0]
                .message
                .contains("DOM field \"*/2\" starts with \"*\"")
        );
        let silent = schedule("0 0 1-31/2 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
        let open_dow = schedule("0 0 */2 * *", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&open_dow)), vec!["CP027"]);
    }

    /// T-14-048: `*/2` with an open other day field is silent for CP004 because AND equals OR.
    #[test]
    fn t_14_048_cp004_is_silent_when_and_equals_or() {
        for expr in ["0 0 */2 * *", "0 0 * * */2"] {
            let schedule = schedule(expr, Dialect::Vixie, Runtime::Cronie, None);
            assert_eq!(rules_of(&lint_once(&schedule)), vec!["CP027"], "{expr}");
        }
    }

    /// The k8s fixture is the same line: robfig parses it as OR while cronie reads AND.
    #[test]
    fn cp004_fires_for_the_star_step_fixture_under_robfig_too() {
        let zone = Some(ZoneSpec::Iana("Etc/UTC".to_string()));
        let schedule = schedule("0 9 */31,2-7 * 1", Dialect::Vixie, Runtime::Cronie, zone);
        let found = lint_once(&schedule);
        assert_eq!(rules_of(&found), vec!["CP004", "CP014"]);
    }
}
