//! The full-cycle audit: recompute all 146,097 days of the 400-year period.
//!
//! Only the oracle's own civil walk and month-scanning matcher are used, so a
//! shared calendar bug cannot make the audit agree with core by construction.

use crate::civil::{days_in_month, weekday};
use crate::matcher::day_matches_context;
use crate::model::OracleSchedule;

/// Days in one 400-year Gregorian cycle.
const CYCLE_DAYS: usize = 146_097;

/// Seconds in one civil day.
const DAY_SECONDS: i64 = 86_400;

/// The full-cycle relation between two schedules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditRelation {
    /// Whether the two schedules fire at exactly the same instants in the cycle.
    pub equal: bool,
    /// Whether every firing of the left schedule is also a firing of the right.
    pub a_subset_b: bool,
    /// Whether every firing of the right schedule is also a firing of the left.
    pub b_subset_a: bool,
    /// Whether some instant fires in both schedules.
    pub overlap: bool,
    /// Firings per 400-year cycle, `(left, right)`.
    pub firings_per_400y: (u64, u64),
    /// Number of cycle days on which the two firing sets differ.
    pub differing_days: u32,
    /// First cycle day at or after `from` where the two firing sets differ.
    pub first_differing_day: Option<u32>,
}

/// Returns the 146,097-bit day set of one schedule.
///
/// Bit `d` is set when the schedule's day rule accepts unix day `d`
/// (`1970-01-01` is day 0). The civil walk is incremental so every day is
/// checked once and the oracle stays independent of core's date formula.
pub fn cycle_days(os: &OracleSchedule) -> Vec<u64> {
    let word_count = CYCLE_DAYS.div_ceil(64);
    let mut bits = vec![0_u64; word_count];
    let mut year = 1970_i64;
    let mut month = 1_u8;
    let mut day = 1_u8;
    let mut month_len = days_in_month(year, month);
    let mut first_weekday = weekday(0);
    for index in 0..CYCLE_DAYS {
        let date_weekday = weekday(i64::try_from(index).unwrap_or(0));
        if day_matches_context(os, year, month, day, month_len, first_weekday, date_weekday)
            && let Some(word) = bits.get_mut(index / 64)
        {
            *word |= 1_u64 << (index % 64);
        }
        day = day.saturating_add(1);
        if day > month_len {
            day = 1;
            month = month.saturating_add(1);
            if month > 12 {
                month = 1;
                year = year.saturating_add(1);
            }
            month_len = days_in_month(year, month);
            first_weekday = weekday(i64::try_from(index.saturating_add(1)).unwrap_or(0));
        }
    }
    bits
}

/// Returns the sorted, deduplicated second-of-day values a schedule can fire at.
///
/// The values are the product of the hour, minute and second sets; day rules
/// do not affect the time set.
pub fn time_set(os: &OracleSchedule) -> Vec<u32> {
    let capacity = os
        .hours
        .len()
        .saturating_mul(os.minutes.len())
        .saturating_mul(os.seconds.len());
    let mut times = Vec::with_capacity(capacity);
    for &hour in &os.hours {
        for &minute in &os.minutes {
            for &second in &os.seconds {
                let value = u32::from(hour) * 3_600 + u32::from(minute) * 60 + u32::from(second);
                times.push(value);
            }
        }
    }
    times.sort_unstable();
    times.dedup();
    times
}

/// Compares two schedules over the full 400-year cycle.
///
/// `from` is a unix timestamp; `first_differing_day` is searched from the
/// cycle day containing `from`, and a difference on that day only counts when
/// one of its differing times is at or after `from`.
pub fn relate(a: &OracleSchedule, b: &OracleSchedule, from: i64) -> AuditRelation {
    let days_a = cycle_days(a);
    let days_b = cycle_days(b);
    let times_a = time_set(a);
    let times_b = time_set(b);
    let count_a = popcount(&days_a);
    let count_b = popcount(&days_b);
    let firings_a = u64::from(count_a).saturating_mul(u64::try_from(times_a.len()).unwrap_or(0));
    let firings_b = u64::from(count_b).saturating_mul(u64::try_from(times_b.len()).unwrap_or(0));
    let empty_a = firings_a == 0;
    let empty_b = firings_b == 0;
    let equal = (empty_a && empty_b) || (days_a == days_b && times_a == times_b);
    let differing_days = if times_a == times_b {
        popcount_xor(&days_a, &days_b)
    } else {
        popcount_or(&days_a, &days_b)
    };
    AuditRelation {
        equal,
        a_subset_b: is_subset(&days_a, &times_a, &days_b, &times_b),
        b_subset_a: is_subset(&days_b, &times_b, &days_a, &times_a),
        overlap: overlaps(&days_a, &times_a, &days_b, &times_b),
        firings_per_400y: (firings_a, firings_b),
        differing_days,
        first_differing_day: first_differing_day(&days_a, &times_a, &days_b, &times_b, from),
    }
}

fn popcount(bits: &[u64]) -> u32 {
    bits.iter().map(|word| word.count_ones()).sum()
}

fn popcount_xor(a: &[u64], b: &[u64]) -> u32 {
    a.iter()
        .zip(b.iter())
        .map(|(left, right)| (left ^ right).count_ones())
        .sum()
}

fn popcount_or(a: &[u64], b: &[u64]) -> u32 {
    a.iter()
        .zip(b.iter())
        .map(|(left, right)| (left | right).count_ones())
        .sum()
}

fn has_bit(bits: &[u64], day: usize) -> bool {
    bits.get(day / 64)
        .is_some_and(|word| (word >> (day % 64)) & 1 == 1)
}

fn has_any_bit(bits: &[u64]) -> bool {
    bits.iter().any(|word| *word != 0)
}

fn time_subset(a: &[u32], b: &[u32]) -> bool {
    a.iter().all(|value| b.binary_search(value).is_ok())
}

fn is_subset(days_a: &[u64], times_a: &[u32], days_b: &[u64], times_b: &[u32]) -> bool {
    if times_a.is_empty() || !has_any_bit(days_a) {
        return true;
    }
    if !time_subset(times_a, times_b) {
        return false;
    }
    days_a
        .iter()
        .zip(days_b.iter())
        .all(|(left, right)| left & !right == 0)
}

fn overlaps(days_a: &[u64], times_a: &[u32], days_b: &[u64], times_b: &[u32]) -> bool {
    if times_a.is_empty() || times_b.is_empty() {
        return false;
    }
    let times_intersect = times_a
        .iter()
        .any(|value| times_b.binary_search(value).is_ok());
    if !times_intersect {
        return false;
    }
    days_a
        .iter()
        .zip(days_b.iter())
        .any(|(left, right)| left & right != 0)
}

fn differs_on_day(
    days_a: &[u64],
    times_a: &[u32],
    days_b: &[u64],
    times_b: &[u32],
    day: usize,
) -> bool {
    let fires_a = has_bit(days_a, day) && !times_a.is_empty();
    let fires_b = has_bit(days_b, day) && !times_b.is_empty();
    match (fires_a, fires_b) {
        (false, false) => false,
        (true, false) | (false, true) => true,
        (true, true) => times_a != times_b,
    }
}

fn symmetric_difference_has_at_or_after(a: &[u32], b: &[u32], from_time: u32) -> bool {
    a.iter()
        .any(|value| *value >= from_time && b.binary_search(value).is_err())
        || b.iter()
            .any(|value| *value >= from_time && a.binary_search(value).is_err())
}

fn differs_at_or_after(
    days_a: &[u64],
    times_a: &[u32],
    days_b: &[u64],
    times_b: &[u32],
    day: usize,
    from_time: u32,
) -> bool {
    let fires_a = has_bit(days_a, day) && !times_a.is_empty();
    let fires_b = has_bit(days_b, day) && !times_b.is_empty();
    match (fires_a, fires_b) {
        (false, false) => false,
        (true, false) => times_a.iter().any(|value| *value >= from_time),
        (false, true) => times_b.iter().any(|value| *value >= from_time),
        (true, true) => symmetric_difference_has_at_or_after(times_a, times_b, from_time),
    }
}

fn cycle_day_of(seconds: i64) -> usize {
    let cycle = i64::try_from(CYCLE_DAYS).unwrap_or(146_097);
    let day = seconds.div_euclid(DAY_SECONDS).rem_euclid(cycle);
    usize::try_from(day).unwrap_or(0)
}

fn first_differing_day(
    days_a: &[u64],
    times_a: &[u32],
    days_b: &[u64],
    times_b: &[u32],
    from: i64,
) -> Option<u32> {
    let start = cycle_day_of(from);
    let from_time = u32::try_from(from.rem_euclid(DAY_SECONDS)).unwrap_or(0);
    for step in 0..=CYCLE_DAYS {
        let day = (start + step) % CYCLE_DAYS;
        let differs = if step == 0 {
            differs_at_or_after(days_a, times_a, days_b, times_b, day, from_time)
        } else {
            differs_on_day(days_a, times_a, days_b, times_b, day)
        };
        if differs {
            return u32::try_from(day).ok();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{AuditRelation, cycle_days, relate, time_set};
    use crate::model::{OCombine, ODom, ODow, OracleSchedule};

    const DEMO_NOW: i64 = 1_797_616_800;
    const DAY_2026_12_18: u32 = 20_805;
    const DAY_2026_12_19: u32 = 20_806;
    const DAY_2026_12_25: u32 = 20_812;

    fn schedule(
        seconds: Vec<u8>,
        minutes: Vec<u8>,
        hours: Vec<u8>,
        months: Vec<u8>,
        dom: Vec<ODom>,
        dow: Vec<ODow>,
        combine: OCombine,
    ) -> OracleSchedule {
        OracleSchedule {
            seconds,
            minutes,
            hours,
            months,
            dom,
            dow,
            combine,
            years: None,
            wildcard_class: false,
        }
    }

    fn day_schedule(
        months: Vec<u8>,
        dom: Vec<ODom>,
        dow: Vec<ODow>,
        combine: OCombine,
    ) -> OracleSchedule {
        schedule(vec![0], vec![0], vec![0], months, dom, dow, combine)
    }

    fn all_months() -> Vec<u8> {
        (1..=12).collect()
    }

    fn all_days() -> Vec<ODom> {
        (1..=31).map(ODom::Day).collect()
    }

    /// The cycle walk must reproduce the hand counts for leap days, Friday the 13th and weekdays.
    /// T-11-040
    #[test]
    fn t_11_040_cycle_days_match_the_hand_cycle_counts() {
        let leap_days = day_schedule(vec![2], vec![ODom::Day(29)], Vec::new(), OCombine::DomOnly);
        assert_eq!(super::popcount(&cycle_days(&leap_days)), 97);
        let friday_13th = day_schedule(
            all_months(),
            vec![ODom::Day(13)],
            vec![ODow::Day(5)],
            OCombine::And,
        );
        assert_eq!(super::popcount(&cycle_days(&friday_13th)), 688);
        let weekdays = day_schedule(
            all_months(),
            Vec::new(),
            (1..=5).map(ODow::Day).collect(),
            OCombine::DowOnly,
        );
        assert_eq!(super::popcount(&cycle_days(&weekdays)), 104_355);
        let leap_count = cycle_days(&leap_days);
        assert!(super::has_bit(&leap_count, 789));
        assert!(!super::has_bit(&leap_count, 788));
    }

    /// The time set must be the sorted, deduplicated product of hours, minutes and seconds.
    /// T-11-041
    #[test]
    fn t_11_041_time_set_enumerates_the_sorted_deduplicated_product() {
        let every_minute = schedule(
            vec![0],
            (0..=59).collect(),
            (0..=23).collect(),
            all_months(),
            vec![],
            vec![],
            OCombine::DomOnly,
        );
        let times = time_set(&every_minute);
        assert_eq!(times.len(), 1_440);
        assert_eq!(times.first().copied(), Some(0));
        assert_eq!(times.last().copied(), Some(23 * 3_600 + 59 * 60));
        assert!(times.windows(2).all(|pair| pair[0] < pair[1]));

        let with_seconds = schedule(
            vec![0, 30],
            vec![0, 45],
            vec![0, 12],
            all_months(),
            vec![],
            vec![],
            OCombine::DomOnly,
        );
        let times = time_set(&with_seconds);
        let expected: Vec<u32> = vec![0, 30, 2_700, 2_730, 43_200, 43_230, 45_900, 45_930];
        assert_eq!(times, expected);
    }

    /// An equal pair must audit with zero differences, including a duplicate-removal case.
    /// EC-ORA-021
    #[test]
    fn t_11_041_relate_audits_an_equal_weekday_pair() {
        let left = schedule(
            vec![0],
            vec![0],
            vec![9],
            all_months(),
            vec![],
            (1..=5).map(ODow::Day).collect(),
            OCombine::DowOnly,
        );
        let right = schedule(
            vec![0],
            vec![0],
            vec![9],
            all_months(),
            vec![],
            (1..=5).map(ODow::Day).collect(),
            OCombine::DowOnly,
        );
        let relation: AuditRelation = relate(&left, &right, DEMO_NOW);
        assert!(relation.equal);
        assert!(relation.a_subset_b);
        assert!(relation.b_subset_a);
        assert!(relation.overlap);
        assert_eq!(relation.firings_per_400y, (104_355, 104_355));
        assert_eq!(relation.differing_days, 0);
        assert_eq!(relation.first_differing_day, None);
    }

    /// A different time on the same days must name the next differing day after `from`.
    /// EC-ORA-022
    #[test]
    fn t_11_041_relate_names_the_next_differing_day_for_differing_times() {
        let left = schedule(
            vec![0],
            vec![0],
            vec![9],
            all_months(),
            all_days(),
            vec![],
            OCombine::DomOnly,
        );
        let right = schedule(
            vec![0],
            vec![0],
            vec![10],
            all_months(),
            all_days(),
            vec![],
            OCombine::DomOnly,
        );
        let relation = relate(&left, &right, DEMO_NOW);
        assert!(!relation.equal);
        assert_eq!(relation.firings_per_400y, (146_097, 146_097));
        assert_eq!(relation.differing_days, 146_097);
        assert_eq!(relation.first_differing_day, Some(DAY_2026_12_19));
        let before = relate(&left, &right, DEMO_NOW - 10 * 3_600);
        assert_eq!(before.first_differing_day, Some(DAY_2026_12_18));
    }

    /// A rare count must be the product of the day count and the time count.
    /// EC-ORA-022
    #[test]
    fn t_11_041_relate_counts_feb29_or_monday() {
        let feb29_or_monday = schedule(
            vec![0],
            vec![0],
            vec![0],
            vec![2],
            vec![ODom::Day(29)],
            vec![ODow::Day(1)],
            OCombine::Or,
        );
        let empty = schedule(
            vec![0],
            vec![0],
            vec![0],
            all_months(),
            vec![],
            vec![],
            OCombine::DomOnly,
        );
        let relation = relate(&feb29_or_monday, &empty, DEMO_NOW);
        assert_eq!(relation.firings_per_400y, (1_697, 0));
        assert!(!relation.equal);
        assert!(!relation.a_subset_b);
        assert!(!relation.overlap);
    }

    /// A not-equal pair must report the first differing day at or after the demo clock.
    #[test]
    fn t_11_041_relate_finds_the_first_differing_day_of_the_witness_pair() {
        let friday_or_15th = schedule(
            vec![0],
            vec![0],
            vec![9],
            all_months(),
            vec![ODom::Day(1), ODom::Day(15)],
            vec![ODow::Day(5)],
            OCombine::Or,
        );
        let first_and_15th = schedule(
            vec![0],
            vec![0],
            vec![9],
            all_months(),
            vec![ODom::Day(1), ODom::Day(15)],
            vec![],
            OCombine::DomOnly,
        );
        let relation = relate(&friday_or_15th, &first_and_15th, DEMO_NOW);
        assert!(!relation.equal);
        assert_eq!(relation.first_differing_day, Some(DAY_2026_12_25));
    }
}
