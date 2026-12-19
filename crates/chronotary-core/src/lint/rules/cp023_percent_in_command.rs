//! CP023: an unescaped `%` in a crontab command becomes a newline and stdin.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, whole_span};

/// Check CP023 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(command) = cx.meta().command.as_deref() else {
        return Ok(Vec::new());
    };
    if !has_unescaped_percent(command) {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP023,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: format!(
            "command \"{}\" contains an unescaped %: crontab turns it into a newline and sends the rest as standard input.",
            crate::escape::escape_for_display(command)
        ),
        help: None,
        evidence: None,
    }])
}

fn has_unescaped_percent(command: &str) -> bool {
    let mut backslashes = 0usize;
    for character in command.chars() {
        if character == '\\' {
            backslashes = backslashes.saturating_add(1);
            continue;
        }
        if character == '%' && backslashes.is_multiple_of(2) {
            return true;
        }
        backslashes = 0;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{SourceKind, SourceMeta};

    /// T-14-023: `date +%Y` fires CP023 and the escaped `date +\%Y` is silent.
    #[test]
    fn t_14_023_cp023_fires_on_unescaped_percent_and_is_silent_when_escaped() {
        let schedule = schedule("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let firing = SourceMeta {
            kind: SourceKind::Crontab,
            command: Some("date +%Y".to_string()),
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&schedule, &firing, NOW)), vec!["CP023"]);
        let silent = SourceMeta {
            kind: SourceKind::Crontab,
            command: Some("date +\\%Y".to_string()),
            ..SourceMeta::default()
        };
        assert!(lint_with(&schedule, &silent, NOW).is_empty());
    }
}
