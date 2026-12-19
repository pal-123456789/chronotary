//! CP022: crontab file format problems that cronie or Debian reject.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LineEnding, LintCtx, LintFinding, SourceKind, whole_span};

/// Check CP022 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let meta = cx.meta();
    if !matches!(meta.kind, SourceKind::Crontab | SourceKind::CronD) {
        return Ok(Vec::new());
    }
    let mut reasons: Vec<String> = Vec::new();
    if matches!(meta.line_ending, LineEnding::Crlf | LineEnding::Mixed) {
        reasons.push(
            "CRLF line endings: cronie rejects the line and Debian ignores the file.".to_string(),
        );
    }
    if !meta.final_newline {
        reasons.push(
            "missing final newline: cronie drops the last line and Debian ignores the file."
                .to_string(),
        );
    }
    if meta.kind == SourceKind::CronD
        && let Some(name) = meta.file_name.as_deref()
        && name.contains('.')
    {
        reasons.push(format!(
            "cron.d filename \"{}\" contains a dot: Debian ignores the file.",
            crate::escape::escape_for_display(name)
        ));
    }
    if reasons.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP022,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: reasons.join(" "),
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{LineEnding, SourceKind, SourceMeta};

    /// T-14-022: a CRLF crontab fires CP022 and an LF crontab is silent.
    #[test]
    fn t_14_022_cp022_fires_on_crlf_and_is_silent_on_lf() {
        let schedule = schedule("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let crlf = SourceMeta {
            kind: SourceKind::Crontab,
            line_ending: LineEnding::Crlf,
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&schedule, &crlf, NOW)), vec!["CP022"]);
        let lf = SourceMeta {
            kind: SourceKind::Crontab,
            line_ending: LineEnding::Lf,
            ..SourceMeta::default()
        };
        assert!(lint_with(&schedule, &lf, NOW).is_empty());
    }

    /// A cron.d filename with a dot is ignored by Debian's run-parts.
    #[test]
    fn cp022_fires_on_a_dotted_cron_d_filename() {
        let schedule = schedule("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let meta = SourceMeta {
            kind: SourceKind::CronD,
            file_name: Some("backup.cron".to_string()),
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&schedule, &meta, NOW)), vec!["CP022"]);
    }
}
