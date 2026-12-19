//! CP007: GitHub Actions schedules must be at least five minutes apart.

use crate::cal::{CYCLE_DAYS, DaySet, floor_div, floor_mod};
use crate::dialect::Dialect;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{
    LintCtx, LintFinding, calendar, day_matches, format_local, format_utc, period_evidence,
    time_set, whole_span,
};
use crate::tz::ZoneSpec;

const MIN_GAP_SECONDS: u64 = 300;
const DAY_SECONDS: i64 = 86_400;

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
    let times = time_set(calendar);
    let tods: Vec<u32> = times.tods().collect();
    if tods.is_empty() {
        return Ok(Vec::new());
    }
    let months = calendar.months;
    let dayset = cx.dayset(&calendar.day, months);
    if dayset.is_empty() {
        return Ok(Vec::new());
    }
    let Some(first) = tods.first().copied() else {
        return Ok(Vec::new());
    };
    let Some(last) = tods.last().copied() else {
        return Ok(Vec::new());
    };
    let g_in = inner_gap(&tods);
    let Some(r) = min_day_distance(&dayset) else {
        return Ok(Vec::new());
    };
    let g_wrap = wrap_gap(first, last, r);
    let gap = g_in.min(g_wrap);
    if gap >= MIN_GAP_SECONDS {
        return Ok(Vec::new());
    }
    let offset = i64::from(cx.zone().offset_at(cx.now()));
    let wall_now = cx.now().as_second().saturating_add(offset);
    let pair = if g_in <= g_wrap {
        first_inner_pair(calendar, &dayset, &tods, wall_now, gap)
    } else {
        first_wrap_pair(calendar, &dayset, first, last, wall_now)
    };
    let Some((a, b)) = pair else {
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
        gap_text(gap)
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

fn inner_gap(tods: &[u32]) -> u64 {
    tods.iter()
        .zip(tods.iter().skip(1))
        .map(|(left, right)| u64::from(right.saturating_sub(*left)))
        .min()
        .unwrap_or(u64::MAX)
}

fn min_day_distance(days: &DaySet) -> Option<u32> {
    let mut first = None;
    let mut previous = None;
    let mut best = u32::MAX;
    for day in 0..CYCLE_DAYS {
        if !days.contains(day) {
            continue;
        }
        if let Some(previous) = previous {
            best = best.min(day.saturating_sub(previous));
        }
        if first.is_none() {
            first = Some(day);
        }
        previous = Some(day);
    }
    let (first, last) = (first?, previous?);
    best = best.min(first.saturating_add(CYCLE_DAYS).saturating_sub(last));
    (best != u32::MAX).then_some(best)
}

fn wrap_gap(first: u32, last: u32, r: u32) -> u64 {
    let tail = 86_400u64.saturating_sub(u64::from(last));
    let head = u64::from(first);
    let between = 86_400u64.saturating_mul(u64::from(r).saturating_sub(1));
    tail.saturating_add(head).saturating_add(between)
}

fn first_inner_pair(
    calendar: &crate::ir::CalendarSpec,
    dayset: &DaySet,
    tods: &[u32],
    wall_now: i64,
    gap: u64,
) -> Option<(i64, i64)> {
    let today = floor_div(wall_now, DAY_SECONDS);
    let now_sod = u32::try_from(floor_mod(wall_now, DAY_SECONDS)).ok()?;
    for step in 0..=CYCLE_DAYS {
        let day = today.saturating_add(i64::from(step));
        if !day_matches(calendar, dayset, day) {
            continue;
        }
        let start_sod = if step == 0 {
            now_sod.saturating_add(1)
        } else {
            0
        };
        let mut previous: Option<u32> = None;
        for &tod in tods {
            if let Some(previous) = previous
                && u64::from(tod.saturating_sub(previous)) == gap
                && previous >= start_sod
            {
                let base = day.checked_mul(DAY_SECONDS)?;
                return Some((
                    base.checked_add(i64::from(previous))?,
                    base.checked_add(i64::from(tod))?,
                ));
            }
            previous = Some(tod);
        }
    }
    None
}

fn first_wrap_pair(
    calendar: &crate::ir::CalendarSpec,
    dayset: &DaySet,
    first: u32,
    last: u32,
    wall_now: i64,
) -> Option<(i64, i64)> {
    let today = floor_div(wall_now, DAY_SECONDS);
    let now_sod = u32::try_from(floor_mod(wall_now, DAY_SECONDS)).ok()?;
    let start_sod = now_sod.saturating_add(1);
    for step in 0..=CYCLE_DAYS {
        let day = today.saturating_add(i64::from(step));
        let next_day = day.checked_add(1)?;
        if !day_matches(calendar, dayset, day) || !day_matches(calendar, dayset, next_day) {
            continue;
        }
        if step == 0 && last < start_sod {
            continue;
        }
        let base = day.checked_mul(DAY_SECONDS)?;
        let next = next_day.checked_mul(DAY_SECONDS)?;
        return Some((
            base.checked_add(i64::from(last))?,
            next.checked_add(i64::from(first))?,
        ));
    }
    None
}

fn gap_text(gap: u64) -> String {
    if gap.is_multiple_of(60) {
        let minutes = gap.checked_div(60).unwrap_or(0);
        if minutes == 1 {
            "1 minute".to_string()
        } else {
            format!("{minutes} minutes")
        }
    } else {
        format!("{gap} seconds")
    }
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
