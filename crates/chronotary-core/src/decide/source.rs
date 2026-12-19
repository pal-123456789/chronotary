//! Firing sources for the decider: the time-of-day bitset and UTC-day signatures.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use jiff::Timestamp;

use crate::cal::{DaySet, DaySetCache, cycle_day, days_in_span, floor_div};
use crate::error::CoreError;
use crate::ir::{Bits24, Bits60, CalendarSpec, DstClass, YearSpec};
use crate::occur::{EvalCtx, TimeSet};
use crate::tz::{Resolved, TransitionCache, ZoneRef, resolve};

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
        signature_index_for(&self.days, unix_day)
    }

    /// The time set of one signature index.
    pub(crate) fn signature(&self, index: usize) -> Option<&SodSet> {
        self.signatures.get(index)
    }
}

/// The signature index of UTC day `unix_day`: one bit per neighbouring day.
fn signature_index_for(days: &DaySet, unix_day: i64) -> usize {
    let mut index = 0usize;
    for shift in -SHIFT_LIMIT..=SHIFT_LIMIT {
        if days.contains(cycle_day(unix_day.saturating_sub(shift))) {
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

/// Whether UTC-day firings are tracked at minute or second resolution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Resolution {
    /// One bit per minute of the day.
    Minutes,
    /// One bit per second of the day.
    Seconds,
}

impl Resolution {
    /// The number of 64-bit words this resolution needs for one UTC day.
    pub(crate) fn words(self) -> usize {
        match self {
            Self::Minutes => 23,
            Self::Seconds => SOD_WORDS,
        }
    }

    /// Seconds in one bit of this resolution.
    pub(crate) fn unit(self) -> i64 {
        match self {
            Self::Minutes => 60,
            Self::Seconds => 1,
        }
    }
}

/// A set of firing bits inside one UTC day, at the scan's resolution.
#[derive(Clone)]
pub(crate) struct DayBits {
    words: Arc<[u64]>,
}

impl DayBits {
    /// An empty day at `resolution`.
    pub(crate) fn empty(resolution: Resolution) -> Self {
        Self {
            words: Arc::from(vec![0u64; resolution.words()].into_boxed_slice()),
        }
    }

    /// The day bits of a seconds-of-day set at `resolution`.
    pub(crate) fn from_sod_set(set: &SodSet, resolution: Resolution) -> Self {
        let mut bits = Self::empty(resolution);
        for (word_index, slot) in set.words.iter().enumerate() {
            let mut value = *slot;
            while value != 0 {
                let offset = value.trailing_zeros();
                if let Some(sod) = u32::try_from(word_index)
                    .ok()
                    .and_then(|index| index.checked_mul(64))
                    .and_then(|base| base.checked_add(offset))
                {
                    bits.insert_sod(sod, resolution);
                }
                value &= value.saturating_sub(1);
            }
        }
        bits
    }

    /// Insert second-of-day `sod` at `resolution`; values outside the day are ignored.
    pub(crate) fn insert_sod(&mut self, sod: u32, resolution: Resolution) {
        if sod >= 86_400 {
            return;
        }
        let bit = match resolution {
            Resolution::Minutes => sod.checked_div(60).unwrap_or(0),
            Resolution::Seconds => sod,
        };
        self.insert_bit(bit);
    }

    fn insert_bit(&mut self, bit: u32) {
        let word = bit
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok());
        let offset = bit.checked_rem(64);
        if let (Some(word), Some(offset)) = (word, offset) {
            let words = Arc::make_mut(&mut self.words);
            if let Some(slot) = words.get_mut(word) {
                *slot |= 1u64.checked_shl(offset).unwrap_or(0);
            }
        }
    }

    fn contains(&self, bit: u32) -> bool {
        bit.checked_div(64)
            .and_then(|word| usize::try_from(word).ok())
            .and_then(|word| {
                self.words.get(word).map(|slot| {
                    bit.checked_rem(64)
                        .is_some_and(|offset| slot.checked_shr(offset).unwrap_or(0) & 1 == 1)
                })
            })
            .unwrap_or(false)
    }

    /// Whether no bit is set.
    pub(crate) fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    /// The first bit at or after `low` that settles `relation`.
    ///
    /// Returns the bit and whether the left and right schedules fire there.
    pub(crate) fn first_for(
        &self,
        other: &DayBits,
        relation: Relation,
        low: u32,
    ) -> Option<(u32, bool, bool)> {
        if self.words.len() != other.words.len() {
            return None;
        }
        let word = low
            .checked_div(64)
            .and_then(|value| usize::try_from(value).ok())?;
        let bit = low.checked_rem(64)?;
        let mask = u64::MAX.checked_shl(bit).unwrap_or(0);
        for (index, (left, right)) in self
            .words
            .iter()
            .zip(other.words.iter())
            .enumerate()
            .skip(word)
        {
            let mut value = match relation {
                Relation::Eq => left ^ right,
                Relation::Subset => left & !right,
                Relation::Overlap => left & right,
            };
            if index == word {
                value &= mask;
            }
            if value != 0 {
                let found = u32::try_from(index)
                    .ok()?
                    .checked_mul(64)?
                    .checked_add(value.trailing_zeros())?;
                let (left_fires, right_fires) = match relation {
                    Relation::Eq => (self.contains(found), other.contains(found)),
                    Relation::Subset => (true, false),
                    Relation::Overlap => (true, true),
                };
                return Some((found, left_fires, right_fires));
            }
        }
        None
    }

    /// The smallest set bit at or after `low`.
    pub(crate) fn first_at_or_after(&self, low: u32) -> Option<u32> {
        self.first_for(self, Relation::Overlap, low)
            .map(|(bit, _, _)| bit)
    }
}

/// The firing bits of one UTC day for one schedule.
#[derive(Clone)]
pub(crate) struct DayFirings {
    /// A policy cell on this day is uncited; the day cannot decide the question.
    pub(crate) unknown: bool,
    /// The firing bits of the day.
    pub(crate) bits: DayBits,
}

/// The first uncited policy cell met by a scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RdCell {
    /// Why the cell is uncited.
    pub(crate) reason: String,
    /// The policy row that leaves the cell open.
    pub(crate) row: &'static str,
}

/// One side of a day-by-day decision scan.
pub(crate) trait DaySource {
    /// The resolution of this source's day bits.
    fn resolution(&self) -> Resolution;

    /// The firings of UTC day `unix_day`, already deduplicated.
    fn day(&mut self, unix_day: i64) -> Result<DayFirings, CoreError>;

    /// The first uncited policy cell this source met.
    fn rd_cell(&self) -> Option<RdCell>;
}

/// A zoned schedule as a day source: cached signatures on cold days, `resolve` on hot days.
pub(crate) struct ZonedSource<'a, 'r> {
    days: Arc<DaySet>,
    tods: Vec<u32>,
    ctx: &'a EvalCtx<'r>,
    class: DstClass,
    cache: TransitionCache,
    resolution: Resolution,
    fixed: BTreeMap<i32, Box<[DayBits; SIGNATURES]>>,
    rd: Option<RdCell>,
}

impl<'a, 'r> ZonedSource<'a, 'r> {
    /// Build the zoned source over UTC days `[u0, u_end)` with a three-day margin.
    pub(crate) fn new(
        calendar: &CalendarSpec,
        ctx: &'a EvalCtx<'r>,
        class: DstClass,
        from: i64,
        u_end: i64,
        force_seconds: bool,
        state: &mut crate::decide::DecideState,
    ) -> Result<Self, CoreError> {
        let days = state
            .dayset_cache
            .get_or_build(&calendar.day, calendar.months);
        let times = TimeSet {
            hours: calendar.hours,
            minutes: calendar.minutes,
            seconds: calendar.seconds,
        };
        let tods: Vec<u32> = times.tods().collect();
        let zone = ctx.zone();
        let u0 = floor_div(from, DAY_SECONDS);
        let mut cache = TransitionCache::new(zone);
        cache
            .ensure(
                zone,
                u0.saturating_mul(DAY_SECONDS)
                    .saturating_sub(3 * DAY_SECONDS),
                u_end
                    .saturating_mul(DAY_SECONDS)
                    .saturating_add(3 * DAY_SECONDS),
            )
            .map_err(|_| CoreError::Invariant("zoned transition range"))?;
        let offsets = collect_offsets(zone, u0, u_end, &cache)?;
        let whole_minutes = offsets
            .iter()
            .all(|offset| offset.checked_rem(60) == Some(0));
        let resolution = if is_seconds_zero(calendar) && whole_minutes && !force_seconds {
            Resolution::Minutes
        } else {
            Resolution::Seconds
        };
        let fixed = fixed_table(calendar, &offsets, resolution, state)?;
        Ok(Self {
            days,
            tods,
            ctx,
            class,
            cache,
            resolution,
            fixed,
            rd: None,
        })
    }

    fn hot(&self, unix_day: i64) -> bool {
        let start = unix_day.saturating_mul(DAY_SECONDS);
        !self
            .cache
            .in_range(
                start.saturating_sub(3 * DAY_SECONDS),
                start.saturating_add(4 * DAY_SECONDS),
            )
            .is_empty()
    }

    fn cold_day(&self, unix_day: i64) -> Result<DayFirings, CoreError> {
        let offset = offset_at_noon(self.ctx.zone(), unix_day)?;
        let index = signature_index_for(&self.days, unix_day);
        let bits = self
            .fixed
            .get(&offset)
            .and_then(|signatures| signatures.get(index))
            .cloned()
            .ok_or(CoreError::Invariant("cold day has no cached signature"))?;
        Ok(DayFirings {
            unknown: false,
            bits,
        })
    }

    fn hot_day(&mut self, unix_day: i64) -> DayFirings {
        let day_start = unix_day.saturating_mul(DAY_SECONDS);
        let mut bits = DayBits::empty(self.resolution);
        let mut unknown = false;
        for local_day in unix_day.saturating_sub(2)..=unix_day.saturating_add(2) {
            if !self.days.contains(cycle_day(local_day)) {
                continue;
            }
            let base = local_day.saturating_mul(DAY_SECONDS);
            for tod in self.tods.clone() {
                let wall = base.saturating_add(i64::from(tod));
                match resolve(
                    wall,
                    self.ctx.zone(),
                    self.ctx.row(),
                    self.class,
                    &mut self.cache,
                ) {
                    Resolved::None => {}
                    Resolved::One(instant, _) => {
                        insert_day_instant(&mut bits, instant, day_start, self.resolution);
                    }
                    Resolved::Two(first, second) => {
                        insert_day_instant(&mut bits, first, day_start, self.resolution);
                        insert_day_instant(&mut bits, second, day_start, self.resolution);
                    }
                    Resolved::RuntimeDependent(reason) => {
                        unknown = true;
                        if self.rd.is_none() {
                            self.rd = Some(RdCell {
                                reason,
                                row: self.ctx.row().id,
                            });
                        }
                    }
                }
            }
        }
        DayFirings { unknown, bits }
    }
}

impl DaySource for ZonedSource<'_, '_> {
    fn resolution(&self) -> Resolution {
        self.resolution
    }

    fn day(&mut self, unix_day: i64) -> Result<DayFirings, CoreError> {
        if self.hot(unix_day) {
            Ok(self.hot_day(unix_day))
        } else {
            self.cold_day(unix_day)
        }
    }

    fn rd_cell(&self) -> Option<RdCell> {
        self.rd.clone()
    }
}

enum DayFilter {
    Cyclic(Arc<DaySet>),
    Span(Vec<i64>),
}

impl DayFilter {
    fn matches(&self, unix_day: i64) -> bool {
        match self {
            Self::Cyclic(set) => set.contains(cycle_day(unix_day)),
            Self::Span(days) => days.binary_search(&unix_day).is_ok(),
        }
    }
}

/// A finite-span schedule as a day source over `[u0, u_end)`.
pub(crate) struct SpanSource<'a, 'r> {
    days: DayFilter,
    tods: Vec<u32>,
    ctx: &'a EvalCtx<'r>,
    class: DstClass,
    cache: TransitionCache,
    resolution: Resolution,
    rd: Option<RdCell>,
}

impl<'a, 'r> SpanSource<'a, 'r> {
    /// Build the span source over UTC days `[u0, u_end)` with a three-day margin.
    pub(crate) fn new(
        calendar: &CalendarSpec,
        ctx: &'a EvalCtx<'r>,
        class: DstClass,
        from: i64,
        u_end: i64,
        force_seconds: bool,
        state: &mut crate::decide::DecideState,
    ) -> Result<Self, CoreError> {
        let days = match &calendar.years {
            YearSpec::Any => DayFilter::Cyclic(
                state
                    .dayset_cache
                    .get_or_build(&calendar.day, calendar.months),
            ),
            YearSpec::Set(years) => {
                DayFilter::Span(days_in_span(&calendar.day, calendar.months, years))
            }
        };
        let times = TimeSet {
            hours: calendar.hours,
            minutes: calendar.minutes,
            seconds: calendar.seconds,
        };
        let tods: Vec<u32> = times.tods().collect();
        let zone = ctx.zone();
        let u0 = floor_div(from, DAY_SECONDS);
        let mut cache = TransitionCache::new(zone);
        cache
            .ensure(
                zone,
                u0.saturating_mul(DAY_SECONDS)
                    .saturating_sub(3 * DAY_SECONDS),
                u_end
                    .saturating_mul(DAY_SECONDS)
                    .saturating_add(3 * DAY_SECONDS),
            )
            .map_err(|_| CoreError::Invariant("span transition range"))?;
        let offsets = collect_offsets(zone, u0, u_end, &cache)?;
        let whole_minutes = offsets
            .iter()
            .all(|offset| offset.checked_rem(60) == Some(0));
        let resolution = if is_seconds_zero(calendar) && whole_minutes && !force_seconds {
            Resolution::Minutes
        } else {
            Resolution::Seconds
        };
        Ok(Self {
            days,
            tods,
            ctx,
            class,
            cache,
            resolution,
            rd: None,
        })
    }

    fn hot(&self, unix_day: i64) -> bool {
        let start = unix_day.saturating_mul(DAY_SECONDS);
        !self
            .cache
            .in_range(
                start.saturating_sub(3 * DAY_SECONDS),
                start.saturating_add(4 * DAY_SECONDS),
            )
            .is_empty()
    }

    fn insert_local_days(&self, bits: &mut DayBits, unix_day: i64, offset: i32) {
        let day_start = unix_day.saturating_mul(DAY_SECONDS);
        for local_day in unix_day.saturating_sub(2)..=unix_day.saturating_add(2) {
            if !self.days.matches(local_day) {
                continue;
            }
            let base = local_day.saturating_mul(DAY_SECONDS);
            for tod in &self.tods {
                let instant = base
                    .saturating_add(i64::from(*tod))
                    .saturating_sub(i64::from(offset));
                insert_day_instant(bits, instant, day_start, self.resolution);
            }
        }
    }

    fn hot_day(&mut self, unix_day: i64) -> DayFirings {
        let day_start = unix_day.saturating_mul(DAY_SECONDS);
        let mut bits = DayBits::empty(self.resolution);
        let mut unknown = false;
        for local_day in unix_day.saturating_sub(2)..=unix_day.saturating_add(2) {
            if !self.days.matches(local_day) {
                continue;
            }
            let base = local_day.saturating_mul(DAY_SECONDS);
            for tod in self.tods.clone() {
                let wall = base.saturating_add(i64::from(tod));
                match resolve(
                    wall,
                    self.ctx.zone(),
                    self.ctx.row(),
                    self.class,
                    &mut self.cache,
                ) {
                    Resolved::None => {}
                    Resolved::One(instant, _) => {
                        insert_day_instant(&mut bits, instant, day_start, self.resolution);
                    }
                    Resolved::Two(first, second) => {
                        insert_day_instant(&mut bits, first, day_start, self.resolution);
                        insert_day_instant(&mut bits, second, day_start, self.resolution);
                    }
                    Resolved::RuntimeDependent(reason) => {
                        unknown = true;
                        if self.rd.is_none() {
                            self.rd = Some(RdCell {
                                reason,
                                row: self.ctx.row().id,
                            });
                        }
                    }
                }
            }
        }
        DayFirings { unknown, bits }
    }
}

impl DaySource for SpanSource<'_, '_> {
    fn resolution(&self) -> Resolution {
        self.resolution
    }

    fn day(&mut self, unix_day: i64) -> Result<DayFirings, CoreError> {
        if self.hot(unix_day) {
            Ok(self.hot_day(unix_day))
        } else {
            let offset = offset_at_noon(self.ctx.zone(), unix_day)?;
            let mut bits = DayBits::empty(self.resolution);
            self.insert_local_days(&mut bits, unix_day, offset);
            Ok(DayFirings {
                unknown: false,
                bits,
            })
        }
    }

    fn rd_cell(&self) -> Option<RdCell> {
        self.rd.clone()
    }
}

/// Whether this side needs second resolution inside `[from, u_end)`.
pub(crate) fn requires_seconds(
    calendar: &CalendarSpec,
    ctx: &EvalCtx<'_>,
    from: i64,
    u_end: i64,
) -> Result<bool, CoreError> {
    if !is_seconds_zero(calendar) {
        return Ok(true);
    }
    let zone = ctx.zone();
    let u0 = floor_div(from, DAY_SECONDS);
    let mut cache = TransitionCache::new(zone);
    cache
        .ensure(
            zone,
            u0.saturating_mul(DAY_SECONDS)
                .saturating_sub(3 * DAY_SECONDS),
            u_end
                .saturating_mul(DAY_SECONDS)
                .saturating_add(3 * DAY_SECONDS),
        )
        .map_err(|_| CoreError::Invariant("zoned transition range"))?;
    let offsets = collect_offsets(zone, u0, u_end, &cache)?;
    Ok(offsets
        .iter()
        .any(|offset| offset.checked_rem(60) != Some(0)))
}

fn collect_offsets(
    zone: &ZoneRef,
    u0: i64,
    u_end: i64,
    cache: &TransitionCache,
) -> Result<BTreeSet<i32>, CoreError> {
    let mut offsets = BTreeSet::new();
    offsets.insert(offset_at_noon(zone, u0)?);
    offsets.insert(offset_at_noon(zone, u_end.saturating_sub(1))?);
    for transition in cache.transitions() {
        offsets.insert(transition.before);
        offsets.insert(transition.after);
    }
    Ok(offsets)
}

fn fixed_table(
    calendar: &CalendarSpec,
    offsets: &BTreeSet<i32>,
    resolution: Resolution,
    state: &mut crate::decide::DecideState,
) -> Result<BTreeMap<i32, Box<[DayBits; SIGNATURES]>>, CoreError> {
    let mut fixed = BTreeMap::new();
    for offset in offsets {
        let source = FixedSource::new(calendar, *offset, &mut state.dayset_cache);
        let mut bits = Vec::with_capacity(SIGNATURES);
        for index in 0..SIGNATURES {
            let set = source
                .signature(index)
                .ok_or(CoreError::Invariant("signature index outside the table"))?;
            bits.push(DayBits::from_sod_set(set, resolution));
        }
        let boxed: Box<[DayBits; SIGNATURES]> = bits
            .into_boxed_slice()
            .try_into()
            .map_err(|_| CoreError::Invariant("signature table has the wrong size"))?;
        fixed.insert(*offset, boxed);
    }
    Ok(fixed)
}

fn insert_day_instant(bits: &mut DayBits, instant: i64, day_start: i64, resolution: Resolution) {
    let difference = instant.saturating_sub(day_start);
    if let Ok(sod) = u32::try_from(difference)
        && sod < 86_400
    {
        bits.insert_sod(sod, resolution);
    }
}

fn offset_at_noon(zone: &ZoneRef, unix_day: i64) -> Result<i32, CoreError> {
    let noon = unix_day.saturating_mul(DAY_SECONDS).saturating_add(43_200);
    let instant =
        Timestamp::from_second(noon).map_err(|_| CoreError::Invariant("noon out of range"))?;
    Ok(zone.offset_at(instant))
}

fn is_seconds_zero(calendar: &CalendarSpec) -> bool {
    let mut values = calendar.seconds.iter();
    values.next() == Some(0) && values.next().is_none()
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
