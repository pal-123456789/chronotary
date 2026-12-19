//! The `selftest` command: version line, embedded EC rows and a small oracle differential.

use chronotary_core::{
    DecideCtx, ErrorCode, Limits, Pair, ParseOptions, decide_eq, decide_never, to_dialect_text,
    tz::ZoneSpec,
};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::io::Write;

use crate::args::{CommonOpts, DialectArg, Format, RuntimeArg, SelftestArgs};
use crate::exit::Outcome;

/// The 46 parse fixture rows embedded at build time.
const PARSE_FIXTURES: &str = include_str!("../../../fixtures/edge/parse.toml");
/// The default differential seed (MOD-00 §11).
const DEFAULT_SEED: u64 = 0x00C0_FFEE_2026;
/// The default number of differential checks in the skeleton.
const DEFAULT_CHECKS: usize = 12;
/// The fixed demo clock used by every embedded decide case.
const DEMO_NOW: &str = "2026-12-18T18:00:00Z";
/// Length of the oracle window used to find the first firing.
const WINDOW_SECONDS: i64 = 45 * 86_400;

#[derive(Deserialize)]
struct FixtureFile {
    #[serde(default)]
    case: Vec<FixtureCase>,
}

#[derive(Deserialize)]
struct FixtureCase {
    id: String,
    op: String,
    expr: String,
    dialect: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    expect: FixtureExpect,
}

#[derive(Deserialize)]
struct FixtureExpect {
    ok: bool,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    canonical: Option<String>,
}

#[derive(Serialize)]
struct SelftestDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    seed: String,
    cases_run: usize,
    cases_failed: usize,
    differential_checks: usize,
    mismatches: Vec<String>,
    ok: bool,
}

enum DecideKind {
    Eq {
        left: &'static str,
        right: &'static str,
        right_tz: Option<&'static str>,
        equal: bool,
        witness: Option<&'static str>,
    },
    Never {
        expr: &'static str,
        never: bool,
        first: Option<&'static str>,
    },
    Refused {
        left: &'static str,
        right: &'static str,
        code: ErrorCode,
    },
}

struct DecideCase {
    id: &'static str,
    kind: DecideKind,
}

fn decide_cases() -> Vec<DecideCase> {
    let mut cases = eq_cases();
    cases.extend(never_cases());
    cases.extend(refusal_cases());
    cases
}

/// `(id, left, right, right_tz, equal, witness)`.
type EqRow = (
    &'static str,
    &'static str,
    &'static str,
    Option<&'static str>,
    bool,
    Option<&'static str>,
);

fn eq_cases() -> Vec<DecideCase> {
    const ROWS: &[EqRow] = &[
        (
            "EC-DEC-007",
            "*/15 * * * *",
            "0,15,30,45 * * * *",
            None,
            true,
            None,
        ),
        (
            "EC-DEC-008",
            "0 0 1-7 * 1",
            "0 0 1-7 * MON",
            None,
            true,
            None,
        ),
        ("EC-DEC-010", "@daily", "0 0 * * *", None, true, None),
        (
            "EC-DEC-048",
            "0 9 * * 1-5",
            "0 10 * * 1-4",
            None,
            false,
            Some("2026-12-21T09:00:00Z"),
        ),
        (
            "EC-DEC-005",
            "15 * * * *",
            "0 * * * *",
            Some("+05:45"),
            true,
            None,
        ),
        ("EC-DEC-040", "0 9 * * 1-5", "0 9 * * 1-5", None, true, None),
        ("EC-DEC-042", "0 0 30 2 *", "0 0 31 4 *", None, true, None),
        (
            "EC-DEC-043",
            "0 0 30 2 *",
            "0 0 * * *",
            None,
            false,
            Some("2026-12-19T00:00:00Z"),
        ),
    ];
    ROWS.iter()
        .map(|(id, left, right, right_tz, equal, witness)| DecideCase {
            id,
            kind: DecideKind::Eq {
                left,
                right,
                right_tz: *right_tz,
                equal: *equal,
                witness: *witness,
            },
        })
        .collect()
}

fn never_cases() -> Vec<DecideCase> {
    vec![
        DecideCase {
            id: "EC-DEC-011",
            kind: DecideKind::Never {
                expr: "0 0 30 2 *",
                never: true,
                first: None,
            },
        },
        DecideCase {
            id: "EC-DEC-012",
            kind: DecideKind::Never {
                expr: "0 0 30 2 1",
                never: false,
                first: Some("2027-02-01T00:00:00Z"),
            },
        },
    ]
}

fn refusal_cases() -> Vec<DecideCase> {
    vec![DecideCase {
        id: "EC-DEC-024",
        kind: DecideKind::Refused {
            left: "@reboot",
            right: "0 0 * * *",
            code: ErrorCode::NotTimeBased,
        },
    }]
}

fn run_cases() -> (usize, Vec<String>) {
    let mut mismatches: Vec<String> = Vec::new();
    let mut cases_run = 0usize;
    let parse_cases = match toml::from_str::<FixtureFile>(PARSE_FIXTURES) {
        Ok(file) => file
            .case
            .into_iter()
            .filter(|case| case.op == "parse")
            .collect::<Vec<_>>(),
        Err(error) => {
            mismatches.push(format!("parse fixture table: {error}"));
            Vec::new()
        }
    };
    for case in &parse_cases {
        cases_run += 1;
        if let Err(message) = check_parse_case(case) {
            mismatches.push(format!("{}: {message}", case.id));
        }
    }
    for case in &decide_cases() {
        cases_run += 1;
        if let Err(message) = check_decide_case(case) {
            mismatches.push(format!("{}: {message}", case.id));
        }
    }
    (cases_run, mismatches)
}

/// Run the `selftest` command and return its outcome.
pub(crate) fn run(args: &SelftestArgs, common: &CommonOpts, out: &mut dyn Write) -> Outcome {
    let seed = args.seed.unwrap_or(DEFAULT_SEED);
    let checks = args.checks.unwrap_or(DEFAULT_CHECKS);
    let (cases_run, mut mismatches) = run_cases();
    let cases_failed = mismatches.len();
    let (differential_checks, differential_mismatches) = differential(seed, checks);
    mismatches.extend(differential_mismatches);
    let total = cases_run.saturating_add(differential_checks);
    let ok = mismatches.is_empty();

    match common.format {
        Format::Json => {
            let document = SelftestDocument {
                schema: "chronotary/selftest/v1",
                chronotary: env!("CARGO_PKG_VERSION"),
                tzdata: jiff_tzdb::VERSION,
                seed: format!("0x{seed:X}"),
                cases_run,
                cases_failed,
                differential_checks,
                mismatches,
                ok,
            };
            if let Ok(text) = serde_json::to_string(&document) {
                let _ = writeln!(out, "{text}");
            }
        }
        Format::Text => {
            let _ = writeln!(
                out,
                "chronotary {}; tzdata {} (jiff-tzdb) = {} (tzdb_data)",
                env!("CARGO_PKG_VERSION"),
                jiff_tzdb::VERSION,
                tzdb_data::VERSION
            );
            if ok {
                let _ = writeln!(out, "cases:        {cases_run}/{cases_run} ok");
                let _ = writeln!(
                    out,
                    "differential: {differential_checks}/{differential_checks} agree (seed 0x{seed:X})"
                );
                let _ = writeln!(out, "selftest: OK ({total} checks)");
            } else {
                for mismatch in &mismatches {
                    let _ = writeln!(out, "  {mismatch}");
                }
                let _ = writeln!(out, "selftest: FAILED (cases {cases_failed}/{cases_run})");
            }
        }
    }
    if ok {
        Outcome::ok()
    } else {
        Outcome::of(chronotary_core::ExitClass::InternalMismatch)
    }
}

fn check_parse_case(case: &FixtureCase) -> Result<(), String> {
    let dialect = DialectArg::from_str(&case.dialect, true)
        .map_err(|error| format!("bad dialect {:?}: {error}", case.dialect))?;
    let runtime = match &case.runtime {
        Some(text) => Some(
            RuntimeArg::from_str(text, true)
                .map_err(|error| format!("bad runtime {text:?}: {error}"))?,
        ),
        None => None,
    };
    let (core_dialect, alias_runtime) = dialect.resolve();
    let core_runtime = runtime
        .map(RuntimeArg::runtime)
        .or(alias_runtime)
        .unwrap_or_else(|| core_dialect.default_runtime());
    let zone = case.tz.as_ref().map(|name| ZoneSpec::Iana(name.clone()));
    let result = chronotary_core::parse(
        &case.expr,
        &ParseOptions {
            dialect: core_dialect,
            runtime: Some(core_runtime),
            zone,
            limits: Limits::default(),
        },
    );
    match (result, case.expect.ok) {
        (Ok(schedule), true) => {
            if let Some(expected) = &case.expect.canonical {
                let actual = to_dialect_text(&schedule, schedule.dialect)
                    .map_err(|error| format!("render failed: {error:?}"))?;
                if &actual != expected {
                    return Err(format!("canonical expected {expected:?} got {actual:?}"));
                }
            }
            Ok(())
        }
        (Err(diagnostics), false) => {
            let actual = diagnostics
                .0
                .first()
                .map_or("<none>", |diagnostic| diagnostic.code.as_str());
            if Some(actual) != case.expect.code.as_deref() {
                return Err(format!("code expected {:?} got {actual}", case.expect.code));
            }
            Ok(())
        }
        (Ok(_), false) => Err(format!(
            "expected {} got ok",
            case.expect.code.as_deref().unwrap_or("<none>")
        )),
        (Err(diagnostics), true) => Err(format!(
            "expected ok got {:?}",
            diagnostics
                .0
                .first()
                .map(|diagnostic| diagnostic.code.as_str())
        )),
    }
}

fn check_decide_case(case: &DecideCase) -> Result<(), String> {
    let from = DEMO_NOW
        .parse::<jiff::Timestamp>()
        .map_err(|error| format!("demo clock: {error}"))?;
    match &case.kind {
        DecideKind::Eq {
            left,
            right,
            right_tz,
            equal,
            witness,
        } => check_eq_case(from, left, right, *right_tz, *equal, *witness),
        DecideKind::Never { expr, never, first } => check_never_case(from, expr, *never, *first),
        DecideKind::Refused { left, right, code } => check_refused_case(from, left, right, *code),
    }
}

fn check_eq_case(
    from: jiff::Timestamp,
    left: &str,
    right: &str,
    right_tz: Option<&str>,
    equal: bool,
    witness: Option<&str>,
) -> Result<(), String> {
    let left_schedule = crate::commands::parse_subject(left, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("left parse: {diagnostics}"))?;
    let right_schedule = crate::commands::parse_subject(right, DialectArg::Vixie, None, right_tz)
        .map_err(|diagnostics| format!("right parse: {diagnostics}"))?;
    let oracle = chronotary_engine::OracleCertifier;
    let ctx = DecideCtx {
        from,
        certifier: Some(&oracle),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict = decide_eq(&left_schedule, &right_schedule, &ctx)
        .map_err(|diagnostics| format!("decision error: {diagnostics}"))?;
    if verdict.equal != equal {
        return Err(format!("equal expected {equal} got {}", verdict.equal));
    }
    match (witness, verdict.witness) {
        (None, None) => Ok(()),
        (Some(expected), Some(actual)) => {
            if actual.instant.to_string() != expected {
                return Err(format!(
                    "witness expected {expected} got {}",
                    actual.instant
                ));
            }
            if !matches!(
                actual.certified,
                chronotary_core::Certification::Certified { .. }
            ) {
                return Err("witness is not certified".to_string());
            }
            Ok(())
        }
        (Some(expected), None) => Err(format!("witness expected {expected} got none")),
        (None, Some(actual)) => Err(format!("witness expected none got {}", actual.instant)),
    }
}

fn check_never_case(
    from: jiff::Timestamp,
    expr: &str,
    never: bool,
    first: Option<&str>,
) -> Result<(), String> {
    let schedule = crate::commands::parse_subject(expr, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("parse: {diagnostics}"))?;
    let ctx = DecideCtx {
        from,
        certifier: None,
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict =
        decide_never(&schedule, &ctx).map_err(|diagnostics| format!("decision: {diagnostics}"))?;
    if verdict.never != never {
        return Err(format!("never expected {never} got {}", verdict.never));
    }
    let actual = verdict.first.map(|instant| instant.to_string());
    if actual.as_deref() != first {
        return Err(format!("first expected {first:?} got {actual:?}"));
    }
    Ok(())
}

fn check_refused_case(
    from: jiff::Timestamp,
    left: &str,
    right: &str,
    code: ErrorCode,
) -> Result<(), String> {
    let left_schedule = crate::commands::parse_subject(left, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("left parse: {diagnostics}"))?;
    let right_schedule = crate::commands::parse_subject(right, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("right parse: {diagnostics}"))?;
    let ctx = DecideCtx {
        from,
        certifier: None,
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    match decide_eq(&left_schedule, &right_schedule, &ctx) {
        Ok(_) => Err(format!("expected {} got a verdict", code.as_str())),
        Err(diagnostics) => {
            let actual = diagnostics.0.first().map(|diagnostic| diagnostic.code);
            if actual == Some(code.into()) {
                Ok(())
            } else {
                Err(format!("expected {} got {diagnostics}", code.as_str()))
            }
        }
    }
}

fn differential(seed: u64, checks: usize) -> (usize, Vec<String>) {
    let expressions = [
        "* * * * *",
        "0 9 * * 1-5",
        "*/15 * * * *",
        "0 0 1 * *",
        "30 2 * * *",
        "0 0 30 2 *",
    ];
    let base = DEMO_NOW
        .parse::<jiff::Timestamp>()
        .map_or(0, jiff::Timestamp::as_second);
    let mut state = seed;
    let mut mismatches = Vec::new();
    let mut ran = 0usize;
    for index in 0..checks {
        let expression = expressions
            .get(index.checked_rem(expressions.len()).unwrap_or(0))
            .copied()
            .unwrap_or("* * * * *");
        let from = base.saturating_add(minute_offset(&mut state));
        ran += 1;
        match differential_check(expression, from) {
            Ok(()) => {}
            Err(message) => {
                mismatches.push(format!("differential {index} {expression:?}: {message}"));
            }
        }
    }
    (ran, mismatches)
}

fn minute_offset(state: &mut u64) -> i64 {
    let span_minutes = 365 * 24 * 60;
    let minutes = splitmix(state).checked_rem(span_minutes).unwrap_or(0);
    i64::try_from(minutes).unwrap_or(0).saturating_mul(60)
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

fn differential_check(expression: &str, from: i64) -> Result<(), String> {
    let schedule = crate::commands::parse_subject(expression, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("parse: {diagnostics}"))?;
    let timestamp = jiff::Timestamp::from_second(from).map_err(|error| error.to_string())?;
    let ctx = DecideCtx {
        from: timestamp,
        certifier: None,
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let core_first = decide_never(&schedule, &ctx)
        .map_err(|diagnostics| format!("core: {diagnostics}"))?
        .first
        .map(jiff::Timestamp::as_second);
    let oracle_schedule =
        chronotary_engine::to_oracle(&schedule).map_err(|error| format!("bridge: {error}"))?;
    let end = from.saturating_add(WINDOW_SECONDS);
    let oracle_first = chronotary_oracle::fire_set(
        &oracle_schedule,
        &chronotary_oracle::OZone::Utc,
        "utc",
        from,
        end,
    )
    .map_err(|error| format!("oracle: {error}"))?
    .into_iter()
    .next();
    if core_first == oracle_first {
        Ok(())
    } else {
        Err(format!(
            "core first {core_first:?}, oracle first {oracle_first:?}"
        ))
    }
}
