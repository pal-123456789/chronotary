//! Where real engines differ from the cited DST policy rows.
//!
//! The measurement behind these rules is in the plan's MOD-08.7/08.8 records:
//! robfig/cron v3.0.1 and Quartz 2.5.2 on unusual changes, and cronie's
//! catch-up starts in a small spring gap.

use crate::cal::{DaySet, DaySetCache, civil_from_days, cycle_day, floor_div, floor_mod};
use crate::dialect::Runtime;
use crate::error::{Diagnostic, Side, WarningCode};
use crate::ir::{CalendarSpec, DomItem, DstClass, Schedule, Trigger, YearSpec};
use crate::occur::TimeSet;
use crate::tz::{Transition, TransitionCache, ZoneRef};

const MAX_CRONIE_GAP_MINUTES: i64 = 179;
const DAY_SECONDS: i64 = 86_400;

/// A measured difference between an engine and its documented policy row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineBug {
    /// robfig/cron v3.0.1 on an odd (non-whole-hour) change or shift.
    RobfigOddChange,
    /// Quartz 2.5.2 on a gap that ends at local midnight.
    QuartzMidnightGap,
    /// Quartz 2.5.2 on a gap longer than 60 minutes.
    QuartzLongGap,
    /// Quartz 2.5.2 drops later runs when a nearest-weekday date moves forward.
    QuartzWeekdayForward,
}

/// The measured engine bug for a policy row and transition.
pub fn engine_bug(row_id: &str, t: &Transition) -> Option<EngineBug> {
    match row_id {
        "k8s" => {
            let delta = i64::from(t.after).saturating_sub(i64::from(t.before));
            let wall = t.at.saturating_add(i64::from(t.before));
            if delta.checked_rem(3_600).unwrap_or(0) != 0
                || wall.checked_rem(3_600).unwrap_or(0) != 0
            {
                Some(EngineBug::RobfigOddChange)
            } else {
                None
            }
        }
        "quartz" => {
            if t.after > t.before
                && t.at
                    .saturating_add(i64::from(t.after))
                    .checked_rem(DAY_SECONDS)
                    .unwrap_or(1)
                    == 0
            {
                return Some(EngineBug::QuartzMidnightGap);
            }
            if i64::from(t.after)
                .saturating_sub(i64::from(t.before))
                .saturating_sub(3_600)
                > 0
            {
                return Some(EngineBug::QuartzLongGap);
            }
            None
        }
        _ => None,
    }
}

/// Whether Quartz 2.5.2's nearest-weekday forward-move bug can affect `schedule`.
pub fn weekday_forward_bug(schedule: &Schedule) -> bool {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return false;
    };
    let count = calendar
        .day
        .dom
        .iter()
        .filter(|item| matches!(item, DomItem::NearestWeekday(_)))
        .count();
    if count == 0 {
        return false;
    }
    let times = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    times.count_per_day() > 1 || count >= 2
}

/// Cronie's process starts at a small spring gap for a fixed cronie.sys job.
///
/// Only Cronie, the fixed DST class and a gap of at most 179 minutes can catch
/// up; the caller also checks that the row is `cronie.sys`.
pub fn catchup_starts(schedule: &Schedule, t: &Transition) -> u32 {
    if schedule.runtime != Runtime::Cronie {
        return 0;
    }
    if schedule.flags.dst_class() != DstClass::Fixed {
        return 0;
    }
    let delta = i64::from(t.after).saturating_sub(i64::from(t.before));
    if delta <= 0 || delta > MAX_CRONIE_GAP_MINUTES.saturating_mul(60) {
        return 0;
    }
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return 0;
    };
    let start = t.wall_before();
    let end = t.at.saturating_add(i64::from(t.after));
    let walls = matching_walls(calendar, start, end.saturating_add(1));
    u32::try_from(walls.len()).unwrap_or(u32::MAX)
}

/// The first local date (`YYYY-MM-DD`) of a transition, taken under its new offset.
pub fn transition_local_date(t: &Transition) -> String {
    let day = floor_div(t.at.saturating_add(i64::from(t.after)), DAY_SECONDS);
    let (year, month, day_of_month) = civil_from_days(day);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

/// The first measured changeover bug in `[from, to)` for this zone and row.
pub fn changeover_bug_in(
    zone: &ZoneRef,
    row_id: &str,
    from: i64,
    to: i64,
) -> Option<(EngineBug, Transition)> {
    let mut cache = TransitionCache::new(zone);
    cache.ensure(zone, from, to).ok()?;
    for transition in cache.in_range(from, to) {
        if let Some(bug) = engine_bug(row_id, transition) {
            return Some((bug, *transition));
        }
    }
    None
}

/// The first measured changeover bug whose local date D-1..D+1 touches `[from, to]`.
///
/// This is the W011 rule for printed firings and windows: the transition itself
/// may sit just outside the range while a printed local date is D-1 or D+1.
pub fn changeover_bug_touching(
    zone: &ZoneRef,
    row_id: &str,
    from: i64,
    to: i64,
) -> Option<(EngineBug, Transition)> {
    let from_day = local_day(zone, from)?;
    let to_day = local_day(zone, to)?;
    let (low, high) = if from_day <= to_day {
        (from_day, to_day)
    } else {
        (to_day, from_day)
    };
    let search_from = from.min(to).saturating_sub(2 * DAY_SECONDS);
    let search_to = from.max(to).saturating_add(2 * DAY_SECONDS);
    let mut cache = TransitionCache::new(zone);
    cache
        .ensure(zone, search_from, search_to.saturating_add(1))
        .ok()?;
    for transition in cache.in_range(search_from, search_to.saturating_add(1)) {
        let Some(bug) = engine_bug(row_id, transition) else {
            continue;
        };
        let day = floor_div(
            transition.at.saturating_add(i64::from(transition.after)),
            DAY_SECONDS,
        );
        if day.saturating_sub(1) <= high && day.saturating_add(1) >= low {
            return Some((bug, *transition));
        }
    }
    None
}

fn local_day(zone: &ZoneRef, at: i64) -> Option<i64> {
    let timestamp = jiff::Timestamp::from_second(at).ok()?;
    let offset = i64::from(zone.offset_at(timestamp));
    Some(floor_div(at.saturating_add(offset), DAY_SECONDS))
}

/// The first transition in `[from, to)` with at least two cronie catch-up starts.
pub fn catchup_transition_in(
    zone: &ZoneRef,
    schedule: &Schedule,
    from: i64,
    to: i64,
) -> Option<(Transition, u32)> {
    let mut cache = TransitionCache::new(zone);
    cache.ensure(zone, from, to).ok()?;
    for transition in cache.in_range(from, to) {
        let starts = catchup_starts(schedule, transition);
        if starts >= 2 {
            return Some((*transition, starts));
        }
    }
    None
}

/// The W011 diagnostic for one measured engine bug.
pub fn changeover_warning(bug: EngineBug, zone_name: &str, date: &str) -> Diagnostic {
    let message = match bug {
        EngineBug::RobfigOddChange => format!(
            "on {date} real robfig/cron v3.0.1, the library Kubernetes uses, drops this run in {zone_name}; reproduce it with oracles/go; this answer follows the documented rule (DIV-K8S-30)"
        ),
        EngineBug::QuartzMidnightGap => format!(
            "on {date} real Quartz 2.5.2 is known to miss runs in {zone_name}; this answer follows the documented rule (DIV-QZ-30)"
        ),
        EngineBug::QuartzLongGap => format!(
            "on {date} real Quartz 2.5.2 is known to miss runs in {zone_name}; this answer follows the documented rule (DIV-QZ-31)"
        ),
        EngineBug::QuartzWeekdayForward => format!(
            "real Quartz 2.5.2 is known to drop later runs when a nearest-weekday date moves forward in {zone_name}; this answer follows the documented rule (DIV-QZ-32)"
        ),
    };
    let mut diagnostic = Diagnostic::new(WarningCode::EngineChangeoverBug);
    diagnostic.message = message;
    diagnostic
}

/// The W012 diagnostic for a cronie catch-up with at least two starts.
pub fn repeated_start_warning(
    schedule: &Schedule,
    t: &Transition,
    side: Option<Side>,
) -> Option<Diagnostic> {
    let starts = catchup_starts(schedule, t);
    if starts < 2 {
        return None;
    }
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return None;
    };
    let start = t.wall_before();
    let end = t.at.saturating_add(i64::from(t.after));
    let skipped = matching_walls(calendar, start, end);
    let normal = matches_wall(calendar, end);
    let skipped_text = skipped
        .iter()
        .map(|wall| wall_clock(*wall))
        .collect::<Vec<_>>()
        .join(", ");
    let plural = if skipped.len() == 1 { "time" } else { "times" };
    let mut message = format!(
        "cronie starts this job {starts} times at {}, about 10 seconds apart: {} skipped {plural} ({skipped_text}) are caught up",
        short_utc(t.at),
        skipped.len()
    );
    if normal {
        message.push_str(", plus the normal ");
        message.push_str(&wall_clock(end));
        message.push_str(" run");
    }
    message.push('.');
    let mut diagnostic = Diagnostic::new(WarningCode::CronieRepeatedStart);
    diagnostic.message = message;
    if let Some(side) = side {
        diagnostic = diagnostic.side(side);
    }
    Some(diagnostic)
}

fn matching_walls(calendar: &CalendarSpec, start: i64, end: i64) -> Vec<i64> {
    let mut walls = Vec::new();
    if start >= end {
        return walls;
    }
    let mut cache = DaySetCache::new();
    let dayset = cache.get_or_build(&calendar.day, calendar.months);
    let times = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let first_day = floor_div(start, DAY_SECONDS);
    let last_day = floor_div(end.saturating_sub(1), DAY_SECONDS);
    let mut day = first_day;
    while day <= last_day {
        if day_matches(calendar, &dayset, day) {
            append_day_walls(&times, day, start, end, &mut walls);
        }
        day = day.saturating_add(1);
    }
    walls
}

fn append_day_walls(times: &TimeSet, day: i64, start: i64, end: i64, walls: &mut Vec<i64>) {
    let Some(day_start) = day.checked_mul(DAY_SECONDS) else {
        return;
    };
    let day_end = day_start.saturating_add(DAY_SECONDS);
    let lo = start.max(day_start);
    let hi = end.min(day_end);
    if lo >= hi {
        return;
    }
    let Some(mut sod) = u32::try_from(lo.saturating_sub(day_start)).ok() else {
        return;
    };
    let Ok(hi_sod) = u32::try_from(hi.saturating_sub(day_start)) else {
        return;
    };
    while let Some(found) = times.next_tod_at_or_after(sod) {
        if found >= hi_sod {
            break;
        }
        walls.push(day_start.saturating_add(i64::from(found)));
        let Some(next) = found.checked_add(1) else {
            break;
        };
        sod = next;
    }
}

fn matches_wall(calendar: &CalendarSpec, wall: i64) -> bool {
    let mut cache = DaySetCache::new();
    let dayset = cache.get_or_build(&calendar.day, calendar.months);
    let day = floor_div(wall, DAY_SECONDS);
    if !day_matches(calendar, &dayset, day) {
        return false;
    }
    let Ok(sod) = u32::try_from(floor_mod(wall, DAY_SECONDS)) else {
        return false;
    };
    let times = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    times.contains_tod(sod)
}

fn day_matches(calendar: &CalendarSpec, dayset: &DaySet, day: i64) -> bool {
    if !dayset.contains(cycle_day(day)) {
        return false;
    }
    match &calendar.years {
        YearSpec::Any => true,
        YearSpec::Set(years) => {
            let (year, _, _) = civil_from_days(day);
            u16::try_from(year).is_ok_and(|year| years.contains(&year))
        }
    }
}

fn wall_clock(wall: i64) -> String {
    let sod = floor_mod(wall, DAY_SECONDS);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    format!("{hour:02}:{minute:02}")
}

fn short_utc(seconds: i64) -> String {
    let day = floor_div(seconds, DAY_SECONDS);
    let sod = floor_mod(seconds, DAY_SECONDS);
    let (year, month, day_of_month) = civil_from_days(day);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    if second == 0 {
        format!("{year:04}-{month:02}-{day_of_month:02}T{hour:02}:{minute:02}Z")
    } else {
        format!("{year:04}-{month:02}-{day_of_month:02}T{hour:02}:{minute:02}:{second:02}Z")
    }
}

// Test ids covered here: T-08-062 T-08-063 T-08-064 T-08-065 T-08-066 T-08-067
// T-08-071 T-08-072 T-08-073 T-08-074 T-05-110 T-05-111.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, ParseOptions, Runtime as Rt};
    use crate::parse;
    use crate::tz::lookup;

    fn timestamp(text: &str) -> i64 {
        text.parse::<jiff::Timestamp>()
            .expect("test instant parses")
            .as_second()
    }

    fn zone(name: &str) -> ZoneRef {
        lookup(name).expect("test zone is accepted").0
    }

    fn transition(zone_name: &str, at: &str) -> Transition {
        let zone = zone(zone_name);
        let at = timestamp(at);
        let mut cache = TransitionCache::new(&zone);
        cache
            .ensure(&zone, at.saturating_sub(86_400), at.saturating_add(86_401))
            .expect("range is valid");
        cache
            .in_range(at, at.saturating_add(1))
            .first()
            .copied()
            .expect("test transition exists")
    }

    fn vixie(expr: &str, zone: Option<ZoneRef>) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Rt::Cronie),
                zone: zone.map(|zone| zone.spec().clone()),
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("test expression parses")
    }

    /// T-08-062: Lord Howe's 30-minute change is a robfig odd change.
    #[test]
    fn t_08_062_lord_howe_is_a_robfig_odd_change() {
        let t = transition("Australia/Lord_Howe", "2027-04-03T15:00:00Z");
        assert_eq!(engine_bug("k8s", &t), Some(EngineBug::RobfigOddChange));
    }

    /// A printed local date on D-1 still touches a buggy transition's D-1..D+1 window.
    #[test]
    fn changeover_bug_touching_includes_the_day_before() {
        let zone = zone("Australia/Lord_Howe");
        let from = timestamp("2027-04-02T12:00:00Z");
        let to = timestamp("2027-04-02T22:30:00Z");
        let found = changeover_bug_touching(&zone, "k8s", from, to);
        assert_eq!(found.map(|(bug, _)| bug), Some(EngineBug::RobfigOddChange));
    }

    /// T-08-063: Chatham's 45-minute offset is a robfig odd change.
    #[test]
    fn t_08_063_chatham_is_a_robfig_odd_change() {
        let t = transition("Pacific/Chatham", "2027-09-25T14:00:00Z");
        assert_eq!(engine_bug("k8s", &t), Some(EngineBug::RobfigOddChange));
    }

    /// T-08-064: Nuuk's midnight gap is a Quartz midnight gap.
    #[test]
    fn t_08_064_nuuk_is_a_quartz_midnight_gap() {
        let t = transition("America/Nuuk", "2027-03-28T01:00:00Z");
        assert_eq!(engine_bug("quartz", &t), Some(EngineBug::QuartzMidnightGap));
    }

    /// T-08-065: Troll's two-hour gap is a Quartz long gap.
    #[test]
    fn t_08_065_troll_is_a_quartz_long_gap() {
        let t = transition("Antarctica/Troll", "2027-03-28T01:00:00Z");
        assert_eq!(engine_bug("quartz", &t), Some(EngineBug::QuartzLongGap));
    }

    /// T-08-067: Santiago's midnight gap is on the hour, so robfig has no bug.
    #[test]
    fn t_08_067_santiago_is_not_a_robfig_bug() {
        let t = transition("America/Santiago", "2026-09-06T04:00:00Z");
        assert_eq!(engine_bug("k8s", &t), None);
    }

    /// T-08-071: `0 2,3` catches up one skipped time plus the normal 03:00 run.
    #[test]
    fn t_08_071_two_starts_for_two_and_three() {
        let zone = zone("America/New_York");
        let t = transition("America/New_York", "2027-03-14T07:00:00Z");
        let schedule = vixie("0 2,3 * * *", Some(zone));
        assert_eq!(catchup_starts(&schedule, &t), 2);
        let warning = repeated_start_warning(&schedule, &t, None).expect("W012");
        assert!(warning.message.contains("2 times at 2027-03-14T07:00Z"));
        assert!(warning.message.contains("1 skipped time (02:00)"));
        assert!(warning.message.contains("plus the normal 03:00 run"));
    }

    /// T-08-072: a single 02:30 run has one start and no W012.
    #[test]
    fn t_08_072_single_run_has_no_warning() {
        let zone = zone("America/New_York");
        let t = transition("America/New_York", "2027-03-14T07:00:00Z");
        let schedule = vixie("30 2 * * *", Some(zone));
        assert_eq!(catchup_starts(&schedule, &t), 1);
        assert!(repeated_start_warning(&schedule, &t, None).is_none());
    }

    /// T-08-073: `0,30 2` catches up two skipped times and no normal run.
    #[test]
    fn t_08_073_two_skipped_times_for_zero_and_thirty() {
        let zone = zone("America/New_York");
        let t = transition("America/New_York", "2027-03-14T07:00:00Z");
        let schedule = vixie("0,30 2 * * *", Some(zone));
        assert_eq!(catchup_starts(&schedule, &t), 2);
        let warning = repeated_start_warning(&schedule, &t, None).expect("W012");
        assert!(warning.message.contains("2 skipped times (02:00, 02:30)"));
        assert!(!warning.message.contains("plus the normal"));
    }

    /// T-08-074: wildcard jobs are not caught up.
    #[test]
    fn t_08_074_wildcard_job_has_no_catchup() {
        let zone = zone("America/New_York");
        let t = transition("America/New_York", "2027-03-14T07:00:00Z");
        let schedule = vixie("0 * * * *", Some(zone));
        assert_eq!(catchup_starts(&schedule, &t), 0);
        assert!(repeated_start_warning(&schedule, &t, None).is_none());
    }

    /// T-05-110: the Quartz 15W schedule with two times a day triggers W011.
    #[test]
    fn t_05_110_quartz_nearest_weekday_two_times_is_a_forward_bug() {
        let schedule = parse(
            "0 0 9,17 15W * ?",
            &ParseOptions {
                dialect: Dialect::Quartz,
                runtime: Some(Rt::Quartz),
                zone: None,
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("quartz expression parses");
        assert!(weekday_forward_bug(&schedule));
        let warning = changeover_warning(EngineBug::QuartzWeekdayForward, "UTC", "2026-12-18");
        assert_eq!(warning.code, WarningCode::EngineChangeoverBug.into());
        assert!(warning.message.contains("DIV-QZ-32"));
    }

    /// T-05-111: two nearest-weekday items also trigger the forward bug.
    #[test]
    fn t_05_111_two_nearest_weekdays_trigger_the_forward_bug() {
        let schedule = parse(
            "0 0 9 15W,LW * ?",
            &ParseOptions {
                dialect: Dialect::Quartz,
                runtime: Some(Rt::Quartz),
                zone: None,
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("quartz expression parses");
        assert!(weekday_forward_bug(&schedule));
        let single = parse(
            "0 0 9 15W * ?",
            &ParseOptions {
                dialect: Dialect::Quartz,
                runtime: Some(Rt::Quartz),
                zone: None,
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("quartz expression parses");
        assert!(!weekday_forward_bug(&single));
    }
}
