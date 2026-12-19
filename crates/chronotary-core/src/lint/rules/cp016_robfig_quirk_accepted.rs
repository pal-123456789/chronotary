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
