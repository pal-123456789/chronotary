//! Shared helper: the candidate days and wall times near a zone transition.

use crate::cal::{DaySet, civil_from_days, cycle_day, floor_div};
use crate::error::Diagnostics;
use crate::ir::{CalendarSpec, YearSpec};
use crate::lint::LintCtx;
use crate::occur::TimeSet;
use crate::tz::Transition;

/// Five civil years in seconds, rounded up to cover every leap arrangement.
const FIVE_YEARS_SECONDS: i64 = (5 * 365 + 2) * 86_400;

/// The first matching wall time in a gap or fold transition in the window.
pub(crate) struct WallHit {
    /// The matched wall second.
    pub wall: i64,
    /// The transition that covers it.
    pub transition: Transition,
}

/// Find the first matching wall time in a gap (or fold) in `[now, now + 5 y)`.
pub(crate) fn first_hit(
    cx: &mut LintCtx<'_>,
    calendar: &CalendarSpec,
    dayset: &DaySet,
    times: &TimeSet,
    want_gap: bool,
) -> Result<Option<WallHit>, Diagnostics> {
    let now = cx.now().as_second();
    let end = now.checked_add(FIVE_YEARS_SECONDS).unwrap_or(i64::MAX);
    let zone = cx.zone().clone();
    let transitions = {
        let cache = cx.transitions();
        cache.ensure(&zone, now, end).map_err(Diagnostics::one)?;
        cache.in_range(now, end).to_vec()
    };
    for transition in transitions {
        if (transition.delta() > 0) != want_gap {
            continue;
        }
        if let Some(wall) = first_affected_wall(calendar, dayset, times, &transition) {
            return Ok(Some(WallHit { wall, transition }));
        }
    }
    Ok(None)
}

/// The first matching wall second inside a transition's gap or fold interval.
pub(crate) fn first_affected_wall(
    calendar: &CalendarSpec,
    dayset: &DaySet,
    times: &TimeSet,
    transition: &Transition,
) -> Option<i64> {
    let (start, end) = if transition.delta() > 0 {
        (transition.wall_before(), transition.wall_after())
    } else {
        (transition.wall_after(), transition.wall_before())
    };
    first_matching_wall(calendar, dayset, times, start, end)
}

/// Whether a unix day matches both the day set and the schedule's year span.
pub(crate) fn day_matches(calendar: &CalendarSpec, dayset: &DaySet, day: i64) -> bool {
    if !dayset.contains(cycle_day(day)) {
        return false;
    }
    match &calendar.years {
        YearSpec::Any => true,
        YearSpec::Set(years) => {
            let (year, _, _) = civil_from_days(day);
            u16::try_from(year).is_ok_and(|year| years.contains(&year))
        }
    }
}

fn first_matching_wall(
    calendar: &CalendarSpec,
    dayset: &DaySet,
    times: &TimeSet,
    start: i64,
    end: i64,
) -> Option<i64> {
    if start >= end {
        return None;
    }
    let last_day = floor_div(end.saturating_sub(1), 86_400);
    let mut day = floor_div(start, 86_400);
    while day <= last_day {
        if day_matches(calendar, dayset, day)
            && let Some(found) = first_tod_in_day(times, day, start, end)
        {
            return Some(found);
        }
        day = day.saturating_add(1);
    }
    None
}

fn first_tod_in_day(times: &TimeSet, day: i64, start: i64, end: i64) -> Option<i64> {
    let day_start = day.checked_mul(86_400)?;
    let lo = start.max(day_start);
    let hi = end.min(day_start.checked_add(86_400)?);
    if lo >= hi {
        return None;
    }
    let sod = u32::try_from(lo.checked_sub(day_start)?).ok()?;
    let hi_sod = u32::try_from(hi.checked_sub(day_start)?).ok()?;
    let found = times.next_tod_at_or_after(sod)?;
    if found >= hi_sod {
        return None;
    }
    day_start.checked_add(i64::from(found))
}
