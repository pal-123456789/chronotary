//! CP024: Kubernetes `startingDeadlineSeconds` below the controller's 10 s check.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, SourceKind, whole_span};

/// Check CP024 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let meta = cx.meta();
    if meta.kind != SourceKind::K8sCronJob {
        return Ok(Vec::new());
    }
    let Some(deadline) = meta.k8s_deadline else {
        return Ok(Vec::new());
    };
    if deadline >= 10 {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP024,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: format!(
            "startingDeadlineSeconds {deadline} is below 10: the CronJob controller checks every 10 s and can miss runs."
        ),
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{NOW, lint_with, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::{SourceKind, SourceMeta};
    use crate::tz::ZoneSpec;

    /// T-14-024: deadline 5 fires CP024 and deadline 60 is silent.
    #[test]
    fn t_14_024_cp024_fires_below_ten_and_is_silent_at_sixty() {
        let schedule = schedule(
            "0 0 * * *",
            Dialect::K8s,
            Runtime::K8s,
            Some(ZoneSpec::Iana("Etc/UTC".to_string())),
        );
        let firing = SourceMeta {
            kind: SourceKind::K8sCronJob,
            k8s_time_zone: Some("Etc/UTC".to_string()),
            k8s_deadline: Some(5),
            ..SourceMeta::default()
        };
        assert_eq!(rules_of(&lint_with(&schedule, &firing, NOW)), vec!["CP024"]);
        let silent = SourceMeta {
            k8s_deadline: Some(60),
            ..firing
        };
        assert!(lint_with(&schedule, &silent, NOW).is_empty());
    }
}
