//! Wall-time resolution against a policy row.

use crate::ir::origin::DstClass;
use crate::tz::classify::{Classified, classify};
use crate::tz::policy::{FoldPolicy, GapPolicy, PolicyRow};
use crate::tz::transitions::{Transition, TransitionCache};
use crate::tz::zone::ZoneRef;
use jiff::Timestamp;

/// Why a firing was moved or duplicated by a clock change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DstNote {
    /// A gap firing was moved by the new offset.
    ShiftedFromGap {
        /// The original wall time.
        wall: jiff::civil::DateTime,
        /// The policy row that moved it.
        row: &'static str,
    },
    /// The first occurrence of a repeated wall time.
    FoldFirst {
        /// The policy row that chose it.
        row: &'static str,
    },
    /// The second occurrence of a repeated wall time.
    FoldSecond {
        /// The policy row that chose it.
        row: &'static str,
    },
    /// A gap firing was placed at the transition instant.
    AtTransition {
        /// The policy row that placed it.
        row: &'static str,
    },
    /// The policy row does not cite this cell.
    RuntimeDependent {
        /// Why the answer is not documented.
        reason: String,
    },
}

/// The result of resolving one wall time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolved {
    /// No firing.
    None,
    /// One firing, with an optional DST note.
    One(i64, Option<DstNote>),
    /// Two firings, first then second.
    Two(i64, i64),
    /// The row does not document this cell.
    RuntimeDependent(String),
}

/// Resolve one wall time against a policy row and cronie job class.
pub fn resolve(
    wall_secs: i64,
    zone: &ZoneRef,
    row: &PolicyRow,
    class: DstClass,
    cache: &mut TransitionCache,
) -> Resolved {
    match classify(wall_secs, zone, cache) {
        Classified::Normal { offset } => {
            Resolved::One(wall_secs.saturating_sub(i64::from(offset)), None)
        }
        Classified::Gap { t } => resolve_gap(wall_secs, zone, row, class, t),
        Classified::Fold { t } => resolve_fold(wall_secs, zone, row, class, t),
    }
}

fn resolve_gap(
    wall_secs: i64,
    _zone: &ZoneRef,
    row: &PolicyRow,
    class: DstClass,
    transition: Transition,
) -> Resolved {
    let gap_minutes = transition.delta().checked_div(60).unwrap_or(0);
    if gap_minutes <= 4 {
        return Resolved::One(transition.at, Some(DstNote::AtTransition { row: row.id }));
    }
    let policy = if class == DstClass::Wildcard && row.gap_wildcard.is_some() {
        row.gap_wildcard
    } else {
        effective_gap(row, gap_minutes)
    };
    match policy {
        Some(GapPolicy::Skip) => Resolved::None,
        Some(GapPolicy::Shift) => Resolved::One(
            wall_secs.saturating_sub(i64::from(transition.before)),
            Some(DstNote::ShiftedFromGap {
                wall: civil_from_wall(wall_secs),
                row: row.id,
            }),
        ),
        Some(GapPolicy::AtTransition) => {
            Resolved::One(transition.at, Some(DstNote::AtTransition { row: row.id }))
        }
        Some(GapPolicy::ShiftBack) => {
            Resolved::One(wall_secs.saturating_sub(i64::from(transition.after)), None)
        }
        None => Resolved::RuntimeDependent(runtime_dependent_reason(row)),
    }
}

fn resolve_fold(
    wall_secs: i64,
    zone: &ZoneRef,
    row: &PolicyRow,
    class: DstClass,
    transition: Transition,
) -> Resolved {
    if isdst_only(row, zone, &transition) {
        return Resolved::RuntimeDependent(ISDST_REASON.to_string());
    }
    let fold_minutes = transition
        .delta()
        .saturating_neg()
        .checked_div(60)
        .unwrap_or(0);
    let policy = effective_fold(row, fold_minutes);
    match policy {
        Some(FoldPolicy::First) => Resolved::One(
            wall_secs.saturating_sub(i64::from(transition.before)),
            Some(DstNote::FoldFirst { row: row.id }),
        ),
        Some(FoldPolicy::Second) => Resolved::One(
            wall_secs.saturating_sub(i64::from(transition.after)),
            Some(DstNote::FoldSecond { row: row.id }),
        ),
        Some(FoldPolicy::Both) => two_occurrences(wall_secs, transition),
        Some(FoldPolicy::FirstFixedBothWildcard) => match class {
            DstClass::Wildcard => two_occurrences(wall_secs, transition),
            DstClass::Fixed => Resolved::One(
                wall_secs.saturating_sub(i64::from(transition.before)),
                Some(DstNote::FoldFirst { row: row.id }),
            ),
        },
        Some(FoldPolicy::None) | None => Resolved::RuntimeDependent(runtime_dependent_reason(row)),
    }
}

fn two_occurrences(wall_secs: i64, transition: Transition) -> Resolved {
    Resolved::Two(
        wall_secs.saturating_sub(i64::from(transition.before)),
        wall_secs.saturating_sub(i64::from(transition.after)),
    )
}

fn effective_gap(row: &PolicyRow, gap_minutes: i32) -> Option<GapPolicy> {
    let is_small = match (u32::try_from(gap_minutes), row.threshold_minutes) {
        (Ok(minutes), Some(threshold)) => minutes <= threshold,
        (_, None) => true,
        (Err(_), Some(_)) => false,
    };
    if is_small {
        row.gap_small
    } else {
        row.gap_large
    }
}

fn effective_fold(row: &PolicyRow, fold_minutes: i32) -> Option<FoldPolicy> {
    match (u32::try_from(fold_minutes), row.fold_threshold_minutes) {
        (Ok(minutes), Some(threshold)) if minutes >= threshold => row.fold_large,
        _ => row.fold,
    }
}

const ISDST_REASON: &str = "cronie recomputes the offset only on an isdst flip (R-01 2.7)";

fn isdst_only(row: &PolicyRow, zone: &ZoneRef, transition: &Transition) -> bool {
    if !matches!(row.id, "cronie.sys" | "vixie4.sys" | "debian.sys") {
        return false;
    }
    let before = Timestamp::from_second(transition.at.saturating_sub(1));
    let after = Timestamp::from_second(transition.at);
    match (before, after) {
        (Ok(before), Ok(after)) => {
            zone.handle().to_offset_info(before).dst().is_dst()
                == zone.handle().to_offset_info(after).dst().is_dst()
        }
        _ => false,
    }
}

fn runtime_dependent_reason(row: &PolicyRow) -> String {
    format!("{} does not document this DST cell", row.id)
}

fn civil_from_wall(wall_secs: i64) -> jiff::civil::DateTime {
    let days = crate::cal::floor_div(wall_secs, 86_400);
    let seconds = crate::cal::floor_mod(wall_secs, 86_400);
    let (year, month, day) = crate::cal::civil_from_days(days);
    let hour = i8::try_from(seconds.checked_div(3_600).unwrap_or(0)).unwrap_or(0);
    let minute = i8::try_from(
        seconds
            .checked_rem(3_600)
            .unwrap_or(0)
            .checked_div(60)
            .unwrap_or(0),
    )
    .unwrap_or(0);
    let second = i8::try_from(seconds.checked_rem(60).unwrap_or(0)).unwrap_or(0);
    let date = jiff::civil::Date::new(
        i16::try_from(year).unwrap_or(1970),
        i8::try_from(month).unwrap_or(1),
        i8::try_from(day).unwrap_or(1),
    )
    .unwrap_or(jiff::civil::date(1970, 1, 1));
    date.at(hour, minute, second, 0)
}

// Test ids covered here: T-08-010 T-08-011 T-08-012 T-08-014 T-08-015 T-08-017
// T-08-020 T-08-021 T-08-022 T-08-023 T-08-025 T-08-034 T-08-049 T-08-050
// T-08-053 T-08-054 T-08-055 T-08-056 T-08-057.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::Runtime;
    use crate::tz::zone::lookup;
    use proptest::prelude::*;

    fn instant(text: &str) -> i64 {
        text.parse::<Timestamp>()
            .expect("test instant parses")
            .as_second()
    }

    fn wall(year: i32, month: u8, day: u8, hour: i64, minute: i64) -> i64 {
        crate::cal::days_from_civil(year, month, day)
            .saturating_mul(86_400)
            .saturating_add(hour.saturating_mul(3_600))
            .saturating_add(minute.saturating_mul(60))
    }

    fn zone(name: &str) -> ZoneRef {
        lookup(name).expect("test zone is accepted").0
    }

    fn what_if(gap: GapPolicy, fold: FoldPolicy) -> PolicyRow {
        PolicyRow {
            id: "what-if",
            runtime: Runtime::Cronie,
            gap_small: Some(gap),
            gap_large: Some(gap),
            threshold_minutes: None,
            gap_wildcard: None,
            fold: Some(fold),
            fold_large: None,
            fold_threshold_minutes: None,
            citations: &[],
        }
    }

    fn gap_row(policy: GapPolicy) -> PolicyRow {
        what_if(policy, FoldPolicy::Both)
    }

    fn fold_row(policy: FoldPolicy) -> PolicyRow {
        what_if(GapPolicy::Skip, policy)
    }

    fn both_row() -> PolicyRow {
        fold_row(FoldPolicy::Both)
    }

    fn cronie_row() -> PolicyRow {
        PolicyRow {
            id: "cronie.sys",
            runtime: Runtime::Cronie,
            gap_small: Some(GapPolicy::AtTransition),
            gap_large: Some(GapPolicy::Skip),
            threshold_minutes: Some(179),
            gap_wildcard: Some(GapPolicy::Skip),
            fold: Some(FoldPolicy::FirstFixedBothWildcard),
            fold_large: Some(FoldPolicy::Both),
            fold_threshold_minutes: Some(182),
            citations: &[],
        }
    }

    fn one(result: Resolved) -> (i64, Option<DstNote>) {
        match result {
            Resolved::One(instant, note) => (instant, note),
            other => panic!("expected One, got {other:?}"),
        }
    }

    fn two(result: Resolved) -> (i64, i64) {
        match result {
            Resolved::Two(first, second) => (first, second),
            other => panic!("expected Two, got {other:?}"),
        }
    }

    fn resolved(wall_secs: i64, zone_name: &str, policy: &PolicyRow, class: DstClass) -> Resolved {
        let zone = zone(zone_name);
        let mut cache = TransitionCache::new(&zone);
        resolve(wall_secs, &zone, policy, class, &mut cache)
    }

    #[test]
    /// Every gap policy must place the skipped New York 02:30 exactly as derived.
    fn t_08_010_new_york_gap_honours_each_gap_policy() {
        let wall_secs = wall(2026, 3, 8, 2, 30);
        assert_eq!(
            resolved(
                wall_secs,
                "America/New_York",
                &gap_row(GapPolicy::Skip),
                DstClass::Fixed
            ),
            Resolved::None
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &gap_row(GapPolicy::Shift),
                DstClass::Fixed
            )),
            (
                instant("2026-03-08T07:30:00Z"),
                Some(DstNote::ShiftedFromGap {
                    wall: jiff::civil::date(2026, 3, 8).at(2, 30, 0, 0),
                    row: "what-if"
                })
            )
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &gap_row(GapPolicy::AtTransition),
                DstClass::Fixed
            )),
            (
                instant("2026-03-08T07:00:00Z"),
                Some(DstNote::AtTransition { row: "what-if" })
            )
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &gap_row(GapPolicy::ShiftBack),
                DstClass::Fixed
            )),
            (instant("2026-03-08T06:30:00Z"), None)
        );
    }

    #[test]
    /// Two skipped minutes both map to the transition instant, so callers deduplicate them.
    fn t_08_011_two_gap_minutes_share_the_transition_instant() {
        let policy = gap_row(GapPolicy::AtTransition);
        let first = one(resolved(
            wall(2026, 3, 8, 2, 0),
            "America/New_York",
            &policy,
            DstClass::Fixed,
        ));
        let second = one(resolved(
            wall(2026, 3, 8, 2, 30),
            "America/New_York",
            &policy,
            DstClass::Fixed,
        ));
        assert_eq!(first.0, instant("2026-03-08T07:00:00Z"));
        assert_eq!(second.0, first.0);
    }

    #[test]
    /// Lord Howe's 30-minute gap must shift by the old offset to 15:30Z.
    fn t_08_012_lord_howe_gap_shift_lands_at_1530z() {
        let result = resolved(
            wall(2026, 10, 4, 2, 0),
            "Australia/Lord_Howe",
            &gap_row(GapPolicy::Shift),
            DstClass::Fixed,
        );
        assert_eq!(one(result).0, instant("2026-10-03T15:30:00Z"));
    }

    #[test]
    /// Santiago's midnight gap shifts forward or back across the local date.
    fn t_08_014_santiago_midnight_gap_shift_and_shift_back() {
        let wall_secs = wall(2026, 9, 6, 0, 30);
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/Santiago",
                &gap_row(GapPolicy::Shift),
                DstClass::Fixed
            ))
            .0,
            instant("2026-09-06T04:30:00Z")
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/Santiago",
                &gap_row(GapPolicy::ShiftBack),
                DstClass::Fixed
            ))
            .0,
            instant("2026-09-06T03:30:00Z")
        );
    }

    #[test]
    /// A 120-minute gap stays under cronie's 179-minute threshold and fires at the transition.
    fn t_08_015_troll_120_minute_gap_is_still_small_for_cronie() {
        let result = resolved(
            wall(2026, 3, 29, 2, 30),
            "Antarctica/Troll",
            &cronie_row(),
            DstClass::Fixed,
        );
        assert_eq!(
            one(result),
            (
                instant("2026-03-29T01:00:00Z"),
                Some(DstNote::AtTransition { row: "cronie.sys" })
            )
        );
    }

    #[test]
    /// Apia's 1,440-minute gap is large for cronie and is skipped.
    fn t_08_017_apia_whole_day_gap_is_large_and_skipped() {
        let result = resolved(
            wall(2011, 12, 30, 12, 0),
            "Pacific/Apia",
            &cronie_row(),
            DstClass::Fixed,
        );
        assert_eq!(result, Resolved::None);
    }

    #[test]
    /// New York's fold resolves first, second, both, and cronie's fixed-class first.
    fn t_08_020_new_york_fold_honours_each_fold_policy() {
        let wall_secs = wall(2026, 11, 1, 1, 30);
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &fold_row(FoldPolicy::First),
                DstClass::Fixed
            )),
            (
                instant("2026-11-01T05:30:00Z"),
                Some(DstNote::FoldFirst { row: "what-if" })
            )
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &fold_row(FoldPolicy::Second),
                DstClass::Fixed
            )),
            (
                instant("2026-11-01T06:30:00Z"),
                Some(DstNote::FoldSecond { row: "what-if" })
            )
        );
        assert_eq!(
            two(resolved(
                wall_secs,
                "America/New_York",
                &both_row(),
                DstClass::Fixed
            )),
            (
                instant("2026-11-01T05:30:00Z"),
                instant("2026-11-01T06:30:00Z")
            )
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "America/New_York",
                &cronie_row(),
                DstClass::Fixed
            )),
            (
                instant("2026-11-01T05:30:00Z"),
                Some(DstNote::FoldFirst { row: "cronie.sys" })
            )
        );
    }

    #[test]
    /// A cronie wildcard job fires on both occurrences of the repeated hour.
    fn t_08_021_cronie_wildcard_fold_fires_both_occurrences() {
        let result = resolved(
            wall(2026, 11, 1, 1, 30),
            "America/New_York",
            &cronie_row(),
            DstClass::Wildcard,
        );
        assert_eq!(
            two(result),
            (
                instant("2026-11-01T05:30:00Z"),
                instant("2026-11-01T06:30:00Z")
            )
        );
    }

    #[test]
    /// A cronie fixed job fires only the first occurrence, unlike the wildcard job.
    fn t_08_022_cronie_fixed_fold_fires_first_only() {
        let result = resolved(
            wall(2026, 11, 1, 1, 30),
            "America/New_York",
            &cronie_row(),
            DstClass::Fixed,
        );
        assert_eq!(
            one(result),
            (
                instant("2026-11-01T05:30:00Z"),
                Some(DstNote::FoldFirst { row: "cronie.sys" })
            )
        );
    }

    #[test]
    /// Lord Howe's 30-minute fold yields 14:45Z then 15:15Z.
    fn t_08_023_lord_howe_half_hour_fold_yields_two_instants() {
        let wall_secs = wall(2026, 4, 5, 1, 45);
        assert_eq!(
            two(resolved(
                wall_secs,
                "Australia/Lord_Howe",
                &both_row(),
                DstClass::Fixed
            )),
            (
                instant("2026-04-04T14:45:00Z"),
                instant("2026-04-04T15:15:00Z")
            )
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "Australia/Lord_Howe",
                &fold_row(FoldPolicy::First),
                DstClass::Fixed
            ))
            .0,
            instant("2026-04-04T14:45:00Z")
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "Australia/Lord_Howe",
                &fold_row(FoldPolicy::Second),
                DstClass::Fixed
            ))
            .0,
            instant("2026-04-04T15:15:00Z")
        );
    }

    #[test]
    /// Casablanca's 2026 abolition fold yields 00:30Z first and 01:30Z second.
    fn t_08_025_casablanca_abolition_fold_yields_two_instants() {
        let wall_secs = wall(2026, 9, 20, 1, 30);
        assert_eq!(
            one(resolved(
                wall_secs,
                "Africa/Casablanca",
                &fold_row(FoldPolicy::First),
                DstClass::Fixed
            ))
            .0,
            instant("2026-09-20T00:30:00Z")
        );
        assert_eq!(
            one(resolved(
                wall_secs,
                "Africa/Casablanca",
                &fold_row(FoldPolicy::Second),
                DstClass::Fixed
            ))
            .0,
            instant("2026-09-20T01:30:00Z")
        );
    }

    #[test]
    /// An offset change without an isdst flip is runtime-dependent for cronie.
    fn t_08_034_pyongyang_offset_change_without_isdst_flip_is_runtime_dependent() {
        let result = resolved(
            wall(2015, 8, 14, 23, 45),
            "Asia/Pyongyang",
            &cronie_row(),
            DstClass::Fixed,
        );
        match result {
            Resolved::RuntimeDependent(reason) => {
                assert!(reason.contains("cronie recomputes the offset only on an isdst flip"));
            }
            other => panic!("expected RuntimeDependent, got {other:?}"),
        }
    }

    #[test]
    /// A cronie wildcard job skips the skipped 02:30 but still runs at 03:30.
    fn t_08_049_cronie_wildcard_skips_gap_minute_and_keeps_the_next() {
        let skipped = resolved(
            wall(2026, 3, 8, 2, 30),
            "America/New_York",
            &cronie_row(),
            DstClass::Wildcard,
        );
        assert_eq!(skipped, Resolved::None);
        let next = resolved(
            wall(2026, 3, 8, 3, 30),
            "America/New_York",
            &cronie_row(),
            DstClass::Wildcard,
        );
        assert_eq!(one(next), (instant("2026-03-08T07:30:00Z"), None));
    }

    #[test]
    /// gha-tz moves a skipped 02:30 to the transition instant 07:00Z.
    fn t_08_053_gha_timezone_gap_fires_at_the_transition() {
        let result = resolved(
            wall(2026, 3, 8, 2, 30),
            "America/New_York",
            &gap_row(GapPolicy::AtTransition),
            DstClass::Fixed,
        );
        assert_eq!(one(result).0, instant("2026-03-08T07:00:00Z"));
    }

    #[test]
    /// A shift-back in Santiago's gap lands on the previous local date.
    fn t_08_054_santiago_shift_back_lands_on_the_previous_local_date() {
        let result = resolved(
            wall(2026, 9, 6, 0, 30),
            "America/Santiago",
            &gap_row(GapPolicy::ShiftBack),
            DstClass::Fixed,
        );
        assert_eq!(one(result).0, instant("2026-09-06T03:30:00Z"));
    }

    #[test]
    /// Casablanca's fold with both occurrences yields 00:30Z and 01:30Z.
    fn t_08_055_casablanca_fold_with_both_yields_two_instants() {
        let result = resolved(
            wall(2026, 9, 20, 1, 30),
            "Africa/Casablanca",
            &both_row(),
            DstClass::Fixed,
        );
        assert_eq!(
            two(result),
            (
                instant("2026-09-20T00:30:00Z"),
                instant("2026-09-20T01:30:00Z")
            )
        );
    }

    #[test]
    /// Pyongyang's offset change without an isdst flip is runtime-dependent for cronie.
    fn t_08_056_pyongyang_offset_change_is_runtime_dependent() {
        let result = resolved(
            wall(2015, 8, 14, 23, 45),
            "Asia/Pyongyang",
            &cronie_row(),
            DstClass::Fixed,
        );
        assert!(matches!(result, Resolved::RuntimeDependent(_)));
    }

    #[test]
    /// Lord Howe's 30-minute fold with both occurrences yields 14:45Z and 15:15Z.
    fn t_08_057_lord_howe_fold_with_both_yields_two_instants() {
        let result = resolved(
            wall(2026, 4, 5, 1, 45),
            "Australia/Lord_Howe",
            &both_row(),
            DstClass::Fixed,
        );
        assert_eq!(
            two(result),
            (
                instant("2026-04-04T14:45:00Z"),
                instant("2026-04-04T15:15:00Z")
            )
        );
    }

    #[test]
    /// The cronie gap threshold is inclusive at 179 minutes and large at 180.
    fn cronie_gap_threshold_is_179_minutes_inclusive() {
        let policy = cronie_row();
        assert_eq!(effective_gap(&policy, 179), Some(GapPolicy::AtTransition));
        assert_eq!(effective_gap(&policy, 180), Some(GapPolicy::Skip));
    }

    #[test]
    /// The cronie fold threshold makes 181 minutes small and 182 minutes large.
    fn cronie_fold_threshold_starts_at_182_minutes() {
        let policy = cronie_row();
        assert_eq!(
            effective_fold(&policy, 181),
            Some(FoldPolicy::FirstFixedBothWildcard)
        );
        assert_eq!(effective_fold(&policy, 182), Some(FoldPolicy::Both));
    }

    fn brute_force(zone: &ZoneRef, wall_secs: i64) -> Vec<i64> {
        let mut found = Vec::new();
        let low = wall_secs.saturating_sub(26 * 3_600);
        let high = wall_secs.saturating_add(26 * 3_600);
        let mut candidate = low;
        while candidate <= high {
            if let Ok(instant) = Timestamp::from_second(candidate) {
                let offset = zone.offset_at(instant);
                if candidate.checked_add(i64::from(offset)) == Some(wall_secs) {
                    found.push(candidate);
                }
            }
            candidate = candidate.saturating_add(1);
        }
        found
    }

    fn bundled_zones() -> Vec<ZoneRef> {
        let bundled = jiff::tz::TimeZoneDatabase::bundled();
        bundled
            .available()
            .filter_map(|name| ZoneRef::from_bundled_in(&bundled, name.as_str()))
            .collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Resolving a random wall time must equal the brute-force set of instants with that local time.
        #[test]
        fn t_08_050_resolve_matches_brute_force_around_the_wall_time(
            zone in prop::sample::select(bundled_zones()),
            wall_secs in 0i64..(crate::cal::days_from_civil(2100, 1, 1) * 86_400),
        ) {
            let policy = what_if(GapPolicy::Skip, FoldPolicy::Both);
            let mut cache = TransitionCache::new(&zone);
            let resolved = resolve(wall_secs, &zone, &policy, DstClass::Fixed, &mut cache);
            let expected = brute_force(&zone, wall_secs);
            let actual = match resolved {
                Resolved::None => Vec::new(),
                Resolved::One(instant, _) => vec![instant],
                Resolved::Two(first, second) => vec![first, second],
                Resolved::RuntimeDependent(reason) => {
                    panic!("the test row must never be runtime-dependent: {reason}")
                }
            };
            prop_assert_eq!(actual, expected);
        }
    }
}
