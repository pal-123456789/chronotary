//! CP027: `*/n` whose step does not divide the field span leaves an uneven last gap.

use crate::error::Diagnostics;
use crate::ir::{FieldOrigin, LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, calendar, field_text, period_evidence};

struct FieldSpec<'a> {
    name: &'static str,
    origin: &'a FieldOrigin,
    start: u32,
    span: u32,
    unit: &'static str,
}

fn field_specs(schedule: &Schedule) -> [FieldSpec<'_>; 6] {
    [
        FieldSpec {
            name: "second",
            origin: &schedule.flags.sec,
            start: 0,
            span: 60,
            unit: "second",
        },
        FieldSpec {
            name: "minute",
            origin: &schedule.flags.min,
            start: 0,
            span: 60,
            unit: "minute",
        },
        FieldSpec {
            name: "hour",
            origin: &schedule.flags.hour,
            start: 0,
            span: 24,
            unit: "hour",
        },
        FieldSpec {
            name: "day-of-month",
            origin: &schedule.flags.dom,
            start: 1,
            span: 31,
            unit: "day",
        },
        FieldSpec {
            name: "month",
            origin: &schedule.flags.month,
            start: 1,
            span: 12,
            unit: "month",
        },
        FieldSpec {
            name: "day-of-week",
            origin: &schedule.flags.dow,
            start: 0,
            span: 7,
            unit: "day",
        },
    ]
}

/// Check CP027 for one schedule.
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
    let mut findings = Vec::new();
    for spec in field_specs(schedule) {
        let text = field_text(schedule, spec.origin);
        let Some(step) = step_of(text) else {
            continue;
        };
        if step <= 1 || spec.span.is_multiple_of(step) {
            continue;
        }
        let last = spec.start.saturating_add(
            step.saturating_mul(spec.span.saturating_sub(1).checked_div(step).unwrap_or(0)),
        );
        let gap = spec.start.saturating_add(spec.span).saturating_sub(last);
        findings.push(LintFinding {
            rule: LintId::CP027,
            severity: crate::error::Severity::Note,
            confidence: crate::lint::Confidence::Certain,
            span: Some(spec.origin.text),
            message: format!(
                "{} field \"{}\": last gap {gap} {} instead of {step}.",
                spec.name,
                crate::escape::escape_for_display(text),
                plural(spec.unit, gap)
            ),
            help: None,
            evidence: Some(period_evidence(calendar, cx.now())),
        });
    }
    Ok(findings)
}

fn step_of(text: &str) -> Option<u32> {
    let digits = text.strip_prefix("*/")?;
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()
}

fn plural(unit: &str, count: u32) -> String {
    if count == 1 {
        unit.to_string()
    } else {
        format!("{unit}s")
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-027: `*/7` minutes fires CP027 and `*/5` minutes is silent.
    #[test]
    fn t_14_027_cp027_fires_on_seven_minutes_and_is_silent_on_five() {
        let firing = schedule("*/7 * * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP027"]);
        let silent = schedule("*/5 * * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// T-14-036: `0 */5 * * *` has a last gap of 4 hours.
    #[test]
    fn t_14_036_cp027_reports_the_four_hour_last_gap() {
        let schedule = schedule("0 */5 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&schedule);
        assert_eq!(rules_of(&found), vec!["CP027"]);
        assert!(
            found[0]
                .message
                .contains("hour field \"*/5\": last gap 4 hours instead of 5.")
        );
    }

    /// A DOM `*/2` has a one-day last gap in 31-day months.
    #[test]
    fn cp027_reports_the_one_day_dom_gap() {
        let schedule = schedule("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&schedule);
        assert!(found.iter().any(|finding| {
            finding
                .message
                .contains("day-of-month field \"*/2\": last gap 1 day instead of 2.")
        }));
    }
}
