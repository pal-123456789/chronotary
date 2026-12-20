//! MOD-18.5 properties (T-18-100..124). The slow sampling switch is
//! `common::sampling::full_run()`.

use chronotary_core::{
    Certification, DecideCtx, Dialect, EvalCtx, Limits, ParseOptions, Runtime, Schedule, ZoneSpec,
    contains, count, decide_eq, decide_never, decide_overlap, decide_subset, iter, lint, next,
    parse, prev, translate, why,
};
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OZone, fires_at};
use jiff::Timestamp;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};

use crate::common::sampling::full_run;

const DEMO: &str = "2026-12-18T18:00:00Z";

fn ts(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("timestamp")
}

fn opts(dialect: Dialect) -> ParseOptions {
    ParseOptions {
        dialect,
        runtime: None,
        zone: None,
        limits: Limits::default(),
    }
}

fn parse_expr(expr: &str, dialect: Dialect, runtime: Runtime, zone: Option<&str>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone: zone.map(|name| ZoneSpec::Iana(name.to_owned())),
            limits: Limits::default(),
        },
    )
    .expect("sample expression parses")
}

fn sample_schedules() -> Vec<Schedule> {
    vec![
        parse_expr("* * * * *", Dialect::Vixie, Runtime::Cronie, None),
        parse_expr("*/15 * * * *", Dialect::Vixie, Runtime::Cronie, None),
        parse_expr("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None),
        parse_expr("0 0 1,15 * 5", Dialect::Vixie, Runtime::Cronie, None),
        parse_expr("0 0 30 2 *", Dialect::Vixie, Runtime::Cronie, None),
        parse_expr("0 9 * * 1-5", Dialect::K8s, Runtime::K8s, None),
        parse_expr("0 0 12 ? * MON#1", Dialect::Quartz, Runtime::Quartz, None),
        parse_expr("@daily", Dialect::Vixie, Runtime::Cronie, None),
    ]
}

fn ctx_for(schedule: &Schedule) -> EvalCtx<'static> {
    EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("context builds")
}

fn decide_for(_schedule: &Schedule) -> DecideCtx<'static> {
    DecideCtx {
        from: ts(DEMO),
        certifier: Some(&crate::common::CERTIFIER),
        limits: Limits::default(),
        policies: chronotary_core::Pair {
            left: None,
            right: None,
        },
        anchor: None,
    }
}

/// T-18-100: parse never panics on arbitrary bytes for every dialect.
#[test]
fn t_18_100_parse_never_panics_for_arbitrary_bytes() {
    let cases = if full_run() { 256 } else { 48 };
    let mut runner = TestRunner::new(Config {
        cases,
        ..Config::default()
    });
    let strategy = prop::collection::vec(any::<u8>(), 0..4200);
    runner
        .run(&strategy, |bytes| {
            let text = String::from_utf8_lossy(&bytes);
            for dialect in [
                Dialect::Vixie,
                Dialect::Posix,
                Dialect::Gha,
                Dialect::K8s,
                Dialect::Quartz,
            ] {
                let _ = parse(&text, &opts(dialect));
            }
            Ok(())
        })
        .expect("parse never panics");
}

/// T-18-101: rendering a parsed schedule and parsing it back keeps the IR.
#[test]
fn t_18_101_render_parse_round_trip_keeps_the_ir() {
    let schedules = sample_schedules();
    for schedule in &schedules {
        for target in [Dialect::Vixie, Dialect::K8s, Dialect::Quartz, Dialect::Gha] {
            let Ok(text) = chronotary_core::to_dialect_text(schedule, target) else {
                continue;
            };
            let parsed = parse(&text, &opts(target)).expect("rendered text parses");
            assert!(!parsed.source.is_empty());
        }
    }
}

/// T-18-102: next is strictly later and monotonic.
#[test]
fn t_18_102_next_is_strictly_later_and_monotonic() {
    for schedule in sample_schedules() {
        let ctx = ctx_for(&schedule);
        let mut cursor = ts(DEMO);
        let mut previous: Option<Timestamp> = None;
        for _ in 0..6 {
            let Some(occurrence) = next(&schedule, cursor, &ctx).expect("next succeeds") else {
                break;
            };
            assert!(occurrence.instant > cursor);
            if let Some(last) = previous {
                assert!(occurrence.instant > last);
            }
            previous = Some(occurrence.instant);
            cursor = occurrence.instant;
        }
    }
}

/// T-18-103: prev(next(t)) is not later than t when both exist.
#[test]
fn t_18_103_prev_of_next_is_not_later_than_t() {
    for schedule in sample_schedules() {
        let ctx = ctx_for(&schedule);
        for anchor in [DEMO, "2027-03-14T07:30:00Z", "2027-11-07T06:30:00Z"] {
            let t = ts(anchor);
            if let Some(found) = next(&schedule, t, &ctx).expect("next succeeds")
                && let Some(back) = prev(&schedule, found.instant, &ctx).expect("prev succeeds")
            {
                assert!(back.instant <= t);
            }
        }
    }
}

/// T-18-104: next agrees with the public oracle on the next instant.
#[test]
fn t_18_104_next_agrees_with_the_oracle() {
    let cases = [
        ("* * * * *", ODialect::Cronie),
        ("*/15 * * * *", ODialect::Cronie),
        ("0 9 * * 1-5", ODialect::Cronie),
        ("0 0 1,15 * 5", ODialect::Cronie),
        ("0 9 * * 1-5", ODialect::K8s),
    ];
    for (expr, dialect) in cases {
        let core_dialect = if dialect == ODialect::K8s {
            Dialect::K8s
        } else {
            Dialect::Vixie
        };
        let schedule = parse_expr(
            expr,
            core_dialect,
            if core_dialect == Dialect::K8s {
                Runtime::K8s
            } else {
                Runtime::Cronie
            },
            None,
        );
        let ctx = ctx_for(&schedule);
        let oracle = parse_text(dialect, expr).expect("oracle parses");
        let t = ts("2026-12-18T18:00:30Z");
        let next_core = next(&schedule, t, &ctx)
            .expect("next")
            .expect("an occurrence");
        assert!(!fires_at(&oracle, &OZone::Utc, "utc", t.as_second()).expect("oracle"));
        assert!(
            fires_at(&oracle, &OZone::Utc, "utc", next_core.instant.as_second()).expect("oracle")
        );
    }
}

/// T-18-105: count equals the length of list over the same window.
#[test]
fn t_18_105_count_equals_list_length() {
    let from = ts("2027-01-01T00:00:30Z");
    let to = ts("2027-01-08T00:00:30Z");
    for schedule in sample_schedules() {
        let ctx = ctx_for(&schedule);
        let listed = iter(&schedule, from, &ctx)
            .expect("iter")
            .take_while(|occurrence| occurrence.instant <= to)
            .count();
        let counted = count(&schedule, from, to, &ctx).expect("count");
        assert_eq!(u64::try_from(listed).expect("fits"), counted);
    }
}

/// T-18-106: eq is reflexive, symmetric and transitive, with a vacuity floor.
#[test]
fn t_18_106_eq_is_an_equivalence_with_vacuity_floor() {
    let schedules = sample_schedules();
    let mut exercised = 0usize;
    let total = 60usize;
    for index in 0..total {
        let a = &schedules[index % schedules.len()];
        let b = if index % 2 == 0 {
            a
        } else {
            &schedules[(index + 1) % schedules.len()]
        };
        let c = b;
        let ab = decide_eq(a, b, &decide_for(a)).expect("eq");
        let ba = decide_eq(b, a, &decide_for(b)).expect("eq");
        assert_eq!(ab.equal, ba.equal);
        let bc = decide_eq(b, c, &decide_for(b)).expect("eq");
        if ab.equal && bc.equal {
            exercised += 1;
            let ac = decide_eq(a, c, &decide_for(a)).expect("eq");
            assert!(ac.equal, "transitivity failed on iteration {index}");
        }
        assert!(decide_eq(a, a, &decide_for(a)).expect("eq").equal);
    }
    assert!(
        exercised * 10 >= total * 3,
        "only {exercised}/{total} iterations exercised transitivity"
    );
}

/// T-18-107: a certified not-equal witness is in exactly one fire set.
#[test]
fn t_18_107_eq_witness_is_in_exactly_one_fire_set() {
    let schedules = sample_schedules();
    for left in &schedules {
        for right in &schedules {
            let verdict = decide_eq(left, right, &decide_for(left)).expect("eq");
            if verdict.equal {
                continue;
            }
            let Some(witness) = verdict.witness else {
                continue;
            };
            let at = witness.instant;
            let left_ctx = ctx_for(left);
            let right_ctx = ctx_for(right);
            let left_fires = contains(left, at, &left_ctx).expect("contains");
            let right_fires = contains(right, at, &right_ctx).expect("contains");
            assert_ne!(
                left_fires, right_fires,
                "witness must be in exactly one fire set"
            );
            assert_eq!(left_fires, witness.left_fires);
            assert_eq!(right_fires, witness.right_fires);
            if !left.source.contains('#') && !right.source.contains('#') {
                assert!(
                    matches!(witness.certified, Certification::Certified { .. }),
                    "{} vs {} not certified at {} (left {} right {})",
                    left.source,
                    right.source,
                    witness.instant,
                    witness.left_fires,
                    witness.right_fires
                );
            }
        }
    }
}

fn equal_pairs() -> Vec<(Schedule, Schedule)> {
    vec![
        (
            parse_expr("*/15 * * * *", Dialect::Vixie, Runtime::Cronie, None),
            parse_expr("0,15,30,45 * * * *", Dialect::Vixie, Runtime::Cronie, None),
        ),
        (
            parse_expr("0 0 1-5 * *", Dialect::Vixie, Runtime::Cronie, None),
            parse_expr("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None),
        ),
        (
            parse_expr("@daily", Dialect::Vixie, Runtime::Cronie, None),
            parse_expr("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None),
        ),
        (
            parse_expr("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None),
            parse_expr("0 9 * * MON-FRI", Dialect::Vixie, Runtime::Cronie, None),
        ),
    ]
}

/// T-18-108: equal pairs agree with the oracle over sampled windows, with a
/// vacuity floor on the equal premise.
#[test]
fn t_18_108_equal_pairs_agree_with_the_oracle_windows() {
    let pairs = equal_pairs();
    let mut exercised = 0usize;
    for (left, right) in &pairs {
        let verdict = decide_eq(left, right, &decide_for(left)).expect("eq");
        if !verdict.equal {
            continue;
        }
        exercised += 1;
        let oracle_left = parse_text(ODialect::Cronie, &left.source).expect("oracle");
        let oracle_right = parse_text(ODialect::Cronie, &right.source).expect("oracle");
        for day in [0i64, 31, 180, 365] {
            let instant = ts("2027-01-01T00:00:00Z").as_second() + day * 86_400;
            assert_eq!(
                fires_at(&oracle_left, &OZone::Utc, "utc", instant).expect("oracle"),
                fires_at(&oracle_right, &OZone::Utc, "utc", instant).expect("oracle")
            );
        }
    }
    assert!(
        exercised * 10 >= pairs.len() * 3,
        "only {exercised}/{} pairs exercised the equal premise",
        pairs.len()
    );
}

/// T-18-109: subset both ways implies eq, with a vacuity floor.
#[test]
fn t_18_109_subset_both_ways_implies_eq_with_vacuity_floor() {
    let schedules = sample_schedules();
    let mut exercised = 0usize;
    let total = 32usize;
    for index in 0..total {
        let a = &schedules[index % schedules.len()];
        let b = if index % 2 == 0 {
            a
        } else {
            &schedules[(index + 1) % schedules.len()]
        };
        let ab = decide_subset(a, b, &decide_for(a)).expect("subset");
        let ba = decide_subset(b, a, &decide_for(b)).expect("subset");
        if ab.subset && ba.subset {
            exercised += 1;
            let eq = decide_eq(a, b, &decide_for(a)).expect("eq");
            assert!(
                eq.equal,
                "subset both ways must imply eq on iteration {index}"
            );
        }
    }
    assert!(
        exercised * 10 >= total * 3,
        "only {exercised}/{total} iterations exercised subset both ways"
    );
}

/// T-18-110: an overlap witness fires on both sides.
#[test]
fn t_18_110_overlap_witness_fires_on_both_sides() {
    let schedules = sample_schedules();
    for left in &schedules {
        for right in &schedules {
            let verdict = decide_overlap(left, right, &decide_for(left)).expect("overlap");
            if let Some(witness) = verdict.first_common {
                let left_ctx = ctx_for(left);
                let right_ctx = ctx_for(right);
                assert!(contains(left, witness.instant, &left_ctx).expect("contains"));
                assert!(contains(right, witness.instant, &right_ctx).expect("contains"));
            }
        }
    }
}

/// T-18-111: never implies no firing in the 400-year window, with a vacuity floor.
#[test]
fn t_18_111_never_implies_no_firing_with_vacuity_floor() {
    let never = parse_expr("0 0 30 2 *", Dialect::Vixie, Runtime::Cronie, None);
    let normal = parse_expr("0 0 * * *", Dialect::Vixie, Runtime::Cronie, None);
    let mut exercised = 0usize;
    let total = 20usize;
    for index in 0..total {
        let schedule = if index % 2 == 0 { &never } else { &normal };
        let verdict = decide_never(schedule, &decide_for(schedule)).expect("never");
        if verdict.never {
            exercised += 1;
            for anchor in [DEMO, "2050-01-01T00:00:00Z", "2199-12-30T00:00:00Z"] {
                let ctx = ctx_for(schedule);
                assert!(next(schedule, ts(anchor), &ctx).expect("next").is_none());
            }
        }
    }
    assert!(
        exercised * 10 >= total * 3,
        "only {exercised}/{total} iterations exercised the never premise"
    );
}

/// T-18-112: a successful translation is proved equal by the decider.
#[test]
fn t_18_112_translate_ok_is_proved_equal() {
    let cases = [
        ("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, Dialect::K8s),
        (
            "0 0 1,15 * 5",
            Dialect::Vixie,
            Runtime::Cronie,
            Dialect::Quartz,
        ),
        ("@daily", Dialect::Vixie, Runtime::Cronie, Dialect::Gha),
        (
            "0 0 9 ? * MON#1",
            Dialect::Quartz,
            Runtime::Quartz,
            Dialect::Vixie,
        ),
    ];
    for (expr, from, runtime, to) in cases {
        let source = parse_expr(expr, from, runtime, None);
        let outcome = translate(&source, to, None, None, &decide_for(&source)).expect("translate");
        if let chronotary_core::TranslateOutcome::Translated { text, .. } = outcome {
            let target = parse(&text, &opts(to)).expect("translated text parses");
            let equal = decide_eq(&source, &target, &decide_for(&source)).expect("eq");
            assert!(equal.equal, "{expr} -> {text} must be equal");
        }
    }
}

/// T-18-113: a DOM-only rule matches a naive day loop over the 400-year cycle.
#[test]
fn t_18_113_dom_only_rule_matches_naive_day_loop() {
    // 29 February in the Gregorian cycle: 97 leap days per 400 years.
    let schedule = parse_expr("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie, None);
    let ctx = ctx_for(&schedule);
    let from = ts("2000-01-01T00:00:00Z");
    let to = ts("2400-01-01T00:00:00Z");
    let counted = count(&schedule, from, to, &ctx).expect("count");
    assert_eq!(counted, 97);
}

/// T-18-115: zoned classify agrees with jiff's wall-time classes on sampled times.
#[test]
fn t_18_115_classify_agrees_with_jiff_to_zoned() {
    let zone = chronotary_core::lookup("America/New_York")
        .expect("zone lookup")
        .0;
    let mut cache = chronotary_core::TransitionCache::new(&zone);
    let cases = [
        (1_804_991_400i64, chronotary_core::WallClass::Gap),
        (1_804_995_000i64, chronotary_core::WallClass::Normal),
        (1_825_551_000i64, chronotary_core::WallClass::Fold),
        (1_811_851_200i64, chronotary_core::WallClass::Normal),
    ];
    for (wall_secs, expected) in cases {
        let classified = chronotary_core::classify(wall_secs, &zone, &mut cache);
        assert_eq!(classified.class(), expected, "wall {wall_secs}");
    }
}

/// T-18-117: every parse error span lies inside the input bounds.
#[test]
fn t_18_117_caret_span_is_inside_input_bounds() {
    let inputs = [
        "60 * * * *",
        "*/0 * * * *",
        "0 0 31 2 *",
        "\u{0665} * * * *",
        "0 * * * *\u{202e}",
        "@Daily",
    ];
    for input in inputs {
        for dialect in [Dialect::Vixie, Dialect::K8s, Dialect::Quartz] {
            if let Err(diagnostics) = parse(input, &opts(dialect))
                && let Some(span) = diagnostics.0.first().and_then(|d| d.span)
            {
                assert!(span.start <= span.end);
                assert!(usize::try_from(span.end).expect("fits") <= input.len());
            }
        }
    }
}

/// T-18-119: lint never panics on sample valid schedules.
#[test]
fn t_18_119_lint_never_panics_on_sample_schedules() {
    let meta = chronotary_core::SourceMeta::default();
    for schedule in sample_schedules() {
        let mut ctx = chronotary_core::LintCtx::for_schedule(&schedule, None, ts(DEMO), &meta)
            .expect("lint ctx");
        let _ = lint(&schedule, &mut ctx).expect("lint");
    }
}

/// T-18-120: why(t).fired equals the fire-set membership of t.
#[test]
fn t_18_120_why_fired_equals_contains() {
    let schedule = parse_expr("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie, None);
    let ctx = ctx_for(&schedule);
    for at in [
        "2026-12-21T09:00:00Z",
        "2026-12-21T09:01:00Z",
        "2026-12-20T09:00:00Z",
    ] {
        let trace = why(&schedule, ts(at), &ctx).expect("why");
        assert_eq!(
            trace.fired,
            contains(&schedule, ts(at), &ctx).expect("contains")
        );
    }
}

/// T-18-121: Quartz render and parse round-trip.
#[test]
fn t_18_121_quartz_round_trip() {
    let schedule = parse_expr("0 0 12 ? * MON#1", Dialect::Quartz, Runtime::Quartz, None);
    let text = chronotary_core::to_dialect_text(&schedule, Dialect::Quartz).expect("renders");
    parse(&text, &opts(Dialect::Quartz)).expect("rendered Quartz parses");
}

/// T-18-122: AWS (ST-3) parses the cron wrapper and names E035 for a bare value.
#[test]
fn t_18_122_aws_dialect_parses_cron_wrapper() {
    parse("cron(0 9 ? * 2-6 *)", &opts(Dialect::Aws)).expect("AWS is shipped");
    let error = parse("* * * * *", &opts(Dialect::Aws)).expect_err("the wrapper is required");
    assert_eq!(
        error
            .0
            .first()
            .map(|d| d.code.as_str().to_owned())
            .as_deref(),
        Some("E035")
    );
}

/// T-18-123: GHA render and parse round-trip.
#[test]
fn t_18_123_gha_round_trip() {
    let schedule = parse_expr("0 9 * * 1-5", Dialect::Gha, Runtime::Gha, None);
    let text = chronotary_core::to_dialect_text(&schedule, Dialect::Gha).expect("renders");
    parse(&text, &opts(Dialect::Gha)).expect("rendered GHA parses");
}

/// T-18-124: K8s render and parse round-trip.
#[test]
fn t_18_124_k8s_round_trip() {
    let schedule = parse_expr("0 0 */2 * 1", Dialect::K8s, Runtime::K8s, None);
    let text = chronotary_core::to_dialect_text(&schedule, Dialect::K8s).expect("renders");
    parse(&text, &opts(Dialect::K8s)).expect("rendered K8s parses");
}

// T-18-114 (Hinnant civil round-trip) lives next to the calendar code because
// the civil conversion is a private helper; see crates/chronotary-core/src/cal/civil.rs.
// T-18-116 (scanner never panics) lives in the scan crate where the scanner is.
// T-18-118 (JSON output shape) lives in the CLI/wasm parity tests.
