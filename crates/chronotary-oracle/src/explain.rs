//! Deterministic oracle trace printed beside core's trace on a disagreement.

use crate::adapter::{
    effective_fold_policy, effective_gap_policy, fold_at, fold_minutes, gap_minutes, split_wall,
};
use crate::matcher::day_matches;
use crate::model::{OZone, OracleError, OracleSchedule};
use crate::rows::{FoldPolicy, GapPolicy, row};
use crate::zone::{ZoneCache, offset_at};

fn zone_name(zone: &OZone) -> String {
    match zone {
        OZone::Utc => "UTC".to_string(),
        OZone::Fixed(offset) => format!("fixed({offset})"),
        OZone::Iana(name) => name.clone(),
    }
}

fn fold_name(policy: Option<FoldPolicy>) -> &'static str {
    match policy {
        Some(FoldPolicy::First) => "First",
        Some(FoldPolicy::Second) => "Second",
        Some(FoldPolicy::Both) => "Both",
        Some(FoldPolicy::None) | None => "runtime-dependent",
        Some(FoldPolicy::FirstFixedBothWildcard) => "FirstFixedBothWildcard",
    }
}

fn gap_name(policy: Option<GapPolicy>) -> &'static str {
    match policy {
        Some(GapPolicy::Skip) => "Skip",
        Some(GapPolicy::Shift) => "Shift",
        Some(GapPolicy::AtTransition) => "AtTransition",
        Some(GapPolicy::ShiftBack) => "ShiftBack",
        None => "runtime-dependent",
    }
}

/// Returns a deterministic trace of the oracle's decision at `t`.
pub fn explain_at(s: &OracleSchedule, z: &OZone, row_id: &str, t: i64) -> String {
    explain_inner(s, z, row_id, t)
        .unwrap_or_else(|error| format!("oracle explain unavailable: {error}"))
}

fn explain_inner(
    s: &OracleSchedule,
    z: &OZone,
    row_id: &str,
    t: i64,
) -> Result<String, OracleError> {
    let policy = row(row_id).ok_or_else(|| OracleError::UnknownRow(row_id.to_string()))?;
    let mut cache = ZoneCache::new();
    let offset = offset_at(z, &mut cache, t)?;
    let wall = t
        .checked_add(i64::from(offset))
        .ok_or(OracleError::Unsupported("instant out of range"))?;
    let (year, month, dom, hour, minute, second) = split_wall(wall)?;
    let seconds_ok = s.seconds.contains(&second);
    let minutes_ok = s.minutes.contains(&minute);
    let hours_ok = s.hours.contains(&hour);
    let day_ok = day_matches(s, year, month, dom);
    let matched = seconds_ok && minutes_ok && hours_ok && day_ok;
    let fold = fold_at(z, &mut cache, t, offset)?;
    let fold_text = match fold {
        None => "fold: no".to_string(),
        Some(found) => format!(
            "fold: yes earlier={} later={} policy={}",
            found.earlier,
            found.later,
            fold_name(effective_fold_policy(policy, fold_minutes(&found)))
        ),
    };
    let previous = t
        .checked_sub(1)
        .map(|prev| offset_at(z, &mut cache, prev))
        .transpose()?;
    let gap_text = match previous {
        Some(before) if before != offset && offset > before => format!(
            "gap: yes ends_at={t} before={before} after={offset} policy={}",
            gap_name(effective_gap_policy(policy, s, gap_minutes(before, offset)))
        ),
        _ => "gap: no".to_string(),
    };
    Ok(format!(
        "oracle: row={row_id} zone={} instant={t}\n\
         local: {year:04}-{month:02}-{dom:02} {hour:02}:{minute:02}:{second:02} offset={offset}\n\
         fields: seconds={seconds_ok} minutes={minutes_ok} hours={hours_ok} day={day_ok} matches={matched}\n\
         {fold_text}\n{gap_text}",
        zone_name(z)
    ))
}
