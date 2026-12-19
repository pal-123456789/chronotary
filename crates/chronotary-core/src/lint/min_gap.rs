//! Shared helper: the exact minimum gap between consecutive runs.

use crate::cal::{CYCLE_DAYS, DaySet, floor_div, floor_mod};
use crate::ir::CalendarSpec;
use crate::lint::{day_matches, time_set};

const DAY_SECONDS: i64 = 86_400;

/// The wall-clock data behind a minimum-gap computation.
pub(crate) struct GapInfo {
    /// The exact minimum gap in seconds.
    pub gap: u64,
    /// The gap inside one day.
    pub g_in: u64,
    /// The gap that crosses a day boundary.
    pub g_wrap: u64,
    /// The matching times of day, sorted.
    pub tods: Vec<u32>,
    /// The first matching time of day.
    pub first: u32,
    /// The last matching time of day.
    pub last: u32,
}

/// Compute the exact minimum gap between consecutive runs.
pub(crate) fn gap_info(calendar: &CalendarSpec, dayset: &DaySet) -> Option<GapInfo> {
    let times = time_set(calendar);
    let tods: Vec<u32> = times.tods().collect();
    let first = *tods.first()?;
    let last = *tods.last()?;
    let g_in = inner_gap(&tods);
    let r = min_day_distance(dayset)?;
    let g_wrap = wrap_gap(first, last, r);
    Some(GapInfo {
        gap: g_in.min(g_wrap),
        g_in,
        g_wrap,
        tods,
        first,
        last,
    })
}

/// The first pair after `wall_now` whose gap is the schedule's minimum.
pub(crate) fn first_pair(
    calendar: &CalendarSpec,
    dayset: &DaySet,
    info: &GapInfo,
    wall_now: i64,
) -> Option<(i64, i64)> {
    if info.g_in <= info.g_wrap {
        first_inner_pair(calendar, dayset, &info.tods, wall_now, info.gap)
    } else {
        first_wrap_pair(calendar, dayset, info.first, info.last, wall_now)
    }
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
    calendar: &CalendarSpec,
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
    calendar: &CalendarSpec,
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

/// Render a gap in seconds as minutes when it is a whole number of minutes.
pub(crate) fn gap_text(gap: u64) -> String {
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
