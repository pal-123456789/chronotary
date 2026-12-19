//! Occurrence tests through the public core API.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{
    Diagnostics, ErrorCode, EvalCtx, Limits, NoNextReason, Occurrence, ParseOptions, Schedule,
    Trigger, next, next_with_reason, parse, prev,
};
use jiff::Timestamp;

fn instant(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
}

fn parse_vixie(expr: &str, zone: Option<ZoneSpec>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect: Dialect::Vixie,
            runtime: Some(Runtime::Cronie),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("vixie test schedule parses")
}

fn parse_with(expr: &str, dialect: Dialect, runtime: Runtime, zone: Option<ZoneSpec>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("test schedule parses")
}

fn parse_quartz(expr: &str, zone: Option<ZoneSpec>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect: Dialect::Quartz,
            runtime: Some(Runtime::Quartz),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("Quartz test schedule parses")
}

fn eval(schedule: &Schedule) -> EvalCtx<'static> {
    EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("test context builds")
}

fn next_instant(schedule: &Schedule, after: &str) -> Result<Option<Timestamp>, Diagnostics> {
    let ctx = eval(schedule);
    next(schedule, instant(after), &ctx).map(|occurrence| occurrence.map(|item| item.instant))
}

fn next_reason(
    schedule: &Schedule,
    after: &str,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let ctx = eval(schedule);
    next_with_reason(schedule, instant(after), &ctx)
}

fn prev_instant(schedule: &Schedule, before: &str) -> Result<Option<Timestamp>, Diagnostics> {
    let ctx = eval(schedule);
    prev(schedule, instant(before), &ctx).map(|occurrence| occurrence.map(|item| item.instant))
}

/// The minute schedule is strictly after the fractional-free anchor, at the next whole minute.
/// T-09-001
#[test]
fn t_09_001_next_is_strictly_after_at_whole_seconds() {
    let schedule = parse_vixie("* * * * *", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-18T18:00:30Z").expect("next succeeds"),
        Some(instant("2026-12-18T18:01:00Z"))
    );
}

/// A 29 February schedule jumps from the demo clock to the next leap day.
/// T-09-002
#[test]
fn t_09_002_next_leap_day_is_2028() {
    let schedule = parse_vixie("0 0 29 2 *", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-18T18:00:00Z").expect("next succeeds"),
        Some(instant("2028-02-29T00:00:00Z"))
    );
}

/// The century 2100 is not a leap year, so the next leap day after 2096 is 2104.
/// T-09-003
#[test]
fn t_09_003_next_leap_day_skips_the_non_leap_2100() {
    let schedule = parse_vixie("0 0 29 2 *", None);
    assert_eq!(
        next_instant(&schedule, "2096-03-01T00:00:00Z").expect("next succeeds"),
        Some(instant("2104-02-29T00:00:00Z"))
    );
}

/// A 31 February day rule is empty and must be reported as `EmptySet`, not a timeout.
/// T-09-004
#[test]
fn t_09_004_february_thirty_first_is_an_empty_set() {
    let schedule = parse_vixie("0 0 31 2 *", None);
    assert_eq!(
        next_reason(&schedule, "2026-12-18T18:00:00Z").expect("next succeeds"),
        Err(NoNextReason::EmptySet)
    );
}

/// A Quartz year span that has ended is reported as `SpanExhausted`.
/// T-09-005
#[test]
fn t_09_005_quartz_year_span_that_ended_is_span_exhausted() {
    let schedule = parse_quartz("* * * * * ? 2010", None);
    assert_eq!(
        next_reason(&schedule, "2026-01-01T00:00:00Z").expect("next succeeds"),
        Err(NoNextReason::SpanExhausted)
    );
}

/// Previous from the 2028 leap day lands on the 2024 leap day.
/// T-09-015
#[test]
fn t_09_015_prev_of_2028_leap_day_is_2024() {
    let schedule = parse_vixie("0 0 29 2 *", None);
    assert_eq!(
        prev_instant(&schedule, "2028-02-29T00:00:00Z").expect("prev succeeds"),
        Some(instant("2024-02-29T00:00:00Z"))
    );
}

/// Quartz's third Friday in December 2026 is the 18th.
/// T-09-023
#[test]
fn t_09_023_quartz_third_friday_is_december_eighteenth() {
    let schedule = parse_quartz("0 0 0 ? * 6#3", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-01T00:00:00Z").expect("next succeeds"),
        Some(instant("2026-12-18T00:00:00Z"))
    );
}

/// A Quartz second-level schedule advances past the fractional part to the next second slot.
/// T-09-026
#[test]
fn t_09_026_quartz_seconds_advance_past_a_fractional_anchor() {
    let schedule = parse_quartz("*/20 * * * * ?", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-18T10:00:00.500Z").expect("next succeeds"),
        Some(instant("2026-12-18T10:00:20Z"))
    );
}

/// The last minute of the year rolls to the last minute of the next year.
/// T-09-037
#[test]
fn t_09_037_year_end_edge_rolls_to_the_next_year() {
    let schedule = parse_vixie("59 23 31 12 *", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-31T23:59:00Z").expect("next succeeds"),
        Some(instant("2027-12-31T23:59:00Z"))
    );
}

/// A fractional anchor on a per-second Quartz schedule must not return its truncated second.
/// T-09-039
#[test]
fn t_09_039_fractional_second_anchor_is_rounded_up() {
    let schedule = parse_quartz("* * * * * ?", None);
    assert_eq!(
        next_instant(&schedule, "2026-12-18T18:00:00.999Z").expect("next succeeds"),
        Some(instant("2026-12-18T18:00:01Z"))
    );
}

/// A fixed +05:45 zone fires at local midnight on 19 December, which is 18 December in UTC.
/// T-09-042
#[test]
fn t_09_042_fixed_offset_midnight_is_utc_evening() {
    let schedule = parse_vixie(
        "0 0 * * *",
        Some(ZoneSpec::Fixed {
            offset_seconds: 20_700,
        }),
    );
    assert_eq!(
        next_instant(&schedule, "2026-12-18T18:00:00Z").expect("next succeeds"),
        Some(instant("2026-12-18T18:15:00Z"))
    );
}

/// An anchored trigger without an anchor is E202.
/// T-09-021
#[test]
fn t_09_021_anchored_trigger_without_anchor_is_e202() {
    let mut schedule = parse_with("* * * * *", Dialect::K8s, Runtime::K8s, None);
    schedule.trigger = Trigger::Anchored {
        period_seconds: 5_400,
    };
    let error = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .err()
        .expect("anchor is required");
    assert_eq!(
        error.0.first().map(|diagnostic| diagnostic.code),
        Some(ErrorCode::AnchorRequired.into())
    );
}

/// A reboot trigger cannot answer occurrence questions and is E201.
/// T-09-022
#[test]
fn t_09_022_reboot_trigger_is_e201() {
    let schedule = parse_vixie("@reboot", None);
    let error = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .err()
        .expect("@reboot is not time-based");
    assert_eq!(
        error.0.first().map(|diagnostic| diagnostic.code),
        Some(ErrorCode::NotTimeBased.into())
    );
}
