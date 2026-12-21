//! Exact occurrence counts for UTC, fixed and zoned schedules.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;

use super::anchored;
use super::utc;
use super::{
    DaySource, EvalCtx, OnceResolution, TimeSet, ceil_second, floor_second, once_resolution,
};
use crate::cal::{DaySetCache, civil_from_days, days_from_civil, floor_div, floor_mod, month_len};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::{CalendarSpec, DstClass, Schedule, Trigger};
use crate::limits::Limits;
use crate::tz::{Resolved, TransitionCache, ZoneRef, resolve};

const DAY: i64 = 86_400;

fn window_reversed() -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::WindowReversed)
            .hint("--to must not be earlier than --from (the window is [from, to))"),
    )
}

fn budget(message: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::SearchBudget);
    diagnostic.message = message.to_string();
    diagnostic.hint = Some("use count or a narrower window".to_string());
    Diagnostics::one(diagnostic)
}

/// Check the half-open window rules shared by `count` and `list`.
pub(crate) fn check_window(
    from: Timestamp,
    to: Timestamp,
    limits: &Limits,
) -> Result<(), Diagnostics> {
    if to < from {
        return Err(window_reversed());
    }
    if to == from {
        return Ok(());
    }
    if exceeds_years(from, to, limits.max_window_years) {
        let message = format!("window is longer than {} years", limits.max_window_years);
        return Err(budget(&message));
    }
    Ok(())
}

fn exceeds_years(from: Timestamp, to: Timestamp, years: u32) -> bool {
    let start = floor_second(from);
    let end = ceil_second(to);
    if end <= start {
        return false;
    }
    let limit = add_years(start, years);
    end > limit
}

fn add_years(secs: i64, years: u32) -> i64 {
    let days = floor_div(secs, DAY);
    let sod = floor_mod(secs, DAY);
    let (year, month, day) = civil_from_days(days);
    let new_year = year.saturating_add(i32::try_from(years).unwrap_or(i32::MAX));
    let new_day = day.min(month_len(new_year, month));
    let new_days = days_from_civil(new_year, month, new_day);
    new_days.saturating_mul(DAY).saturating_add(sod)
}

/// Count the distinct firing instants in `[from, to)`.
pub(crate) fn count(
    schedule: &Schedule,
    from: Timestamp,
    to: Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<u64, Diagnostics> {
    check_window(from, to, ctx.limits())?;
    let start = ceil_second(from);
    let end = ceil_second(to);
    if end <= start {
        return Ok(0);
    }
    match &schedule.trigger {
        Trigger::Calendar(calendar) => {
            if calendar.nondeterministic {
                return Err(Diagnostics::one(Diagnostic::new(
                    ErrorCode::NondeterministicField,
                )));
            }
            count_calendar(calendar, start, end, ctx, schedule.flags.dst_class())
        }
        Trigger::Anchored { period_seconds } => {
            let Some(anchor) = ctx.anchor() else {
                return Err(Diagnostics::one(Diagnostic::new(ErrorCode::AnchorRequired)));
            };
            Ok(anchored::count(anchor, *period_seconds, from, to))
        }
        Trigger::Once { local } => match once_resolution(*local, ctx) {
            OnceResolution::Single(instant) => Ok(u64::from(instant >= start && instant < end)),
            OnceResolution::RuntimeDependent {
                lower,
                upper,
                reason,
                ..
            } => {
                if upper >= start && lower < end {
                    let diagnostic =
                        Diagnostic::new(ErrorCode::QuestionRuntimeDependent).hint(reason);
                    Err(Diagnostics::one(diagnostic))
                } else {
                    Ok(0)
                }
            }
        },
        Trigger::Reboot => Err(Diagnostics::one(Diagnostic::new(ErrorCode::NotTimeBased))),
    }
}

fn count_calendar(
    calendar: &CalendarSpec,
    start: i64,
    end: i64,
    ctx: &EvalCtx<'_>,
    class: DstClass,
) -> Result<u64, Diagnostics> {
    let mut cache = DaySetCache::new();
    let days = DaySource::new(calendar, &mut cache);
    let times = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    if times.count_per_day() == 0 || days.is_empty() {
        return Ok(0);
    }
    if let Some(offset) = utc::fixed_offset(ctx.zone()) {
        return Ok(count_utc(&days, &times, offset, start, end));
    }
    count_zoned(&days, &times, ctx, class, start, end)
}

fn count_utc(days: &DaySource, times: &TimeSet, offset: i32, start: i64, end: i64) -> u64 {
    let wall_start = start.saturating_add(i64::from(offset));
    let wall_end = end.saturating_add(i64::from(offset));
    let first_day = floor_div(wall_start, DAY);
    let boundary = floor_mod(wall_end, DAY) == 0;
    let last_day = if boundary {
        floor_div(wall_end, DAY).saturating_sub(1)
    } else {
        floor_div(wall_end, DAY)
    };
    let sod_start = u32::try_from(floor_mod(wall_start, DAY)).unwrap_or(0);
    let sod_end = if boundary {
        86_400
    } else {
        u32::try_from(floor_mod(wall_end, DAY)).unwrap_or(0)
    };
    if first_day == last_day {
        return if days.matches(first_day) {
            u64::from(times.count_in(sod_start, sod_end))
        } else {
            0
        };
    }
    let mut total = 0u64;
    if days.matches(first_day) {
        total = total.saturating_add(u64::from(times.count_in(sod_start, 86_400)));
    }
    if days.matches(last_day) {
        total = total.saturating_add(u64::from(times.count_in(0, sod_end)));
    }
    let middle = days.days_in(first_day.saturating_add(1), last_day);
    total.saturating_add(middle.saturating_mul(u64::from(times.count_per_day())))
}

#[derive(Clone, Copy)]
struct Special {
    lo: i64,
    hi: i64,
    before: i32,
    after: i32,
    whole: bool,
}

struct Counter<'a, 'r> {
    days: &'a DaySource,
    times: &'a TimeSet,
    ctx: &'a EvalCtx<'r>,
    class: DstClass,
    cache: TransitionCache,
    special: BTreeMap<i64, Special>,
    instants: BTreeSet<i64>,
    start: i64,
    end: i64,
    runtime_dependent: bool,
}

impl<'a, 'r> Counter<'a, 'r> {
    fn new(
        days: &'a DaySource,
        times: &'a TimeSet,
        ctx: &'a EvalCtx<'r>,
        class: DstClass,
        start: i64,
        end: i64,
    ) -> Result<Self, Diagnostics> {
        let mut cache = TransitionCache::new(ctx.zone());
        cache
            .ensure(
                ctx.zone(),
                start.saturating_sub(3 * DAY),
                end.saturating_add(3 * DAY),
            )
            .map_err(Diagnostics::one)?;
        let mut counter = Self {
            days,
            times,
            ctx,
            class,
            cache,
            special: BTreeMap::new(),
            instants: BTreeSet::new(),
            start,
            end,
            runtime_dependent: false,
        };
        counter.build_special();
        Ok(counter)
    }

    fn build_special(&mut self) {
        let from = self.start.saturating_sub(2 * DAY);
        let to = self.end.saturating_add(2 * DAY);
        let transitions = self.cache.in_range(from, to).to_vec();
        for transition in transitions {
            let delta = transition.delta();
            if delta == 0 {
                continue;
            }
            let (low, high) = if delta > 0 {
                (
                    transition.at.saturating_add(i64::from(transition.before)),
                    transition.at.saturating_add(i64::from(transition.after)),
                )
            } else {
                (
                    transition.at.saturating_add(i64::from(transition.after)),
                    transition.at.saturating_add(i64::from(transition.before)),
                )
            };
            let first = floor_div(low, DAY);
            let last = floor_div(high.saturating_sub(1), DAY);
            let mut day = first;
            while day <= last {
                let lo = low.max(civil_secs(day));
                let hi = high.min(civil_secs(day.saturating_add(1)));
                match self.special.get_mut(&day) {
                    Some(existing) => {
                        existing.whole = true;
                        existing.lo = existing.lo.min(lo);
                        existing.hi = existing.hi.max(hi);
                    }
                    None => {
                        self.special.insert(
                            day,
                            Special {
                                lo,
                                hi,
                                before: transition.before,
                                after: transition.after,
                                whole: false,
                            },
                        );
                    }
                }
                day = day.saturating_add(1);
            }
        }
    }

    fn count_normal_day(&self, day: i64) -> u64 {
        let offset = offset_at_day(self.ctx.zone(), day);
        self.count_part(
            day,
            civil_secs(day),
            civil_secs(day.saturating_add(1)),
            offset,
        )
    }

    fn count_special_normal(&self, day: i64, special: &Special) -> u64 {
        let day_start = civil_secs(day);
        let day_end = civil_secs(day.saturating_add(1));
        self.count_part(day, day_start, special.lo, special.before)
            .saturating_add(self.count_part(day, special.hi, day_end, special.after))
    }

    fn count_part(&self, day: i64, low: i64, high: i64, offset: i32) -> u64 {
        if low >= high {
            return 0;
        }
        let wall_low = low.max(self.start.saturating_add(i64::from(offset)));
        let wall_high = high.min(self.end.saturating_add(i64::from(offset)));
        if wall_low >= wall_high {
            return 0;
        }
        let day_start = civil_secs(day);
        let lo = u32::try_from(wall_low.saturating_sub(day_start).clamp(0, 86_400)).unwrap_or(0);
        let hi =
            u32::try_from(wall_high.saturating_sub(day_start).clamp(0, 86_400)).unwrap_or(86_400);
        u64::from(self.times.count_in(lo, hi))
    }

    fn resolve_wall(&mut self, wall: i64) {
        match resolve(
            wall,
            self.ctx.zone(),
            self.ctx.row(),
            self.class,
            &mut self.cache,
        ) {
            Resolved::None => {}
            Resolved::One(instant, _) => self.remember(instant),
            Resolved::Two(first, second) => {
                self.remember(first);
                self.remember(second);
            }
            Resolved::RuntimeDependent(_) => self.runtime_dependent = true,
        }
    }

    fn remember(&mut self, instant: i64) {
        if instant >= self.start && instant < self.end {
            self.instants.insert(instant);
        }
    }

    fn resolve_special_day(&mut self, day: i64, low: i64, high: i64) {
        let day_start = civil_secs(day);
        let lo = low.saturating_sub(day_start);
        let hi = high.saturating_sub(day_start);
        for tod in self.times.tods() {
            let sod = i64::from(tod);
            if sod >= lo && sod < hi {
                let wall = day_start.saturating_add(sod);
                self.resolve_wall(wall);
            }
        }
    }

    fn arithmetic_counts(&self, instant: i64) -> bool {
        let zone = self.ctx.zone();
        let offset =
            Timestamp::from_second(instant).map_or(0, |timestamp| zone.offset_at(timestamp));
        let wall = instant.saturating_add(i64::from(offset));
        let day = floor_div(wall, DAY);
        let sod = u32::try_from(floor_mod(wall, DAY)).unwrap_or(0);
        if !self.days.matches(day) || !self.times.contains_tod(sod) {
            return false;
        }
        if let Some(special) = self.special.get(&day) {
            if special.whole {
                return false;
            }
            if wall >= special.lo && wall < special.hi {
                return false;
            }
        }
        true
    }

    fn run(mut self) -> Result<u64, Diagnostics> {
        let mut arithmetic = 0u64;
        let first = floor_div(self.start.saturating_sub(15 * 3_600), DAY).saturating_sub(1);
        let last = floor_div(self.end.saturating_add(15 * 3_600), DAY).saturating_add(1);
        let mut day = first;
        while let Some(match_day) = self.days.next_match_day(day) {
            if match_day > last {
                break;
            }
            match self.special.get(&match_day).copied() {
                Some(special) if special.whole => {
                    let day_start = civil_secs(match_day);
                    self.resolve_special_day(match_day, day_start, day_start.saturating_add(DAY));
                }
                Some(special) => {
                    arithmetic =
                        arithmetic.saturating_add(self.count_special_normal(match_day, &special));
                    self.resolve_special_day(match_day, special.lo, special.hi);
                }
                None => {
                    arithmetic = arithmetic.saturating_add(self.count_normal_day(match_day));
                }
            }
            day = match_day.saturating_add(1);
        }
        let mut total = arithmetic;
        for instant in &self.instants {
            if *instant >= self.start && *instant < self.end && !self.arithmetic_counts(*instant) {
                total = total.saturating_add(1);
            }
        }
        if self.runtime_dependent {
            return Err(Diagnostics::one(Diagnostic::new(
                ErrorCode::QuestionRuntimeDependent,
            )));
        }
        Ok(total)
    }
}

fn count_zoned(
    days: &DaySource,
    times: &TimeSet,
    ctx: &EvalCtx<'_>,
    class: DstClass,
    start: i64,
    end: i64,
) -> Result<u64, Diagnostics> {
    Counter::new(days, times, ctx, class, start, end)?.run()
}

fn civil_secs(day: i64) -> i64 {
    day.saturating_mul(DAY)
}

fn offset_at_day(zone: &ZoneRef, day: i64) -> i32 {
    let noon = civil_secs(day).saturating_add(43_200);
    Timestamp::from_second(noon).map_or(0, |timestamp| zone.offset_at(timestamp))
}
