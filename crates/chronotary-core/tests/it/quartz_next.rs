//! Quartz next-date tests from the MOD-05 edge table.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::{EvalCtx, Limits, ParseOptions, Schedule, next, parse};
use jiff::Timestamp;

fn instant(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
}

fn parse_quartz(expr: &str) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect: Dialect::Quartz,
            runtime: Some(Runtime::Quartz),
            zone: None,
            limits: Limits::default(),
        },
    )
    .expect("Quartz test schedule parses")
}

fn next_of(schedule: &Schedule, after: &str) -> Option<Timestamp> {
    let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default())
        .expect("test context builds");
    next(schedule, instant(after), &ctx)
        .expect("next succeeds")
        .map(|occurrence| occurrence.instant)
}

fn next_text(expr: &str, after: &str) -> Option<String> {
    next_of(&parse_quartz(expr), after).map(|instant| instant.to_string())
}

/// The first weekday nearest to the first of February 2025 is Monday the 3rd.
/// T-05-047
#[test]
fn t_05_047_quartz_first_weekday_of_february_2025_is_the_third() {
    assert_eq!(
        next_text("0 0 0 1W * ?", "2025-01-15T00:00:00Z"),
        Some("2025-02-03T00:00:00Z".to_string())
    );
}

/// The weekday nearest to 31 May 2026 is Friday the 29th.
/// T-05-048
#[test]
fn t_05_048_quartz_last_day_of_may_2026_moves_to_the_29th() {
    assert_eq!(
        next_text("0 0 0 31W * ?", "2026-05-01T00:00:00Z"),
        Some("2026-05-29T00:00:00Z".to_string())
    );
}

/// The last weekday of February 2027 is Friday the 26th.
/// T-05-049
#[test]
fn t_05_049_quartz_last_weekday_of_february_2027_is_the_26th() {
    assert_eq!(
        next_text("0 0 0 LW * ?", "2027-02-01T00:00:00Z"),
        Some("2027-02-26T00:00:00Z".to_string())
    );
}

/// Two days before the end of February 2010 is the 26th at 10:15.
/// T-05-050
#[test]
fn t_05_050_quartz_last_minus_two_in_february_2010_is_the_26th() {
    assert_eq!(
        next_text("0 15 10 L-2 * ? 2010", "2010-02-01T00:00:00Z"),
        Some("2010-02-26T10:15:00Z".to_string())
    );
}

/// The weekday nearest to five days before the end of September 2010 is the 24th.
/// T-05-051
#[test]
fn t_05_051_quartz_last_minus_five_weekday_in_september_2010() {
    assert_eq!(
        next_text("0 15 10 L-5W * ? 2010", "2010-09-01T00:00:00Z"),
        Some("2010-09-24T10:15:00Z".to_string())
    );
}

/// The second of October 2010 is a Saturday, so 2W fires on Friday the 1st.
/// T-05-052
#[test]
fn t_05_052_quartz_second_weekday_in_october_2010_is_the_first() {
    assert_eq!(
        next_text("0 15 10 2W,16 * ? 2010", "2010-09-30T00:00:00Z"),
        Some("2010-10-01T10:15:00Z".to_string())
    );
}

/// Quartz's third Friday of December 2026 is the 18th.
/// T-05-053
/// T-09-023
#[test]
fn t_05_053_quartz_third_friday_of_december_2026_is_the_18th() {
    assert_eq!(
        next_text("0 0 0 ? * 6#3", "2026-12-01T00:00:00Z"),
        Some("2026-12-18T00:00:00Z".to_string())
    );
}

/// Quartz's last Friday of December 2026 is the 25th.
/// T-05-054
#[test]
fn t_05_054_quartz_last_friday_of_december_2026_is_the_25th() {
    assert_eq!(
        next_text("0 0 0 ? * 6L", "2026-12-01T00:00:00Z"),
        Some("2026-12-25T00:00:00Z".to_string())
    );
}

/// The last day of November 2025 fires at 23:59:59.
/// T-05-058
#[test]
fn t_05_058_quartz_last_day_of_november_2025_fires_at_the_last_second() {
    assert_eq!(
        next_text("59 59 23 L * ?", "2025-11-18T00:00:00Z"),
        Some("2025-11-30T23:59:59Z".to_string())
    );
}

/// The next 29 February after 2026 is 2028.
/// T-05-059
#[test]
fn t_05_059_quartz_next_leap_day_after_2026_is_2028() {
    assert_eq!(
        next_text("0 0 0 29 2 ? *", "2026-03-01T00:00:00Z"),
        Some("2028-02-29T00:00:00Z".to_string())
    );
}

const QUARTZ_NEXT_CASES: &[(&str, &str, &str)] = &[
    (
        "0 0 0 1W * ?",
        "2025-01-15T00:00:00Z",
        "2025-02-03T00:00:00Z",
    ),
    (
        "0 0 0 31W * ?",
        "2026-05-01T00:00:00Z",
        "2026-05-29T00:00:00Z",
    ),
    (
        "0 0 0 LW * ?",
        "2027-02-01T00:00:00Z",
        "2027-02-26T00:00:00Z",
    ),
    (
        "0 15 10 L-2 * ? 2010",
        "2010-02-01T00:00:00Z",
        "2010-02-26T10:15:00Z",
    ),
    (
        "0 15 10 L-5W * ? 2010",
        "2010-09-01T00:00:00Z",
        "2010-09-24T10:15:00Z",
    ),
    (
        "0 15 10 2W,16 * ? 2010",
        "2010-09-30T00:00:00Z",
        "2010-10-01T10:15:00Z",
    ),
    (
        "0 0 0 ? * 6#3",
        "2026-12-01T00:00:00Z",
        "2026-12-18T00:00:00Z",
    ),
    (
        "0 0 0 ? * 6L",
        "2026-12-01T00:00:00Z",
        "2026-12-25T00:00:00Z",
    ),
    (
        "59 59 23 L * ?",
        "2025-11-18T00:00:00Z",
        "2025-11-30T23:59:59Z",
    ),
    (
        "0 0 0 29 2 ? *",
        "2026-03-01T00:00:00Z",
        "2028-02-29T00:00:00Z",
    ),
];

/// All EC-QZ-047..060 next expectations follow the Quartz table.
/// T-09-024
#[test]
fn t_09_024_all_quartz_next_dates_follow_the_quartz_table() {
    for (expr, after, expected) in QUARTZ_NEXT_CASES {
        assert_eq!(next_text(expr, after), Some(expected.to_string()), "{expr}");
    }
    let capped = parse_quartz("* * * * * ? 2010");
    let ctx =
        EvalCtx::for_schedule(&capped, None, None, Limits::default()).expect("test context builds");
    assert_eq!(
        next(&capped, instant("2026-01-01T00:00:00Z"), &ctx).expect("next succeeds"),
        None
    );
    let _ = parse_quartz("0 0 22-2 ? * *");
    let _ = parse_quartz("0 0 0 ? NOV-FEB MON");
}
