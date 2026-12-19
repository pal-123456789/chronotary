//! CP029: a Kubernetes `CronJob` that allows concurrent runs and starts often.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::min_gap;
use crate::lint::{LintCtx, LintFinding, SourceKind, calendar, whole_span};

const CONCURRENCY_GAP_SECONDS: u64 = 900;

/// Check CP029 for one schedule.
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
    if !matches!(meta.k8s_concurrency_policy.as_deref(), None | Some("Allow")) {
        return Ok(Vec::new());
    }
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let dayset = cx.dayset(&calendar.day, calendar.months);
    if dayset.is_empty() {
        return Ok(Vec::new());
    }
    let Some(info) = min_gap::gap_info(calendar, &dayset) else {
        return Ok(Vec::new());
    };
    if info.gap > CONCURRENCY_GAP_SECONDS {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP029,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message: format!(
            "a run longer than {} starts a second copy; set concurrencyPolicy: Forbid.",
            min_gap::gap_text(info.gap)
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

    fn cronjob() -> crate::ir::Schedule {
        schedule(
            "*/10 * * * *",
            Dialect::K8s,
            Runtime::K8s,
            Some(ZoneSpec::Iana("Etc/UTC".to_string())),
        )
    }

    fn meta(policy: Option<&str>) -> SourceMeta {
        SourceMeta {
            kind: SourceKind::K8sCronJob,
            k8s_time_zone: Some("Etc/UTC".to_string()),
            k8s_concurrency_policy: policy.map(str::to_string),
            ..SourceMeta::default()
        }
    }

    /// CP029 fires for an absent or explicit Allow policy on a 10-minute `CronJob`.
    #[test]
    fn cp029_fires_on_absent_or_allow_policy_with_a_short_gap() {
        let job = cronjob();
        let found = lint_with(&job, &meta(None), NOW);
        assert_eq!(rules_of(&found), vec!["CP029"]);
        assert_eq!(
            found[0].message,
            "a run longer than 10 minutes starts a second copy; set concurrencyPolicy: Forbid. Set `concurrencyPolicy: Forbid` (or `Replace`) if two runs must not overlap."
        );
        assert_eq!(
            rules_of(&lint_with(&job, &meta(Some("Allow")), NOW)),
            vec!["CP029"]
        );
    }

    /// Forbid, Replace, a daily schedule and a bare expression are all silent.
    #[test]
    fn cp029_is_silent_for_forbid_replace_daily_and_bare_expressions() {
        let job = cronjob();
        assert!(lint_with(&job, &meta(Some("Forbid")), NOW).is_empty());
        assert!(lint_with(&job, &meta(Some("Replace")), NOW).is_empty());
        let daily = schedule(
            "0 3 * * *",
            Dialect::K8s,
            Runtime::K8s,
            Some(ZoneSpec::Iana("Etc/UTC".to_string())),
        );
        assert!(lint_with(&daily, &meta(None), NOW).is_empty());
        let bare = SourceMeta::default();
        assert!(lint_with(&job, &bare, NOW).is_empty());
    }
}
