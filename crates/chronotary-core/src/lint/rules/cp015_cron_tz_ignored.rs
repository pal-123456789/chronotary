//! CP015: Debian and vixie4 ignore a `CRON_TZ=` line.

use crate::dialect::{Runtime, runtime_name};
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, whole_span};

/// Check CP015 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if !matches!(schedule.runtime, Runtime::Debian | Runtime::Vixie4) {
        return Ok(Vec::new());
    }
    if !cx
        .meta()
        .crontab_env
        .iter()
        .any(|(name, _)| name == "CRON_TZ")
    {
        return Ok(Vec::new());
    }
    // CIT-DEBIAN-03 / CIT-VIXIE-03: neither runtime reads CRON_TZ; it is a
    // plain variable passed to the job and scheduling uses the system zone.
    Ok(vec![LintFinding {
        rule: LintId::CP015,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: format!(
            "CRON_TZ= is ignored by {}: it is a plain environment variable passed to the job, so scheduling uses the system zone.",
            runtime_name(schedule.runtime)
        ),
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_once, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{SourceKind, SourceMeta};

    /// T-14-015: a Debian crontab with `CRON_TZ` fires CP015 and the same cronie file is silent.
    #[test]
    fn t_14_015_cp015_fires_on_debian_crontab_and_is_silent_on_cronie() {
        let debian = schedule("0 0 * * *", Dialect::Vixie, Runtime::Debian, None);
        let meta = SourceMeta {
            kind: SourceKind::Crontab,
            crontab_env: vec![("CRON_TZ".to_string(), "UTC".to_string())],
            ..SourceMeta::default()
        };
        let found = lint_with(&debian, &meta, NOW);
        assert_eq!(rules_of(&found), vec!["CP015"]);
        assert!(found[0].message.contains("ignored by debian"));
        let cronie = schedule("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(lint_with(&cronie, &meta, NOW).is_empty());
        assert!(lint_once(&debian).is_empty());
    }

    /// A vixie4 crontab with `CRON_TZ` also fires CP015.
    #[test]
    fn cp015_fires_for_vixie4_with_crontab_env() {
        let vixie4 = schedule("0 0 * * *", Dialect::Vixie, Runtime::Vixie4, None);
        let meta = SourceMeta {
            kind: SourceKind::Crontab,
            crontab_env: vec![("CRON_TZ".to_string(), "America/New_York".to_string())],
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&vixie4, &meta, NOW)), vec!["CP015"]);
    }
}
