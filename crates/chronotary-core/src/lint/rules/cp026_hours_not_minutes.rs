//! CP026: `* HH * * *` runs every minute of one hour, not once at HH:00.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, calendar, field_text, period_evidence, whole_span};

/// Check CP026 for one schedule.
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
    let minute = field_text(schedule, &schedule.flags.min);
    if minute != "*" {
        return Ok(Vec::new());
    }
    let hour = field_text(schedule, &schedule.flags.hour);
    let Some(value) = single_hour(hour) else {
        return Ok(Vec::new());
    };
    Ok(vec![LintFinding {
        rule: LintId::CP026,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::Medium,
        span: whole_span(schedule),
        message: format!(
            "runs 60 times between {value:02}:00 and {value:02}:59; did you mean `0 {hour} * * *`?"
        ),
        help: None,
        evidence: Some(period_evidence(calendar, cx.now())),
    }])
}

/// The rule's suggestion: `0 HH * * *` (replace the minute field only, so the
/// dialect's field layout is preserved).
pub(crate) fn suggestion(schedule: &Schedule) -> Option<String> {
    let minute = field_text(schedule, &schedule.flags.min);
    if minute != "*" {
        return None;
    }
    let hour = field_text(schedule, &schedule.flags.hour);
    single_hour(hour)?;
    crate::lint::fix::replace_source(schedule, schedule.flags.min.text, "0")
}

fn single_hour(text: &str) -> Option<u8> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u8>().ok().filter(|value| *value < 24)
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-026: `* 3 * * *` fires CP026; `0 3 * * *` is silent.
    #[test]
    fn t_14_026_cp026_fires_on_a_star_minute_and_single_hour() {
        let firing = schedule("* 3 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP026"]);
        let silent = schedule("0 3 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// T-14-038: the message suggests the single-run form `0 3 * * *`.
    #[test]
    fn t_14_038_cp026_message_suggests_the_fixed_minute() {
        let schedule = schedule("* 3 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&schedule);
        assert!(
            found[0]
                .message
                .contains("runs 60 times between 03:00 and 03:59; did you mean `0 3 * * *`?")
        );
    }
}
