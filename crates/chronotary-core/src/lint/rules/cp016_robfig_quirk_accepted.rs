//! CP016: Kubernetes accepts non-portable robfig syntax.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, span_text};

/// Check CP016 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let findings = schedule
        .flags
        .notes
        .iter()
        .filter(|note| note.lint == LintId::CP016)
        .map(|note| {
            let text = span_text(schedule, note.span);
            LintFinding {
                rule: LintId::CP016,
                severity: crate::error::Severity::Warning,
                confidence: crate::lint::Confidence::Certain,
                span: Some(note.span),
                message: format!(
                    "Kubernetes accepts \"{text}\" as {}; other cron implementations reject it.",
                    meaning(&note.fact)
                ),
                help: None,
                evidence: None,
            }
        })
        .collect();
    Ok(findings)
}

/// The portability candidate: the canonical IR rendered in the same dialect.
/// This drops the quirks (`*-5` tails, `+`, empty list items, `?` in minutes,
/// Unicode separators) without changing what the runtime reads.
pub(crate) fn suggestion(schedule: &Schedule) -> Option<String> {
    let text = crate::ir::to_dialect_text(schedule, schedule.dialect).ok()?;
    let text = normalize_full_k8s_fields(schedule, text);
    (text != schedule.source).then_some(text)
}

/// MOD-02's renderer keeps a non-star flag on a full time field (`0-59`).
/// CP016's candidate is the canonical spelling, which writes such a field as
/// `*`; the expected OD-01 texts depend on that. This adapts only the k8s
/// five-field form, where `*` and the full range are the same reading.
fn normalize_full_k8s_fields(schedule: &Schedule, text: String) -> String {
    use crate::ir::{Bits7, Bits12, Bits24, Bits31, Bits60, Trigger};
    if schedule.dialect != crate::dialect::Dialect::K8s {
        return text;
    }
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return text;
    };
    let mut fields: Vec<String> = text.split_ascii_whitespace().map(str::to_string).collect();
    if fields.len() != 5 {
        return text;
    }
    let monthday_full = day_dom_bits(&calendar.day).is_some_and(|bits| bits == Bits31::full());
    let weekday_full = day_dow_bits(&calendar.day).is_some_and(|bits| bits == Bits7::full());
    let replacements = [
        calendar.minutes == Bits60::full(),
        calendar.hours == Bits24::full(),
        monthday_full,
        calendar.months == Bits12::full(),
        weekday_full,
    ];
    for (index, replace) in replacements.into_iter().enumerate() {
        if replace && let Some(field) = fields.get_mut(index) {
            *field = "*".to_string();
        }
    }
    fields.join(" ")
}

fn day_dom_bits(day: &crate::ir::DayRule) -> Option<crate::ir::Bits31> {
    let mut bits = crate::ir::Bits31::empty();
    for item in &day.dom {
        if let crate::ir::DomItem::Days(days) = item {
            bits = bits.union(*days);
        } else {
            return None;
        }
    }
    Some(bits)
}

fn day_dow_bits(day: &crate::ir::DayRule) -> Option<crate::ir::Bits7> {
    let mut bits = crate::ir::Bits7::empty();
    for item in &day.dow {
        if let crate::ir::DowItem::Days(days) = item {
            bits = bits.union(*days);
        } else {
            return None;
        }
    }
    Some(bits)
}

fn meaning(fact: &str) -> &'static str {
    if fact.contains("ignores the rest of a range after a star head") || fact.contains("? as *") {
        "a wildcard field"
    } else if fact.contains("leading plus sign in a number") {
        "the number without the plus sign"
    } else if fact.contains("leading plus sign in a step") {
        "the step without the plus sign"
    } else if fact.contains("drops an empty list item") {
        "the list without the empty item"
    } else if fact.contains("accepts U+") {
        "a field separator"
    } else {
        "the same value"
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-016: `*-5` in a Kubernetes field is accepted with a CP016 warning.
    #[test]
    fn t_14_016_cp016_fires_on_robfig_star_range_and_is_silent_on_plain_star() {
        let firing = schedule("*-5 * * * *", Dialect::K8s, Runtime::K8s, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP016"]);
        assert!(
            found[0]
                .message
                .contains("Kubernetes accepts \"*-5\" as a wildcard field")
        );
        let silent = schedule("* * * * *", Dialect::K8s, Runtime::K8s, None);
        assert!(lint_once(&silent).is_empty());
    }
}
