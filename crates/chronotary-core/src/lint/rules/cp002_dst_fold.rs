//! CP002: a matching wall time falls in a repeated hour and runs more than once.

use crate::decide::Evidence;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{
    LintCtx, LintFinding, calendar, first_hit, runtime_text, time_set, wall_date, wall_time,
    whole_span,
};
use crate::tz::{Resolved, resolve};

/// Check CP002 for one schedule.
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let times = time_set(calendar);
    let months = calendar.months;
    let dayset = cx.dayset(&calendar.day, months);
    let Some(hit) = first_hit(cx, calendar, &dayset, &times, false)? else {
        return Ok(Vec::new());
    };
    let now = cx.now();
    let zone = cx.zone().clone();
    let row = cx.row();
    let class = schedule.flags.dst_class();
    let runs = match resolve(hit.wall, &zone, row, class, cx.transitions()) {
        Resolved::Two(_, _) => 2,
        Resolved::None | Resolved::One(_, _) | Resolved::RuntimeDependent(_) => {
            return Ok(Vec::new());
        }
    };
    let message = format!(
        "{} happens twice on {} in {}; under {} (row {}) this job runs {} times.",
        wall_time(hit.wall),
        wall_date(hit.wall),
        zone.name(),
        runtime_text(schedule.runtime),
        row.id,
        runs
    );
    Ok(vec![LintFinding {
        rule: LintId::CP002,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(Evidence::ExactPeriodProof {
            tzdata: crate::tz::TZDATA,
            from: now,
        }),
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::tz::ZoneSpec;

    /// T-14-002: Kubernetes runs 01:30 twice on the fold, while UTC and cronie run it once.
    #[test]
    fn t_14_002_cp002_fires_on_the_k8s_fold_and_is_silent_for_one_run() {
        let new_york = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let firing = schedule("30 1 * * *", Dialect::K8s, Runtime::K8s, new_york.clone());
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP002"]);
        assert!(
            found[0]
                .message
                .contains("01:30 happens twice on 2027-11-07 in America/New_York")
        );
        assert!(found[0].message.contains("this job runs 2 times"));
        let utc = schedule("30 1 * * *", Dialect::K8s, Runtime::K8s, None);
        assert!(lint_once(&utc).is_empty());
        let cronie = schedule("30 1 * * *", Dialect::Vixie, Runtime::Cronie, new_york);
        assert!(lint_once(&cronie).is_empty());
    }

    /// T-14-049: cronie's fixed-class job runs the repeated hour once, so CP002 is silent.
    #[test]
    fn t_14_049_cp002_is_silent_for_the_cronie_fixed_fold() {
        let new_york = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let schedule = schedule("30 1 * * *", Dialect::Vixie, Runtime::Cronie, new_york);
        assert!(lint_once(&schedule).is_empty());
    }
}
