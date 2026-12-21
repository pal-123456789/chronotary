//! Occurrence engine: next, prev, iter and count.

mod anchored;
mod count;
mod timeset;
mod utc;
mod zoned;

pub use timeset::{SodSet, TimeSet};

/// The first unix day after the exhaustive Theorem 2 horizon (2200-01-01 + 146,097 days).
pub(crate) const HORIZON_UNIX_DAY: i64 = 84_006 + 146_097;

use std::sync::Arc;

use jiff::Timestamp;

use crate::cal::{
    CYCLE_DAYS, civil_from_days, cycle_day, cycle_index, days_in_span, floor_div, floor_mod,
    unix_day_of,
};
use crate::cal::{DaySet, DaySetCache};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::{CalendarSpec, DstClass, Schedule, Trigger, YearSpec};
use crate::limits::Limits;
use crate::tz::{Classified, DstNote, PolicyRow, TransitionCache, ZoneRef, classify, default_row};

/// One firing of a schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// The firing instant.
    pub instant: Timestamp,
    /// The local wall-clock time at the firing.
    pub local: jiff::civil::DateTime,
    /// The UTC offset east of UTC in seconds at the firing.
    pub offset_seconds: i32,
    /// Why a policy moved or duplicated the firing.
    pub dst_note: Option<DstNote>,
}

/// Why no further firing exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoNextReason {
    /// The day rule or time set is empty.
    EmptySet,
    /// The year span has ended or the domain start is reached.
    SpanExhausted,
    /// The schedule never fires again, by the Theorem 2 horizon proof.
    HorizonProof,
}

/// The evaluation context of one schedule.
pub struct EvalCtx<'r> {
    zone: ZoneRef,
    row: &'r PolicyRow,
    anchor: Option<Timestamp>,
    limits: Limits,
    zone_assumed: bool,
}

impl<'r> EvalCtx<'r> {
    /// Build the evaluation context for a schedule.
    ///
    /// The zone always comes from the schedule; the row is `policy` or the
    /// runtime's default row. A missing anchor on an anchored schedule is E202.
    pub fn for_schedule(
        schedule: &Schedule,
        policy: Option<&'r PolicyRow>,
        anchor: Option<Timestamp>,
        limits: Limits,
    ) -> Result<Self, Diagnostics> {
        let zone = match &schedule.zone {
            Some(spec) => ZoneRef::from_spec(spec).map_err(Diagnostics::one)?,
            None => ZoneRef::utc(),
        };
        let row = match policy {
            Some(row) => row,
            None => default_row(schedule.runtime, &zone).map_err(Diagnostics::one)?,
        };
        match &schedule.trigger {
            Trigger::Calendar(calendar) if calendar.nondeterministic => {
                return Err(Diagnostics::one(Diagnostic::new(
                    ErrorCode::NondeterministicField,
                )));
            }
            Trigger::Reboot => {
                return Err(Diagnostics::one(Diagnostic::new(ErrorCode::NotTimeBased)));
            }
            Trigger::Anchored { .. } if anchor.is_none() => {
                return Err(Diagnostics::one(Diagnostic::new(ErrorCode::AnchorRequired)));
            }
            Trigger::Calendar(_) | Trigger::Anchored { .. } | Trigger::Once { .. } => {}
        }
        Ok(Self {
            zone_assumed: schedule.zone.is_none(),
            zone,
            row,
            anchor,
            limits,
        })
    }

    /// The resolved zone.
    pub fn zone(&self) -> &ZoneRef {
        &self.zone
    }

    /// The borrowed DST policy row.
    pub fn row(&self) -> &'r PolicyRow {
        self.row
    }

    /// The anchor of an anchored schedule.
    pub fn anchor(&self) -> Option<Timestamp> {
        self.anchor
    }

    /// The effective limits.
    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Whether the schedule had no zone and UTC was assumed.
    pub fn zone_assumed(&self) -> bool {
        self.zone_assumed
    }
}

/// The firing days of a calendar schedule, either cyclic or a finite span.
pub(crate) struct DaySource {
    set: Option<Arc<DaySet>>,
    span: Option<Vec<i64>>,
}

impl DaySource {
    /// Build the day source from a calendar specification.
    pub(crate) fn new(calendar: &CalendarSpec, cache: &mut DaySetCache) -> Self {
        match &calendar.years {
            YearSpec::Any => Self {
                set: Some(cache.get_or_build(&calendar.day, calendar.months)),
                span: None,
            },
            YearSpec::Set(years) => Self {
                set: None,
                span: Some(days_in_span(&calendar.day, calendar.months, years)),
            },
        }
    }

    /// Whether no day ever matches.
    pub(crate) fn is_empty(&self) -> bool {
        self.set.as_ref().is_some_and(|set| set.is_empty())
            || self.span.as_ref().is_some_and(Vec::is_empty)
    }

    /// Whether the day set is a finite year span.
    pub(crate) fn is_finite(&self) -> bool {
        self.span.is_some()
    }

    /// Whether unix day `day` matches.
    pub(crate) fn matches(&self, day: i64) -> bool {
        if let Some(set) = &self.set {
            return set.contains(cycle_day(day));
        }
        self.span
            .as_ref()
            .is_some_and(|span| span.binary_search(&day).is_ok())
    }

    /// The first matching day at or after `day`.
    pub(crate) fn next_match_day(&self, day: i64) -> Option<i64> {
        if let Some(span) = &self.span {
            let index = span.partition_point(|value| *value < day);
            return span.get(index).copied();
        }
        let set = self.set.as_ref()?;
        let cycle = cycle_day(day);
        let index = cycle_index(day);
        let next = set.next_set_at_or_after(cycle)?;
        let index = if next < cycle {
            index.checked_add(1)?
        } else {
            index
        };
        Some(unix_day_of(index, next))
    }

    /// The last matching day at or before `day`.
    pub(crate) fn prev_match_day(&self, day: i64) -> Option<i64> {
        if let Some(span) = &self.span {
            let index = span.partition_point(|value| *value <= day);
            return index
                .checked_sub(1)
                .and_then(|slot| span.get(slot).copied());
        }
        let set = self.set.as_ref()?;
        let cycle = cycle_day(day);
        let index = cycle_index(day);
        let previous = set.prev_set_at_or_before(cycle)?;
        let index = if previous > cycle {
            index.checked_sub(1)?
        } else {
            index
        };
        Some(unix_day_of(index, previous))
    }

    /// The number of matching days in `[lo, hi)`.
    pub(crate) fn days_in(&self, lo: i64, hi: i64) -> u64 {
        if lo >= hi {
            return 0;
        }
        if let Some(span) = &self.span {
            let first = span.partition_point(|value| *value < lo);
            let last = span.partition_point(|value| *value < hi);
            return u64::try_from(last.saturating_sub(first)).unwrap_or(0);
        }
        let Some(set) = &self.set else {
            return 0;
        };
        let start_day = cycle_day(lo);
        let start_cycle = cycle_index(lo);
        let end_day = cycle_day(hi);
        let end_cycle = cycle_index(hi);
        if start_cycle == end_cycle {
            return u64::from(set.count_range(start_day, end_day));
        }
        let head = u64::from(set.count_range(start_day, CYCLE_DAYS));
        let tail = u64::from(set.count_range(0, end_day));
        let middle_cycles = u64::try_from(
            end_cycle
                .saturating_sub(start_cycle)
                .saturating_sub(1)
                .max(0),
        )
        .unwrap_or(0);
        let middle = middle_cycles.saturating_mul(u64::from(set.count()));
        head.saturating_add(tail).saturating_add(middle)
    }

    /// Why no further matching day was found.
    pub(crate) fn empty_reason(&self) -> NoNextReason {
        if self.is_empty() {
            NoNextReason::EmptySet
        } else if self.is_finite() {
            NoNextReason::SpanExhausted
        } else {
            NoNextReason::EmptySet
        }
    }
}

struct Engine<'a, 'r> {
    schedule: &'a Schedule,
    ctx: &'a EvalCtx<'r>,
    days: Option<DaySource>,
    cache: TransitionCache,
    class: DstClass,
}

impl<'a, 'r> Engine<'a, 'r> {
    fn new(schedule: &'a Schedule, ctx: &'a EvalCtx<'r>) -> Self {
        let days = match &schedule.trigger {
            Trigger::Calendar(calendar) => {
                let mut day_cache = DaySetCache::new();
                Some(DaySource::new(calendar, &mut day_cache))
            }
            Trigger::Anchored { .. } | Trigger::Reboot | Trigger::Once { .. } => None,
        };
        Self {
            schedule,
            ctx,
            days,
            cache: TransitionCache::new(ctx.zone()),
            class: schedule.flags.dst_class(),
        }
    }

    fn next_with_reason(
        &mut self,
        after: Timestamp,
    ) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        let Trigger::Calendar(calendar) = &self.schedule.trigger else {
            return next_non_calendar(self.schedule, after, self.ctx);
        };
        if calendar.nondeterministic {
            return Err(Diagnostics::one(Diagnostic::new(
                ErrorCode::NondeterministicField,
            )));
        }
        let Some(days) = self.days.as_ref() else {
            return Err(internal("calendar days missing"));
        };
        let times = TimeSet {
            hours: calendar.hours,
            minutes: calendar.minutes,
            seconds: calendar.seconds,
        };
        if times.count_per_day() == 0 || days.is_empty() {
            return Ok(Err(NoNextReason::EmptySet));
        }
        if let Some(offset) = utc::fixed_offset(self.ctx.zone()) {
            return match utc::next(days, &times, offset, after) {
                Ok(instant) => Ok(Ok(occurrence_at(instant, self.ctx, None)?)),
                Err(reason) => Ok(Err(reason)),
            };
        }
        zoned::next(days, &times, self.ctx, self.class, after, &mut self.cache)
    }

    fn prev_with_reason(
        &mut self,
        before: Timestamp,
    ) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        let Trigger::Calendar(calendar) = &self.schedule.trigger else {
            return prev_non_calendar(self.schedule, before, self.ctx);
        };
        if calendar.nondeterministic {
            return Err(Diagnostics::one(Diagnostic::new(
                ErrorCode::NondeterministicField,
            )));
        }
        let Some(days) = self.days.as_ref() else {
            return Err(internal("calendar days missing"));
        };
        let times = TimeSet {
            hours: calendar.hours,
            minutes: calendar.minutes,
            seconds: calendar.seconds,
        };
        if times.count_per_day() == 0 || days.is_empty() {
            return Ok(Err(NoNextReason::EmptySet));
        }
        if let Some(offset) = utc::fixed_offset(self.ctx.zone()) {
            return match utc::prev(days, &times, offset, before) {
                Ok(instant) => Ok(Ok(occurrence_at(instant, self.ctx, None)?)),
                Err(reason) => Ok(Err(reason)),
            };
        }
        zoned::prev(days, &times, self.ctx, self.class, before, &mut self.cache)
    }
}

/// The first firing strictly after `after`.
pub fn next(
    schedule: &Schedule,
    after: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Option<Occurrence>, Diagnostics> {
    next_with_reason(schedule, after, ctx).map(Result::ok)
}

/// The first firing strictly after `after`, or the reason there is none.
pub fn next_with_reason(
    schedule: &Schedule,
    after: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let mut engine = Engine::new(schedule, ctx);
    engine.next_with_reason(after)
}

/// The resolved shape of one AWS `at()` trigger.
pub(crate) enum OnceResolution {
    /// A normal wall time, mapped to one instant.
    Single(i64),
    /// A gap or overlap: the answer is runtime-dependent between two bounds.
    RuntimeDependent {
        /// The earliest possible instant.
        lower: i64,
        /// The latest possible instant.
        upper: i64,
        /// Why the runtime does not document this case.
        reason: String,
        /// The local time happens twice, so both bounds are real candidates.
        overlap: bool,
    },
}

fn once_wall_seconds(local: jiff::civil::DateTime) -> i64 {
    let days = crate::cal::days_from_civil(
        i32::from(local.year()),
        u8::try_from(local.month()).unwrap_or(1),
        u8::try_from(local.day()).unwrap_or(1),
    );
    days.saturating_mul(86_400)
        .saturating_add(i64::from(local.hour()).saturating_mul(3_600))
        .saturating_add(i64::from(local.minute()).saturating_mul(60))
        .saturating_add(i64::from(local.second()))
}

/// Resolve an `at()` local time under its zone and policy row.
pub(crate) fn once_resolution(local: jiff::civil::DateTime, ctx: &EvalCtx<'_>) -> OnceResolution {
    let wall = once_wall_seconds(local);
    let mut cache = TransitionCache::new(ctx.zone());
    match classify(wall, ctx.zone(), &mut cache) {
        Classified::Normal { offset } => {
            OnceResolution::Single(wall.saturating_sub(i64::from(offset)))
        }
        // WHY: AWS documents neither the gap nor the overlap case for at(); D-R04-09.
        Classified::Gap { t } => OnceResolution::RuntimeDependent {
            lower: wall.saturating_sub(i64::from(t.after)),
            upper: wall.saturating_sub(i64::from(t.before)),
            reason: "AWS does not document at() in a DST gap".to_string(),
            overlap: false,
        },
        Classified::Fold { t } => OnceResolution::RuntimeDependent {
            lower: wall.saturating_sub(i64::from(t.before)),
            upper: wall.saturating_sub(i64::from(t.after)),
            reason: "AWS does not document at() in a DST overlap".to_string(),
            overlap: true,
        },
    }
}

fn next_once(
    local: jiff::civil::DateTime,
    after: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let start = floor_second(after).saturating_add(1);
    match once_resolution(local, ctx) {
        OnceResolution::Single(instant) => {
            if instant >= start {
                Ok(Ok(occurrence_at(instant, ctx, None)?))
            } else {
                Ok(Err(NoNextReason::SpanExhausted))
            }
        }
        OnceResolution::RuntimeDependent {
            lower,
            upper,
            reason,
            overlap,
        } => {
            // WHY: only real candidate instants; see zoned::marker_instants.
            let candidates = [Some(lower), overlap.then_some(upper)];
            let Some(marker) = candidates.into_iter().flatten().find(|at| *at >= start) else {
                return Ok(Err(NoNextReason::SpanExhausted));
            };
            Ok(Ok(occurrence_at(
                marker,
                ctx,
                Some(DstNote::RuntimeDependent { reason }),
            )?))
        }
    }
}

fn prev_once(
    local: jiff::civil::DateTime,
    before: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let last = strict_before_second(before);
    match once_resolution(local, ctx) {
        OnceResolution::Single(instant) => {
            if instant <= last {
                Ok(Ok(occurrence_at(instant, ctx, None)?))
            } else {
                Ok(Err(NoNextReason::SpanExhausted))
            }
        }
        OnceResolution::RuntimeDependent {
            lower,
            upper,
            reason,
            overlap,
        } => {
            let candidates = [overlap.then_some(upper), Some(lower)];
            let Some(marker) = candidates.into_iter().flatten().find(|at| *at <= last) else {
                return Ok(Err(NoNextReason::SpanExhausted));
            };
            Ok(Ok(occurrence_at(
                marker,
                ctx,
                Some(DstNote::RuntimeDependent { reason }),
            )?))
        }
    }
}

fn next_non_calendar(
    schedule: &Schedule,
    after: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    match &schedule.trigger {
        Trigger::Anchored { period_seconds } => {
            let Some(anchor) = ctx.anchor() else {
                return Err(Diagnostics::one(Diagnostic::new(ErrorCode::AnchorRequired)));
            };
            match anchored::next(anchor, *period_seconds, after) {
                Some(instant) => Ok(Ok(occurrence_at(instant, ctx, None)?)),
                None => Ok(Err(NoNextReason::SpanExhausted)),
            }
        }
        Trigger::Once { local } => next_once(*local, after, ctx),
        Trigger::Reboot => Err(Diagnostics::one(Diagnostic::new(ErrorCode::NotTimeBased))),
        Trigger::Calendar(_) => Err(internal("calendar trigger reached the non-calendar branch")),
    }
}

/// The last firing strictly before `before`.
pub fn prev(
    schedule: &Schedule,
    before: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Option<Occurrence>, Diagnostics> {
    prev_with_reason(schedule, before, ctx).map(Result::ok)
}

/// The last firing strictly before `before`, or the reason there is none.
pub(crate) fn prev_with_reason(
    schedule: &Schedule,
    before: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let mut engine = Engine::new(schedule, ctx);
    engine.prev_with_reason(before)
}

fn prev_non_calendar(
    schedule: &Schedule,
    before: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    match &schedule.trigger {
        Trigger::Anchored { period_seconds } => {
            let Some(anchor) = ctx.anchor() else {
                return Err(Diagnostics::one(Diagnostic::new(ErrorCode::AnchorRequired)));
            };
            match anchored::prev(anchor, *period_seconds, before) {
                Some(instant) => Ok(Ok(occurrence_at(instant, ctx, None)?)),
                None => Ok(Err(NoNextReason::SpanExhausted)),
            }
        }
        Trigger::Once { local } => prev_once(*local, before, ctx),
        Trigger::Reboot => Err(Diagnostics::one(Diagnostic::new(ErrorCode::NotTimeBased))),
        Trigger::Calendar(_) => Err(internal("calendar trigger reached the non-calendar branch")),
    }
}

/// The firing occurrences at or after `from`, in ascending order.
pub fn iter<'a>(
    schedule: &'a Schedule,
    from: Timestamp,
    ctx: &'a EvalCtx<'a>,
) -> Result<OccurrenceIter<'a>, Diagnostics> {
    let engine = Engine::new(schedule, ctx);
    Ok(OccurrenceIter {
        engine,
        cursor: ceil_second(from).saturating_sub(1),
        reason: None,
        done: false,
    })
}

/// An iterator over the firing occurrences at or after its start instant.
pub struct OccurrenceIter<'a> {
    engine: Engine<'a, 'a>,
    cursor: i64,
    reason: Option<NoNextReason>,
    done: bool,
}

impl OccurrenceIter<'_> {
    /// Why the iterator ended, once it has ended.
    pub fn end_reason(&self) -> Option<NoNextReason> {
        self.reason
    }
}

impl Iterator for OccurrenceIter<'_> {
    type Item = Occurrence;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let Ok(after) = Timestamp::from_second(self.cursor) else {
            self.done = true;
            return None;
        };
        match self.engine.next_with_reason(after) {
            Ok(Ok(occurrence)) => {
                self.cursor = occurrence.instant.as_second();
                Some(occurrence)
            }
            Ok(Err(reason)) => {
                self.reason = Some(reason);
                self.done = true;
                None
            }
            Err(_) => {
                self.done = true;
                None
            }
        }
    }
}

/// Count the distinct firing instants in `[from, to)`.
pub fn count(
    schedule: &Schedule,
    from: Timestamp,
    to: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<u64, Diagnostics> {
    count::count(schedule, from, to, ctx)
}

/// Whether the schedule fires at exactly `at`.
pub fn contains(
    schedule: &Schedule,
    at: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<bool, Diagnostics> {
    let millis = at.as_millisecond();
    if millis.rem_euclid(1000) != 0 {
        return Ok(false);
    }
    let second = millis.div_euclid(1000);
    if second < 0 {
        return Ok(false);
    }
    let before =
        Timestamp::from_second(second.saturating_sub(1)).map_err(|_| instant_out_of_range())?;
    match next_with_reason(schedule, before, ctx)? {
        Ok(occurrence) => Ok(occurrence.instant.as_second() == second),
        Err(_) => Ok(false),
    }
}

/// Build an occurrence from an instant and its DST note.
pub(crate) fn occurrence_at(
    instant_secs: i64,
    ctx: &EvalCtx<'_>,
    note: Option<DstNote>,
) -> Result<Occurrence, Diagnostics> {
    let instant = Timestamp::from_second(instant_secs).map_err(|_| instant_out_of_range())?;
    let offset = ctx.zone().offset_at(instant);
    let wall = instant_secs.saturating_add(i64::from(offset));
    let local = civil_from_wall_seconds(wall)?;
    Ok(Occurrence {
        instant,
        local,
        offset_seconds: offset,
        dst_note: note,
    })
}

pub(crate) fn floor_second(timestamp: Timestamp) -> i64 {
    timestamp.as_millisecond().div_euclid(1000)
}

pub(crate) fn ceil_second(timestamp: Timestamp) -> i64 {
    let millis = timestamp.as_millisecond();
    let second = millis.div_euclid(1000);
    if millis.rem_euclid(1000) == 0 {
        second
    } else {
        second.saturating_add(1)
    }
}

pub(crate) fn strict_before_second(timestamp: Timestamp) -> i64 {
    let millis = timestamp.as_millisecond();
    let second = millis.div_euclid(1000);
    if millis.rem_euclid(1000) == 0 {
        second.saturating_sub(1)
    } else {
        second
    }
}

pub(crate) fn civil_from_wall_seconds(
    wall_secs: i64,
) -> Result<jiff::civil::DateTime, Diagnostics> {
    let days = floor_div(wall_secs, 86_400);
    let sod = floor_mod(wall_secs, 86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = i8::try_from(sod.checked_div(3_600).unwrap_or(0)).unwrap_or(0);
    let minute = i8::try_from(
        sod.checked_rem(3_600)
            .unwrap_or(0)
            .checked_div(60)
            .unwrap_or(0),
    )
    .unwrap_or(0);
    let second = i8::try_from(sod.checked_rem(60).unwrap_or(0)).unwrap_or(0);
    let date = jiff::civil::Date::new(
        i16::try_from(year).map_err(|_| instant_out_of_range())?,
        i8::try_from(month).map_err(|_| instant_out_of_range())?,
        i8::try_from(day).map_err(|_| instant_out_of_range())?,
    )
    .map_err(|_| instant_out_of_range())?;
    Ok(date.at(hour, minute, second, 0))
}

fn instant_out_of_range() -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InstantOutOfRange))
}

fn internal(why: &'static str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why))
}

#[cfg(test)]
mod tests {
    use super::{EvalCtx, NoNextReason, prev_with_reason};
    use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
    use crate::limits::Limits;
    use jiff::Timestamp;

    /// Previous before 1970 is `SpanExhausted`, the existing reason, not a new one.
    /// T-09-038
    #[test]
    fn t_09_038_prev_before_the_domain_is_span_exhausted() {
        let schedule = parse(
            "0 0 1 1 *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("vixie schedule parses");
        let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .expect("context builds");
        let before = "1970-01-01T00:00:00Z"
            .parse::<Timestamp>()
            .expect("test instant parses");
        assert_eq!(
            prev_with_reason(&schedule, before, &ctx).expect("prev succeeds"),
            Err(NoNextReason::SpanExhausted)
        );
    }
}
