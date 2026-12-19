//! Constant-offset occurrence search for UTC and fixed zones.

use jiff::Timestamp;

use super::DaySource;
use super::{NoNextReason, TimeSet, strict_before_second};
use crate::cal::{floor_div, floor_mod};
use crate::tz::{ZoneRef, ZoneSpec};

/// The constant offset of a fixed zone, or `None` for an IANA zone.
pub(crate) fn fixed_offset(zone: &ZoneRef) -> Option<i32> {
    match zone.spec() {
        ZoneSpec::Utc => Some(0),
        ZoneSpec::Fixed { offset_seconds } => Some(*offset_seconds),
        ZoneSpec::Iana(_) => None,
    }
}

/// The first firing strictly after `after` in a constant-offset zone.
pub(crate) fn next(
    days: &DaySource,
    times: &TimeSet,
    offset: i32,
    after: Timestamp,
) -> Result<i64, NoNextReason> {
    if times.first().is_none() || days.is_empty() {
        return Err(NoNextReason::EmptySet);
    }
    let start = super::floor_second(after).saturating_add(1).max(0);
    let wall = start.saturating_add(i64::from(offset));
    let mut day = floor_div(wall, 86_400);
    let mut sod = u32::try_from(floor_mod(wall, 86_400)).unwrap_or(0);
    loop {
        if days.matches(day)
            && let Some(tod) = times.next_tod_at_or_after(sod)
        {
            let instant = day
                .saturating_mul(86_400)
                .saturating_add(i64::from(tod))
                .saturating_sub(i64::from(offset));
            if instant >= start {
                return Ok(instant);
            }
        }
        let Some(next_day) = days.next_match_day(day.saturating_add(1)) else {
            return Err(days.empty_reason());
        };
        day = next_day;
        sod = 0;
    }
}

/// The last firing strictly before `before` in a constant-offset zone.
pub(crate) fn prev(
    days: &DaySource,
    times: &TimeSet,
    offset: i32,
    before: Timestamp,
) -> Result<i64, NoNextReason> {
    if times.last().is_none() || days.is_empty() {
        return Err(NoNextReason::EmptySet);
    }
    let last = strict_before_second(before);
    if last < 0 {
        return Err(NoNextReason::SpanExhausted);
    }
    let wall = last.saturating_add(i64::from(offset));
    let mut day = floor_div(wall, 86_400);
    let mut sod = u32::try_from(floor_mod(wall, 86_400)).unwrap_or(0);
    loop {
        if day < -1 {
            return Err(NoNextReason::SpanExhausted);
        }
        if days.matches(day)
            && let Some(tod) = times.prev_tod_at_or_before(sod)
        {
            let instant = day
                .saturating_mul(86_400)
                .saturating_add(i64::from(tod))
                .saturating_sub(i64::from(offset));
            if instant >= 0 && instant <= last {
                return Ok(instant);
            }
        }
        if day == -1 {
            return Err(NoNextReason::SpanExhausted);
        }
        let Some(previous_day) = days.prev_match_day(day.saturating_sub(1)) else {
            return Err(days.empty_reason());
        };
        if previous_day < -1 {
            return Err(NoNextReason::SpanExhausted);
        }
        day = previous_day;
        sod = 86_399;
    }
}
