//! CP010: `TZ=` or `CRON_TZ=` inside a Kubernetes `spec.schedule` is rejected on create.

use crate::dialect::{Dialect, Runtime};
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding};
use crate::span::Span;

/// Check CP010 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if schedule.dialect != Dialect::K8s
        || schedule.runtime != Runtime::K8s
        || !schedule.flags.tz_prefix
    {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP010,
        severity: crate::error::Severity::Error,
        confidence: crate::lint::Confidence::Certain,
        span: prefix_span(schedule),
        message: "Kubernetes rejects TZ=/CRON_TZ= in spec.schedule (validation.go L1013-1018); use spec.timeZone."
            .to_string(),
        help: None,
        evidence: None,
    }])
}

fn prefix_span(schedule: &Schedule) -> Option<Span> {
    if schedule.source.is_empty() {
        return None;
    }
    let end = schedule
        .source
        .find(char::is_whitespace)
        .unwrap_or(schedule.source.len());
    Some(Span {
        start: 0,
        end: u32::try_from(end).unwrap_or(u32::MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-010: Kubernetes rejects the prefix, while robfig accepts it silently.
    #[test]
    fn t_14_010_cp010_fires_for_k8s_tz_prefix_and_is_silent_for_robfig() {
        let firing = schedule("TZ=UTC 0 0 * * *", Dialect::K8s, Runtime::K8s, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP010"]);
        assert_eq!(
            found[0].span.map(|span| (span.start, span.end)),
            Some((0, 6))
        );
        let silent = schedule("TZ=UTC 0 0 * * *", Dialect::K8s, Runtime::Robfig, None);
        assert!(lint_once(&silent).is_empty());
    }
}
