//! CP012: Quartz/AWS numeric weekdays or month syntax that a Vixie reader misreads.

use crate::dialect::Dialect;
use crate::error::Diagnostics;
use crate::ir::{LintId, ParseNote, Schedule};
use crate::lint::{LintCtx, LintFinding, dialect_text, field_text, span_text};

/// Check CP012 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let notes: Vec<&ParseNote> = schedule
        .flags
        .notes
        .iter()
        .filter(|note| note.lint == LintId::CP012)
        .collect();
    if !notes.is_empty() {
        let findings = notes
            .into_iter()
            .map(|note| {
                finding_for(
                    schedule,
                    note.span,
                    span_text(schedule, note.span),
                    Some(&note.fact),
                )
            })
            .collect();
        return Ok(findings);
    }
    if !matches!(schedule.dialect, Dialect::Quartz | Dialect::Aws) {
        return Ok(Vec::new());
    }
    let text = field_text(schedule, &schedule.flags.dow);
    if weekday_meanings(text).is_none() {
        return Ok(Vec::new());
    }
    Ok(vec![finding_for(
        schedule,
        schedule.flags.dow.text,
        text,
        None,
    )])
}

/// The rule's suggestion: the weekday names that spell out the Vixie reading.
pub(crate) fn suggestion(schedule: &Schedule) -> Option<String> {
    let text = field_text(schedule, &schedule.flags.dow);
    let names = weekday_names_for_vixie_reading(text)?;
    crate::lint::fix::replace_source(schedule, schedule.flags.dow.text, &names)
}

fn weekday_names_for_vixie_reading(text: &str) -> Option<String> {
    let names = match text {
        "1-5" => "MON-FRI".to_string(),
        "2-6" => "TUE-SAT".to_string(),
        "0-4" => "SUN-THU".to_string(),
        "1-7" => "MON,TUE,WED,THU,FRI,SAT,SUN".to_string(),
        "*/2" => "MON,WED,FRI,SUN".to_string(),
        "5L" => "FRI".to_string(),
        "6L" => "SAT".to_string(),
        _ => {
            let (day, nth) = text.split_once('#')?;
            let name = match day {
                "5" => "FRI",
                "6" => "SAT",
                _ => return None,
            };
            if nth.is_empty() || !nth.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            format!("{name}#{nth}")
        }
    };
    Some(names)
}

fn finding_for(
    schedule: &Schedule,
    span: crate::span::Span,
    text: &str,
    fact: Option<&str>,
) -> LintFinding {
    let dialect = dialect_text(schedule.dialect);
    let message = match weekday_meanings(text) {
        Some((quartz, vixie)) => {
            format!("{dialect} numbers weekdays SUN=1: \"{text}\" is {quartz}, not {vixie}.")
        }
        // WHY: a parser note can come from the day-of-month field (`1,L`), so it is
        // labelled by its text only; the weekday label is kept for the weekday check.
        None => match fact {
            Some(fact) => format!("{dialect} field \"{text}\": {fact}."),
            None => format!("{dialect} weekday field \"{text}\": check the weekday numbering."),
        },
    };
    LintFinding {
        rule: LintId::CP012,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::Medium,
        span: Some(span),
        message,
        help: None,
        evidence: None,
    }
}

fn weekday_meanings(text: &str) -> Option<(String, String)> {
    let pair = match text {
        "1-5" => ("Sunday to Thursday", "Monday to Friday"),
        "2-6" => ("Monday to Friday", "Tuesday to Saturday"),
        "1-7" => ("Sunday to Saturday", "Monday to Sunday"),
        "5L" => ("the last Thursday", "the last Friday"),
        "6L" => ("the last Friday", "the last Saturday"),
        "*/2" => (
            "every other weekday from Sunday (SUN, TUE, THU, SAT)",
            "MON, WED, FRI, SUN",
        ),
        _ => return weekday_specials(text),
    };
    Some((pair.0.to_string(), pair.1.to_string()))
}

fn weekday_specials(text: &str) -> Option<(String, String)> {
    let (day, nth) = text.split_once('#')?;
    let nth = nth.parse::<u8>().ok()?;
    let (quartz_day, vixie_day) = match day {
        "5" => ("Thursday", "Friday"),
        "6" => ("Friday", "Saturday"),
        _ => return None,
    };
    Some((
        format!("the {} {quartz_day}", ordinal(nth)),
        format!("the {} {vixie_day}", ordinal(nth)),
    ))
}

fn ordinal(number: u8) -> String {
    let tens = number.checked_rem(100).unwrap_or(number);
    let ones = number.checked_rem(10).unwrap_or(number);
    let suffix = match ones {
        1 if tens != 11 => "st",
        2 if tens != 12 => "nd",
        3 if tens != 13 => "rd",
        _ => "th",
    };
    format!("{number}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-012: quartz 1-5 is SUN-THU, while the names MON-FRI are silent.
    #[test]
    fn t_14_012_cp012_fires_on_quartz_numeric_weekdays_and_is_silent_on_names() {
        let firing = schedule("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP012"]);
        assert!(found[0].message.contains(
            "quartz numbers weekdays SUN=1: \"1-5\" is Sunday to Thursday, not Monday to Friday"
        ));
        let silent = schedule("0 0 9 ? * MON-FRI", Dialect::Quartz, Runtime::Quartz, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// Quartz 6#3 is the third Friday, unlike the Vixie/Spring third Saturday.
    #[test]
    fn cp012_reports_the_third_friday_for_quartz_six_hash_three() {
        let schedule = schedule("0 0 9 ? * 6#3", Dialect::Quartz, Runtime::Quartz, None);
        let found = lint_once(&schedule);
        assert_eq!(rules_of(&found), vec!["CP012"]);
        let cp012 = found
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP012)
            .expect("CP012 finding");
        assert!(
            cp012
                .message
                .contains("the 3rd Friday, not the 3rd Saturday")
        );
    }

    /// ST-6: Spring numbers weekdays like Vixie (0 and 7 are Sunday), so CP012 is silent.
    #[test]
    fn cp012_is_silent_for_spring_weekday_numbers() {
        for expr in [
            "0 0 0 * * 1-5",
            "0 0 0 * * */2",
            "0 0 0 * * 5L",
            "0 0 0 * * 6#3",
            "0 0 0 * * 0-7",
        ] {
            let schedule = schedule(expr, Dialect::Spring, Runtime::Spring, None);
            let found = lint_once(&schedule);
            assert!(
                !found
                    .iter()
                    .any(|finding| finding.rule == crate::ir::LintId::CP012),
                "{expr} must not report CP012: {:?}",
                rules_of(&found)
            );
        }
    }
}
