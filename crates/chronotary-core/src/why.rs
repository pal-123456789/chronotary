//! `why`: a field-by-field trace of one instant, with the DST policy row.

use jiff::Timestamp;

use crate::cal::MonthInfo;
use crate::error::Diagnostics;
use crate::ir::{
    CalendarSpec, DayCombine, DayRule, DstClass, Schedule, Trigger, Weekday, YearSpec,
};
use crate::occur::{EvalCtx, Occurrence, civil_from_wall_seconds};
use crate::tz::{
    Classified, DstNote, Resolved, Transition, TransitionCache, WallClass, ZoneRef, classify,
    policy_table, resolve,
};

/// Two days of seconds around the explained wall time.
const TWO_DAYS: i64 = 2 * 86_400;

/// The result of a `why` question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhyTrace {
    /// The instant that was explained.
    pub instant: Timestamp,
    /// Whether the schedule fires at exactly `instant`, from the occurrence engine.
    pub fired: bool,
    /// The field, day-rule and DST steps.
    pub steps: Vec<WhyStep>,
    /// The previous firing before `instant`.
    pub prev: Option<Occurrence>,
    /// The next firing after `instant`.
    pub next: Option<Occurrence>,
}

/// One step of a `why` trace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WhyStep {
    /// A field matched.
    FieldOk {
        /// The field.
        field: Field,
        /// The wall value.
        value: u32,
    },
    /// A field did not match.
    FieldRejected {
        /// The field.
        field: Field,
        /// The wall value.
        value: u32,
        /// The allowed values as text.
        allowed: String,
    },
    /// The day-of-month and day-of-week fields were combined.
    DayRule {
        /// The combine mode.
        combine: DayCombine,
        /// Whether the day-of-month side matched.
        dom_ok: bool,
        /// Whether the day-of-week side matched.
        dow_ok: bool,
    },
    /// A DST gap or fold affected this wall time under the policy row.
    Dst {
        /// The wall-time class.
        class: WallClass,
        /// The policy row id.
        policy: &'static str,
        /// The human-readable effect.
        effect: String,
    },
    /// The wall year is outside the schedule's year span.
    YearOutOfSpan {
        /// The wall year.
        year: i16,
    },
}

/// A field named in a `why` step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Day of the month.
    DayOfMonth,
    /// Month.
    Month,
    /// Day of the week.
    DayOfWeek,
    /// Year.
    Year,
}

impl Field {
    /// The lower-case JSON name of this field.
    pub fn name(self) -> &'static str {
        match self {
            Self::Second => "second",
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::DayOfMonth => "day_of_month",
            Self::Month => "month",
            Self::DayOfWeek => "day_of_week",
            Self::Year => "year",
        }
    }
}

impl DayCombine {
    /// The lower-case JSON name of this combine mode.
    pub fn name(self) -> &'static str {
        match self {
            Self::Or => "or",
            Self::And => "and",
            Self::DomOnly => "dom_only",
            Self::DowOnly => "dow_only",
        }
    }
}

impl WallClass {
    /// The lower-case JSON name of this wall class.
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Gap => "gap",
            Self::Fold => "fold",
        }
    }
}

/// Explain whether the schedule fires at `at`.
pub fn why(schedule: &Schedule, at: Timestamp, ctx: &EvalCtx<'_>) -> Result<WhyTrace, Diagnostics> {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return Err(Diagnostics::one(crate::error::Diagnostic::new(
            crate::error::ErrorCode::NotTimeBased,
        )));
    };
    let zone = ctx.zone();
    let offset = zone.offset_at(at);
    let wall = at.as_second().saturating_add(i64::from(offset));
    let mut cache = TransitionCache::new(zone);
    let _ = cache.ensure(
        zone,
        wall.saturating_sub(TWO_DAYS),
        wall.saturating_add(TWO_DAYS),
    );
    let date = civil_from_wall_seconds(wall).ok();
    let mut steps = calendar_steps(calendar, date.as_ref());
    steps.extend(dst_steps(schedule, calendar, ctx, zone, &mut cache, wall));
    let fired = crate::occur::contains(schedule, at, ctx)?;
    let prev = crate::occur::prev(schedule, at, ctx)?;
    let next = crate::occur::next(schedule, at, ctx)?;
    Ok(WhyTrace {
        instant: at,
        fired,
        steps,
        prev,
        next,
    })
}

fn calendar_steps(calendar: &CalendarSpec, date: Option<&jiff::civil::DateTime>) -> Vec<WhyStep> {
    let mut steps = Vec::new();
    let (year, month, day, hour, minute, second) = date_fields(date);
    steps.extend(year_steps(calendar, year));
    steps.extend(month_steps(calendar, month));
    let day_of_month_ok = day_side_ok(calendar, date, DayCombine::DomOnly);
    let day_of_week_ok = day_side_ok(calendar, date, DayCombine::DowOnly);
    steps.push(field_step(
        Field::DayOfMonth,
        u32::from(day),
        day_of_month_ok,
        &dom_allowed(calendar),
    ));
    let weekday = date.map_or(1, |dt| {
        u8::try_from(dt.date().weekday().to_monday_one_offset()).unwrap_or(1)
    });
    steps.push(field_step(
        Field::DayOfWeek,
        u32::from(weekday),
        day_of_week_ok,
        &dow_allowed(calendar),
    ));
    steps.push(WhyStep::DayRule {
        combine: calendar.day.combine,
        dom_ok: day_of_month_ok,
        dow_ok: day_of_week_ok,
    });
    steps.push(field_step(
        Field::Hour,
        u32::from(hour),
        calendar.hours.contains(hour),
        &values_text(calendar.hours.iter()),
    ));
    steps.push(field_step(
        Field::Minute,
        u32::from(minute),
        calendar.minutes.contains(minute),
        &values_text(calendar.minutes.iter()),
    ));
    steps.push(field_step(
        Field::Second,
        u32::from(second),
        calendar.seconds.contains(second),
        &values_text(calendar.seconds.iter()),
    ));
    steps
}

fn date_fields(date: Option<&jiff::civil::DateTime>) -> (i32, u8, u8, u8, u8, u8) {
    let Some(dt) = date else {
        return (1970, 1, 1, 0, 0, 0);
    };
    (
        i32::from(dt.year()),
        u8::try_from(dt.month()).unwrap_or(1),
        u8::try_from(dt.day()).unwrap_or(1),
        u8::try_from(dt.hour()).unwrap_or(0),
        u8::try_from(dt.minute()).unwrap_or(0),
        u8::try_from(dt.second()).unwrap_or(0),
    )
}

fn field_step(field: Field, value: u32, ok: bool, allowed: &str) -> WhyStep {
    if ok {
        WhyStep::FieldOk { field, value }
    } else {
        WhyStep::FieldRejected {
            field,
            value,
            allowed: allowed.to_string(),
        }
    }
}

fn year_steps(calendar: &CalendarSpec, year: i32) -> Vec<WhyStep> {
    match &calendar.years {
        YearSpec::Any => vec![WhyStep::FieldOk {
            field: Field::Year,
            value: u32::try_from(year).unwrap_or(0),
        }],
        YearSpec::Set(years) => {
            if let Ok(wall_year) = u16::try_from(year)
                && years.contains(&wall_year)
            {
                vec![WhyStep::FieldOk {
                    field: Field::Year,
                    value: u32::from(wall_year),
                }]
            } else {
                vec![WhyStep::YearOutOfSpan {
                    year: i16::try_from(year).unwrap_or(i16::MAX),
                }]
            }
        }
    }
}

fn month_steps(calendar: &CalendarSpec, month: u8) -> Vec<WhyStep> {
    vec![field_step(
        Field::Month,
        u32::from(month),
        calendar.months.contains(month),
        &values_text(calendar.months.iter()),
    )]
}

fn day_side_ok(
    calendar: &CalendarSpec,
    date: Option<&jiff::civil::DateTime>,
    side: DayCombine,
) -> bool {
    let Some(dt) = date else {
        return false;
    };
    let Ok(day) = u8::try_from(dt.day()) else {
        return false;
    };
    let year = i32::from(dt.year());
    let month = u8::try_from(dt.month()).unwrap_or(1);
    let some_rule = DayRule {
        combine: side,
        dom: if side == DayCombine::DowOnly {
            Vec::new()
        } else {
            calendar.day.dom.clone()
        },
        dow: if side == DayCombine::DomOnly {
            Vec::new()
        } else {
            calendar.day.dow.clone()
        },
    };
    let Some(info) = month_info(year, month) else {
        return false;
    };
    let mask = crate::cal::month_mask(&some_rule, info);
    mask & 1u32.checked_shl(u32::from(day)).unwrap_or(0) != 0
}

fn month_info(year: i32, month: u8) -> Option<&'static MonthInfo> {
    let year_off = u16::try_from((year.saturating_sub(2000)).rem_euclid(400)).ok()?;
    crate::cal::months()
        .iter()
        .find(|info| info.year_off == year_off && info.month == month)
}

fn dom_allowed(calendar: &CalendarSpec) -> String {
    let mut values = Vec::new();
    let mut parts = Vec::new();
    for item in &calendar.day.dom {
        match item {
            crate::ir::DomItem::Days(bits) => values.extend(bits.iter()),
            crate::ir::DomItem::Last { offset } => parts.push(match offset {
                0 => "the last day of the month".to_string(),
                n => format!("{n} days before the last day of the month"),
            }),
            crate::ir::DomItem::NearestWeekday(base) => parts.push(nearest_allowed(*base)),
        }
    }
    if !values.is_empty() {
        parts.push(values_text(values.into_iter()));
    }
    parts.join(" and ")
}

fn nearest_allowed(base: crate::ir::NearestWeekdayBase) -> String {
    match base {
        crate::ir::NearestWeekdayBase::Day(day) => format!("the weekday nearest day {day}"),
        crate::ir::NearestWeekdayBase::DayNoGuard(day) => {
            format!("the weekday nearest day {day} (a month-end Sunday moves to the next month)")
        }
        crate::ir::NearestWeekdayBase::LastMinus(0) => "the last weekday of the month".to_string(),
        crate::ir::NearestWeekdayBase::LastMinus(offset) => {
            format!("the weekday nearest to the day {offset} days before the last day of the month")
        }
    }
}

fn dow_allowed(calendar: &CalendarSpec) -> String {
    let mut values = Vec::new();
    let mut parts = Vec::new();
    for item in &calendar.day.dow {
        match item {
            crate::ir::DowItem::Days(bits) => values.extend(bits.iter()),
            crate::ir::DowItem::Last(day) => parts.push(format!("the last {}", weekday_name(*day))),
            crate::ir::DowItem::Nth(day, nth) => {
                parts.push(format!("the {} {}", ordinal(*nth), weekday_name(*day)));
            }
        }
    }
    if !values.is_empty() {
        let names: Vec<&str> = values
            .iter()
            .filter_map(|value| Weekday::from_iso(*value))
            .map(weekday_name)
            .collect();
        parts.push(names.join(", "));
    }
    parts.join(" and ")
}

fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

fn ordinal(nth: u8) -> &'static str {
    match nth {
        1 => "first",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        _ => "last",
    }
}

fn values_text(iter: impl Iterator<Item = u8>) -> String {
    let values: Vec<u8> = iter.collect();
    let parts: Vec<String> = values.iter().map(u8::to_string).collect();
    join_and(&parts)
}

fn join_and(parts: &[String]) -> String {
    let Some((last, rest)) = parts.split_last() else {
        return String::new();
    };
    if rest.is_empty() {
        return last.clone();
    }
    let mut text = rest.join(", ");
    text.push_str(" and ");
    text.push_str(last);
    text
}

fn dst_steps(
    schedule: &Schedule,
    calendar: &CalendarSpec,
    ctx: &EvalCtx<'_>,
    zone: &ZoneRef,
    cache: &mut TransitionCache,
    wall: i64,
) -> Vec<WhyStep> {
    let mut steps = Vec::new();
    let transitions: Vec<Transition> = cache.around_wall(wall).to_vec();
    for transition in transitions {
        let delta = transition.delta();
        let (lo, hi) = match delta.cmp(&0) {
            std::cmp::Ordering::Greater => (
                transition.wall_before(),
                transition.wall_before().saturating_add(i64::from(delta)),
            ),
            std::cmp::Ordering::Less => (
                transition.wall_before().saturating_add(i64::from(delta)),
                transition.wall_before(),
            ),
            std::cmp::Ordering::Equal => continue,
        };
        let Some(matched) = first_matching_wall(calendar, lo, hi) else {
            continue;
        };
        if date_text(matched) != date_text(wall) {
            continue;
        }
        if delta > 0 {
            steps.extend(gap_steps(schedule, ctx, zone, cache, transition, matched));
        } else {
            steps.extend(fold_steps(schedule, ctx, zone, cache, transition, matched));
        }
    }
    steps
}

fn first_matching_wall(calendar: &CalendarSpec, lo: i64, hi: i64) -> Option<i64> {
    let mut wall = lo;
    while wall < hi {
        if wall_matches(calendar, wall) {
            return Some(wall);
        }
        wall = wall.saturating_add(1);
    }
    None
}

fn wall_matches(calendar: &CalendarSpec, wall: i64) -> bool {
    let Ok(dt) = civil_from_wall_seconds(wall) else {
        return false;
    };
    let year = i32::from(dt.year());
    let month = u8::try_from(dt.month()).unwrap_or(0);
    let hour = u8::try_from(dt.hour()).unwrap_or(99);
    let minute = u8::try_from(dt.minute()).unwrap_or(99);
    let second = u8::try_from(dt.second()).unwrap_or(99);
    if !calendar.months.contains(month) || !calendar.hours.contains(hour) {
        return false;
    }
    if !calendar.minutes.contains(minute) || !calendar.seconds.contains(second) {
        return false;
    }
    match &calendar.years {
        YearSpec::Any => {}
        YearSpec::Set(years) => {
            if !u16::try_from(year).is_ok_and(|value| years.contains(&value)) {
                return false;
            }
        }
    }
    let dt_opt = Some(&dt);
    match calendar.day.combine {
        DayCombine::Or => {
            day_side_ok(calendar, dt_opt, DayCombine::DomOnly)
                || day_side_ok(calendar, dt_opt, DayCombine::DowOnly)
        }
        DayCombine::And => {
            day_side_ok(calendar, dt_opt, DayCombine::DomOnly)
                && day_side_ok(calendar, dt_opt, DayCombine::DowOnly)
        }
        DayCombine::DomOnly => day_side_ok(calendar, dt_opt, DayCombine::DomOnly),
        DayCombine::DowOnly => day_side_ok(calendar, dt_opt, DayCombine::DowOnly),
    }
}

fn gap_steps(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    zone: &ZoneRef,
    cache: &mut TransitionCache,
    transition: Transition,
    wall: i64,
) -> Vec<WhyStep> {
    let row = ctx.row();
    let resolved = resolve(wall, zone, row, schedule.flags.dst_class(), cache);
    let wall_time = clock(wall);
    let date = date_text(wall);
    let before = clock(transition.wall_before());
    let after = clock(
        transition
            .wall_before()
            .saturating_add(i64::from(transition.delta())),
    );
    let before_abbr = abbreviation(zone, transition.at.saturating_sub(1));
    let after_abbr = abbreviation(zone, transition.at);
    let minutes = transition.delta().checked_div(60).unwrap_or(0);
    let first = format!(
        "{wall_time} does not exist on {date}: clocks jumped {before} {before_abbr} -> {after} {after_abbr} at {}Z (gap of {minutes} min)",
        clock(transition.at)
    );
    let mut effect = match &resolved {
        Resolved::RuntimeDependent(reason) => format!("runtime-dependent: {reason}"),
        Resolved::None | Resolved::One(_, _) | Resolved::Two(_, _) => format!(
            "gap policy {} -> {}",
            gap_label(&resolved),
            gap_outcome(&resolved, &wall_time)
        ),
    };
    if let Some(other) = other_runtimes_line(schedule, wall, zone, row.id, cache) {
        effect.push_str("; ");
        effect.push_str(&other);
    }
    vec![
        WhyStep::Dst {
            class: WallClass::Gap,
            policy: row.id,
            effect: first,
        },
        WhyStep::Dst {
            class: WallClass::Gap,
            policy: row.id,
            effect,
        },
    ]
}

fn gap_label(resolved: &Resolved) -> &'static str {
    match resolved {
        Resolved::None => "SKIP",
        Resolved::One(_, Some(DstNote::AtTransition { .. })) => "AT_TRANSITION",
        Resolved::One(_, Some(DstNote::ShiftedFromGap { .. })) => "SHIFT",
        Resolved::One(_, Some(DstNote::FoldFirst { .. } | DstNote::FoldSecond { .. })) => "FIRST",
        Resolved::One(_, Some(DstNote::RuntimeDependent { .. }))
        | Resolved::RuntimeDependent(_) => "RUNTIME-DEPENDENT",
        Resolved::One(_, None) => "SHIFT_BACK",
        Resolved::Two(_, _) => "BOTH",
    }
}

fn gap_outcome(resolved: &Resolved, wall_time: &str) -> String {
    match resolved {
        Resolved::None => format!("the {wall_time} run does not happen"),
        Resolved::One(instant, _) => {
            format!("the {wall_time} run runs at {}Z", clock(*instant))
        }
        Resolved::Two(first, second) => format!(
            "the {wall_time} run runs at {}Z and {}Z",
            clock(*first),
            clock(*second)
        ),
        Resolved::RuntimeDependent(reason) => format!("runtime-dependent: {reason}"),
    }
}

fn fold_steps(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    zone: &ZoneRef,
    cache: &mut TransitionCache,
    transition: Transition,
    wall: i64,
) -> Vec<WhyStep> {
    let row = ctx.row();
    let resolved = resolve(wall, zone, row, schedule.flags.dst_class(), cache);
    let first_instant = wall.saturating_sub(i64::from(transition.before));
    let second_instant = wall.saturating_sub(i64::from(transition.after));
    let wall_time = clock(wall);
    let date = date_text(wall);
    let first = format!(
        "{wall_time} happens twice on {date}: first at {}Z ({}), second at {}Z ({})",
        clock(first_instant),
        offset_text(transition.before),
        clock(second_instant),
        offset_text(transition.after)
    );
    let mut effect = match &resolved {
        Resolved::RuntimeDependent(reason) => {
            let reason = if row.id == "gha-tz" {
                "GitHub does not document fall-back".to_string()
            } else {
                reason.clone()
            };
            format!("runtime-dependent: {reason}")
        }
        Resolved::One(instant, _) => {
            let pass = if *instant == first_instant {
                "First"
            } else {
                "Second"
            };
            let job = match schedule.flags.dst_class() {
                DstClass::Fixed => " for a fixed job",
                DstClass::Wildcard => " for a wildcard job",
            };
            format!(
                "fold policy {pass} only{job} -> this job runs once, at {}Z",
                clock(*instant)
            )
        }
        Resolved::Two(a, b) => format!(
            "fold policy both passes -> this job runs twice, at {}Z and {}Z",
            clock(*a),
            clock(*b)
        ),
        Resolved::None => "fold policy no pass -> this job does not run".to_string(),
    };
    if let Some(other) = other_runtimes_line(schedule, wall, zone, row.id, cache) {
        effect.push_str("; ");
        effect.push_str(&other);
    }
    vec![
        WhyStep::Dst {
            class: WallClass::Fold,
            policy: row.id,
            effect: first,
        },
        WhyStep::Dst {
            class: WallClass::Fold,
            policy: row.id,
            effect,
        },
    ]
}

/// The comparison clause for the other shipped rows at the same wall time.
pub(crate) fn other_runtimes_line(
    schedule: &Schedule,
    wall: i64,
    zone: &ZoneRef,
    this_row: &str,
    cache: &mut TransitionCache,
) -> Option<String> {
    let class = classify(wall, zone, cache);
    if matches!(class, Classified::Normal { .. }) {
        return None;
    }
    let mut parts = Vec::new();
    for row in policy_table() {
        if row.id == this_row || !matches!(row.id, "cronie.sys" | "k8s" | "gha-tz" | "quartz") {
            continue;
        }
        let resolved = resolve(wall, zone, row, schedule.flags.dst_class(), cache);
        match resolved {
            Resolved::One(instant, _) => {
                parts.push(format!("{} {}Z", row_label(row.id), clock(instant)));
            }
            Resolved::Two(first, second) => {
                parts.push(format!(
                    "{} {}Z+{}Z",
                    row_label(row.id),
                    clock(first),
                    clock(second)
                ));
            }
            Resolved::None | Resolved::RuntimeDependent(_) => {}
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(format!("other runtimes: {}", parts.join(", ")))
    }
}

fn row_label(id: &str) -> &str {
    match id {
        "cronie.sys" => "cronie",
        other => other,
    }
}

fn abbreviation(zone: &ZoneRef, instant: i64) -> String {
    match Timestamp::from_second(instant) {
        Ok(ts) => zone.handle().to_offset_info(ts).abbreviation().to_string(),
        Err(_) => String::new(),
    }
}

fn clock(instant: i64) -> String {
    let sod = crate::cal::floor_mod(instant, 86_400);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    if second == 0 {
        format!("{hour:02}:{minute:02}")
    } else {
        format!("{hour:02}:{minute:02}:{second:02}")
    }
}

fn date_text(wall: i64) -> String {
    let day = crate::cal::floor_div(wall, 86_400);
    let (year, month, day_of_month) = crate::cal::civil_from_days(day);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

fn offset_text(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let total = seconds.unsigned_abs();
    let hours = total / 3_600;
    let minutes = (total % 3_600) / 60;
    format!("{sign}{hours:02}:{minutes:02}")
}

/// A compact one-line rendering of the trace steps, used by the E900 message.
pub(crate) fn steps_text(trace: &WhyTrace) -> String {
    let mut parts = Vec::new();
    for step in &trace.steps {
        match step {
            WhyStep::FieldOk { field, value } => {
                parts.push(format!("{} {value} ok", field_label(*field)));
            }
            WhyStep::FieldRejected {
                field,
                value,
                allowed,
            } => {
                parts.push(format!(
                    "{} {value} no (allowed: {allowed})",
                    field_label(*field)
                ));
            }
            WhyStep::DayRule {
                combine,
                dom_ok,
                dow_ok,
            } => {
                parts.push(format!(
                    "day rule {}: day-of-month {}, day-of-week {}",
                    combine.name(),
                    yes(*dom_ok),
                    yes(*dow_ok)
                ));
            }
            WhyStep::Dst {
                class,
                policy,
                effect,
            } => {
                parts.push(format!("dst {} row {policy}: {effect}", class.name()));
            }
            WhyStep::YearOutOfSpan { year } => {
                parts.push(format!("year {year} out of span"));
            }
        }
    }
    parts.join("; ")
}

fn yes(value: bool) -> &'static str {
    if value { "ok" } else { "no" }
}

fn field_label(field: Field) -> &'static str {
    match field {
        Field::Second => "second",
        Field::Minute => "minute",
        Field::Hour => "hour",
        Field::DayOfMonth => "day-of-month",
        Field::Month => "month",
        Field::DayOfWeek => "day-of-week",
        Field::Year => "year",
    }
}

// Test ids covered here: T-13-010 T-13-011 T-13-012 T-13-013 T-13-015
// T-13-016 T-13-017 T-13-018 T-13-019 T-13-031.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
    use crate::limits::Limits;
    use crate::tz::ZoneSpec;

    fn schedule(expr: &str, dialect: Dialect, runtime: Runtime, tz: Option<&str>) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: tz.map(|name| ZoneSpec::Iana(name.to_string())),
                limits: Limits::default(),
            },
        )
        .expect("test expression parses")
    }

    fn trace(schedule: &Schedule, at: &str) -> WhyTrace {
        let at = at.parse::<Timestamp>().expect("test instant parses");
        let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("ctx");
        why(schedule, at, &ctx).expect("why succeeds")
    }

    /// EC-WHY-001: the k8s gap trace names the skipped wall time and the row.
    #[test]
    fn t_13_010_k8s_gap_trace_reports_the_skipped_run() {
        let s = schedule(
            "30 2 * * *",
            Dialect::K8s,
            Runtime::K8s,
            Some("America/New_York"),
        );
        let result = trace(&s, "2027-03-14T07:30:00Z");
        assert!(!result.fired);
        let text = steps_text(&result);
        assert!(text.contains("minute 30 ok"), "{text}");
        assert!(text.contains("hour 3 no (allowed: 2)"), "{text}");
        assert!(
            text.contains("02:30 does not exist on 2027-03-14"),
            "{text}"
        );
        assert!(
            text.contains("gap policy SKIP -> the 02:30 run does not happen"),
            "{text}"
        );
        assert!(
            text.contains("other runtimes: cronie 07:00Z, gha-tz 07:00Z"),
            "{text}"
        );
        assert_eq!(
            result.prev.map(|item| item.instant.to_string()),
            Some("2027-03-13T07:30:00Z".to_string())
        );
        assert_eq!(
            result.next.map(|item| item.instant.to_string()),
            Some("2027-03-15T06:30:00Z".to_string())
        );
    }

    /// EC-WHY-002/006: cronie's fixed fold job runs only the first pass, so the second did not fire.
    #[test]
    fn t_13_011_cronie_fixed_fold_job_runs_first_pass_only() {
        let s = schedule(
            "30 1 * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some("America/New_York"),
        );
        let result = trace(&s, "2027-11-07T06:30:00Z");
        assert!(!result.fired);
        let text = steps_text(&result);
        assert!(text.contains("happens twice on 2027-11-07"), "{text}");
        assert!(text.contains("First only for a fixed job"), "{text}");
        assert!(
            result
                .steps
                .iter()
                .any(|step| matches!(step, WhyStep::Dst { policy, .. } if *policy == "cronie.sys")),
            "{result:?}"
        );
        assert_eq!(
            result.prev.map(|item| item.instant.to_string()),
            Some("2027-11-07T05:30:00Z".to_string())
        );
        assert_eq!(
            result.next.map(|item| item.instant.to_string()),
            Some("2027-11-08T06:30:00Z".to_string())
        );
    }

    /// EC-WHY-003: day fields OR, day 8 rejected, Friday accepted, so it fired.
    #[test]
    fn t_13_012_day_rule_or_fires_on_a_friday() {
        let s = schedule("0 0 1,15 * 5", Dialect::Vixie, Runtime::Cronie, None);
        let result = trace(&s, "2027-01-08T00:00:00Z");
        assert!(result.fired);
        let text = steps_text(&result);
        assert!(text.contains("day-of-month 8 no"), "{text}");
        assert!(text.contains("day-of-week 5 ok"), "{text}");
        assert!(
            text.contains("day rule or: day-of-month no, day-of-week ok"),
            "{text}"
        );
    }

    /// EC-WHY-004: gha's fold is undocumented and reads as runtime-dependent.
    #[test]
    fn t_13_013_gha_fold_is_runtime_dependent() {
        let s = schedule(
            "30 1 * * *",
            Dialect::Gha,
            Runtime::Gha,
            Some("America/New_York"),
        );
        let result = trace(&s, "2027-11-07T06:30:00Z");
        let text = steps_text(&result);
        assert!(
            text.contains("runtime-dependent: GitHub does not document fall-back"),
            "{text}"
        );
    }

    /// EC-WHY-007: cronie's wildcard job fires on both fold passes, so the second pass fired.
    #[test]
    fn t_13_016_cronie_wildcard_fold_job_fires_on_both_passes() {
        let s = schedule(
            "30 * * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some("America/New_York"),
        );
        let result = trace(&s, "2027-11-07T06:30:00Z");
        assert!(result.fired);
        let text = steps_text(&result);
        assert!(text.contains("both passes"), "{text}");
    }

    /// EC-WHY-008: a never-firing schedule explains every field and has no neighbours.
    #[test]
    fn t_13_017_never_firing_schedule_explains_the_rejected_day() {
        let s = schedule("0 0 30 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let result = trace(&s, "2027-01-01T00:00:00Z");
        assert!(!result.fired);
        assert!(result.prev.is_none());
        assert!(result.next.is_none());
        let text = steps_text(&result);
        assert!(text.contains("day-of-month 1 no (allowed: 30)"), "{text}");
        assert!(text.contains("month 1 no (allowed: 2)"), "{text}");
    }

    /// T-13-018: a normal UTC instant has all fields ok and no DST step.
    #[test]
    fn t_13_018_utc_normal_instant_has_field_ok_steps_only() {
        let s = schedule("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None);
        let result = trace(&s, "2026-12-21T09:00:00Z");
        assert!(result.fired);
        assert!(
            result
                .steps
                .iter()
                .all(|step| !matches!(step, WhyStep::Dst { .. }))
        );
        let text = steps_text(&result);
        assert!(text.contains("hour 9 ok"), "{text}");
    }

    /// T-13-019: prev and next surround the instant for a plain daily schedule.
    #[test]
    fn t_13_019_prev_and_next_surround_the_instant() {
        let s = schedule("0 12 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let result = trace(&s, "2026-12-18T18:00:00Z");
        assert_eq!(
            result.prev.map(|item| item.instant.to_string()),
            Some("2026-12-18T12:00:00Z".to_string())
        );
        assert_eq!(
            result.next.map(|item| item.instant.to_string()),
            Some("2026-12-19T12:00:00Z".to_string())
        );
    }

    /// T-13-031: `why` fired equals the occurrence engine's membership on random pairs.
    #[test]
    fn t_13_031_why_fired_equals_occurrence_membership() {
        let expressions = [
            ("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None),
            (
                "30 2 * * *",
                Dialect::Vixie,
                Runtime::Cronie,
                Some("America/New_York"),
            ),
            (
                "30 1 * * *",
                Dialect::K8s,
                Runtime::K8s,
                Some("America/New_York"),
            ),
            ("*/15 * * * *", Dialect::Vixie, Runtime::Cronie, None),
            ("0 0 1,15 * 5", Dialect::Vixie, Runtime::Cronie, None),
            (
                "30 * * * *",
                Dialect::Vixie,
                Runtime::Cronie,
                Some("America/New_York"),
            ),
        ];
        let mut state = 0x00C0_FFEE_2026u64;
        for _ in 0..1000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let index = usize::try_from(state % expressions.len() as u64).unwrap_or(0);
            let (expr, dialect, runtime, zone) = expressions[index];
            let s = schedule(expr, dialect, runtime, zone);
            let day_offset = i64::try_from((state >> 16) % 200).unwrap_or(0);
            let minute_offset = i64::try_from((state >> 8) % 1440).unwrap_or(0);
            let instant = 1_798_761_600i64
                .saturating_add(day_offset.saturating_mul(86_400))
                .saturating_add(minute_offset.saturating_mul(60));
            let at = Timestamp::from_second(instant).expect("instant in range");
            let ctx = EvalCtx::for_schedule(&s, None, None, Limits::default()).expect("ctx");
            let expected = crate::occur::contains(&s, at, &ctx).expect("contains");
            let result = why(&s, at, &ctx).expect("why");
            assert_eq!(result.fired, expected, "{expr} at {at}");
        }
    }
}
