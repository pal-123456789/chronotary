//! Exact count and iteration tests through the public core API.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{
    Diagnostics, ErrorCode, EvalCtx, Limits, ParseOptions, Schedule, count, iter, parse,
};
use jiff::Timestamp;

fn instant(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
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

fn count_with(
    schedule: &Schedule,
    from: &str,
    to: &str,
    limits: Limits,
) -> Result<u64, Diagnostics> {
    let ctx = EvalCtx::for_schedule(schedule, None, None, limits).expect("test context builds");
    count(schedule, instant(from), instant(to), &ctx)
}

fn count_default(schedule: &Schedule, from: &str, to: &str) -> u64 {
    count_with(schedule, from, to, Limits::default()).expect("count succeeds")
}

fn code_of(result: Result<u64, Diagnostics>) -> Option<ErrorCode> {
    match result {
        Ok(_) => None,
        Err(diagnostics) => match diagnostics.0.first().map(|item| item.code) {
            Some(chronotary_core::Code::E(code)) => Some(code),
            Some(chronotary_core::Code::W(_)) | None => None,
        },
    }
}

/// An hourly UTC schedule has one firing per hour in a non-leap year.
/// T-09-016
#[test]
fn t_09_016_utc_year_of_hourly_firings_is_8760() {
    let hourly = parse_with("0 * * * *", Dialect::Vixie, Runtime::Cronie, None);
    assert_eq!(
        count_default(&hourly, "2027-01-01T00:00:00Z", "2028-01-01T00:00:00Z"),
        8_760
    );
}

/// The cronie wildcard job keeps both passes of the fall fold and loses the spring gap.
/// T-09-017
#[test]
fn t_09_017_new_york_hourly_count_is_still_8760() {
    let schedule = parse_with(
        "0 * * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(ZoneSpec::Iana("America/New_York".to_string())),
    );
    assert_eq!(
        count_default(&schedule, "2027-01-01T00:00:00Z", "2028-01-01T00:00:00Z"),
        8_760
    );
}

/// In 2027 New York, cronie fixed loses the second fold hour while k8s keeps every hour.
/// T-09-018
#[test]
fn t_09_018_cronie_fixed_and_k8s_differ_by_one_hour() {
    let cronie = parse_with(
        "0 0-23 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(ZoneSpec::Iana("America/New_York".to_string())),
    );
    let k8s = parse_with(
        "0 0-23 * * *",
        Dialect::K8s,
        Runtime::K8s,
        Some(ZoneSpec::Iana("America/New_York".to_string())),
    );
    assert_eq!(
        count_default(&cronie, "2027-01-01T00:00:00Z", "2028-01-01T00:00:00Z"),
        8_759
    );
    assert_eq!(
        count_default(&k8s, "2027-01-01T00:00:00Z", "2028-01-01T00:00:00Z"),
        8_760
    );
}

/// A window longer than the configured 100 years is E120.
/// T-09-019
#[test]
fn t_09_019_count_window_over_100_years_is_e120() {
    let schedule = parse_with("0 * * * *", Dialect::Vixie, Runtime::Cronie, None);
    let limits = Limits {
        max_window_years: 100,
        ..Limits::default()
    };
    let result = count_with(
        &schedule,
        "2026-01-01T00:00:00Z",
        "2127-01-01T00:00:00Z",
        limits,
    );
    assert_eq!(code_of(result), Some(ErrorCode::SearchBudget));
}

/// Fifteen-minute firings over 2027 total 365 x 96.
/// T-09-035
#[test]
fn t_09_035_fifteen_minute_year_is_35040() {
    let schedule = parse_with("*/15 * * * *", Dialect::Vixie, Runtime::Cronie, None);
    assert_eq!(
        count_default(&schedule, "2027-01-01T00:00:00Z", "2028-01-01T00:00:00Z"),
        35_040
    );
}

/// A 400-year window is E120 at the CLI limit but counts 97 leap days for a library caller.
/// T-09-036
#[test]
fn t_09_036_four_hundred_year_count_window_cap() {
    let schedule = parse_with("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie, None);
    let cli_limits = Limits {
        max_window_years: 100,
        ..Limits::default()
    };
    let capped = count_with(
        &schedule,
        "2000-03-01T00:00:00Z",
        "2400-03-01T00:00:00Z",
        cli_limits,
    );
    assert_eq!(code_of(capped), Some(ErrorCode::SearchBudget));
    assert_eq!(
        count_default(&schedule, "2000-03-01T00:00:00Z", "2400-03-01T00:00:00Z"),
        97
    );
}

/// The iterator is inclusive of a firing at its start instant.
/// T-09-040
#[test]
fn t_09_040_iter_from_a_firing_is_inclusive() {
    let schedule = parse_with("0 18 * * *", Dialect::Vixie, Runtime::Cronie, None);
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .expect("test context builds");
    let from = instant("2026-12-18T18:00:00Z");
    let first = iter(&schedule, from, &ctx)
        .expect("iter builds")
        .next()
        .expect("a firing exists");
    assert_eq!(first.instant, from);
}

/// Listing a weekday morning schedule from the demo clock starts on Monday the 21st.
/// T-09-034
#[test]
fn t_09_034_weekday_list_from_demo_clock_starts_monday() {
    let schedule = parse_with("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None);
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .expect("test context builds");
    let from = instant("2026-12-18T18:00:00Z");
    let found: Vec<String> = iter(&schedule, from, &ctx)
        .expect("iter builds")
        .take(5)
        .map(|occurrence| occurrence.instant.to_string())
        .collect();
    assert_eq!(
        found,
        vec![
            "2026-12-21T09:00:00Z",
            "2026-12-22T09:00:00Z",
            "2026-12-23T09:00:00Z",
            "2026-12-24T09:00:00Z",
            "2026-12-25T09:00:00Z",
        ]
    );
}

/// A reversed window is E113 before any counting work starts.
#[test]
fn count_reversed_window_is_e113() {
    let schedule = parse_with("0 * * * *", Dialect::Vixie, Runtime::Cronie, None);
    let result = count_with(
        &schedule,
        "2027-01-02T00:00:00Z",
        "2027-01-01T00:00:00Z",
        Limits::default(),
    );
    assert_eq!(code_of(result), Some(ErrorCode::WindowReversed));
}

/// Quartz's fifth Monday occurs 1,671 times in a 400-year cycle.
/// T-05-100
#[test]
fn t_05_100_quartz_fifth_monday_count_per_cycle() {
    let schedule = parse_with("0 0 0 ? * 2#5", Dialect::Quartz, Runtime::Quartz, None);
    assert_eq!(
        count_default(&schedule, "2000-03-01T00:00:00Z", "2400-03-01T00:00:00Z"),
        1_671
    );
}
