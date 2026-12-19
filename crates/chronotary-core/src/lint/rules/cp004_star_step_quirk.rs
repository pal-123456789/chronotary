//! CP004: a stepped `*/n` in one day field flips AND/OR across runtimes.

use crate::error::{Diagnostics, Severity};
use crate::ir::{Bits12, DayCombine, DayRule, FieldOrigin, LintId, Schedule};

use super::super::{Confidence, LintCtx, LintFinding, calendar, field_text};

/// Report the CP004 star-step quirk when the two day-set readings differ.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: the RuleSpec check signature returns Result for rules that can spend a search budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let dom_text = field_text(schedule, &schedule.flags.dom);
    let weekday_text = field_text(schedule, &schedule.flags.dow);
    let mut findings = Vec::new();
    if starts_with_step_star(dom_text, &schedule.flags.dom)
        && other_is_open(&schedule.flags.dow, weekday_text)
        && day_sets_differ(&calendar.day)
    {
        findings.push(finding("DOM", dom_text, &schedule.flags.dom));
    }
    if starts_with_step_star(weekday_text, &schedule.flags.dow)
        && other_is_open(&schedule.flags.dom, dom_text)
        && day_sets_differ(&calendar.day)
    {
        findings.push(finding("DOW", weekday_text, &schedule.flags.dow));
    }
    Ok(findings)
}

fn finding(field: &str, text: &str, origin: &FieldOrigin) -> LintFinding {
    let escaped = crate::escape::escape_for_display(text);
    LintFinding {
        rule: LintId::CP004,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        span: Some(origin.text),
        message: format!(
            "{field} field \"{escaped}\" starts with \"*\": cronie uses AND for the day fields, Kubernetes/robfig uses OR."
        ),
        help: None,
        evidence: None,
    }
}

fn starts_with_step_star(text: &str, origin: &FieldOrigin) -> bool {
    if !origin.first_char_star || !origin.had_step_gt1 {
        return false;
    }
    let Some(rest) = text.strip_prefix("*/") else {
        return false;
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<u32>().is_ok_and(|step| step > 1)
}

fn other_is_open(origin: &FieldOrigin, text: &str) -> bool {
    !origin.first_char_star && !text.trim_start().starts_with('?')
}

fn day_sets_differ(day: &DayRule) -> bool {
    let and_rule = DayRule {
        combine: DayCombine::And,
        dom: day.dom.clone(),
        dow: day.dow.clone(),
    };
    let or_rule = DayRule {
        combine: DayCombine::Or,
        dom: day.dom.clone(),
        dow: day.dow.clone(),
    };
    crate::cal::DaySet::build(&and_rule, Bits12::full())
        != crate::cal::DaySet::build(&or_rule, Bits12::full())
}

// Test ids covered here: T-13-002 T-14-004 T-14-048.
#[cfg(test)]
mod tests {
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{lint_once, rules_of, schedule};

    /// EC-LINT-004: vixie `0 0 */2 * 1` runs on odd dates AND Mondays under cronie.
    #[test]
    fn t_14_004_stepped_dom_with_a_restricted_weekday_fires_cp004() {
        let s = schedule("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let findings = lint_once(&s);
        assert!(rules_of(&findings).contains(&"CP004".to_string()));
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP004)
            .expect("CP004 finding");
        assert!(
            finding.message.contains("DOM field \"*/2\""),
            "{}",
            finding.message
        );
        assert_eq!(finding.severity, crate::error::Severity::Warning);
        let span = finding.span.expect("span");
        assert_eq!(&s.source[span.start as usize..span.end as usize], "*/2");
    }

    /// EC-LINT-004 silence: a stepped DOW with an open DOM agrees under AND and OR.
    #[test]
    fn t_14_004_open_other_day_field_keeps_cp004_silent() {
        for expr in ["0 0 */2 * *", "0 0 * * */2"] {
            let s = schedule(expr, Dialect::Vixie, Runtime::Cronie, None);
            assert!(
                !rules_of(&lint_once(&s)).contains(&"CP004".to_string()),
                "{expr}"
            );
        }
    }

    /// EC-LINT-042: `*/2` with an explicit `1-31/2` is not the star form.
    #[test]
    fn t_14_048_explicit_range_step_is_not_the_star_form() {
        let s = schedule("0 0 1-31/2 * 1", Dialect::Vixie, Runtime::Cronie, None);
        assert!(!rules_of(&lint_once(&s)).contains(&"CP004".to_string()));
    }
}
