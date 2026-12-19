//! CP007: GitHub Actions schedules must be at least five minutes apart.

use crate::dialect::Dialect;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::min_gap;
use crate::lint::{
    LintCtx, LintFinding, calendar, format_local, format_utc, period_evidence, whole_span,
};
use crate::tz::ZoneSpec;

const MIN_GAP_SECONDS: u64 = 300;

/// Check CP007 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if schedule.dialect != Dialect::Gha {
        return Ok(Vec::new());
    }
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let months = calendar.months;
    let dayset = cx.dayset(&calendar.day, months);
    if dayset.is_empty() {
        return Ok(Vec::new());
    }
    let Some(info) = min_gap::gap_info(calendar, &dayset) else {
        return Ok(Vec::new());
    };
    if info.gap >= MIN_GAP_SECONDS {
        return Ok(Vec::new());
    }
    let offset = i64::from(cx.zone().offset_at(cx.now()));
    let wall_now = cx.now().as_second().saturating_add(offset);
    let Some((a, b)) = min_gap::first_pair(calendar, &dayset, &info, wall_now) else {
        return Ok(Vec::new());
    };
    let utc = matches!(schedule.zone, None | Some(ZoneSpec::Utc));
    let (a_text, b_text) = if utc {
        (format_utc(a), format_utc(b))
    } else {
        (format_local(a), format_local(b))
    };
    let message = format!(
        "runs {} apart at {a_text} -> {b_text}; GitHub's minimum interval is 5 minutes.",
        min_gap::gap_text(info.gap)
    );
    Ok(vec![LintFinding {
        rule: LintId::CP007,
        severity: crate::error::Severity::Error,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(period_evidence(calendar, cx.now())),
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    fn gha(expr: &str) -> Vec<String> {
        let schedule = schedule(expr, Dialect::Gha, Runtime::Gha, None);
        rules_of(&lint_once(&schedule))
    }

    /// T-14-007: three-minute and two-minute schedules fire; five minutes is the boundary.
    #[test]
    fn t_14_007_cp007_fires_below_five_minutes_and_is_silent_at_five() {
        assert_eq!(gha("*/3 * * * *"), vec!["CP007", "CP008"]);
        assert_eq!(gha("0,3 0 1 1 *"), vec!["CP007", "CP008"]);
        assert_eq!(gha("0,10,12 9 15 * *"), vec!["CP007", "CP008"]);
        assert_eq!(gha("*/5 * * * *"), vec!["CP008"]);
    }

    /// T-14-034: the first minimum-gap pair after the demo clock is 18:03 -> 18:06 UTC.
    #[test]
    fn t_14_034_cp007_reports_the_pair_at_1803_and_1806() {
        let schedule = schedule("*/3 * * * *", Dialect::Gha, Runtime::Gha, None);
        let found = lint_once(&schedule);
        let cp007 = found
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP007)
            .expect("CP007 finding");
        assert!(
            cp007
                .message
                .contains("3 minutes apart at 2026-12-18T18:03:00Z -> 2026-12-18T18:06:00Z")
        );
    }

    /// T-14-047: the 09:10 -> 09:12 pair is the minimum gap of 0,10,12 9 15 * *.
    #[test]
    fn t_14_047_cp007_reports_the_pair_at_0910_and_0912() {
        let schedule = schedule("0,10,12 9 15 * *", Dialect::Gha, Runtime::Gha, None);
        let found = lint_once(&schedule);
        let cp007 = found
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP007)
            .expect("CP007 finding");
        assert!(
            cp007
                .message
                .contains("2 minutes apart at 2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z")
        );
    }
}
