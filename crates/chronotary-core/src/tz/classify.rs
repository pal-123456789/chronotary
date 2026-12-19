//! Gap/fold classification of a wall time from offset deltas only.

use crate::tz::transitions::{Transition, TransitionCache};
use crate::tz::zone::{ZoneRef, ZoneSpec};
use jiff::Timestamp;

/// The wall-time class of one local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Classified {
    /// The wall time maps to one instant with this offset.
    Normal {
        /// Offset east of UTC in seconds at that instant.
        offset: i32,
    },
    /// The wall time is skipped by this transition.
    Gap {
        /// The transition that skips it.
        t: Transition,
    },
    /// The wall time occurs twice because of this transition.
    Fold {
        /// The transition that repeats it.
        t: Transition,
    },
}

/// The class alone, without the covering transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallClass {
    /// A unique wall time.
    Normal,
    /// A skipped wall time.
    Gap,
    /// A repeated wall time.
    Fold,
}

impl Classified {
    /// The class without the covering transition.
    pub fn class(&self) -> WallClass {
        match self {
            Self::Normal { .. } => WallClass::Normal,
            Self::Gap { .. } => WallClass::Gap,
            Self::Fold { .. } => WallClass::Fold,
        }
    }
}

/// Classify a wall time in a zone, extending the cache around it.
pub fn classify(wall_secs: i64, zone: &ZoneRef, cache: &mut TransitionCache) -> Classified {
    if zone.is_fixed() {
        return Classified::Normal {
            offset: fixed_offset(zone),
        };
    }
    let half = 3 * 86_400 + 26 * 3_600;
    let from = wall_secs.saturating_sub(half);
    let to = wall_secs.saturating_add(half);
    if cache.ensure(zone, from, to).is_err() {
        let mut fresh = TransitionCache::new(zone);
        if fresh.ensure(zone, from, to).is_err() {
            return Classified::Normal {
                offset: offset_at_instant(zone, wall_secs),
            };
        }
        return classify_against(zone, wall_secs, &fresh);
    }
    classify_against(zone, wall_secs, cache)
}

fn fixed_offset(zone: &ZoneRef) -> i32 {
    match zone.spec() {
        ZoneSpec::Fixed { offset_seconds } => *offset_seconds,
        ZoneSpec::Utc | ZoneSpec::Iana(_) => 0,
    }
}

fn offset_at_instant(zone: &ZoneRef, instant_secs: i64) -> i32 {
    match Timestamp::from_second(instant_secs) {
        Ok(instant) => zone.offset_at(instant),
        Err(_) => fixed_offset(zone),
    }
}

fn classify_against(zone: &ZoneRef, wall_secs: i64, cache: &TransitionCache) -> Classified {
    for transition in cache.around_wall(wall_secs) {
        let delta = transition.delta();
        if delta > 0 {
            if transition.wall_before() <= wall_secs && wall_secs < transition.wall_after() {
                return Classified::Gap { t: *transition };
            }
        } else if transition.wall_after() <= wall_secs && wall_secs < transition.wall_before() {
            return Classified::Fold { t: *transition };
        }
    }
    let guess = offset_guess(zone, wall_secs, cache);
    let instant = wall_secs.saturating_sub(i64::from(guess));
    Classified::Normal {
        offset: offset_at_instant(zone, instant),
    }
}

fn offset_guess(zone: &ZoneRef, wall_secs: i64, cache: &TransitionCache) -> i32 {
    let mut best_wall = i64::MIN;
    let mut guess = None;
    for transition in cache.transitions() {
        let wall_before = transition.wall_before();
        if wall_before <= wall_secs && wall_before >= best_wall {
            best_wall = wall_before;
            guess = Some(transition.before);
        }
    }
    guess.unwrap_or_else(|| offset_at_instant(zone, wall_secs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tz::zone::lookup;

    fn wall(year: i32, month: u8, day: u8, hour: i64, minute: i64) -> i64 {
        crate::cal::days_from_civil(year, month, day)
            .saturating_mul(86_400)
            .saturating_add(hour.saturating_mul(3_600))
            .saturating_add(minute.saturating_mul(60))
    }

    #[test]
    /// Classification must distinguish the skipped hour, the repeated hour and a normal time.
    fn classify_reports_gap_fold_and_normal_classes() {
        let (zone, _) = lookup("America/New_York").expect("zone is accepted");
        let mut cache = TransitionCache::new(&zone);
        let gap = classify(wall(2026, 3, 8, 2, 30), &zone, &mut cache);
        assert_eq!(gap.class(), WallClass::Gap);
        let fold = classify(wall(2026, 11, 1, 1, 30), &zone, &mut cache);
        assert_eq!(fold.class(), WallClass::Fold);
        let normal = classify(wall(2026, 3, 8, 3, 30), &zone, &mut cache);
        assert_eq!(normal.class(), WallClass::Normal);
    }

    #[test]
    /// A fixed zone never consults transitions and reports its constant offset.
    fn classify_treats_a_fixed_zone_as_normal() {
        let (zone, _) = lookup("+05:30").expect("fixed zone is accepted");
        let mut cache = TransitionCache::new(&zone);
        let result = classify(wall(2026, 3, 8, 2, 30), &zone, &mut cache);
        assert_eq!(result, Classified::Normal { offset: 19_800 });
    }
}
