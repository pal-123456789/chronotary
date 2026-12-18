//! Gap and fold adapter: turns one matched wall time into firing instants.
//!
//! An uncited policy cell returns `RuntimeDependent`, so the certifier says
//! `NotCertified` instead of a false answer.

use crate::model::{OZone, OracleError, OracleSchedule};
use crate::rows::{FoldPolicy, GapPolicy, PolicyRow};
use crate::zone::{ZoneCache, offset_at};

// WHY: tzdata 2026f has folds wider than two hours (Antarctica/Vostok, seven hours,
// transition 1994-01-31T17:00Z; Antarctica/Casey, three hours, 2010-03-04T15:00Z), so
// the probe spans one day. EC-ORA-028 guards that every bundled fold fits this width.
pub(crate) const FOLD_PROBE_SECONDS: i64 = 86_400;
const FOLD_PROBES: [i64; 6] = [
    -FOLD_PROBE_SECONDS,
    -FOLD_PROBE_SECONDS / 3,
    -FOLD_PROBE_SECONDS / 12,
    FOLD_PROBE_SECONDS / 12,
    FOLD_PROBE_SECONDS / 3,
    FOLD_PROBE_SECONDS,
];
const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 3_600;

/// A fold found at one wall time: its two instants and their offsets.
pub(crate) struct Fold {
    /// The first occurrence.
    pub(crate) earlier: i64,
    /// The second occurrence.
    pub(crate) later: i64,
    /// The offset before the fold.
    pub(crate) before: i32,
    /// The offset after the fold.
    pub(crate) after: i32,
}

fn out_of_range() -> OracleError {
    OracleError::Unsupported("instant out of range")
}

/// Returns the fold at `t`, if the wall time `t + offset` occurs twice.
pub(crate) fn fold_at(
    z: &OZone,
    cache: &mut ZoneCache,
    t: i64,
    offset: i32,
) -> Result<Option<Fold>, OracleError> {
    let wall = t.checked_add(i64::from(offset)).ok_or_else(out_of_range)?;
    let mut instants = vec![t];
    for probe_delta in FOLD_PROBES {
        let probe = t.checked_add(probe_delta).ok_or_else(out_of_range)?;
        let probe_offset = offset_at(z, cache, probe)?;
        let candidate = wall
            .checked_sub(i64::from(probe_offset))
            .ok_or_else(out_of_range)?;
        if candidate == t || instants.contains(&candidate) {
            continue;
        }
        let candidate_offset = offset_at(z, cache, candidate)?;
        if candidate
            .checked_add(i64::from(candidate_offset))
            .is_some_and(|candidate_wall| candidate_wall == wall)
        {
            instants.push(candidate);
        }
    }
    if instants.len() < 2 {
        return Ok(None);
    }
    instants.sort_unstable();
    let earlier = *instants.first().ok_or_else(out_of_range)?;
    let later = *instants.last().ok_or_else(out_of_range)?;
    let before = offset_at(z, cache, earlier)?;
    let after = offset_at(z, cache, later)?;
    if before <= after {
        return Ok(None);
    }
    Ok(Some(Fold {
        earlier,
        later,
        before,
        after,
    }))
}

/// Returns the fold's size in minutes.
pub(crate) fn fold_minutes(fold: &Fold) -> u32 {
    let seconds = i64::from(fold.before) - i64::from(fold.after);
    u32::try_from(seconds / SECONDS_PER_MINUTE).unwrap_or(0)
}

/// Returns the gap's size in minutes.
pub(crate) fn gap_minutes(before: i32, after: i32) -> u32 {
    let seconds = i64::from(after) - i64::from(before);
    u32::try_from(seconds / SECONDS_PER_MINUTE).unwrap_or(0)
}

/// Selects the fold cell that applies to a fold of `minutes`.
pub(crate) fn effective_fold_policy(row: &PolicyRow, minutes: u32) -> Option<FoldPolicy> {
    let is_large = row
        .fold_threshold_minutes
        .is_some_and(|threshold| minutes >= threshold);
    if is_large { row.fold_large } else { row.fold }
}

/// Selects the gap cell that applies to a gap of `minutes`.
pub(crate) fn effective_gap_policy(
    row: &PolicyRow,
    schedule: &OracleSchedule,
    minutes: u32,
) -> Option<GapPolicy> {
    if schedule.wildcard_class && row.gap_wildcard.is_some() {
        return row.gap_wildcard;
    }
    let is_small = row
        .threshold_minutes
        .is_none_or(|threshold| minutes <= threshold);
    if is_small {
        row.gap_small
    } else {
        row.gap_large
    }
}

/// Applies the fold policy and returns the instant to keep, if any.
pub(crate) fn fold_keeps(
    schedule: &OracleSchedule,
    row: &PolicyRow,
    t: i64,
    fold: &Fold,
) -> Result<Option<i64>, OracleError> {
    let policy = effective_fold_policy(row, fold_minutes(fold)).ok_or(
        OracleError::RuntimeDependent("fold policy is runtime-dependent"),
    )?;
    match policy {
        FoldPolicy::First => Ok(Some(fold.earlier)),
        FoldPolicy::Second => Ok(Some(fold.later)),
        FoldPolicy::Both => Ok(Some(t)),
        FoldPolicy::None => Err(OracleError::RuntimeDependent(
            "fold policy is runtime-dependent",
        )),
        FoldPolicy::FirstFixedBothWildcard => {
            if schedule.wildcard_class {
                Ok(Some(t))
            } else {
                Ok(Some(fold.earlier))
            }
        }
    }
}

/// Applies the gap policy to one wall instant and returns its firing instant.
pub(crate) fn gap_instant(
    policy: GapPolicy,
    transition: i64,
    wall: i64,
    before: i32,
    after: i32,
) -> Result<Option<i64>, OracleError> {
    match policy {
        GapPolicy::Skip => Ok(None),
        GapPolicy::Shift => wall
            .checked_sub(i64::from(before))
            .map(Some)
            .ok_or_else(out_of_range),
        GapPolicy::AtTransition => Ok(Some(transition)),
        GapPolicy::ShiftBack => wall
            .checked_sub(i64::from(after))
            .map(Some)
            .ok_or_else(out_of_range),
    }
}

/// Converts a wall-clock time into its civil parts.
pub(crate) fn split_wall(wall: i64) -> Result<(i64, u8, u8, u8, u8, u8), OracleError> {
    let day = wall.div_euclid(86_400);
    let second_of_day = wall.rem_euclid(86_400);
    let (year, month, dom) = crate::civil::civil(day);
    let hour = u8::try_from(second_of_day / SECONDS_PER_HOUR).map_err(|_| out_of_range())?;
    let minute =
        u8::try_from((second_of_day % SECONDS_PER_HOUR) / 60).map_err(|_| out_of_range())?;
    let second = u8::try_from(second_of_day % 60).map_err(|_| out_of_range())?;
    Ok((year, month, dom, hour, minute, second))
}
