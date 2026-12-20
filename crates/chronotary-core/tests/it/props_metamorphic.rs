//! P2-4 metamorphic laws (INN-09): MR-03, MR-07, MR-09 and MR-10
//! (T-18-160..163). The laws rewrite text, never the IR, and every proptest
//! uses a fixed seed so a failing case is reproducible.

use std::cell::Cell;
use std::collections::BTreeSet;

use chronotary_core::{
    DecideCtx, Dialect, EvalCtx, Limits, ParseOptions, Schedule, ZoneSpec, count, decide_eq, parse,
};
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OZone, fire_set};
use jiff::Timestamp;
use proptest::prelude::*;
use proptest::test_runner::{Config, RngSeed, TestRunner};

use crate::common::{CYCLE_SECONDS, arb_expr, arb_window};

const DEMO: &str = "2026-12-18T18:00:00Z";
const NAME_CASES: u32 = 64;
const SHIFT_CASES: u32 = 96;
const EMBED_CASES: u32 = 64;
const SEED_MR03: u64 = 0x4D52_3033_0001_0260;
const SEED_MR07_UTC: u64 = 0x4D52_3037_0002_0260;
const SEED_MR07_ZONED: u64 = 0x4D52_3037_0003_0260;
const SEED_MR09_VIXIE: u64 = 0x4D52_3039_0004_0260;
const SEED_MR09_QUARTZ: u64 = 0x4D52_3039_0005_0260;
const SEED_MR10: u64 = 0x4D52_3130_0006_0260;

const MONTH_NAMES: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const DOW_NAMES: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];
const NAME_DIALECTS: &[Dialect] = &[
    Dialect::Vixie,
    Dialect::Gha,
    Dialect::K8s,
    Dialect::Quartz,
    Dialect::Spring,
];
const SHIFT_DIALECTS: &[Dialect] = &[
    Dialect::Vixie,
    Dialect::Gha,
    Dialect::K8s,
    Dialect::Quartz,
    Dialect::Spring,
];
const STABLE_ZONES: &[&str] = &[
    "Etc/GMT-14",
    "Asia/Kolkata",
    "Asia/Kathmandu",
    "America/New_York",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Riga",
    "Europe/Dublin",
    "Australia/Lord_Howe",
    "Australia/Sydney",
    "Pacific/Chatham",
    "America/St_Johns",
    "America/Santiago",
    "Antarctica/Troll",
    "America/Nuuk",
];

fn ts(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("timestamp")
}

fn parse_with(expr: &str, dialect: Dialect, zone: Option<&str>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(dialect.default_runtime()),
            zone: zone.map(|name| ZoneSpec::Iana(name.to_owned())),
            limits: Limits::default(),
        },
    )
    .unwrap_or_else(|diagnostics| panic!("{dialect:?} expression {expr:?} parses: {diagnostics}"))
}

fn ctx_for(schedule: &Schedule) -> EvalCtx<'static> {
    EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("context builds")
}

fn decide_ctx() -> DecideCtx<'static> {
    DecideCtx {
        from: ts(DEMO),
        certifier: None,
        limits: Limits::default(),
        policies: chronotary_core::Pair {
            left: None,
            right: None,
        },
        anchor: None,
    }
}

fn assert_equal(left: &Schedule, right: &Schedule, label: &str) {
    let verdict = decide_eq(left, right, &decide_ctx()).expect("decide_eq");
    assert!(
        verdict.equal,
        "{label}: schedules differ; witness {:?}",
        verdict.witness.map(|witness| witness.instant)
    );
}

fn oracle_dialect(dialect: Dialect) -> Option<ODialect> {
    match dialect {
        Dialect::Vixie => Some(ODialect::Cronie),
        Dialect::Posix => Some(ODialect::Posix),
        Dialect::Gha => Some(ODialect::Gha),
        Dialect::K8s => Some(ODialect::K8s),
        Dialect::Quartz => Some(ODialect::Quartz),
        Dialect::Aws | Dialect::Spring | Dialect::Systemd => None,
    }
}

fn oracle_fire_set(expr: &str, dialect: Dialect, from: Timestamp, to: Timestamp) -> BTreeSet<i64> {
    let oracle_dialect = oracle_dialect(dialect).expect("dialect has an oracle grammar");
    let schedule = parse_text(oracle_dialect, expr)
        .unwrap_or_else(|error| panic!("oracle parses {expr:?}: {error}"));
    fire_set(
        &schedule,
        &OZone::Utc,
        "utc",
        from.as_second(),
        to.as_second(),
    )
    .expect("oracle fire set")
}

fn runner(cases: u32, seed: u64) -> TestRunner {
    TestRunner::new(Config {
        cases,
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        ..Config::default()
    })
}

fn shift(instant: Timestamp, seconds: i64) -> Timestamp {
    Timestamp::from_second(instant.as_second() + seconds).expect("shifted instant is in range")
}

fn month_dow_indexes(dialect: Dialect) -> Option<(usize, usize)> {
    match dialect {
        Dialect::Vixie | Dialect::Posix | Dialect::Gha | Dialect::K8s => Some((3, 4)),
        Dialect::Quartz | Dialect::Spring => Some((4, 5)),
        Dialect::Aws | Dialect::Systemd => None,
    }
}

fn rewrite_operands(field: &str, map: impl Fn(&str) -> Option<String>) -> String {
    if field.contains('/') {
        return field.to_owned();
    }
    let mut changed = false;
    let mut items = Vec::new();
    for item in field.split(',') {
        let (left, right) = match item.split_once('-') {
            Some((left, right)) => (left, Some(right)),
            None => (item, None),
        };
        let Some(new_left) = map(left) else {
            return field.to_owned();
        };
        changed |= new_left != left;
        let new_item = if let Some(right) = right {
            let Some(new_right) = map(right) else {
                return field.to_owned();
            };
            changed |= new_right != right;
            format!("{new_left}-{new_right}")
        } else {
            new_left
        };
        items.push(new_item);
    }
    if changed {
        items.join(",")
    } else {
        field.to_owned()
    }
}

fn month_name_operand(token: &str) -> Option<String> {
    if let Ok(value) = token.parse::<u8>() {
        return (1..=12)
            .contains(&value)
            .then(|| MONTH_NAMES[usize::from(value - 1)].to_owned());
    }
    let upper = token.to_ascii_uppercase();
    MONTH_NAMES.contains(&upper.as_str()).then_some(upper)
}

fn month_number_operand(token: &str) -> Option<String> {
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(token.to_owned());
    }
    let upper = token.to_ascii_uppercase();
    MONTH_NAMES
        .iter()
        .position(|name| *name == upper)
        .map(|index| (index + 1).to_string())
}

fn dow_name_operand(dialect: Dialect, token: &str) -> Option<String> {
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        let value = token.parse::<u8>().ok()?;
        let index = if dialect == Dialect::Quartz {
            if !(1..=7).contains(&value) {
                return None;
            }
            usize::from(value - 1)
        } else {
            match value {
                0..=6 => usize::from(value),
                7 => 0,
                _ => return None,
            }
        };
        return Some(DOW_NAMES[index].to_owned());
    }
    let upper = token.to_ascii_uppercase();
    DOW_NAMES.contains(&upper.as_str()).then_some(upper)
}

fn dow_number_operand(dialect: Dialect, token: &str) -> Option<String> {
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(token.to_owned());
    }
    let upper = token.to_ascii_uppercase();
    let index = DOW_NAMES.iter().position(|name| *name == upper)?;
    let value = if dialect == Dialect::Quartz {
        index + 1
    } else {
        index
    };
    Some(value.to_string())
}

fn rewrite_expr(expr: &str, dialect: Dialect, to_names: bool) -> String {
    let Some((month_index, dow_index)) = month_dow_indexes(dialect) else {
        return expr.to_owned();
    };
    let mut fields: Vec<String> = expr.split_whitespace().map(str::to_owned).collect();
    if let Some(field) = fields.get_mut(month_index) {
        let rewritten = rewrite_operands(field.as_str(), |token| {
            if to_names {
                month_name_operand(token)
            } else {
                month_number_operand(token)
            }
        });
        *field = rewritten;
    }
    if let Some(field) = fields.get_mut(dow_index) {
        let rewritten = rewrite_operands(field.as_str(), |token| {
            if to_names {
                dow_name_operand(dialect, token)
            } else {
                dow_number_operand(dialect, token)
            }
        });
        *field = rewritten;
    }
    fields.join(" ")
}

fn check_name_law_case(expr: &str, dialect: Dialect, from: Timestamp, to: Timestamp) -> bool {
    let named = rewrite_expr(expr, dialect, true);
    let numeric = rewrite_expr(&named, dialect, false);
    let original = parse_with(expr, dialect, None);
    let named_schedule = parse_with(&named, dialect, None);
    let numeric_schedule = parse_with(&numeric, dialect, None);
    assert_equal(
        &original,
        &named_schedule,
        &format!("MR-03 names {expr:?} -> {named:?}"),
    );
    assert_equal(
        &original,
        &numeric_schedule,
        &format!("MR-03 numbers {expr:?} -> {numeric:?}"),
    );
    if oracle_dialect(dialect).is_some() {
        let expected = oracle_fire_set(expr, dialect, from, to);
        assert_eq!(
            expected,
            oracle_fire_set(&named, dialect, from, to),
            "MR-03 oracle names {expr:?} -> {named:?}"
        );
        assert_eq!(
            expected,
            oracle_fire_set(&numeric, dialect, from, to),
            "MR-03 oracle numbers {expr:?} -> {numeric:?}"
        );
    }
    named != expr || numeric != expr
}

fn check_name_law_examples() {
    let from = ts("2200-01-01T00:00:00Z");
    let to = ts("2200-01-08T00:00:00Z");
    for (expr, dialect) in [
        ("0 9 * * 1-5", Dialect::Vixie),
        ("0 9 * * 7", Dialect::Vixie),
        ("0 9 * * 0-4", Dialect::Gha),
        ("0 9 * * 1-5", Dialect::K8s),
        ("0 0 9 ? * 2-6", Dialect::Quartz),
        ("0 0 9 ? * 2-6", Dialect::Spring),
    ] {
        assert!(
            check_name_law_case(expr, dialect, from, to),
            "example {expr:?} in {dialect:?} must rewrite a name or number"
        );
    }
}

/// T-18-160: month and weekday names must mean the same numbers in every naming dialect.
#[test]
fn t_18_160_mr03_month_and_weekday_names_equal_numbers() {
    let strategy = prop::sample::select(NAME_DIALECTS)
        .prop_flat_map(|dialect| (arb_expr(dialect), arb_window(), Just(dialect)));
    let mut runner = runner(NAME_CASES, SEED_MR03);
    let rewritten = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (from, to), dialect)| {
            if check_name_law_case(&expr, dialect, from, to) {
                rewritten.set(rewritten.get() + 1);
            }
            Ok(())
        })
        .expect("MR-03 names and numbers agree");
    let rewritten = rewritten.get();
    assert!(
        rewritten * 10 >= NAME_CASES as usize * 3,
        "MR-03 only rewrote {rewritten}/{NAME_CASES} cases"
    );
    check_name_law_examples();
}

fn check_utc_shift(expr: &str, dialect: Dialect, from: Timestamp, to: Timestamp) -> bool {
    let schedule = parse_with(expr, dialect, None);
    let ctx = ctx_for(&schedule);
    let before = count(&schedule, from, to, &ctx).expect("count before the shift");
    let after = count(
        &schedule,
        shift(from, CYCLE_SECONDS),
        shift(to, CYCLE_SECONDS),
        &ctx,
    )
    .expect("count after the shift");
    assert_eq!(
        before, after,
        "MR-07 UTC {dialect:?} {expr:?} window {from}..{to}"
    );
    before > 0
}

fn check_zoned_shift(
    expr: &str,
    dialect: Dialect,
    zone: &str,
    from: Timestamp,
    to: Timestamp,
) -> bool {
    let schedule = parse_with(expr, dialect, Some(zone));
    let ctx = ctx_for(&schedule);
    let before = count(&schedule, from, to, &ctx).expect("count before the shift");
    let after = count(
        &schedule,
        shift(from, CYCLE_SECONDS),
        shift(to, CYCLE_SECONDS),
        &ctx,
    )
    .expect("count after the shift");
    assert_eq!(
        before, after,
        "MR-07 zoned {dialect:?} {zone} {expr:?} window {from}..{to}"
    );
    before > 0
}

fn run_utc_shift_cases() {
    let strategy = prop::sample::select(SHIFT_DIALECTS)
        .prop_flat_map(|dialect| (arb_expr(dialect), arb_window(), Just(dialect)));
    let mut runner = runner(SHIFT_CASES, SEED_MR07_UTC);
    let exercised = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (from, to), dialect)| {
            if check_utc_shift(&expr, dialect, from, to) {
                exercised.set(exercised.get() + 1);
            }
            Ok(())
        })
        .expect("MR-07 UTC translation invariance holds");
    let exercised = exercised.get();
    assert!(
        exercised * 10 >= SHIFT_CASES as usize * 3,
        "MR-07 UTC only fired in {exercised}/{SHIFT_CASES} cases"
    );
}

fn run_zoned_shift_cases() {
    let strategy = (
        prop::sample::select(SHIFT_DIALECTS),
        prop::sample::select(STABLE_ZONES),
        arb_window(),
    )
        .prop_flat_map(|(dialect, zone, (from, to))| {
            (arb_expr(dialect), Just((dialect, zone, from, to)))
        });
    let mut runner = runner(SHIFT_CASES, SEED_MR07_ZONED);
    let exercised = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (dialect, zone, from, to))| {
            if check_zoned_shift(&expr, dialect, zone, from, to) {
                exercised.set(exercised.get() + 1);
            }
            Ok(())
        })
        .expect("MR-07 zoned translation invariance holds from 2200");
    let exercised = exercised.get();
    assert!(
        exercised * 10 >= SHIFT_CASES as usize * 3,
        "MR-07 zoned only fired in {exercised}/{SHIFT_CASES} cases"
    );
}

/// T-18-161: a schedule's fire set repeats after one 400-year Gregorian cycle.
#[test]
fn t_18_161_mr07_fire_sets_repeat_every_400_years() {
    run_utc_shift_cases();
    run_zoned_shift_cases();
}

fn map_dow_operand(token: &str, map: &impl Fn(u8) -> Option<u8>) -> Option<String> {
    if !token.is_empty() && token.bytes().all(|byte| byte.is_ascii_digit()) {
        let value = token.parse::<u8>().ok()?;
        return map(value).map(|mapped| mapped.to_string());
    }
    let upper = token.to_ascii_uppercase();
    DOW_NAMES.contains(&upper.as_str()).then_some(upper)
}

fn map_dow_field(field: &str, map: impl Fn(u8) -> Option<u8>) -> Option<String> {
    if field == "*" || field.starts_with("*/") {
        return Some(field.to_owned());
    }
    if field.contains('/') {
        return None;
    }
    let mut items = Vec::new();
    for item in field.split(',') {
        let (left, right) = match item.split_once('-') {
            Some((left, right)) => (left, Some(right)),
            None => (item, None),
        };
        let new_left = map_dow_operand(left, &map)?;
        let new_item = if let Some(right) = right {
            let new_right = map_dow_operand(right, &map)?;
            if let (Ok(low), Ok(high)) = (new_left.parse::<u8>(), new_right.parse::<u8>())
                && low > high
            {
                return None;
            }
            format!("{new_left}-{new_right}")
        } else {
            new_left
        };
        items.push(new_item);
    }
    Some(items.join(","))
}

fn vixie_dow_to_quartz(field: &str) -> Option<String> {
    map_dow_field(field, |value| match value {
        0..=6 => Some(value + 1),
        7 => Some(1),
        _ => None,
    })
}

fn quartz_dow_to_vixie(field: &str) -> Option<String> {
    map_dow_field(field, |value| (1..=7).contains(&value).then(|| value - 1))
}

fn embed_vixie_in_quartz(expr: &str) -> Option<String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }
    let (minute, hour, dom, month, dow) = (fields[0], fields[1], fields[2], fields[3], fields[4]);
    if dom != "*" && dow != "*" {
        return None;
    }
    let (target_day, target_weekday) = if dom == "*" && dow == "*" {
        ("*".to_owned(), "?".to_owned())
    } else if dom == "*" {
        ("?".to_owned(), vixie_dow_to_quartz(dow)?)
    } else {
        (dom.to_owned(), "?".to_owned())
    };
    Some(format!(
        "0 {minute} {hour} {target_day} {month} {target_weekday}"
    ))
}

fn embed_quartz_in_vixie(expr: &str) -> Option<String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 6 {
        return None;
    }
    let (second, minute, hour, dom, month, dow) = (
        fields[0], fields[1], fields[2], fields[3], fields[4], fields[5],
    );
    if second != "0" {
        return None;
    }
    let (target_day, target_weekday) = if dom == "?" && dow != "?" {
        ("*".to_owned(), quartz_dow_to_vixie(dow)?)
    } else if dow == "?" && dom != "?" {
        (dom.to_owned(), "*".to_owned())
    } else {
        return None;
    };
    Some(format!(
        "{minute} {hour} {target_day} {month} {target_weekday}"
    ))
}

fn check_embedding(vixie_text: &str, quartz_text: &str, from: Timestamp, to: Timestamp) {
    let vixie = parse_with(vixie_text, Dialect::Vixie, None);
    let quartz = parse_with(quartz_text, Dialect::Quartz, None);
    assert_equal(
        &vixie,
        &quartz,
        &format!("MR-09 vixie {vixie_text:?} vs quartz {quartz_text:?}"),
    );
    let expected = oracle_fire_set(vixie_text, Dialect::Vixie, from, to);
    let actual = oracle_fire_set(quartz_text, Dialect::Quartz, from, to);
    assert_eq!(
        expected, actual,
        "MR-09 oracle vixie {vixie_text:?} vs quartz {quartz_text:?}"
    );
}

fn check_vixie_to_quartz(expr: &str, from: Timestamp, to: Timestamp) -> bool {
    let Some(quartz_text) = embed_vixie_in_quartz(expr) else {
        return false;
    };
    check_embedding(expr, &quartz_text, from, to);
    true
}

fn check_quartz_to_vixie(expr: &str, from: Timestamp, to: Timestamp) -> bool {
    let Some(vixie_text) = embed_quartz_in_vixie(expr) else {
        return false;
    };
    check_embedding(&vixie_text, expr, from, to);
    true
}

fn run_vixie_to_quartz_cases() {
    let strategy = (arb_expr(Dialect::Vixie), arb_window());
    let mut runner = runner(EMBED_CASES, SEED_MR09_VIXIE);
    let exercised = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (from, to))| {
            if check_vixie_to_quartz(&expr, from, to) {
                exercised.set(exercised.get() + 1);
            }
            Ok(())
        })
        .expect("MR-09 vixie embedding holds");
    let exercised = exercised.get();
    assert!(
        exercised * 10 >= EMBED_CASES as usize * 3,
        "MR-09 vixie embedding only ran in {exercised}/{EMBED_CASES} cases"
    );
}

fn run_quartz_to_vixie_cases() {
    let strategy = (arb_expr(Dialect::Quartz), arb_window());
    let mut runner = runner(EMBED_CASES, SEED_MR09_QUARTZ);
    let exercised = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (from, to))| {
            if check_quartz_to_vixie(&expr, from, to) {
                exercised.set(exercised.get() + 1);
            }
            Ok(())
        })
        .expect("MR-09 quartz embedding holds");
    let exercised = exercised.get();
    assert!(
        exercised * 10 >= EMBED_CASES as usize * 3,
        "MR-09 quartz embedding only ran in {exercised}/{EMBED_CASES} cases"
    );
}

/// T-18-162: embedding a plain Vixie or Quartz text in the other dialect keeps the fire set.
#[test]
fn t_18_162_mr09_vixie_and_quartz_embedding_agrees() {
    run_vixie_to_quartz_cases();
    run_quartz_to_vixie_cases();
}

fn robfig_dow_to_spring(field: &str) -> String {
    match field.strip_prefix("*/") {
        // EC-K8S-030: k8s/robfig has no seconds field; Spring starts DOW at 1,
        // so `*/n` becomes the explicit 0-6 range that robfig expands.
        Some(rest) => format!("0-6/{rest}"),
        None => field.to_owned(),
    }
}

fn robfig_to_six_field(expr: &str) -> Option<String> {
    let fields: Vec<&str> = expr.split_whitespace().collect();
    if fields.len() != 5 {
        return None;
    }
    let (minute, hour, dom, month, dow) = (fields[0], fields[1], fields[2], fields[3], fields[4]);
    if dom != "*" && dow != "*" {
        return None;
    }
    let spring_dow = robfig_dow_to_spring(dow);
    Some(format!("0 {minute} {hour} {dom} {month} {spring_dow}"))
}

fn check_robfig_six(expr: &str, from: Timestamp, to: Timestamp) -> bool {
    let Some(six_field) = robfig_to_six_field(expr) else {
        return false;
    };
    let five = parse_with(expr, Dialect::K8s, None);
    let six = parse_with(&six_field, Dialect::Spring, None);
    assert_equal(
        &five,
        &six,
        &format!("MR-10 robfig {expr:?} vs six-field {six_field:?}"),
    );
    let five_ctx = ctx_for(&five);
    let six_ctx = ctx_for(&six);
    assert_eq!(
        count(&five, from, to, &five_ctx).expect("count five-field"),
        count(&six, from, to, &six_ctx).expect("count six-field"),
        "MR-10 window {from}..{to} for {expr:?}"
    );
    true
}

/// T-18-163: a robfig five-field line equals the same line with a leading zero second.
#[test]
fn t_18_163_mr10_robfig_five_field_equals_six_field_second_zero() {
    // WHY: k8s/robfig is robfig ParseStandard (five fields, EC-K8S-030), so
    // the seconds-first six-field side is the shipped Spring grammar, whose
    // weekday numbering matches robfig and whose AND day rule agrees whenever
    // one day field is exactly `*`.
    let strategy = (arb_expr(Dialect::K8s), arb_window());
    let mut runner = runner(EMBED_CASES, SEED_MR10);
    let exercised = Cell::new(0usize);
    runner
        .run(&strategy, |(expr, (from, to))| {
            if check_robfig_six(&expr, from, to) {
                exercised.set(exercised.get() + 1);
            }
            Ok(())
        })
        .expect("MR-10 robfig five-field and six-field agree");
    let exercised = exercised.get();
    assert!(
        exercised * 10 >= EMBED_CASES as usize * 3,
        "MR-10 only ran in {exercised}/{EMBED_CASES} cases"
    );
}
