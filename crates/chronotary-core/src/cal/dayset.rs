//! The 146,097-bit `DaySet`, its cache and finite-span day lists.

use std::sync::Arc;

use super::civil::{days_from_civil, month_len, weekday_iso};
use super::cycle::{self, CYCLE_DAYS, MonthInfo};
use super::dayrule::month_mask;
use crate::ir::canon::day_key;
use crate::ir::{Bits12, CanonicalKey, DayRule};

/// WHY: 2283 words = ceil(146097/64); the 15 spare bits stay zero (EC-CAL-024) so `count()` is exact.
const WORDS: usize = 2_283;
/// Valid bits in the last word: `146_097 - 2_282 * 64`.
const PAYLOAD_BITS: u32 = 49;
const CACHE_CAPACITY: usize = 8;

/// A 146,097-bit calendar: bit `d` is set when cycle day `d` fires.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct DaySet {
    words: Box<[u64; WORDS]>,
}

impl DaySet {
    /// Build the set of cycle days on which `rule` matches inside the selected `months`.
    pub(crate) fn build(rule: &DayRule, months: Bits12) -> Self {
        let mut words = Box::new([0u64; WORDS]);
        for info in cycle::months() {
            if !months.contains(info.month) {
                continue;
            }
            let mask = month_mask(rule, info);
            if mask != 0 {
                place_mask(&mut words, info.start, mask);
            }
        }
        let set = Self { words };
        debug_assert!(set.spare_bits_are_zero());
        set
    }

    /// Whether cycle day `cycle_day` fires.
    pub(crate) fn contains(&self, cycle_day: u32) -> bool {
        if cycle_day >= CYCLE_DAYS {
            return false;
        }
        let word = cycle_day
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let bit = cycle_day.checked_rem(64);
        match (word, bit) {
            (Some(word), Some(bit)) => self
                .words
                .get(word)
                .is_some_and(|value| value.checked_shr(bit).unwrap_or(0) & 1 == 1),
            _ => false,
        }
    }

    /// The first firing cycle day at or after `cycle_day`, wrapping once around the cycle.
    pub(crate) fn next_set_at_or_after(&self, cycle_day: u32) -> Option<u32> {
        if cycle_day >= CYCLE_DAYS {
            return None;
        }
        let word = usize::try_from(cycle_day.checked_div(64)?).ok()?;
        let bit = cycle_day.checked_rem(64)?;
        let at_or_above = !low_bits(bit);
        if let Some(found) = self.scan_set(word, WORDS, at_or_above, u64::MAX) {
            return Some(found);
        }
        let below = low_bits(bit);
        self.scan_set(0, word.saturating_add(1).min(WORDS), u64::MAX, below)
    }

    /// The last firing cycle day at or before `cycle_day`, wrapping once around the cycle.
    pub(crate) fn prev_set_at_or_before(&self, cycle_day: u32) -> Option<u32> {
        if cycle_day >= CYCLE_DAYS {
            return None;
        }
        let word = usize::try_from(cycle_day.checked_div(64)?).ok()?;
        let bit = cycle_day.checked_rem(64)?;
        let at_or_below = low_bits(bit.saturating_add(1));
        if let Some(found) = self.scan_set_rev(0, word.saturating_add(1), u64::MAX, at_or_below) {
            return Some(found);
        }
        let above = !low_bits(bit.saturating_add(1));
        self.scan_set_rev(word, WORDS, above, u64::MAX)
    }

    /// The number of firing days per 400 years.
    pub(crate) fn count(&self) -> u32 {
        self.words
            .iter()
            .fold(0u32, |total, word| total.saturating_add(word.count_ones()))
    }

    /// The first cycle day at or after `from` whose membership differs between the two sets.
    pub(crate) fn first_difference(&self, other: &DaySet, from: u32) -> Option<u32> {
        if from >= CYCLE_DAYS {
            return None;
        }
        let word = usize::try_from(from.checked_div(64)?).ok()?;
        let bit = from.checked_rem(64)?;
        let mask = !low_bits(bit);
        for (word_index, (left, right)) in self
            .words
            .iter()
            .zip(other.words.iter())
            .enumerate()
            .skip(word)
        {
            let mut value = left ^ right;
            if word_index == word {
                value &= mask;
            }
            if value != 0 {
                let index = index_of(word_index, value.trailing_zeros())?;
                if index < CYCLE_DAYS {
                    return Some(index);
                }
            }
        }
        None
    }

    /// The intersection of two sets.
    pub(crate) fn and(&self, other: &DaySet) -> DaySet {
        self.combine(other, |left, right| left & right)
    }

    /// The union of two sets.
    pub(crate) fn or(&self, other: &DaySet) -> DaySet {
        self.combine(other, |left, right| left | right)
    }

    /// The days in this set that are not in `other`.
    pub(crate) fn and_not(&self, other: &DaySet) -> DaySet {
        self.combine(other, |left, right| left & !right)
    }

    /// The set with every firing day moved forward by `days` (negative moves it back).
    pub(crate) fn shifted(&self, days: i64) -> DaySet {
        let shift = days.rem_euclid(i64::from(CYCLE_DAYS));
        let mut words = Box::new([0u64; WORDS]);
        for day in 0..CYCLE_DAYS {
            if !self.contains(day) {
                continue;
            }
            let moved = i64::from(day)
                .saturating_add(shift)
                .rem_euclid(i64::from(CYCLE_DAYS));
            let Ok(moved) = u32::try_from(moved) else {
                continue;
            };
            let word = moved
                .checked_div(64)
                .and_then(|value| usize::try_from(value).ok());
            let bit = moved.checked_rem(64);
            if let (Some(word), Some(bit)) = (word, bit)
                && let Some(slot) = words.get_mut(word)
            {
                *slot |= 1u64.checked_shl(bit).unwrap_or(0);
            }
        }
        DaySet { words }
    }

    /// The days in exactly one of the two sets.
    pub(crate) fn xor(&self, other: &DaySet) -> DaySet {
        self.combine(other, |left, right| left ^ right)
    }

    /// The number of firing days in `[lo, hi)`; bounds outside the cycle are clamped.
    pub(crate) fn count_range(&self, lo: u32, hi: u32) -> u32 {
        let lo = lo.min(CYCLE_DAYS);
        let hi = hi.min(CYCLE_DAYS);
        if lo >= hi {
            return 0;
        }
        let first_word = lo
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let last_word = hi
            .saturating_sub(1)
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let (Some(first_word), Some(last_word)) = (first_word, last_word) else {
            return 0;
        };
        let mut total = 0u32;
        for word_index in first_word..=last_word {
            let low = if word_index == first_word {
                lo.checked_rem(64).unwrap_or(0)
            } else {
                0
            };
            let high = if word_index == last_word {
                hi.saturating_sub(1)
                    .checked_rem(64)
                    .unwrap_or(0)
                    .saturating_add(1)
            } else {
                64
            };
            let mask = low_bits(high) & !low_bits(low);
            let value = self.words.get(word_index).copied().unwrap_or(0) & mask;
            total = total.saturating_add(value.count_ones());
        }
        total
    }

    /// The longest cyclic run of non-firing days as `(start, length)`, or `None` for an empty set.
    ///
    /// Ties go to the smaller start; a full set has a zero-length gap at day 0.
    pub(crate) fn longest_gap(&self) -> Option<(u32, u32)> {
        if self.is_empty() {
            return None;
        }
        let mut best: Option<(u32, u32)> = None;
        let mut head: Option<(u32, u32)> = None;
        let mut tail: Option<(u32, u32)> = None;
        let mut run_start: Option<u32> = None;
        for day in 0..CYCLE_DAYS {
            if self.contains(day) {
                if let Some(start) = run_start.take() {
                    let run = (start, day.saturating_sub(start));
                    if start == 0 {
                        head = Some(run);
                    }
                    consider_gap(&mut best, run);
                }
            } else if run_start.is_none() {
                run_start = Some(day);
            }
        }
        if let Some(start) = run_start {
            let run = (start, CYCLE_DAYS.saturating_sub(start));
            if start > 0 {
                tail = Some(run);
            }
            consider_gap(&mut best, run);
        }
        if let (Some(head_run), Some(tail_run)) = (head, tail) {
            let joined = (tail_run.0, tail_run.1.saturating_add(head_run.1));
            consider_gap(&mut best, joined);
        }
        Some(best.unwrap_or((0, 0)))
    }

    /// Whether no day fires.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    fn spare_bits_are_zero(&self) -> bool {
        match self.words.last() {
            Some(word) => word.checked_shr(PAYLOAD_BITS).unwrap_or(0) == 0,
            None => true,
        }
    }

    fn combine(&self, other: &DaySet, op: fn(u64, u64) -> u64) -> DaySet {
        let words = Box::new(std::array::from_fn(|index| {
            let left = self.words.get(index).copied().unwrap_or(0);
            let right = other.words.get(index).copied().unwrap_or(0);
            op(left, right)
        }));
        DaySet { words }
    }

    fn scan_set(
        &self,
        from_word: usize,
        to_word: usize,
        first_mask: u64,
        last_mask: u64,
    ) -> Option<u32> {
        if from_word >= to_word {
            return None;
        }
        let last_word = to_word.saturating_sub(1);
        for (word_index, slot) in self
            .words
            .iter()
            .enumerate()
            .skip(from_word)
            .take(to_word.saturating_sub(from_word))
        {
            let mut value = *slot;
            if word_index == from_word {
                value &= first_mask;
            }
            if word_index == last_word {
                value &= last_mask;
            }
            if value != 0 {
                let index = index_of(word_index, value.trailing_zeros())?;
                if index < CYCLE_DAYS {
                    return Some(index);
                }
            }
        }
        None
    }

    fn scan_set_rev(
        &self,
        low_word: usize,
        high_word: usize,
        low_mask: u64,
        high_mask: u64,
    ) -> Option<u32> {
        if low_word >= high_word {
            return None;
        }
        let last_word = high_word.saturating_sub(1);
        for word_index in (low_word..high_word).rev() {
            let Some(slot) = self.words.get(word_index) else {
                continue;
            };
            let mut value = *slot;
            if word_index == low_word {
                value &= low_mask;
            }
            if word_index == last_word {
                value &= high_mask;
            }
            if value != 0 {
                let offset = 63u32.saturating_sub(value.leading_zeros());
                let index = index_of(word_index, offset)?;
                if index < CYCLE_DAYS {
                    return Some(index);
                }
            }
        }
        None
    }
}

fn low_bits(count: u32) -> u64 {
    if count >= 64 {
        u64::MAX
    } else {
        u64::MAX
            .checked_shr(64u32.saturating_sub(count))
            .unwrap_or(0)
    }
}

fn index_of(word: usize, offset: u32) -> Option<u32> {
    u32::try_from(word)
        .ok()?
        .checked_mul(64)?
        .checked_add(offset)
}

fn consider_gap(best: &mut Option<(u32, u32)>, candidate: (u32, u32)) {
    match best {
        None => *best = Some(candidate),
        Some((start, len)) => {
            if candidate.1 > *len || (candidate.1 == *len && candidate.0 < *start) {
                *best = Some(candidate);
            }
        }
    }
}

fn place_mask(words: &mut [u64; WORDS], start: u32, mask: u32) {
    let shifted = u64::from(mask.checked_shr(1).unwrap_or(0));
    if shifted == 0 {
        return;
    }
    let word = start
        .checked_div(64)
        .and_then(|value| usize::try_from(value).ok());
    let bit = start.checked_rem(64).unwrap_or(0);
    let Some(word) = word else {
        return;
    };
    if let Some(slot) = words.get_mut(word) {
        *slot |= shifted.checked_shl(bit).unwrap_or(0);
    }
    if bit > 0 {
        let carry = shifted.checked_shr(64u32.saturating_sub(bit)).unwrap_or(0);
        if carry != 0
            && let Some(slot) = words.get_mut(word.saturating_add(1))
        {
            *slot |= carry;
        }
    }
}

/// An eight-entry LRU cache of `DaySet`s keyed by the canonical day-rule bytes.
pub(crate) struct DaySetCache {
    entries: Vec<(CanonicalKey, Arc<DaySet>)>,
}

impl DaySetCache {
    /// An empty cache.
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Return the cached set for `(rule, months)`, building it when absent and moving hits to the front.
    pub(crate) fn get_or_build(&mut self, rule: &DayRule, months: Bits12) -> Arc<DaySet> {
        let key = day_key(rule, months);
        if let Some(position) = self
            .entries
            .iter()
            .position(|(existing, _)| existing == &key)
        {
            let (_, set) = self.entries.remove(position);
            let hit = Arc::clone(&set);
            self.entries.insert(0, (key, Arc::clone(&hit)));
            return hit;
        }
        let set = Arc::new(DaySet::build(rule, months));
        if self.entries.len() >= CACHE_CAPACITY {
            self.entries.pop();
        }
        self.entries.insert(0, (key, Arc::clone(&set)));
        set
    }
}

impl Default for DaySetCache {
    fn default() -> Self {
        Self::new()
    }
}

/// The sorted unix days matched by `rule` inside `months` for exactly the listed `years`.
///
/// Years are sorted and deduplicated first, so the result is always sorted.
pub(crate) fn days_in_span(rule: &DayRule, months: Bits12, years: &[u16]) -> Vec<i64> {
    let mut sorted_years: Vec<u16> = years.to_vec();
    sorted_years.sort_unstable();
    sorted_years.dedup();
    let mut days = Vec::new();
    for year in sorted_years {
        let year_number = i32::from(year);
        for month in 1u8..=12 {
            if !months.contains(month) {
                continue;
            }
            let first = days_from_civil(year_number, month, 1);
            let info = MonthInfo {
                start: 0,
                year_off: 0,
                month,
                len: month_len(year_number, month),
                w1: weekday_iso(first),
            };
            let mask = month_mask(rule, &info);
            for day in 1u8..=info.len {
                if mask.checked_shr(u32::from(day)).unwrap_or(0) & 1 == 1 {
                    days.push(days_from_civil(year_number, month, day));
                }
            }
        }
    }
    days
}

// Test ids covered here: T-07-004 T-07-005 T-07-006 T-07-007 T-07-009 T-07-010 T-07-012 T-07-013
// T-07-014 T-07-023 T-07-024 T-07-027 T-07-028 T-07-029 T-07-030 T-07-031 T-07-036 T-07-037.
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::{CACHE_CAPACITY, PAYLOAD_BITS, WORDS};
    use crate::cal::{
        CYCLE_DAYS, DaySet, DaySetCache, civil_from_days, cycle_day, days_from_civil, days_in_span,
        unix_day_of,
    };
    use crate::ir::canon::day_key;
    use crate::ir::{
        Bits7, Bits12, Bits31, DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase, Weekday,
    };
    use proptest::prelude::*;

    fn bits31(values: &[u8]) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            bits.insert(*value).expect("day fits");
        }
        bits
    }

    fn bits7(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            bits.insert(*value).expect("weekday fits");
        }
        bits
    }

    fn bits12(values: &[u8]) -> Bits12 {
        let mut bits = Bits12::empty();
        for value in values {
            bits.insert(*value).expect("month fits");
        }
        bits
    }

    fn rule(combine: DayCombine, dom: Vec<DomItem>, dow: Vec<DowItem>) -> DayRule {
        DayRule { combine, dom, dow }
    }

    fn set_of(days: &[u32]) -> DaySet {
        let mut words = Box::new([0u64; WORDS]);
        for day in days {
            let word = usize::try_from(day / 64).expect("word fits");
            let bit = day % 64;
            if let Some(slot) = words.get_mut(word) {
                *slot |= 1u64 << bit;
            }
        }
        DaySet { words }
    }

    fn members(set: &DaySet) -> Vec<u32> {
        (0..CYCLE_DAYS).filter(|day| set.contains(*day)).collect()
    }

    fn date_of_cycle(day: u32) -> (i32, u8, u8) {
        civil_from_days(unix_day_of(0, day))
    }

    fn full_day_rule() -> DayRule {
        rule(
            DayCombine::And,
            vec![DomItem::Days(Bits31::full())],
            vec![DowItem::Days(Bits7::full())],
        )
    }

    /// Friday the 13th must be the most common thirteenth (688) across the cycle.
    /// EC-CAL-004
    #[test]
    fn t_07_004_friday_the_thirteenth_is_the_most_common_thirteenth() {
        let weekdays = [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ];
        let expected = [685u32, 685, 687, 684, 688, 684, 687];
        for (weekday, expected_count) in weekdays.into_iter().zip(expected) {
            let day = rule(
                DayCombine::And,
                vec![DomItem::Days(bits31(&[13]))],
                vec![DowItem::Days(bits7(&[weekday.number()]))],
            );
            let set = DaySet::build(&day, Bits12::full());
            assert_eq!(set.count(), expected_count, "13th on {weekday:?}");
        }
    }

    /// A 29 February on each weekday must total 97 per cycle, split as the hand table says.
    /// EC-CAL-005
    #[test]
    fn t_07_005_leap_days_split_by_weekday_totals_ninety_seven() {
        let weekdays = [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ];
        let expected = [15u32, 13, 15, 13, 14, 14, 13];
        let february = bits12(&[2]);
        for (weekday, expected_count) in weekdays.into_iter().zip(expected) {
            let day = rule(
                DayCombine::And,
                vec![DomItem::Days(bits31(&[29]))],
                vec![DowItem::Days(bits7(&[weekday.number()]))],
            );
            let set = DaySet::build(&day, february);
            assert_eq!(set.count(), expected_count, "29 February on {weekday:?}");
        }
        assert_eq!(expected.iter().sum::<u32>(), 97);
    }

    /// Months with a 31st and months with a 30th must total 2,800 and 4,400 per cycle.
    /// EC-CAL-006
    #[test]
    fn t_07_006_thirty_and_thirty_one_day_months_count_per_cycle() {
        let thirty_first = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[31]))],
            Vec::new(),
        );
        let thirtieth = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[30]))],
            Vec::new(),
        );
        assert_eq!(DaySet::build(&thirty_first, Bits12::full()).count(), 2_800);
        assert_eq!(DaySet::build(&thirtieth, Bits12::full()).count(), 4_400);
    }

    /// A fifth Friday exists in exactly 1,671 months per cycle.
    /// EC-CAL-007
    #[test]
    fn t_07_007_fifth_fridays_total_1671_per_cycle() {
        let day = rule(
            DayCombine::DowOnly,
            Vec::new(),
            vec![DowItem::Nth(Weekday::Fri, 5)],
        );
        let set = DaySet::build(&day, Bits12::full());
        assert_eq!(set.count(), 1_671);
    }

    /// The next 29 February on a Monday, Friday or Sunday must land on the hand-computed years.
    /// EC-CAL-009
    #[test]
    fn t_07_009_next_leap_day_weekdays_land_on_expected_years() {
        let start = cycle_day(days_from_civil(2026, 1, 1));
        let february = bits12(&[2]);
        let cases = [
            (Weekday::Mon, (2044, 2, 29), Some((2072, 2, 29))),
            (Weekday::Fri, (2036, 2, 29), None),
            (Weekday::Sun, (2032, 2, 29), None),
        ];
        for (weekday, first, second) in cases {
            let day = rule(
                DayCombine::And,
                vec![DomItem::Days(bits31(&[29]))],
                vec![DowItem::Days(bits7(&[weekday.number()]))],
            );
            let set = DaySet::build(&day, february);
            let next = set
                .next_set_at_or_after(start)
                .expect("a matching 29 February exists in the cycle");
            assert_eq!(date_of_cycle(next), first, "{weekday:?}");
            if let Some(second) = second {
                let later = set
                    .next_set_at_or_after(next + 1)
                    .expect("a second matching 29 February exists in the cycle");
                assert_eq!(date_of_cycle(later), second, "{weekday:?}");
            }
        }
    }

    /// In the window [2096, 2105) only 2096 and 2104 are leap years, so only two days fire.
    /// EC-CAL-010
    #[test]
    fn t_07_010_leap_days_in_the_2096_to_2105_window_are_two() {
        let day = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[29]))],
            Vec::new(),
        );
        let set = DaySet::build(&day, bits12(&[2]));
        let lo = cycle_day(days_from_civil(2096, 1, 1));
        let hi = cycle_day(days_from_civil(2105, 1, 1));
        assert_eq!(set.count_range(lo, hi), 2);
        assert!(set.contains(cycle_day(days_from_civil(2096, 2, 29))));
        assert!(set.contains(cycle_day(days_from_civil(2104, 2, 29))));
        let century = cycle_day(days_from_civil(2100, 1, 1));
        assert_eq!(set.count_range(lo, century), 1);
        assert_eq!(set.count_range(century, hi), 1);
    }

    /// Friday the 13ths after 5 December 2026 must be 13 August 2027 and 13 October 2028.
    /// EC-CAL-012
    #[test]
    fn t_07_012_next_friday_thirteenths_after_2026_are_2027_and_2028() {
        let day = rule(
            DayCombine::And,
            vec![DomItem::Days(bits31(&[13]))],
            vec![DowItem::Days(bits7(&[5]))],
        );
        let set = DaySet::build(&day, Bits12::full());
        let from = cycle_day(days_from_civil(2026, 12, 5));
        let first = set
            .next_set_at_or_after(from)
            .expect("a Friday the 13th exists");
        assert_eq!(date_of_cycle(first), (2027, 8, 13));
        let second = set
            .next_set_at_or_after(first + 1)
            .expect("a second Friday the 13th exists");
        assert_eq!(date_of_cycle(second), (2028, 10, 13));
    }

    /// Day 30 of February never exists, so a DOM-only rule for it is empty.
    /// EC-CAL-013
    #[test]
    fn t_07_013_february_thirtieth_is_empty() {
        let day = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[30]))],
            Vec::new(),
        );
        let set = DaySet::build(&day, bits12(&[2]));
        assert!(set.is_empty());
        assert_eq!(set.count(), 0);
        assert_eq!(set.next_set_at_or_after(0), None);
    }

    /// With OR, the impossible 30 February falls away and the Monday side keeps every February Monday.
    /// EC-CAL-014
    #[test]
    fn t_07_014_or_with_impossible_dom_keeps_february_mondays() {
        let february = bits12(&[2]);
        let dom_only = DaySet::build(
            &rule(
                DayCombine::DomOnly,
                vec![DomItem::Days(bits31(&[30]))],
                Vec::new(),
            ),
            february,
        );
        assert!(dom_only.is_empty());
        let or_set = DaySet::build(
            &rule(
                DayCombine::Or,
                vec![DomItem::Days(bits31(&[30]))],
                vec![DowItem::Days(bits7(&[1]))],
            ),
            february,
        );
        let mondays = DaySet::build(
            &rule(
                DayCombine::DowOnly,
                Vec::new(),
                vec![DowItem::Days(bits7(&[1]))],
            ),
            february,
        );
        assert!(!or_set.is_empty());
        assert!(or_set == mondays);
    }

    /// A cyclic search that reaches the end of the cycle must wrap to the first firing day.
    /// EC-CAL-023
    #[test]
    fn t_07_023_next_search_wraps_from_the_last_day_to_day_zero() {
        let set = set_of(&[0, 500]);
        assert_eq!(set.next_set_at_or_after(146_096), Some(0));
        assert_eq!(set.next_set_at_or_after(146_097), None);
        let last_only = set_of(&[146_096]);
        assert_eq!(last_only.next_set_at_or_after(146_096), Some(146_096));
        let reverse = set_of(&[1, 146_096]);
        assert_eq!(reverse.prev_set_at_or_before(0), Some(146_096));
    }

    /// Every bit above the 146,097th must stay zero after construction and every set operation.
    /// EC-CAL-024
    #[test]
    fn t_07_024_spare_bits_stay_zero_after_every_operation() {
        let left = DaySet::build(
            &rule(
                DayCombine::Or,
                vec![DomItem::Days(bits31(&[13]))],
                vec![DowItem::Days(bits7(&[5]))],
            ),
            Bits12::full(),
        );
        let right = DaySet::build(
            &rule(
                DayCombine::And,
                vec![DomItem::Days(bits31(&[1, 15, 31]))],
                vec![DowItem::Days(bits7(&[1, 2, 3, 4, 5]))],
            ),
            bits12(&[1, 3, 5, 7, 8, 10, 12]),
        );
        let sets = [
            left.clone(),
            right.clone(),
            left.and(&right),
            left.or(&right),
            left.and_not(&right),
            left.xor(&right),
        ];
        for set in &sets {
            assert!(set.spare_bits_are_zero());
            assert_eq!(set.words[WORDS - 1] >> PAYLOAD_BITS, 0);
        }
    }

    /// A vixie OR of day 13 and Friday fires on 4,800 + 20,871 - 688 = 24,983 days per cycle.
    /// EC-CAL-027
    #[test]
    fn t_07_027_thirteenth_or_friday_totals_24983() {
        let day = rule(
            DayCombine::Or,
            vec![DomItem::Days(bits31(&[13]))],
            vec![DowItem::Days(bits7(&[5]))],
        );
        let set = DaySet::build(&day, Bits12::full());
        assert_eq!(set.count(), 24_983);
    }

    /// Monday through Friday fires on 5 x 20,871 = 104,355 days per cycle.
    /// EC-CAL-028
    #[test]
    fn t_07_028_weekdays_one_to_five_total_104355() {
        let day = rule(
            DayCombine::And,
            vec![DomItem::Days(Bits31::full())],
            vec![DowItem::Days(bits7(&[1, 2, 3, 4, 5]))],
        );
        let set = DaySet::build(&day, Bits12::full());
        assert_eq!(set.count(), 104_355);
    }

    /// The longest gap of a 29 February schedule starts the day after 2096-02-29 and lasts 2,920 days.
    /// EC-CAL-029
    #[test]
    fn t_07_029_leap_day_longest_gap_is_2920_days_from_march_2096() {
        let day = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[29]))],
            Vec::new(),
        );
        let set = DaySet::build(&day, bits12(&[2]));
        let start = cycle_day(days_from_civil(2096, 3, 1));
        assert_eq!(set.longest_gap(), Some((start, 2_920)));
    }

    /// An empty set has no next day and no gap.
    /// EC-CAL-033
    #[test]
    fn t_07_036_empty_set_has_no_next_day_or_gap() {
        let empty = DaySet::build(
            &rule(
                DayCombine::DomOnly,
                vec![DomItem::Days(Bits31::empty())],
                Vec::new(),
            ),
            Bits12::full(),
        );
        assert!(empty.is_empty());
        assert_eq!(empty.count(), 0);
        assert_eq!(empty.next_set_at_or_after(0), None);
        assert_eq!(empty.prev_set_at_or_before(146_096), None);
        assert_eq!(empty.longest_gap(), None);
        assert_eq!(empty.first_difference(&empty, 0), None);
    }

    /// A rule matching every day has 146,097 firing days and a zero-length gap at day 0.
    /// EC-CAL-034
    #[test]
    fn t_07_037_full_set_counts_every_cycle_day() {
        let full = DaySet::build(&full_day_rule(), Bits12::full());
        assert!(!full.is_empty());
        assert_eq!(full.count(), 146_097);
        assert_eq!(full.longest_gap(), Some((0, 0)));
        assert!(full.contains(0));
        assert!(full.contains(146_096));
    }

    /// Set algebra, range counts, searches and first-difference must agree with plain membership.
    #[test]
    fn set_algebra_ranges_and_searches_match_membership() {
        let left = set_of(&[0, 5, 64, 146_096]);
        let right = set_of(&[5, 63, 65, 146_096]);
        assert_eq!(members(&left), vec![0, 5, 64, 146_096]);
        assert_eq!(members(&left.and(&right)), vec![5, 146_096]);
        assert_eq!(members(&left.or(&right)), vec![0, 5, 63, 64, 65, 146_096]);
        assert_eq!(members(&left.and_not(&right)), vec![0, 64]);
        assert_eq!(members(&left.xor(&right)), vec![0, 63, 64, 65]);
        assert_eq!(left.first_difference(&right, 0), Some(0));
        assert_eq!(left.first_difference(&right, 1), Some(63));
        assert_eq!(left.first_difference(&right, 64), Some(64));
        assert_eq!(left.first_difference(&right, 65), Some(65));
        assert_eq!(left.first_difference(&right, 66), None);
        assert_eq!(left.first_difference(&right, 146_097), None);
        assert_eq!(left.next_set_at_or_after(0), Some(0));
        assert_eq!(left.next_set_at_or_after(1), Some(5));
        assert_eq!(left.next_set_at_or_after(5), Some(5));
        assert_eq!(left.next_set_at_or_after(6), Some(64));
        assert_eq!(left.next_set_at_or_after(65), Some(146_096));
        assert_eq!(left.next_set_at_or_after(146_096), Some(146_096));
        assert_eq!(left.prev_set_at_or_before(0), Some(0));
        assert_eq!(left.prev_set_at_or_before(4), Some(0));
        assert_eq!(left.prev_set_at_or_before(5), Some(5));
        assert_eq!(left.prev_set_at_or_before(63), Some(5));
        assert_eq!(left.prev_set_at_or_before(64), Some(64));
        assert_eq!(left.prev_set_at_or_before(146_096), Some(146_096));
        let single = set_of(&[10]);
        assert_eq!(single.next_set_at_or_after(11), Some(10));
        assert_eq!(single.prev_set_at_or_before(9), Some(10));
        assert_eq!(left.count_range(0, CYCLE_DAYS), 4);
        assert_eq!(left.count_range(0, 1), 1);
        assert_eq!(left.count_range(1, 64), 1);
        assert_eq!(left.count_range(1, 5), 0);
        assert_eq!(left.count_range(65, 146_097), 1);
        assert_eq!(left.count_range(146_096, 146_097), 1);
        assert_eq!(left.count_range(0, 146_096), 3);
        assert_eq!(left.count_range(7, 7), 0);
        assert_eq!(left.count_range(10, 3), 0);
        assert_eq!(left.count_range(0, CYCLE_DAYS + 100), 4);
        assert_eq!(left.count_range(CYCLE_DAYS + 100, CYCLE_DAYS + 200), 0);
    }

    /// Longest gaps must join the head and tail runs across the cycle boundary.
    #[test]
    fn longest_gap_joins_the_wrapped_zero_runs() {
        assert_eq!(set_of(&[0]).longest_gap(), Some((1, 146_096)));
        assert_eq!(set_of(&[146_096]).longest_gap(), Some((0, 146_096)));
        assert_eq!(set_of(&[10, 20]).longest_gap(), Some((21, 146_086)));
    }

    /// A cache hit must return the same allocation, while a different month set must not.
    #[test]
    fn dayset_cache_reuses_the_same_allocation_for_equal_keys() {
        let mut cache = DaySetCache::new();
        let day = rule(
            DayCombine::Or,
            vec![DomItem::Days(bits31(&[13]))],
            vec![DowItem::Days(bits7(&[5]))],
        );
        let split = rule(
            DayCombine::Or,
            vec![DomItem::Days(bits31(&[13])), DomItem::Days(bits31(&[13]))],
            vec![DowItem::Days(bits7(&[5]))],
        );
        assert_eq!(
            day_key(&day, Bits12::full()),
            day_key(&split, Bits12::full())
        );
        assert_ne!(day_key(&day, Bits12::full()), day_key(&day, bits12(&[1])));
        let first = cache.get_or_build(&day, Bits12::full());
        let second = cache.get_or_build(&day, Bits12::full());
        let equivalent = cache.get_or_build(&split, Bits12::full());
        assert!(Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first, &equivalent));
        let other_months = cache.get_or_build(&day, bits12(&[1]));
        assert!(!Arc::ptr_eq(&first, &other_months));
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(DaySetCache::default().entries.len(), 0);
    }

    /// The cache is bounded at eight entries and evicts the least recently used one.
    #[test]
    fn dayset_cache_evicts_the_least_recently_used_entry() {
        let mut cache = DaySetCache::new();
        let rules: Vec<DayRule> = (1u8..=10)
            .map(|day| {
                rule(
                    DayCombine::DomOnly,
                    vec![DomItem::Days(bits31(&[day]))],
                    Vec::new(),
                )
            })
            .collect();
        let sets: Vec<Arc<DaySet>> = rules
            .iter()
            .map(|day| cache.get_or_build(day, Bits12::full()))
            .collect();
        assert_eq!(cache.entries.len(), CACHE_CAPACITY);
        let newest = cache.get_or_build(&rules[9], Bits12::full());
        assert!(Arc::ptr_eq(&sets[9], &newest));
        let rebuilt = cache.get_or_build(&rules[1], Bits12::full());
        assert!(!Arc::ptr_eq(&sets[1], &rebuilt));
        assert_eq!(cache.entries.len(), CACHE_CAPACITY);
        let touched = cache.get_or_build(&rules[4], Bits12::full());
        assert!(Arc::ptr_eq(&sets[4], &touched));
        let _ = cache.get_or_build(&rules[0], Bits12::full());
        let kept = cache.get_or_build(&rules[4], Bits12::full());
        assert!(Arc::ptr_eq(&sets[4], &kept));
        assert_eq!(cache.entries.len(), CACHE_CAPACITY);
    }

    /// The finite-span list must sort years, drop duplicates and use only the listed years.
    #[test]
    fn days_in_span_lists_only_the_listed_years_in_order() {
        let day = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[1]))],
            Vec::new(),
        );
        let january = bits12(&[1]);
        let days = days_in_span(&day, january, &[2199, 1970, 2000]);
        assert_eq!(
            days,
            vec![
                days_from_civil(1970, 1, 1),
                days_from_civil(2000, 1, 1),
                days_from_civil(2199, 1, 1),
            ]
        );
        let duplicated = days_in_span(&day, january, &[1970, 1970, 2199]);
        assert_eq!(
            duplicated,
            vec![days_from_civil(1970, 1, 1), days_from_civil(2199, 1, 1)]
        );
        assert!(days_in_span(&day, january, &[]).is_empty());
    }

    /// A finite span over 2096..=2104 must list the two leap days that the day set reports.
    #[test]
    fn days_in_span_matches_the_leap_day_window() {
        let day = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[29]))],
            Vec::new(),
        );
        let years: Vec<u16> = (2096..=2104).collect();
        let days = days_in_span(&day, bits12(&[2]), &years);
        assert_eq!(
            days,
            vec![days_from_civil(2096, 2, 29), days_from_civil(2104, 2, 29),]
        );
    }

    // The independent oracle below never calls `dayrule` or `civil`: it counts days from
    // 1970-01-01 and scans the month directly, so a mask bug cannot hide behind shared code.

    fn brute_is_leap(year: i32) -> bool {
        (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
    }

    fn brute_month_len(year: i32, month: u8) -> u8 {
        match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 => {
                if brute_is_leap(year) {
                    29
                } else {
                    28
                }
            }
            _ => 0,
        }
    }

    fn brute_weekday(year: i32, month: u8, day: u8) -> u8 {
        let mut offset: i64 = 0;
        if year >= 1970 {
            let mut current = 1970;
            while current < year {
                offset += 365 + i64::from(brute_is_leap(current));
                current += 1;
            }
        } else {
            let mut current = year;
            while current < 1970 {
                offset -= 365 + i64::from(brute_is_leap(current));
                current += 1;
            }
        }
        let mut current_month = 1;
        while current_month < month {
            offset += i64::from(brute_month_len(year, current_month));
            current_month += 1;
        }
        offset += i64::from(day) - 1;
        u8::try_from((offset + 3).rem_euclid(7) + 1).unwrap_or(1)
    }

    fn brute_dom(item: DomItem, year: i32, month: u8, day: u8) -> bool {
        let len = brute_month_len(year, month);
        match item {
            DomItem::Days(bits) => bits.contains(day),
            DomItem::Last { offset } => {
                let mut remaining = i32::from(offset);
                let mut candidate = i32::from(len);
                while candidate >= 1 {
                    if remaining == 0 {
                        return u8::try_from(candidate).unwrap_or(0) == day;
                    }
                    remaining -= 1;
                    candidate -= 1;
                }
                false
            }
            DomItem::NearestWeekday(base) => {
                let (base_day, no_guard) = match base {
                    NearestWeekdayBase::Day(number) => (i32::from(number), false),
                    NearestWeekdayBase::DayNoGuard(number) => (i32::from(number), true),
                    NearestWeekdayBase::LastMinus(offset) => {
                        (i32::from(len) - i32::from(offset), false)
                    }
                };
                if base_day < 1 || base_day > i32::from(len) {
                    return false;
                }
                if no_guard && base_day == i32::from(len) && brute_weekday(year, month, len) == 7 {
                    // Spring's month-end Sunday moves into the next month: no run this month.
                    return false;
                }
                let mut best: Option<(i32, u8)> = None;
                for candidate in 1..=len {
                    let weekday = brute_weekday(year, month, candidate);
                    if weekday <= 5 {
                        let distance = (i32::from(candidate) - base_day).abs();
                        if best.is_none_or(|(closest, _)| distance < closest) {
                            best = Some((distance, candidate));
                        }
                    }
                }
                best.is_some_and(|(_, closest)| closest == day)
            }
        }
    }

    fn brute_dow(item: DowItem, year: i32, month: u8, day: u8) -> bool {
        let len = brute_month_len(year, month);
        match item {
            DowItem::Days(bits) => bits.contains(brute_weekday(year, month, day)),
            DowItem::Last(weekday) => {
                let wanted = weekday.number();
                let mut last = 0u8;
                for candidate in 1..=len {
                    if brute_weekday(year, month, candidate) == wanted {
                        last = candidate;
                    }
                }
                last == day
            }
            DowItem::Nth(weekday, nth) => {
                let wanted = weekday.number();
                let mut seen = 0u8;
                for candidate in 1..=len {
                    if brute_weekday(year, month, candidate) == wanted {
                        seen += 1;
                        if seen == nth {
                            return candidate == day;
                        }
                    }
                }
                false
            }
        }
    }

    fn brute_match(rule: &DayRule, months: Bits12, year: i32, month: u8, day: u8) -> bool {
        if !months.contains(month) {
            return false;
        }
        let dom = rule
            .dom
            .iter()
            .copied()
            .any(|item| brute_dom(item, year, month, day));
        let dow = rule
            .dow
            .iter()
            .copied()
            .any(|item| brute_dow(item, year, month, day));
        match rule.combine {
            DayCombine::Or => dom || dow,
            DayCombine::And => dom && dow,
            DayCombine::DomOnly => dom,
            DayCombine::DowOnly => dow,
        }
    }

    fn weekday_strategy() -> impl Strategy<Value = Weekday> {
        (1u8..=7).prop_map(|number| Weekday::from_iso(number).unwrap_or(Weekday::Mon))
    }

    fn dom_item_strategy() -> impl Strategy<Value = DomItem> {
        prop_oneof![
            prop::collection::vec(1u8..=31, 0..=8).prop_map(|days| DomItem::Days(bits31(&days))),
            (0u8..=30).prop_map(|offset| DomItem::Last { offset }),
            (1u8..=31).prop_map(|day| DomItem::NearestWeekday(NearestWeekdayBase::Day(day))),
            (1u8..=31).prop_map(|day| DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(day))),
            (0u8..=30)
                .prop_map(|offset| DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(offset))),
        ]
    }

    fn dow_items_strategy() -> impl Strategy<Value = Vec<DowItem>> {
        prop_oneof![
            prop::collection::vec(1u8..=7, 0..=7)
                .prop_map(|days| vec![DowItem::Days(bits7(&days))]),
            weekday_strategy().prop_map(|day| vec![DowItem::Last(day)]),
            (weekday_strategy(), 1u8..=5).prop_map(|(day, nth)| vec![DowItem::Nth(day, nth)]),
        ]
    }

    fn day_rule_strategy() -> impl Strategy<Value = DayRule> {
        let dom = prop::collection::vec(dom_item_strategy(), 0..=4);
        let dow = dow_items_strategy();
        let combine = prop::sample::select(vec![
            DayCombine::Or,
            DayCombine::And,
            DayCombine::DomOnly,
            DayCombine::DowOnly,
        ]);
        (combine, dom, dow).prop_map(|(combine, dom, dow)| {
            let dom = if combine == DayCombine::DowOnly {
                Vec::new()
            } else {
                dom
            };
            let dow = if combine == DayCombine::DomOnly {
                Vec::new()
            } else {
                dow
            };
            DayRule { combine, dom, dow }
        })
    }

    fn months_strategy() -> impl Strategy<Value = Bits12> {
        prop::collection::vec(1u8..=12, 0..=12).prop_map(|values| bits12(&values))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// A random rule's bitset must equal the independent month-scanning oracle on random days.
        #[test]
        fn t_07_030_dayset_contains_matches_the_independent_oracle(
            day in day_rule_strategy(),
            month_set in months_strategy(),
            unix_day in 0i64..157_114,
        ) {
            let set = DaySet::build(&day, month_set);
            let (year, month, day_of_month) = civil_from_days(unix_day);
            prop_assert_eq!(
                set.contains(cycle_day(unix_day)),
                brute_match(&day, month_set, year, month, day_of_month)
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// The executable form of Theorem 1: membership repeats after 146,097 days for random rules.
        #[test]
        fn t_07_031_dayset_membership_is_periodic_over_the_cycle(
            day in day_rule_strategy(),
            month_set in months_strategy(),
            position in 0u32..CYCLE_DAYS,
            unix_day in 0i64..157_114,
        ) {
            let set = DaySet::build(&day, month_set);
            let wrapped = (position + CYCLE_DAYS) % CYCLE_DAYS;
            prop_assert_eq!(set.contains(position), set.contains(wrapped));
            let (year, month, day_of_month) = civil_from_days(unix_day);
            let (later_year, later_month, later_day) = civil_from_days(unix_day + 146_097);
            prop_assert_eq!(
                brute_match(&day, month_set, year, month, day_of_month),
                brute_match(&day, month_set, later_year, later_month, later_day)
            );
            prop_assert_eq!(
                set.contains(cycle_day(unix_day)),
                set.contains(cycle_day(unix_day + 146_097))
            );
        }
    }
}
