//! CP014: parser notes for vixie-family syntax whose meaning depends on the runtime.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, span_text};

/// Check CP014 for one schedule.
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
        .filter(|note| note.lint == LintId::CP014)
        .map(|note| {
            let text = span_text(schedule, note.span);
            LintFinding {
                rule: LintId::CP014,
                severity: crate::error::Severity::Warning,
                confidence: crate::lint::Confidence::Certain,
                span: Some(note.span),
                message: format!("portability: {} in \"{text}\".", note.fact),
                help: None,
                evidence: None,
            }
        })
        .collect();
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-014: Debian's accepted star junk fires CP014 while plain cronie is silent.
    #[test]
    fn t_14_014_cp014_fires_on_debian_junk_and_is_silent_on_plain_cronie() {
        let firing = schedule("*x * * * *", Dialect::Vixie, Runtime::Debian, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP014"]);
        assert!(found[0].message.contains("ignores trailing junk"));
        let silent = schedule("* * * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// A vixie4 step beyond the stop does not produce a CP014 note because it fills the range.
    #[test]
    fn cp014_is_silent_for_vixie4_step_fill_and_fires_for_cronie_warning() {
        let vixie4 = schedule("0 */24 * * *", Dialect::Vixie, Runtime::Vixie4, None);
        assert!(lint_once(&vixie4).is_empty());
        let cronie = schedule("0 */24 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert_eq!(rules_of(&lint_once(&cronie)), vec!["CP014"]);
    }
}
