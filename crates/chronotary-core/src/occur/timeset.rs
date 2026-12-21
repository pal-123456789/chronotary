//! Time-of-day sets: the product form and the general 86,400-bit form.

use crate::ir::{Bits24, Bits60};

const SECONDS_PER_DAY: u32 = 86_400;
const SECONDS_PER_HOUR: u32 = 3_600;
const SECONDS_PER_MINUTE: u32 = 60;
const WORDS: usize = 1_350;

/// The firing seconds of one local day as hours x minutes x seconds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TimeSet {
    /// Allowed hours, 0 through 23.
    pub hours: Bits24,
    /// Allowed minutes, 0 through 59.
    pub minutes: Bits60,
    /// Allowed seconds, 0 through 59.
    pub seconds: Bits60,
}

impl TimeSet {
    /// The first matching second of the day at or after `sod`.
    pub fn next_tod_at_or_after(&self, sod: u32) -> Option<u32> {
        // WHY: with every set non-empty the loop below ends in a few steps; an empty set
        // would walk every minute of the day first (and Kani could not bound it).
        if sod >= SECONDS_PER_DAY || self.has_empty_set() {
            return None;
        }
        let mut hour = u8::try_from(sod.checked_div(SECONDS_PER_HOUR)?).ok()?;
        let mut minute =
            u8::try_from(sod.checked_div(SECONDS_PER_MINUTE)?.checked_rem(60)?).ok()?;
        let mut second = u8::try_from(sod.checked_rem(SECONDS_PER_MINUTE)?).ok()?;
        loop {
            let next_hour = self.hours.next_at_or_after(hour)?;
            if next_hour > hour {
                hour = next_hour;
                minute = 0;
                second = 0;
            }
            let Some(next_minute) = self.minutes.next_at_or_after(minute) else {
                hour = hour.checked_add(1)?;
                minute = 0;
                second = 0;
                continue;
            };
            if next_minute > minute {
                minute = next_minute;
                second = 0;
            }
            let Some(next_second) = self.seconds.next_at_or_after(second) else {
                let next = minute.checked_add(1)?;
                if next >= 60 {
                    hour = hour.checked_add(1)?;
                    minute = 0;
                } else {
                    minute = next;
                }
                second = 0;
                continue;
            };
            return seconds_of_day(hour, minute, next_second);
        }
    }

    /// The last matching second of the day at or before `sod`.
    pub fn prev_tod_at_or_before(&self, sod: u32) -> Option<u32> {
        // WHY: with every set non-empty the loop below ends in a few steps; an empty set
        // would walk every minute of the day first (and Kani could not bound it).
        if sod >= SECONDS_PER_DAY || self.has_empty_set() {
            return None;
        }
        let mut hour = u8::try_from(sod.checked_div(SECONDS_PER_HOUR)?).ok()?;
        let mut minute =
            u8::try_from(sod.checked_div(SECONDS_PER_MINUTE)?.checked_rem(60)?).ok()?;
        let mut second = u8::try_from(sod.checked_rem(SECONDS_PER_MINUTE)?).ok()?;
        loop {
            let previous_hour = self.hours.prev_at_or_before(hour)?;
            if previous_hour < hour {
                hour = previous_hour;
                minute = 59;
                second = 59;
            }
            let Some(previous_minute) = self.minutes.prev_at_or_before(minute) else {
                hour = hour.checked_sub(1)?;
                minute = 59;
                second = 59;
                continue;
            };
            if previous_minute < minute {
                minute = previous_minute;
                second = 59;
            }
            let Some(previous_second) = self.seconds.prev_at_or_before(second) else {
                if minute == 0 {
                    hour = hour.checked_sub(1)?;
                    minute = 59;
                } else {
                    minute = minute.checked_sub(1)?;
                }
                second = 59;
                continue;
            };
            return seconds_of_day(hour, minute, previous_second);
        }
    }

    fn has_empty_set(&self) -> bool {
        self.hours.is_empty() || self.minutes.is_empty() || self.seconds.is_empty()
    }

    /// The first matching second of the day.
    pub fn first(&self) -> Option<u32> {
        self.next_tod_at_or_after(0)
    }

    /// The last matching second of the day.
    pub fn last(&self) -> Option<u32> {
        self.prev_tod_at_or_before(SECONDS_PER_DAY.checked_sub(1)?)
    }

    /// The number of matching seconds in one full local day.
    pub fn count_per_day(&self) -> u32 {
        self.hours
            .count()
            .saturating_mul(self.minutes.count())
            .saturating_mul(self.seconds.count())
    }

    /// The number of matching seconds of the day inside `[lo, hi)`.
    pub fn count_in(&self, lo: u32, hi: u32) -> u32 {
        if lo >= hi || lo >= SECONDS_PER_DAY {
            return 0;
        }
        let hi = hi.min(SECONDS_PER_DAY);
        let minute_count = self.minutes.count();
        let second_count = self.seconds.count();
        let mut total = 0u32;
        for hour in self.hours.iter() {
            let hour_start = u32::from(hour).saturating_mul(SECONDS_PER_HOUR);
            let hour_end = hour_start.saturating_add(SECONDS_PER_HOUR);
            if hour_end <= lo || hour_start >= hi {
                continue;
            }
            if hour_start >= lo && hour_end <= hi {
                total = total.saturating_add(minute_count.saturating_mul(second_count));
                continue;
            }
            for minute in self.minutes.iter() {
                let minute_start =
                    hour_start.saturating_add(u32::from(minute).saturating_mul(SECONDS_PER_MINUTE));
                let minute_end = minute_start.saturating_add(SECONDS_PER_MINUTE);
                if minute_end <= lo || minute_start >= hi {
                    continue;
                }
                if minute_start >= lo && minute_end <= hi {
                    total = total.saturating_add(second_count);
                    continue;
                }
                for second in self.seconds.iter() {
                    let sod = minute_start.saturating_add(u32::from(second));
                    if sod >= lo && sod < hi {
                        total = total.saturating_add(1);
                    }
                }
            }
        }
        total
    }

    /// Whether second `sod` of the day is in the set.
    pub(crate) fn contains_tod(&self, sod: u32) -> bool {
        if sod >= SECONDS_PER_DAY {
            return false;
        }
        let hour = u8::try_from(sod.checked_div(SECONDS_PER_HOUR).unwrap_or(0)).unwrap_or(255);
        let minute = u8::try_from(
            sod.checked_div(SECONDS_PER_MINUTE)
                .and_then(|value| value.checked_rem(60))
                .unwrap_or(0),
        )
        .unwrap_or(255);
        let second = u8::try_from(sod.checked_rem(SECONDS_PER_MINUTE).unwrap_or(0)).unwrap_or(255);
        self.hours.contains(hour) && self.minutes.contains(minute) && self.seconds.contains(second)
    }

    /// Every matching second of the day in ascending order.
    pub(crate) fn tods(&self) -> impl Iterator<Item = u32> {
        let hours = self.hours;
        let minutes = self.minutes;
        let seconds = self.seconds;
        hours.iter().flat_map(move |hour| {
            let hour = u32::from(hour).saturating_mul(SECONDS_PER_HOUR);
            minutes.iter().flat_map(move |minute| {
                let base =
                    hour.saturating_add(u32::from(minute).saturating_mul(SECONDS_PER_MINUTE));
                seconds
                    .iter()
                    .map(move |second| base.saturating_add(u32::from(second)))
            })
        })
    }
}

fn seconds_of_day(hour: u8, minute: u8, second: u8) -> Option<u32> {
    u32::from(hour)
        .checked_mul(SECONDS_PER_HOUR)?
        .checked_add(u32::from(minute).checked_mul(SECONDS_PER_MINUTE)?)?
        .checked_add(u32::from(second))
}

/// An arbitrary set of seconds of the day, for sets that need not be a product.
#[derive(Clone, PartialEq, Eq)]
pub struct SodSet(Box<[u64; WORDS]>);

impl SodSet {
    /// The empty set.
    pub fn empty() -> Self {
        Self(Box::new([0u64; WORDS]))
    }

    /// The set of every second in `times`.
    pub fn from_times(times: &TimeSet) -> Self {
        let mut set = Self::empty();
        for sod in times.tods() {
            set.insert(sod);
        }
        set
    }

    /// Add one second of the day; values at or beyond 86,400 are ignored.
    pub fn insert(&mut self, sod: u32) {
        if sod >= SECONDS_PER_DAY {
            return;
        }
        let word = usize::try_from(sod.checked_div(64).unwrap_or(0)).unwrap_or(0);
        let bit = sod.checked_rem(64).unwrap_or(0);
        if let Some(slot) = self.0.get_mut(word) {
            *slot |= 1u64.checked_shl(bit).unwrap_or(0);
        }
    }

    /// The intersection of two sets.
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left & right)
    }

    /// The union of two sets.
    #[must_use]
    pub fn or(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left | right)
    }

    /// The seconds in exactly one of the two sets.
    #[must_use]
    pub fn xor(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left ^ right)
    }

    /// The seconds in this set that are not in `other`.
    #[must_use]
    pub fn and_not(&self, other: &Self) -> Self {
        self.combine(other, |left, right| left & !right)
    }

    fn combine(&self, other: &Self, op: fn(u64, u64) -> u64) -> Self {
        let words = Box::new(std::array::from_fn(|index| {
            let left = self.0.get(index).copied().unwrap_or(0);
            let right = other.0.get(index).copied().unwrap_or(0);
            op(left, right)
        }));
        Self(words)
    }

    /// Whether no second is set.
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    /// The number of seconds in the set.
    pub fn count(&self) -> u32 {
        self.0
            .iter()
            .fold(0u32, |total, word| total.saturating_add(word.count_ones()))
    }

    /// The first set second at or after `sod`.
    pub fn first_at_or_after(&self, sod: u32) -> Option<u32> {
        if sod >= SECONDS_PER_DAY {
            return None;
        }
        let mut word_index = usize::try_from(sod.checked_div(64)?).ok()?;
        let mut bit = sod.checked_rem(64)?;
        while word_index < WORDS {
            let slot = *self.0.get(word_index)?;
            let value = slot & u64::MAX.checked_shl(bit).unwrap_or(0);
            if value != 0 {
                let offset = value.trailing_zeros();
                let index = u32::try_from(word_index)
                    .ok()?
                    .checked_mul(64)?
                    .checked_add(offset)?;
                return (index < SECONDS_PER_DAY).then_some(index);
            }
            word_index = word_index.checked_add(1)?;
            bit = 0;
        }
        None
    }

    /// The product timeset this set equals, if any.
    pub fn as_product(&self) -> Option<TimeSet> {
        let mut hours = Bits24::empty();
        let mut minutes = Bits60::empty();
        let mut seconds = Bits60::empty();
        for sod in 0..SECONDS_PER_DAY {
            if !self.contains(sod) {
                continue;
            }
            let hour = u8::try_from(sod.checked_div(SECONDS_PER_HOUR)?).ok()?;
            let minute =
                u8::try_from(sod.checked_div(SECONDS_PER_MINUTE)?.checked_rem(60)?).ok()?;
            let second = u8::try_from(sod.checked_rem(SECONDS_PER_MINUTE)?).ok()?;
            hours.insert(hour).ok()?;
            minutes.insert(minute).ok()?;
            seconds.insert(second).ok()?;
        }
        let times = TimeSet {
            hours,
            minutes,
            seconds,
        };
        (times.count_per_day() == self.count()).then_some(times)
    }

    fn contains(&self, sod: u32) -> bool {
        if sod >= SECONDS_PER_DAY {
            return false;
        }
        let word = usize::try_from(sod.checked_div(64).unwrap_or(0)).unwrap_or(0);
        let bit = sod.checked_rem(64).unwrap_or(0);
        self.0
            .get(word)
            .is_some_and(|value| value.checked_shr(bit).unwrap_or(0) & 1 == 1)
    }
}

// Test ids covered here: T-09-031 (timeset subset).
#[cfg(test)]
mod tests {
    use super::*;

    fn bits60(values: &[u8]) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            bits.insert(*value).expect("minute or second fits");
        }
        bits
    }

    fn bits24(values: &[u8]) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            bits.insert(*value).expect("hour fits");
        }
        bits
    }

    fn timeset(hours: &[u8], minutes: &[u8], seconds: &[u8]) -> TimeSet {
        TimeSet {
            hours: bits24(hours),
            minutes: bits60(minutes),
            seconds: bits60(seconds),
        }
    }

    #[test]
    fn field_jumping_finds_the_next_and_previous_matching_second() {
        let set = timeset(&[1, 3], &[5, 10], &[7, 8]);
        assert_eq!(set.first(), Some(3_907));
        assert_eq!(set.last(), Some(11_408));
        let first = set.first().expect("set is not empty");
        assert_eq!(set.next_tod_at_or_after(first), Some(first));
        assert_eq!(set.next_tod_at_or_after(first + 1), Some(first + 1));
        assert_eq!(set.next_tod_at_or_after(first + 2), Some(4_207));
        assert_eq!(set.prev_tod_at_or_before(first), Some(first));
        assert_eq!(set.prev_tod_at_or_before(first - 1), None);
        assert_eq!(set.next_tod_at_or_after(86_400), None);
        assert_eq!(set.prev_tod_at_or_before(86_400), None);
        assert_eq!(set.count_per_day(), 8);
    }

    #[test]
    fn count_in_matches_a_linear_scan_of_the_product() {
        let set = timeset(&[0, 1, 23], &[0, 15, 59], &[0, 30, 59]);
        for lo in [0u32, 1, 60, 3_599, 3_600, 86_399, 86_400] {
            for hi in [0u32, 1, 61, 3_600, 3_601, 86_400, 86_500] {
                let expected = u32::try_from(
                    (lo.min(86_400)..hi.min(86_400))
                        .filter(|sod| set.contains_tod(*sod))
                        .count(),
                )
                .expect("count fits in u32");
                assert_eq!(set.count_in(lo, hi), expected, "lo={lo} hi={hi}");
            }
        }
    }

    #[test]
    fn contains_tod_matches_next_tod() {
        let set = timeset(&[5], &[0, 30], &[10]);
        for sod in [0u32, 5 * 3_600 + 10, 5 * 3_600 + 30 * 60 + 10, 86_399] {
            assert_eq!(
                set.contains_tod(sod),
                set.next_tod_at_or_after(sod) == Some(sod)
            );
        }
    }

    #[test]
    fn sod_set_algebra_matches_plain_membership() {
        let mut left = SodSet::empty();
        for sod in [0u32, 5, 63, 64, 86_399] {
            left.insert(sod);
        }
        let mut right = SodSet::empty();
        for sod in [5u32, 63, 65, 86_399] {
            right.insert(sod);
        }
        let members = |set: &SodSet| -> Vec<u32> {
            (0..86_400)
                .filter(|sod| set.first_at_or_after(*sod) == Some(*sod))
                .collect()
        };
        assert_eq!(members(&left), vec![0, 5, 63, 64, 86_399]);
        assert_eq!(members(&left.and(&right)), vec![5, 63, 86_399]);
        assert_eq!(members(&left.or(&right)), vec![0, 5, 63, 64, 65, 86_399]);
        assert_eq!(members(&left.xor(&right)), vec![0, 64, 65]);
        assert_eq!(members(&left.and_not(&right)), vec![0, 64]);
        assert_eq!(left.count(), 5);
        assert!(!left.is_empty());
        assert!(SodSet::empty().is_empty());
        assert_eq!(SodSet::empty().first_at_or_after(0), None);
        left.insert(86_400);
        assert_eq!(left.count(), 5);
    }

    #[test]
    fn sod_set_round_trips_a_product_timeset() {
        let set = timeset(&[1, 2], &[3, 4], &[5, 6]);
        let sod = SodSet::from_times(&set);
        assert_eq!(sod.count(), 8);
        assert_eq!(sod.as_product(), Some(set));
        let mut not_product = SodSet::empty();
        not_product.insert(0);
        not_product.insert(1);
        assert_eq!(not_product.as_product(), Some(timeset(&[0], &[0], &[0, 1])));
        let mut missing = SodSet::from_times(&set);
        missing = missing.and_not(&SodSet::from_times(&timeset(&[1], &[3], &[5])));
        assert_eq!(missing.as_product(), None);
    }

    /// OD-04.E11: the last second of a full day is found, and no later second exists.
    #[test]
    fn t_04_111_kani_edge_last_second_is_found_only_when_present() {
        let full = TimeSet {
            hours: Bits24::full(),
            minutes: Bits60::full(),
            seconds: Bits60::full(),
        };
        assert_eq!(full.next_tod_at_or_after(86_399), Some(86_399));
        let mut seconds = Bits60::empty();
        seconds.insert(0).expect("second zero is valid");
        let at_midnight_only = TimeSet {
            hours: Bits24::full(),
            minutes: Bits60::full(),
            seconds,
        };
        assert_eq!(at_midnight_only.next_tod_at_or_after(86_399), None);
    }
}
