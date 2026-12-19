//! CP009: a scanned Kubernetes `CronJob` has no `spec.timeZone`.

use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, SourceKind, whole_span};

/// Check CP009 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let meta = cx.meta();
    if meta.kind != SourceKind::K8sCronJob || meta.k8s_time_zone.is_some() {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP009,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message:
            "CronJob has no spec.timeZone: it runs in kube-controller-manager's local time zone."
                .to_string(),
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

    /// T-14-009: a `CronJob` manifest without timeZone fires CP009 and its help names the versions.
    #[test]
    fn t_14_009_cp009_fires_without_timezone_and_help_names_the_kubernetes_versions() {
        let firing = schedule("0 0 * * *", Dialect::K8s, Runtime::K8s, None);
        let meta = SourceMeta {
            kind: SourceKind::K8sCronJob,
            ..SourceMeta::default()
        };
        let found = lint_with(&firing, &meta, NOW);
        assert_eq!(rules_of(&found), vec!["CP009"]);
        let help = found[0].help.as_deref().expect("help");
        assert!(help.contains("Kubernetes 1.25+"));
        assert!(help.contains("GA in 1.27"));
        assert!(help.contains("convert it to UTC"));
        let silent = schedule(
            "0 0 * * *",
            Dialect::K8s,
            Runtime::K8s,
            Some(ZoneSpec::Iana("Etc/UTC".to_string())),
        );
        let meta = SourceMeta {
            kind: SourceKind::K8sCronJob,
            k8s_time_zone: Some("Etc/UTC".to_string()),
            ..SourceMeta::default()
        };
        assert!(lint_with(&silent, &meta, NOW).is_empty());
    }

    /// T-14-039: a bare k8s expression is not a manifest, so it gets no CP009.
    #[test]
    fn t_14_039_bare_k8s_expression_has_no_cp009_finding() {
        let schedule = schedule("0 0 * * *", Dialect::K8s, Runtime::K8s, None);
        let meta = SourceMeta {
            kind: SourceKind::Expression,
            ..SourceMeta::default()
        };
        assert!(lint_with(&schedule, &meta, NOW).is_empty());
    }
}
