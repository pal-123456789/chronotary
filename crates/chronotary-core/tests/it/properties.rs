//! Property and guard tests for the occurrence engine.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{
    EvalCtx, Limits, ParseOptions, Schedule, Trigger, count, iter, next, parse, prev,
};
use jiff::Timestamp;
use jiff::tz::TimeZoneDatabase;
use proptest::prelude::*;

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

fn schedule_for(expr: &str, dialect: Dialect, runtime: Runtime, zone: Option<&str>) -> Schedule {
    parse_with(
        expr,
        dialect,
        runtime,
        zone.map(|name| ZoneSpec::Iana(name.to_string())),
    )
}

const CASES: &[(&str, Dialect, Runtime, Option<&str>)] = &[
    ("0 * * * *", Dialect::Vixie, Runtime::Cronie, None),
    (
        "30 2 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some("America/New_York"),
    ),
    ("*/15 * * * *", Dialect::Vixie, Runtime::Cronie, None),
    (
        "30 * * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some("America/New_York"),
    ),
    (
        "0 9 * * 1-5",
        Dialect::K8s,
        Runtime::K8s,
        Some("Europe/Berlin"),
    ),
    (
        "0 30 2 ? * *",
        Dialect::Quartz,
        Runtime::Quartz,
        Some("America/New_York"),
    ),
    (
        "0,30 2 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some("Australia/Lord_Howe"),
    ),
];

fn case_strategy() -> impl Strategy<Value = (&'static str, Dialect, Runtime, Option<&'static str>)>
{
    prop::sample::select(CASES)
}

/// Next is strictly after its anchor, prev(next(t)) is not later than t, and iter is ordered.
/// T-09-031
#[test]
fn t_09_031_occurrence_invariants_hold_for_sample_schedules() {
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig::with_cases(128));
    let strategy = (case_strategy(), 1_767_225_600i64..1_830_297_600i64);
    runner
        .run(&strategy, |((expr, dialect, runtime, zone), seconds)| {
            let schedule = schedule_for(expr, dialect, runtime, zone);
            let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
                .expect("context builds");
            let after = Timestamp::from_second(seconds).expect("timestamp in range");
            if let Some(occurrence) = next(&schedule, after, &ctx).expect("next succeeds") {
                prop_assert!(occurrence.instant > after);
                if let Some(previous) =
                    prev(&schedule, occurrence.instant, &ctx).expect("prev succeeds")
                {
                    prop_assert!(previous.instant <= after);
                }
            }
            let mut iterator = iter(&schedule, after, &ctx).expect("iter builds");
            let mut previous: Option<Timestamp> = None;
            for _ in 0..5 {
                let Some(occurrence) = iterator.next() else {
                    break;
                };
                prop_assert!(occurrence.instant >= after);
                if let Some(last) = previous {
                    prop_assert!(occurrence.instant > last);
                }
                previous = Some(occurrence.instant);
            }
            Ok(())
        })
        .expect("occurrence invariants hold");
}

/// Random minutes and hours over a three-day UTC window match a minute-stepping brute force.
/// T-09-032
#[test]
fn t_09_032_utc_count_matches_minute_stepping() {
    let expressions = [
        "0 0 * * *",
        "*/7 * * * *",
        "15,45 9-17 * * *",
        "0 12 * * *",
        "5 3 * * *",
        "0,30 0-23 * * *",
    ];
    let mut state = 0x00C0_FFEE_2026u64;
    let expression_count = u64::try_from(expressions.len()).unwrap_or(1);
    for _ in 0..200 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let index = usize::try_from(state % expression_count).unwrap_or(0);
        let expression = expressions[index];
        let schedule = parse_with(expression, Dialect::Vixie, Runtime::Cronie, None);
        let Trigger::Calendar(calendar) = &schedule.trigger else {
            panic!("test expression is a calendar schedule");
        };
        let day_offset = i64::try_from((state >> 16) % 350).expect("day offset fits in i64");
        let minute_offset = i64::try_from(state & 0x3f).expect("minute offset fits in i64");
        let start = 1_798_761_600i64 + day_offset * 86_400;
        let start = start + minute_offset * 60;
        let end = start + 3 * 86_400;
        let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default()).expect("context");
        let expected = {
            let mut total = 0u64;
            let mut t = start;
            while t < end {
                let sod = t.rem_euclid(86_400);
                let hour = u8::try_from(sod / 3_600).expect("hour fits");
                let minute = u8::try_from((sod / 60) % 60).expect("minute fits");
                if calendar.seconds.contains(0)
                    && calendar.hours.contains(hour)
                    && calendar.minutes.contains(minute)
                {
                    total += 1;
                }
                t += 60;
            }
            total
        };
        let actual = count(
            &schedule,
            Timestamp::from_second(start).expect("start in range"),
            Timestamp::from_second(end).expect("end in range"),
            &ctx,
        )
        .expect("count succeeds");
        assert_eq!(actual, expected, "{expression} from {start}");
    }
}

/// Every bundled zone's offsets stay between -12:00 and +14:00 over 1970-2200.
/// T-09-033
#[test]
fn t_09_033_every_bundled_zone_offset_is_within_the_safety_margin() {
    let from = instant("1970-01-01T00:00:00Z");
    let to = instant("2200-01-01T00:00:00Z");
    let database = TimeZoneDatabase::bundled();
    let mut zones = 0usize;
    for name in database.available() {
        let zone = database
            .get(name.as_str())
            .expect("bundled zone is present");
        zones += 1;
        for stamp in [
            from,
            instant("2000-01-01T00:00:00Z"),
            instant("2026-01-01T00:00:00Z"),
            instant("2100-01-01T00:00:00Z"),
            to,
        ] {
            let offset = zone.to_offset(stamp).seconds();
            assert!(
                (-43_200..=50_400).contains(&offset),
                "{} has offset {offset}",
                name.as_str()
            );
        }
        let mut previous = zone.to_offset(from).seconds();
        for transition in zone.following(from) {
            if transition.timestamp() >= to {
                break;
            }
            let after = transition.offset().seconds();
            assert!(
                (-43_200..=50_400).contains(&previous) && (-43_200..=50_400).contains(&after),
                "{} has transition offset outside the margin",
                name.as_str()
            );
            previous = after;
        }
    }
    assert!(zones > 0, "the bundled tzdb must not be empty");
}
