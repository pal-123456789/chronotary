//! Zoned occurrence search with an ordered buffer, dedup and the horizon proof.

use std::collections::BTreeMap;

use jiff::Timestamp;

use super::{
    DaySource, EvalCtx, HORIZON_UNIX_DAY, NoNextReason, Occurrence, TimeSet, floor_second,
    occurrence_at, strict_before_second,
};
use crate::cal::{CYCLE_DAYS, floor_div};
use crate::error::Diagnostics;
use crate::ir::DstClass;
use crate::tz::{Classified, DstNote, Resolved, TransitionCache, ZoneRef, classify, resolve};

const DAY: i64 = 86_400;
const SAFETY_MARGIN: i64 = 40 * 3_600;

struct Zoned<'a, 'r> {
    days: &'a DaySource,
    times: &'a TimeSet,
    ctx: &'a EvalCtx<'r>,
    class: DstClass,
    cache: &'a mut TransitionCache,
    buffer: BTreeMap<i64, Option<DstNote>>,
    start: i64,
    last: i64,
}

impl<'a, 'r> Zoned<'a, 'r> {
    fn new(
        days: &'a DaySource,
        times: &'a TimeSet,
        ctx: &'a EvalCtx<'r>,
        class: DstClass,
        start: i64,
        last: i64,
        cache: &'a mut TransitionCache,
    ) -> Self {
        Self {
            days,
            times,
            ctx,
            class,
            cache,
            buffer: BTreeMap::new(),
            start,
            last,
        }
    }

    fn insert(&mut self, instant: i64, note: Option<DstNote>) {
        if instant >= self.start {
            self.buffer.entry(instant).or_insert(note);
        }
    }

    fn insert_before(&mut self, instant: i64, note: Option<DstNote>) {
        if instant >= 0 && instant <= self.last {
            self.buffer.entry(instant).or_insert(note);
        }
    }

    fn resolve_next(&mut self, wall: i64) {
        match resolve(
            wall,
            self.ctx.zone(),
            self.ctx.row(),
            self.class,
            self.cache,
        ) {
            Resolved::None => {}
            Resolved::One(instant, note) => self.insert(instant, note),
            Resolved::Two(first, second) => {
                let row = self.ctx.row().id;
                self.insert(first, Some(DstNote::FoldFirst { row }));
                self.insert(second, Some(DstNote::FoldSecond { row }));
            }
            Resolved::RuntimeDependent(reason) => {
                let (lower, upper) = marker_bounds(wall, self.ctx.zone(), self.cache);
                if upper >= self.start {
                    let key = lower.max(self.start);
                    self.buffer
                        .entry(key)
                        .or_insert(Some(DstNote::RuntimeDependent { reason }));
                }
            }
        }
    }

    fn resolve_prev(&mut self, wall: i64) {
        match resolve(
            wall,
            self.ctx.zone(),
            self.ctx.row(),
            self.class,
            self.cache,
        ) {
            Resolved::None => {}
            Resolved::One(instant, note) => self.insert_before(instant, note),
            Resolved::Two(first, second) => {
                let row = self.ctx.row().id;
                self.insert_before(first, Some(DstNote::FoldFirst { row }));
                self.insert_before(second, Some(DstNote::FoldSecond { row }));
            }
            Resolved::RuntimeDependent(reason) => {
                let (lower, upper) = marker_bounds(wall, self.ctx.zone(), self.cache);
                if lower <= self.last && upper >= 0 {
                    let key = upper.min(self.last);
                    self.buffer
                        .entry(key)
                        .or_insert(Some(DstNote::RuntimeDependent { reason }));
                }
            }
        }
    }

    fn process_next_day(&mut self, day: i64) {
        if is_hot(self.cache, day) {
            for tod in self.times.tods() {
                let wall = civil_secs(day).saturating_add(i64::from(tod));
                self.resolve_next(wall);
            }
            return;
        }
        let offset = offset_at_day(self.ctx.zone(), day);
        let min_sod = self
            .start
            .saturating_add(i64::from(offset))
            .saturating_sub(civil_secs(day));
        if min_sod >= DAY {
            return;
        }
        let sod = u32::try_from(min_sod.max(0)).unwrap_or(0);
        if let Some(tod) = self.times.next_tod_at_or_after(sod) {
            let instant = civil_secs(day)
                .saturating_add(i64::from(tod))
                .saturating_sub(i64::from(offset));
            self.insert(instant, None);
        }
    }

    fn process_prev_day(&mut self, day: i64) {
        if is_hot(self.cache, day) {
            for tod in self.times.tods() {
                let wall = civil_secs(day).saturating_add(i64::from(tod));
                self.resolve_prev(wall);
            }
            return;
        }
        let offset = offset_at_day(self.ctx.zone(), day);
        let max_sod = self
            .last
            .saturating_add(i64::from(offset))
            .saturating_sub(civil_secs(day));
        if max_sod < 0 {
            return;
        }
        let sod = u32::try_from(max_sod.min(DAY.saturating_sub(1))).unwrap_or(0);
        if let Some(tod) = self.times.prev_tod_at_or_before(sod) {
            let instant = civil_secs(day)
                .saturating_add(i64::from(tod))
                .saturating_sub(i64::from(offset));
            self.insert_before(instant, None);
        }
    }

    fn run_next(
        mut self,
        first_day: i64,
        limit_day: i64,
    ) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        let mut day = first_day;
        loop {
            let Some(match_day) = self.days.next_match_day(day) else {
                return self.finish_next(false);
            };
            if match_day > limit_day {
                return self.finish_next(true);
            }
            self.process_next_day(match_day);
            let safe = civil_secs(match_day.saturating_add(1)).saturating_sub(SAFETY_MARGIN);
            if safe > self.start
                && let Some((&instant, note)) = self.buffer.range(self.start..safe).next()
            {
                return Ok(Ok(occurrence_at(instant, self.ctx, note.clone())?));
            }
            day = match_day.saturating_add(1);
            if day > limit_day {
                return self.finish_next(true);
            }
        }
    }

    fn finish_next(
        &self,
        horizon_hit: bool,
    ) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        if let Some((&instant, note)) = self.buffer.range(self.start..).next() {
            return Ok(Ok(occurrence_at(instant, self.ctx, note.clone())?));
        }
        if horizon_hit {
            Ok(Err(NoNextReason::HorizonProof))
        } else {
            Ok(Err(self.days.empty_reason()))
        }
    }

    fn run_prev(mut self, first_day: i64) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        let mut day = first_day;
        loop {
            let Some(match_day) = self.days.prev_match_day(day) else {
                return self.finish_prev();
            };
            if match_day < -1 {
                return self.finish_prev();
            }
            self.process_prev_day(match_day);
            let safe = civil_secs(match_day).saturating_add(SAFETY_MARGIN);
            if let Some((&instant, note)) = self.buffer.range(..=self.last).next_back()
                && (instant > safe || match_day == -1)
            {
                return Ok(Ok(occurrence_at(instant, self.ctx, note.clone())?));
            }
            if match_day == -1 {
                return self.finish_prev();
            }
            day = match_day.saturating_sub(1);
        }
    }

    fn finish_prev(&self) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
        if let Some((&instant, note)) = self.buffer.range(..=self.last).next_back() {
            return Ok(Ok(occurrence_at(instant, self.ctx, note.clone())?));
        }
        if self.days.is_empty() {
            Ok(Err(NoNextReason::EmptySet))
        } else {
            Ok(Err(NoNextReason::SpanExhausted))
        }
    }
}

/// The first zoned firing strictly after `after`.
pub(crate) fn next(
    days: &DaySource,
    times: &TimeSet,
    ctx: &EvalCtx<'_>,
    class: DstClass,
    after: Timestamp,
    cache: &mut TransitionCache,
) -> Result<Result<super::Occurrence, NoNextReason>, Diagnostics> {
    let start = floor_second(after).saturating_add(1).max(0);
    let after_day = local_day(ctx.zone(), start);
    let limit_day = if after_day > HORIZON_UNIX_DAY {
        after_day.saturating_add(i64::from(CYCLE_DAYS))
    } else {
        HORIZON_UNIX_DAY
    };
    let first_day = after_day.saturating_sub(3);
    cache
        .ensure(
            ctx.zone(),
            civil_secs(first_day.saturating_sub(3)),
            civil_secs(limit_day.saturating_add(3)),
        )
        .map_err(Diagnostics::one)?;
    let zoned = Zoned::new(days, times, ctx, class, start, 0, cache);
    zoned.run_next(first_day, limit_day)
}

/// The last zoned firing strictly before `before`.
pub(crate) fn prev(
    days: &DaySource,
    times: &TimeSet,
    ctx: &EvalCtx<'_>,
    class: DstClass,
    before: Timestamp,
    cache: &mut TransitionCache,
) -> Result<Result<super::Occurrence, NoNextReason>, Diagnostics> {
    let last = strict_before_second(before);
    if last < 0 {
        return Ok(Err(NoNextReason::SpanExhausted));
    }
    let before_day = local_day(ctx.zone(), last);
    let first_day = before_day.saturating_add(3);
    cache
        .ensure(
            ctx.zone(),
            civil_secs(-3),
            civil_secs(first_day.saturating_add(3)),
        )
        .map_err(Diagnostics::one)?;
    let zoned = Zoned::new(days, times, ctx, class, 0, last, cache);
    zoned.run_prev(first_day)
}

fn civil_secs(day: i64) -> i64 {
    day.saturating_mul(DAY)
}

fn local_day(zone: &ZoneRef, instant: i64) -> i64 {
    let offset = Timestamp::from_second(instant).map_or(0, |timestamp| zone.offset_at(timestamp));
    floor_div(instant.saturating_add(i64::from(offset)), DAY)
}

fn offset_at_day(zone: &ZoneRef, day: i64) -> i32 {
    let noon = civil_secs(day).saturating_add(43_200);
    Timestamp::from_second(noon).map_or(0, |timestamp| zone.offset_at(timestamp))
}

fn is_hot(cache: &TransitionCache, day: i64) -> bool {
    !cache.around_wall(civil_secs(day)).is_empty()
}

fn marker_bounds(wall: i64, zone: &ZoneRef, cache: &mut TransitionCache) -> (i64, i64) {
    match classify(wall, zone, cache) {
        Classified::Fold { t } => (
            wall.saturating_sub(i64::from(t.before)),
            wall.saturating_sub(i64::from(t.after)),
        ),
        Classified::Gap { t } => (
            wall.saturating_sub(i64::from(t.after)),
            wall.saturating_sub(i64::from(t.before)),
        ),
        Classified::Normal { offset } => {
            let instant = wall.saturating_sub(i64::from(offset));
            (instant, instant)
        }
    }
}
