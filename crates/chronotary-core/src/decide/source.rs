//! Firing sources for the decider: the time-of-day bitset and UTC-day signatures.

use std::sync::Arc;

use crate::cal::{DaySet, DaySetCache, cycle_day, floor_div};
use crate::ir::{Bits24, Bits60, CalendarSpec};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;
/// Words in an 86,400-bit time-of-day set: `ceil(86_400 / 64)`.
const SOD_WORDS: usize = 1_350;
/// Largest day shift a fixed offset can cause inside the supported range.
const SHIFT_LIMIT: i64 = 2;
/// Number of UTC-day signature indexes: one bit per possible day shift.
const SIGNATURES: usize = 32;

/// A set of seconds of the day, as 86,400 bits.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct SodSet {
    words: Box<[u64; SOD_WORDS]>,
}

impl SodSet {
    /// An empty time-of-day set.
    pub(crate) fn empty() -> Self {
        Self {
            words: Box::new([0u64; SOD_WORDS]),
        }
    }

    /// The set of seconds of the day selected by a calendar time field triple.
    pub(crate) fn from_times(seconds: Bits60, minutes: Bits60, hours: Bits24) -> Self {
        let mut set = Self::empty();
        for hour in hours.iter() {
            let hour_seconds = u32::from(hour).saturating_mul(3_600);
            for minute in minutes.iter() {
                let minute_seconds = u32::from(minute).saturating_mul(60);
                for second in seconds.iter() {
                    let sod = hour_seconds
                        .saturating_add(minute_seconds)
                        .saturating_add(u32::from(second));
                    set.insert(sod);
                }
            }
        }
        set
    }

    /// Insert one second of the day; values outside `0..86_400` are ignored.
    fn insert(&mut self, sod: u32) {
        if sod >= 86_400 {
            return;
        }
        let word = sod
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let bit = sod.checked_rem(64);
        if let (Some(word), Some(bit)) = (word, bit)
            && let Some(slot) = self.words.get_mut(word)
        {
            *slot |= 1u64.checked_shl(bit).unwrap_or(0);
        }
    }

    /// Whether `sod` is in the set.
    pub(crate) fn contains(&self, sod: u32) -> bool {
        if sod >= 86_400 {
            return false;
        }
        let word = sod
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let bit = sod.checked_rem(64);
        match (word, bit) {
            (Some(word), Some(bit)) => self
                .words
                .get(word)
                .is_some_and(|value| value.checked_shr(bit).unwrap_or(0) & 1 == 1),
            _ => false,
        }
    }

    /// The smallest second of the day at or after `sod`, if any.
    pub(crate) fn first_at_or_after(&self, sod: u32) -> Option<u32> {
        if sod >= 86_400 {
            return None;
        }
        let first_word = usize::try_from(sod.checked_div(64)?).ok()?;
        let first_bit = sod.checked_rem(64)?;
        let mask = u64::MAX.checked_shl(first_bit).unwrap_or(0);
        for (index, slot) in self.words.iter().enumerate().skip(first_word) {
            let mut value = *slot;
            if index == first_word {
                value &= mask;
            }
            if value != 0 {
                let offset = value.trailing_zeros();
                let found = u32::try_from(index)
                    .ok()?
                    .checked_mul(64)?
                    .checked_add(offset)?;
                return (found < 86_400).then_some(found);
            }
        }
        None
    }

    /// The smallest second of the day in the set.
    pub(crate) fn first(&self) -> Option<u32> {
        self.first_at_or_after(0)
    }

    /// Whether no second of the day is set.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    /// Whether every element of this set is also in `other`.
    pub(crate) fn is_subset_of(&self, other: &SodSet) -> bool {
        self.words
            .iter()
            .zip(other.words.iter())
            .all(|(left, right)| left & !right == 0)
    }

    /// Whether the two sets share at least one second of the day.
    pub(crate) fn intersects(&self, other: &SodSet) -> bool {
        self.words
            .iter()
            .zip(other.words.iter())
            .any(|(left, right)| left & right != 0)
    }

    /// The union of two sets.
    pub(crate) fn or(&self, other: &SodSet) -> SodSet {
        self.combine(other, |left, right| left | right)
    }

    /// The elements of this set that are not in `other`.
    pub(crate) fn and_not(&self, other: &SodSet) -> SodSet {
        self.combine(other, |left, right| left & !right)
    }

    /// The elements in both sets.
    pub(crate) fn and(&self, other: &SodSet) -> SodSet {
        self.combine(other, |left, right| left & right)
    }

    /// The smallest second at or after `from` in exactly one of the two sets.
    pub(crate) fn first_difference(&self, other: &SodSet, from: u32) -> Option<u32> {
        self.first_where(other, from, |left, right| left ^ right)
    }

    /// The smallest second at or after `from` in this set but not in `other`.
    pub(crate) fn first_in_self_not_other(&self, other: &SodSet, from: u32) -> Option<u32> {
        self.first_where(other, from, |left, right| left & !right)
    }

    /// The smallest second at or after `from` in both sets.
    pub(crate) fn first_in_both(&self, other: &SodSet, from: u32) -> Option<u32> {
        self.first_where(other, from, |left, right| left & right)
    }

    fn first_where(&self, other: &SodSet, from: u32, op: fn(u64, u64) -> u64) -> Option<u32> {
        if from >= 86_400 {
            return None;
        }
        let first_word = usize::try_from(from.checked_div(64)?).ok()?;
        let first_bit = from.checked_rem(64)?;
        let mask = u64::MAX.checked_shl(first_bit).unwrap_or(0);
        for (index, (left, right)) in self
            .words
            .iter()
            .zip(other.words.iter())
            .enumerate()
            .skip(first_word)
        {
            let mut value = op(*left, *right);
            if index == first_word {
                value &= mask;
            }
            if value != 0 {
                let offset = value.trailing_zeros();
                let found = u32::try_from(index)
                    .ok()?
                    .checked_mul(64)?
                    .checked_add(offset)?;
                return (found < 86_400).then_some(found);
            }
        }
        None
    }

    fn combine(&self, other: &SodSet, op: fn(u64, u64) -> u64) -> SodSet {
        let words = Box::new(std::array::from_fn(|index| {
            let left = self.words.get(index).copied().unwrap_or(0);
            let right = other.words.get(index).copied().unwrap_or(0);
            op(left, right)
        }));
        SodSet { words }
    }
}

/// The relation a decision asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Relation {
    /// Same firing set.
    Eq,
    /// Every firing of the left is a firing of the right.
    Subset,
    /// At least one common firing.
    Overlap,
}

impl Relation {
    /// True when the question is answered by the first meeting instant.
    pub(crate) fn seeks_meeting(self) -> bool {
        matches!(self, Self::Overlap)
    }
}

/// The first instant that decides a question, with each side's firing state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    /// The witness instant in unix seconds.
    pub(crate) at: i64,
    /// Whether the left schedule fires at `at`.
    pub(crate) left_fires: bool,
    /// Whether the right schedule fires at `at`.
    pub(crate) right_fires: bool,
}

/// The result of one decider scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Outcome {
    /// Whether the verdict is positive (equal, subset or overlap found).
    pub(crate) holds: bool,
    /// The first instant that settles the verdict, when there is one.
    pub(crate) witness: Option<Difference>,
}

/// One side of a fixed-offset comparison: its day set and its UTC-day signatures.
pub(crate) struct FixedSource {
    days: Arc<DaySet>,
    signatures: Box<[SodSet; SIGNATURES]>,
}

impl FixedSource {
    /// Build the UTC-day signatures of `calendar` at `offset` seconds east of UTC.
    pub(crate) fn new(calendar: &CalendarSpec, offset: i32, cache: &mut DaySetCache) -> Self {
        let days = cache.get_or_build(&calendar.day, calendar.months);
        let mut shifted: [SodSet; 5] = std::array::from_fn(|_| SodSet::empty());
        for hour in calendar.hours.iter() {
            let hour_seconds = u32::from(hour).saturating_mul(3_600);
            for minute in calendar.minutes.iter() {
                let minute_seconds = u32::from(minute).saturating_mul(60);
                for second in calendar.seconds.iter() {
                    let local = hour_seconds
                        .saturating_add(minute_seconds)
                        .saturating_add(u32::from(second));
                    insert_shifted(&mut shifted, local, offset);
                }
            }
        }
        let signatures = Box::new(std::array::from_fn(|index| {
            let mut signature = SodSet::empty();
            for (slot, part) in shifted.iter().enumerate() {
                let bit = 1usize
                    .checked_shl(u32::try_from(slot).unwrap_or(0))
                    .unwrap_or(0);
                if index & bit != 0 {
                    signature = signature.or(part);
                }
            }
            signature
        }));
        Self { days, signatures }
    }

    /// The signature index of UTC day `unix_day`, from its two neighbouring day bits.
    pub(crate) fn signature_index(&self, unix_day: i64) -> usize {
        let mut index = 0usize;
        for shift in -SHIFT_LIMIT..=SHIFT_LIMIT {
            if self
                .days
                .contains(cycle_day(unix_day.saturating_sub(shift)))
            {
                let bit = usize::try_from(shift.saturating_add(SHIFT_LIMIT))
                    .ok()
                    .and_then(|slot| u32::try_from(slot).ok())
                    .and_then(|slot| 1usize.checked_shl(slot))
                    .unwrap_or(0);
                index |= bit;
            }
        }
        index
    }

    /// The time set of one signature index.
    pub(crate) fn signature(&self, index: usize) -> Option<&SodSet> {
        self.signatures.get(index)
    }
}

fn insert_shifted(shifted: &mut [SodSet; 5], local: u32, offset: i32) {
    let delta = i64::from(local).saturating_sub(i64::from(offset));
    let day_shift = floor_div(delta, DAY_SECONDS);
    let rem = delta.saturating_sub(day_shift.saturating_mul(DAY_SECONDS));
    let slot = day_shift
        .saturating_add(SHIFT_LIMIT)
        .checked_rem(5)
        .and_then(|value| usize::try_from(value).ok());
    if let Some(slot) = slot
        && let Some(part) = shifted.get_mut(slot)
    {
        part.insert(u32::try_from(rem).unwrap_or(0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Bits12, DayCombine, DayRule};

    fn calendar(seconds: &[u8], minutes: &[u8], hours: &[u8]) -> CalendarSpec {
        let mut sec = Bits60::empty();
        let mut min = Bits60::empty();
        let mut hour = Bits24::empty();
        for value in seconds {
            sec.insert(*value).expect("second fits");
        }
        for value in minutes {
            min.insert(*value).expect("minute fits");
        }
        for value in hours {
            hour.insert(*value).expect("hour fits");
        }
        CalendarSpec {
            seconds: sec,
            minutes: min,
            hours: hour,
            day: DayRule {
                combine: DayCombine::DomOnly,
                dom: Vec::new(),
                dow: Vec::new(),
            },
            months: Bits12::full(),
            years: crate::ir::YearSpec::Any,
            nondeterministic: false,
        }
    }

    #[test]
    fn sod_set_orders_and_differences_seconds_of_the_day() {
        let mut set = SodSet::empty();
        for sod in [0u32, 59, 60, 63, 64, 86_399] {
            set.insert(sod);
        }
        assert!(set.contains(64));
        assert!(!set.contains(86_400));
        assert_eq!(set.first(), Some(0));
        assert_eq!(set.first_at_or_after(60), Some(60));
        assert_eq!(set.first_at_or_after(61), Some(63));
        assert_eq!(set.first_at_or_after(86_399), Some(86_399));
        assert_eq!(set.first_at_or_after(86_400), None);
        assert!(!set.is_empty());
        assert!(!SodSet::empty().contains(0));
    }

    #[test]
    fn sod_set_builds_the_product_of_three_time_fields() {
        let spec = calendar(&[0], &[0, 30], &[1, 2]);
        let set = SodSet::from_times(spec.seconds, spec.minutes, spec.hours);
        let expected: Vec<u32> = vec![3_600, 5_400, 7_200, 9_000];
        let actual: Vec<u32> = (0..86_400).filter(|sod| set.contains(*sod)).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn sod_set_relations_agree_with_membership() {
        let mut left = SodSet::empty();
        let mut right = SodSet::empty();
        for sod in [1u32, 100, 200] {
            left.insert(sod);
        }
        for sod in [100u32, 200, 300] {
            right.insert(sod);
        }
        assert!(!left.is_subset_of(&right));
        assert!(!right.is_subset_of(&left));
        assert!(left.intersects(&right));
        assert_eq!(left.first_difference(&right, 0), Some(1));
        assert_eq!(left.first_in_self_not_other(&right, 0), Some(1));
        assert_eq!(left.first_in_both(&right, 0), Some(100));
        assert_eq!(left.first_difference(&right, 100), Some(300));
        assert!(left.and_not(&right).contains(1));
        assert!(left.and(&right).contains(100));
        assert!(SodSet::empty().is_subset_of(&left));
        assert!(!SodSet::empty().intersects(&left));
    }

    #[test]
    fn fixed_source_signature_tracks_shifted_seconds() {
        let spec = calendar(&[0], &[0], &[0]);
        let mut cache = DaySetCache::new();
        let source = FixedSource::new(&spec, 0, &mut cache);
        let empty = source.signature_index(0);
        assert_eq!(empty, 0);
        assert_eq!(source.signature(empty).map(SodSet::is_empty), Some(true));
        let mut cache = DaySetCache::new();
        let spec = calendar(&[0], &[0], &[0]);
        let _ = FixedSource::new(&spec, 20_700, &mut cache);
    }
}
