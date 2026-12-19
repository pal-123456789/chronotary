//! CP021: the schedule meets a gap or fold whose policy cell is undocumented.

use crate::decide::Evidence;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{
    LintCtx, LintFinding, calendar, first_hit, runtime_text, time_set, wall_date, wall_time,
    whole_span,
};
use crate::tz::{Resolved, resolve};

/// Check CP021 for one schedule.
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
    let mut findings = Vec::new();
    for (want_gap, label) in [(true, "gap"), (false, "fold")] {
        let Some(hit) = first_hit(cx, calendar, &dayset, &times, want_gap)? else {
            continue;
        };
        let zone = cx.zone().clone();
        let row = cx.row();
        let class = schedule.flags.dst_class();
        let Resolved::RuntimeDependent(reason) =
            resolve(hit.wall, &zone, row, class, cx.transitions())
        else {
            continue;
        };
        let message = format!(
            "{} on {} is in a {label}; {} does not document what happens (row {}): runtime-dependent.",
            wall_time(hit.wall),
            wall_date(hit.wall),
            runtime_text(schedule.runtime),
            row.id
        );
        findings.push(LintFinding {
            rule: LintId::CP021,
            severity: crate::error::Severity::Warning,
            confidence: crate::lint::Confidence::Medium,
            span: whole_span(schedule),
            message,
            help: None,
            evidence: Some(Evidence::RuntimeDependent {
                reason,
                policy_row: Some(row.id),
            }),
        });
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::tz::ZoneSpec;

    /// T-14-021: GHA's undocumented fall-back behaviour fires CP021; UTC has no transition.
    #[test]
    fn t_14_021_cp021_fires_on_the_gha_fold_and_is_silent_in_utc() {
        let new_york = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let firing = schedule("30 1 * * *", Dialect::Gha, Runtime::Gha, new_york);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP021"]);
        assert!(
            found[0]
                .message
                .contains("01:30 on 2027-11-07 is in a fold; gha does not document what happens (row gha-tz): runtime-dependent.")
        );
        let silent = schedule("30 1 * * *", Dialect::Gha, Runtime::Gha, None);
        assert!(lint_once(&silent).is_empty());
    }
}
