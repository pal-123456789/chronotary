//! UTC-offset transitions, detected from offset deltas only.

use crate::error::{Diagnostic, ErrorCode};
use crate::tz::zone::ZoneRef;
use jiff::Timestamp;

/// One offset change: the instant and the offsets before and after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    /// The transition instant in unix seconds.
    pub at: i64,
    /// Offset east of UTC in seconds before the transition.
    pub before: i32,
    /// Offset east of UTC in seconds after the transition.
    pub after: i32,
}

impl Transition {
    /// The offset change in seconds; never zero in a cache.
    pub fn delta(&self) -> i32 {
        self.after.saturating_sub(self.before)
    }

    /// The wall-clock second of the transition under the pre-transition offset.
    pub fn wall_before(&self) -> i64 {
        self.at.saturating_add(i64::from(self.before))
    }

    /// The wall-clock second of the transition under the post-transition offset.
    pub(crate) fn wall_after(&self) -> i64 {
        self.at.saturating_add(i64::from(self.after))
    }
}

/// A lazy, sorted transition list for exactly one zone.
pub struct TransitionCache {
    zone: String,
    from: i64,
    to: i64,
    list: Vec<Transition>,
}

impl TransitionCache {
    /// Start an empty cache owned by one zone.
    pub fn new(zone: &ZoneRef) -> Self {
        Self {
            zone: zone.name().to_string(),
            from: i64::MAX,
            to: i64::MIN,
            list: Vec::new(),
        }
    }

    /// Extend the covered range `[from, to)`; the range never shrinks.
    ///
    /// Returns E901 when the cache belongs to another zone or the range is
    /// outside the timestamp domain.
    pub fn ensure(&mut self, zone: &ZoneRef, from: i64, to: i64) -> Result<(), Diagnostic> {
        if zone.name() != self.zone {
            return Err(Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "transition cache used with a different zone"));
        }
        if from >= to || (self.from <= from && to <= self.to) {
            return Ok(());
        }
        let new_from = self.from.min(from);
        let new_to = self.to.max(to);
        self.rebuild(zone, new_from, new_to)
    }

    /// Transitions whose pre-transition wall second is within two days of `wall_secs`.
    pub fn around_wall(&self, wall_secs: i64) -> &[Transition] {
        let mut first = None;
        let mut last = None;
        for (index, transition) in self.list.iter().enumerate() {
            let distance = transition
                .wall_before()
                .saturating_sub(wall_secs)
                .saturating_abs();
            if distance < 172_800 {
                if first.is_none() {
                    first = Some(index);
                }
                last = Some(index);
            }
        }
        match (first, last) {
            (Some(low), Some(high)) => self.list.get(low..=high).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// Transitions whose instant is in `[from, to)`.
    pub fn in_range(&self, from: i64, to: i64) -> &[Transition] {
        let start = self.list.partition_point(|transition| transition.at < from);
        let end = self.list.partition_point(|transition| transition.at < to);
        self.list.get(start..end).unwrap_or(&[])
    }

    pub(crate) fn transitions(&self) -> &[Transition] {
        &self.list
    }

    fn rebuild(&mut self, zone: &ZoneRef, from: i64, to: i64) -> Result<(), Diagnostic> {
        let start_secs = from.saturating_sub(2 * 86_400);
        let end_secs = to.saturating_add(2 * 86_400);
        let start = Timestamp::from_second(start_secs).map_err(|_| {
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "transition range is outside the timestamp domain")
        })?;
        let mut previous = zone.offset_at(start);
        let mut list: Vec<Transition> = Vec::new();
        for item in zone.handle().following(start) {
            let at = item.timestamp().as_second();
            if at >= end_secs {
                break;
            }
            let after = item.offset().seconds();
            if after != previous {
                list.push(Transition {
                    at,
                    before: previous,
                    after,
                });
                previous = after;
            }
        }
        list.sort_unstable_by_key(|transition| transition.at);
        list.dedup_by_key(|transition| transition.at);
        self.list = list;
        self.from = from;
        self.to = to;
        Ok(())
    }
}

// Test ids covered here: T-08-006 T-08-007 T-08-040 T-08-042 T-08-048.
#[cfg(test)]
mod tests {
    use super::*;

    fn lookup_zone(name: &str) -> ZoneRef {
        crate::tz::zone::lookup(name)
            .expect("test zone is accepted")
            .0
    }

    fn timestamp(text: &str) -> i64 {
        text.parse::<Timestamp>()
            .expect("test instant parses")
            .as_second()
    }

    fn cache_for(name: &str, from: i64, to: i64) -> (ZoneRef, TransitionCache) {
        let zone = lookup_zone(name);
        let mut cache = TransitionCache::new(&zone);
        cache.ensure(&zone, from, to).expect("test range is valid");
        (zone, cache)
    }

    #[test]
    /// Vancouver's 2026 abbreviation change is not an offset change and must be dropped.
    fn t_08_006_vancouver_delta_zero_change_is_not_a_transition() {
        let (_, cache) = cache_for(
            "America/Vancouver",
            timestamp("2026-10-31T00:00:00Z"),
            timestamp("2026-11-03T00:00:00Z"),
        );
        assert!(
            cache
                .in_range(
                    timestamp("2026-11-01T00:00:00Z"),
                    timestamp("2026-11-02T00:00:00Z")
                )
                .is_empty()
        );
    }

    #[test]
    /// Dublin's negative DST must produce the same offset transitions as London.
    fn t_08_007_dublin_and_london_have_identical_transitions() {
        let from = timestamp("2024-01-01T00:00:00Z");
        let to = timestamp("2031-01-01T00:00:00Z");
        let (_, dublin) = cache_for("Europe/Dublin", from, to);
        let (_, london) = cache_for("Europe/London", from, to);
        assert_eq!(dublin.in_range(from, to), london.in_range(from, to));
        assert!(!dublin.in_range(from, to).is_empty());
    }

    #[test]
    /// Every bundled zone's last transition must fall before 2199-12-30.
    fn t_08_040_every_zone_reaches_the_theorem_two_horizon() {
        let from = 0i64;
        let to = crate::cal::days_from_civil(2200, 1, 1)
            .checked_mul(86_400)
            .expect("2200 fits");
        let cutoff = crate::cal::days_from_civil(2199, 12, 30)
            .checked_mul(86_400)
            .expect("2199 fits");
        let database = jiff::tz::TimeZoneDatabase::bundled();
        let mut zones = 0usize;
        for name in database.available() {
            let Some(zone) = ZoneRef::from_bundled_in(&database, name.as_str()) else {
                continue;
            };
            zones += 1;
            let mut cache = TransitionCache::new(&zone);
            cache.ensure(&zone, from, to).expect("range is valid");
            let transitions = cache.in_range(from, to);
            if let Some(last) = transitions.last() {
                assert!(
                    last.at < cutoff,
                    "{} has a transition at or after 2199-12-30",
                    name.as_str()
                );
            }
        }
        assert!(zones > 0, "bundled tzdb is empty");
    }

    #[test]
    /// No bundled zone may have a positive gap of four minutes or less from 1970 to 2200.
    fn t_08_042_no_tiny_positive_gap_exists_in_the_bundled_tzdb() {
        let from = 0i64;
        let to = crate::cal::days_from_civil(2200, 1, 1)
            .checked_mul(86_400)
            .expect("2200 fits");
        let database = jiff::tz::TimeZoneDatabase::bundled();
        for name in database.available() {
            let Some(zone) = ZoneRef::from_bundled_in(&database, name.as_str()) else {
                continue;
            };
            let mut cache = TransitionCache::new(&zone);
            cache.ensure(&zone, from, to).expect("range is valid");
            for transition in cache.in_range(from, to) {
                let delta = transition.delta();
                assert!(
                    delta <= 0 || delta > 4 * 60,
                    "{} has a {delta}-second gap",
                    name.as_str()
                );
            }
        }
    }

    #[test]
    /// The worked transitions of the H0 probe must exist exactly in 2026f.
    fn t_08_048_h0_probe_transitions_exist_exactly() {
        for &(zone_name, instant_text, before, after) in H0_EXPECTED {
            let at = timestamp(instant_text);
            let (zone, cache) = cache_for(
                zone_name,
                at.saturating_sub(86_400),
                at.saturating_add(86_401),
            );
            let found = cache
                .in_range(at.saturating_sub(86_400), at.saturating_add(86_401))
                .iter()
                .find(|transition| transition.at == at);
            if before == after {
                assert!(
                    found.is_none(),
                    "{zone_name} at {instant_text} must be dropped"
                );
            } else {
                let transition = found.expect("worked transition is present");
                assert_eq!(
                    (transition.before, transition.after),
                    (before, after),
                    "{zone_name} at {instant_text}"
                );
                assert_eq!(zone.name(), zone_name);
            }
        }
    }

    const H0_EXPECTED: &[(&str, &str, i32, i32)] = &[
        ("America/New_York", "2026-03-08T07:00:00Z", -18_000, -14_400),
        ("America/New_York", "2026-11-01T06:00:00Z", -14_400, -18_000),
        (
            "Australia/Lord_Howe",
            "2026-04-04T15:00:00Z",
            39_600,
            37_800,
        ),
        (
            "Australia/Lord_Howe",
            "2026-10-03T15:30:00Z",
            37_800,
            39_600,
        ),
        ("America/Santiago", "2026-09-06T04:00:00Z", -14_400, -10_800),
        ("Antarctica/Troll", "2026-03-29T01:00:00Z", 0, 7_200),
        ("Pacific/Apia", "2011-12-30T10:00:00Z", -36_000, 50_400),
        ("Africa/Casablanca", "2026-09-20T01:00:00Z", 3_600, 0),
        (
            "America/Vancouver",
            "2026-11-01T09:00:00Z",
            -25_200,
            -25_200,
        ),
        ("Asia/Pyongyang", "2015-08-14T15:00:00Z", 32_400, 30_600),
        (
            "America/Los_Angeles",
            "2027-11-07T09:00:00Z",
            -25_200,
            -28_800,
        ),
    ];
}
