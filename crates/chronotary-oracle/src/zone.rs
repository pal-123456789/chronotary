//! Zone access through tz-rs, using offsets at UTC instants only.
//!
//! Offsets by instant have no ambiguity, so gaps and folds are discovered from
//! offset changes, never assumed from a local time.

use crate::model::{OZone, OracleError};

/// A small linear cache of parsed zones, capped at four entries.
pub struct ZoneCache {
    map: Vec<(String, tz::TimeZone)>,
}

impl ZoneCache {
    /// Creates an empty cache.
    pub fn new() -> Self {
        Self { map: Vec::new() }
    }
}

impl Default for ZoneCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns the UTC offset, in seconds, in force in `z` at `unix_s`.
pub fn offset_at(z: &OZone, cache: &mut ZoneCache, unix_s: i64) -> Result<i32, OracleError> {
    let name = match z {
        OZone::Utc => return Ok(0),
        OZone::Fixed(offset) => return Ok(*offset),
        OZone::Iana(name) => name,
    };
    let index = if let Some(index) = cache.map.iter().position(|(key, _)| key == name) {
        index
    } else {
        let bytes = tzdb_data::find_raw(name.as_bytes())
            .ok_or_else(|| OracleError::UnknownZone(name.clone()))?;
        let zone = tz::TimeZone::from_tz_data(bytes)
            .map_err(|_| OracleError::UnknownZone(name.clone()))?;
        if cache.map.len() >= 4 {
            cache.map.remove(0);
        }
        cache.map.push((name.clone(), zone));
        cache.map.len().saturating_sub(1)
    };
    let zone = cache
        .map
        .get(index)
        .map(|(_, zone)| zone)
        .ok_or_else(|| OracleError::UnknownZone(name.clone()))?;
    let local = zone
        .find_local_time_type(unix_s)
        .map_err(|_| OracleError::Unsupported("tz-rs time lookup failed"))?;
    Ok(local.ut_offset())
}

/// Bisects `(lo, hi]` for the first instant whose offset differs from `before`.
pub(crate) fn find_transition(
    z: &OZone,
    cache: &mut ZoneCache,
    mut lo: i64,
    mut hi: i64,
    before: i32,
) -> Result<i64, OracleError> {
    while hi.saturating_sub(lo) > 1 {
        let mid = lo + hi.saturating_sub(lo) / 2;
        if offset_at(z, cache, mid)? == before {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok(hi)
}

#[cfg(test)]
mod tests {
    use super::{ZoneCache, offset_at};
    use crate::civil::unix_day;
    use crate::model::OZone;

    fn at(y: i64, m: u8, d: u8, hh: i64, mm: i64) -> i64 {
        unix_day(y, m, d) * 86_400 + hh * 3_600 + mm * 60
    }

    /// Offsets by instant must follow Kathmandu's +05:30 to +05:45 change in 1986.
    /// EC-ORA-013
    #[test]
    fn t_11_013_kathmandu_offsets_follow_the_1986_change() {
        let zone = OZone::Iana("Asia/Kathmandu".to_string());
        let mut cache = ZoneCache::new();
        assert_eq!(
            offset_at(&zone, &mut cache, at(1970, 1, 1, 0, 0)),
            Ok(19_800)
        );
        assert_eq!(
            offset_at(&zone, &mut cache, at(1986, 1, 1, 0, 0)),
            Ok(20_700)
        );
        let boundary = at(1985, 12, 31, 18, 30);
        assert_eq!(offset_at(&zone, &mut cache, boundary - 1), Ok(19_800));
        assert_eq!(offset_at(&zone, &mut cache, boundary), Ok(20_700));
    }

    /// A zero-delta transition in Vancouver must not look like a fold to the oracle.
    /// EC-ORA-014
    #[test]
    fn t_11_014_vancouver_zero_delta_transition_is_not_a_fold() {
        let zone = OZone::Iana("America/Vancouver".to_string());
        let mut cache = ZoneCache::new();
        let before = at(2026, 11, 1, 8, 30);
        let after = at(2026, 11, 1, 9, 30);
        assert_eq!(offset_at(&zone, &mut cache, before), Ok(-25_200));
        assert_eq!(offset_at(&zone, &mut cache, after), Ok(-25_200));
        assert_eq!(
            offset_at(&zone, &mut cache, at(2026, 11, 1, 9, 0)),
            Ok(-25_200)
        );
    }

    /// tzdata 2026f has seven-hour folds (Antarctica/Vostok, transition
    /// 1994-01-31T17:00Z), so the oracle's probe must cover the widest bundled fold.
    /// EC-ORA-028
    #[test]
    fn t_11_043_fold_probe_covers_the_widest_bundled_fold() {
        let start = unix_day(1970, 1, 1) * 86_400;
        let end = unix_day(2200, 1, 1) * 86_400;
        let mut worst = (0_i64, String::new(), 0_i64);
        for name in tzdb_data::TZ_NAMES {
            let zone = tzdb_data::find_tz(name.as_bytes()).expect("zone name");
            let mut previous = zone
                .find_local_time_type(start)
                .expect("offset")
                .ut_offset();
            let mut instant = start + 86_400;
            while instant < end {
                let current = zone
                    .find_local_time_type(instant)
                    .expect("offset")
                    .ut_offset();
                let drop = i64::from(previous) - i64::from(current);
                if drop > worst.0 {
                    worst = (drop, name.to_string(), instant);
                }
                previous = current;
                instant += 86_400;
            }
        }
        assert_eq!(
            (worst.0, worst.1.as_str()),
            (25_200, "Antarctica/Vostok"),
            "widest post-1970 fold in tzdata 2026f: {worst:?}"
        );
        assert!(worst.0 <= crate::adapter::FOLD_PROBE_SECONDS);

        // The 3-hour Casey fold is the concrete sibling case named in the finding.
        let casey = tzdb_data::find_tz(b"Antarctica/Casey").expect("casey");
        let before = casey
            .find_local_time_type(at(2010, 3, 4, 14, 59))
            .expect("offset")
            .ut_offset();
        let after = casey
            .find_local_time_type(at(2010, 3, 4, 15, 0))
            .expect("offset")
            .ut_offset();
        assert_eq!(i64::from(before) - i64::from(after), 10_800);

        // The widest fold is Vostok's seven-hour drop at 1994-01-31T17:00:00Z.
        let vostok = tzdb_data::find_tz(b"Antarctica/Vostok").expect("vostok");
        let before = vostok
            .find_local_time_type(at(1994, 1, 31, 16, 59))
            .expect("offset")
            .ut_offset();
        let after = vostok
            .find_local_time_type(at(1994, 1, 31, 17, 0))
            .expect("offset")
            .ut_offset();
        assert_eq!(i64::from(before) - i64::from(after), 25_200);
    }
}
