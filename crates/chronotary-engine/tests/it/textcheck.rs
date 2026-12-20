use std::path::PathBuf;

use chronotary_core::{Code, Dialect, ErrorCode, Limits, ParseOptions, Runtime, Trigger, parse};
use chronotary_engine::{CrossParse, cross_parse};
use chronotary_oracle::ODow;
use chronotary_oracle::text::{ODialect, parse_text};
use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, TestRunner};

fn options(dialect: Dialect, runtime: Runtime) -> ParseOptions {
    ParseOptions {
        dialect,
        runtime: Some(runtime),
        zone: None,
        limits: Limits::default(),
    }
}

fn dialect_enabled(dialect: Dialect, runtime: Runtime) -> bool {
    let probe = match dialect {
        Dialect::Quartz => "0 0 0 ? * *",
        Dialect::Vixie
        | Dialect::Posix
        | Dialect::Gha
        | Dialect::K8s
        | Dialect::Aws
        | Dialect::Spring
        | Dialect::Systemd => "0 0 * * *",
    };
    match parse(probe, &options(dialect, runtime)) {
        Ok(_) => true,
        Err(diagnostics) => !diagnostics
            .0
            .iter()
            .any(|diagnostic| matches!(diagnostic.code, Code::E(ErrorCode::DialectNotEnabled))),
    }
}

fn dialect_for(name: &str) -> Option<(Dialect, Runtime, ODialect)> {
    match name {
        "vixie" => Some((Dialect::Vixie, Runtime::Cronie, ODialect::Cronie)),
        "posix" => Some((Dialect::Posix, Runtime::Posix, ODialect::Posix)),
        "gha" => Some((Dialect::Gha, Runtime::Gha, ODialect::Gha)),
        "k8s" => Some((Dialect::K8s, Runtime::K8s, ODialect::K8s)),
        "robfig" => Some((Dialect::K8s, Runtime::Robfig, ODialect::K8s)),
        "quartz" => Some((Dialect::Quartz, Runtime::Quartz, ODialect::Quartz)),
        _ => None,
    }
}

fn numeric_field(seed: u8, lo: u8, hi: u8, allow_step: bool, allow_single: bool) -> String {
    let span = hi - lo + 1;
    let value = lo + seed % span;
    let other = lo + (seed / 7) % span;
    let step = 2 + seed % 5;
    match seed % 6 {
        0 => "*".to_string(),
        1 if allow_step => format!("*/{step}"),
        2 => format!("{lo}-{hi}"),
        3 => value.to_string(),
        4 => format!("{value},{other}"),
        _ if allow_step && allow_single => format!("{value}/{step}"),
        _ if allow_step => format!("{lo}-{hi}/{step}"),
        _ => format!("{value},{other}"),
    }
}

fn build_expr(dialect: ODialect, seed: u64) -> String {
    let bytes = seed.to_le_bytes();
    let (allow_step, allow_single, dow_lo, dow_hi) = match dialect {
        ODialect::Vixie | ODialect::Cronie => (true, false, 0, 7),
        ODialect::Posix => (false, false, 0, 6),
        ODialect::Gha | ODialect::K8s => (true, true, 0, 6),
        ODialect::Quartz => (true, true, 1, 7),
    };
    let minute = numeric_field(bytes[0], 0, 59, allow_step, allow_single);
    let hour = numeric_field(bytes[1], 0, 23, allow_step, allow_single);
    let month = numeric_field(bytes[2], 1, 12, allow_step, allow_single);
    if dialect == ODialect::Quartz {
        let seconds = numeric_field(bytes[5], 0, 59, true, true);
        let dom = numeric_field(bytes[3], 1, 31, true, true);
        let dow = numeric_field(bytes[4], 1, 7, true, true);
        let (dom, dow) = if bytes[6].is_multiple_of(2) {
            (dom, "?".to_string())
        } else {
            ("?".to_string(), dow)
        };
        let year = if bytes[7].is_multiple_of(2) {
            "*".to_string()
        } else {
            format!("{}", 1970 + u16::from(bytes[7]) % 230)
        };
        format!("{seconds} {minute} {hour} {dom} {month} {dow} {year}")
    } else {
        let dom = numeric_field(bytes[3], 1, 31, allow_step, allow_single);
        let dow = numeric_field(bytes[4], dow_lo, dow_hi, allow_step, allow_single);
        format!("{minute} {hour} {dom} {month} {dow}")
    }
}

fn proptest_cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(256)
}

/// Generated schedules must read identically through core's bridge and the
/// clean-room text parser in every shipped dialect.
/// T-11-034
#[test]
fn t_11_034_bridge_and_text_agree_on_generated_schedules() {
    let cases = proptest_cases();
    let targets = [
        (ODialect::Vixie, Dialect::Vixie, Runtime::Cronie),
        (ODialect::Cronie, Dialect::Vixie, Runtime::Cronie),
        (ODialect::Posix, Dialect::Posix, Runtime::Posix),
        (ODialect::Gha, Dialect::Gha, Runtime::Gha),
        (ODialect::K8s, Dialect::K8s, Runtime::K8s),
        (ODialect::Quartz, Dialect::Quartz, Runtime::Quartz),
    ];
    let mut tested = 0usize;
    for (oracle_dialect, dialect, runtime) in targets {
        if !dialect_enabled(dialect, runtime) {
            continue;
        }
        tested += 1;
        let mut runner = TestRunner::new(ProptestConfig::with_cases(cases));
        let strategy = any::<u64>();
        runner
            .run(&strategy, |seed| {
                let expr = build_expr(oracle_dialect, seed);
                let schedule = parse(&expr, &options(dialect, runtime)).map_err(|error| {
                    TestCaseError::fail(format!("core rejected {expr}: {error:?}"))
                })?;
                let result = cross_parse(&expr, oracle_dialect, &schedule);
                if !matches!(result, CrossParse::Agree) {
                    return Err(TestCaseError::fail(format!(
                        "{oracle_dialect:?} {expr}: {result:?}"
                    )));
                }
                Ok(())
            })
            .unwrap();
    }
    assert!(tested > 0, "no shipped dialect was tested");
}

struct FixtureRow {
    id: String,
    expr: String,
    dialect: String,
    runtime: Option<String>,
    accepted: bool,
}

fn parse_fixture_rows(text: &str) -> Vec<FixtureRow> {
    let mut rows = Vec::new();
    for section in text.split("[[case]]").skip(1) {
        let mut id = String::new();
        let mut expr = String::new();
        let mut dialect = String::new();
        let mut runtime = None;
        let mut accepted = false;
        for line in section.lines() {
            let line = line.trim();
            if let Some(value) = line.strip_prefix("id = ") {
                id = unquote(value);
            } else if let Some(value) = line.strip_prefix("expr = ") {
                expr = unquote(value);
            } else if let Some(value) = line.strip_prefix("dialect = ") {
                dialect = unquote(value);
            } else if let Some(value) = line.strip_prefix("runtime = ") {
                runtime = Some(unquote(value));
            } else if line.starts_with("expect = ") {
                accepted = line.contains("ok = true");
            }
        }
        if !id.is_empty() {
            rows.push(FixtureRow {
                id,
                expr,
                dialect,
                runtime,
                accepted,
            });
        }
    }
    rows
}

fn unquote(value: &str) -> String {
    let value = value.trim();
    let inner = value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(value);
    unescape(inner)
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(character) = chars.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('"') => out.push('"'),
            Some('\\') | None => out.push('\\'),
            Some('u') => {
                let mut hex = String::new();
                for _ in 0..4 {
                    if let Some(digit) = chars.next() {
                        hex.push(digit);
                    }
                }
                if let Ok(code) = u32::from_str_radix(&hex, 16)
                    && let Some(decoded) = char::from_u32(code)
                {
                    out.push(decoded);
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
        }
    }
    out
}

/// Every accepted parse fixture row must be read the same way by core and the
/// clean-room parser; non-calendar triggers and the deliberately unmodelled
/// `TZ=`/`CRON_TZ=` zone prefixes fall back to the IR (T-11-037 covers the
/// prefix rejection).
/// T-11-035
#[test]
fn t_11_035_accepted_parse_fixture_rows_cross_parse_to_agree() {
    let rows = parse_fixture_rows(include_str!("../../../../fixtures/edge/parse.toml"));
    let mut checked = 0usize;
    for row in rows.iter().filter(|row| row.accepted) {
        let (dialect, runtime, oracle_dialect) =
            dialect_for(&row.dialect).expect("fixture dialect is known");
        let (runtime, oracle_dialect) = match row.runtime.as_deref() {
            Some("debian") if dialect == Dialect::Vixie => (Runtime::Debian, ODialect::Vixie),
            Some("vixie4") if dialect == Dialect::Vixie => (Runtime::Vixie4, ODialect::Vixie),
            _ => (runtime, oracle_dialect),
        };
        let schedule = parse(&row.expr, &options(dialect, runtime))
            .expect("an accepted fixture row parses in core");
        match cross_parse(&row.expr, oracle_dialect, &schedule) {
            CrossParse::Agree => checked += 1,
            CrossParse::OracleRejected(reason)
                if !matches!(schedule.trigger, Trigger::Calendar(_))
                    || row.expr.starts_with("TZ=")
                    || row.expr.starts_with("CRON_TZ=")
                    || matches!(schedule.runtime, Runtime::Debian | Runtime::Vixie4) =>
            {
                assert!(
                    !reason.is_empty(),
                    "{} was rejected without a reason",
                    row.id
                );
            }
            other => panic!("{} {}: {other:?}", row.id, row.expr),
        }
    }
    assert!(checked > 0, "no calendar fixture rows were checked");
}

/// A bridge that shifts the weekday by one must be reported as a mismatch,
/// never as agreement.
/// T-11-036
#[test]
fn t_11_036_a_shifted_bridge_dow_is_a_mismatch() {
    let wrong = parse("0 0 * * 2", &options(Dialect::Vixie, Runtime::Cronie))
        .expect("the shifted schedule parses");
    match cross_parse("0 0 * * 1", ODialect::Cronie, &wrong) {
        CrossParse::Mismatch { bridge, text } => {
            assert_eq!(bridge.dow, vec![ODow::Day(2)]);
            assert_eq!(text.dow, vec![ODow::Day(1)]);
        }
        other => panic!("expected a mismatch, got {other:?}"),
    }
}

fn assert_oracle_rejected(
    expr: &str,
    dialect: Dialect,
    runtime: Runtime,
    oracle_dialect: ODialect,
) {
    let schedule = parse(expr, &options(dialect, runtime)).expect("core accepts the input");
    match cross_parse(expr, oracle_dialect, &schedule) {
        CrossParse::OracleRejected(reason) => assert!(!reason.is_empty()),
        other => panic!("expected an oracle rejection for {expr}, got {other:?}"),
    }
}

/// An expression the text oracle does not model must be rejected for a reason
/// so the caller can emit W010 and fall back to the IR.
/// T-11-037
#[test]
fn t_11_037_an_unmodelled_expression_is_oracle_rejected() {
    if dialect_enabled(Dialect::K8s, Runtime::K8s) {
        assert_oracle_rejected(
            "CRON_TZ=UTC 0 * * * *",
            Dialect::K8s,
            Runtime::K8s,
            ODialect::K8s,
        );
    } else {
        assert_oracle_rejected("@reboot", Dialect::Vixie, Runtime::Cronie, ODialect::Cronie);
    }
}

fn target_dir() -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target"),
    }
}

/// The rejection-agreement report records accept/reject differences without
/// failing the build, so a parser gap is visible without hiding a gate.
/// T-11-038
#[test]
fn t_11_038_rejection_agreement_report_is_written() {
    let rows = parse_fixture_rows(include_str!("../../../../fixtures/edge/parse.toml"));
    let mut both_accepted = 0usize;
    let mut both_rejected = 0usize;
    let mut core_rejected_text_accepted = 0usize;
    let mut core_accepted_text_rejected = 0usize;
    let mut mismatches = 0usize;
    let mut lines = vec![format!(
        "T-11-038 rejection agreement: {} fixture rows",
        rows.len()
    )];
    for row in &rows {
        let Some((dialect, runtime, oracle_dialect)) = dialect_for(&row.dialect) else {
            continue;
        };
        let core_result = parse(&row.expr, &options(dialect, runtime));
        let text_result = parse_text(oracle_dialect, &row.expr);
        match (core_result, text_result) {
            (Ok(schedule), Ok(_)) => {
                both_accepted += 1;
                if !matches!(
                    cross_parse(&row.expr, oracle_dialect, &schedule),
                    CrossParse::Agree
                ) {
                    mismatches += 1;
                    lines.push(format!("MISMATCH {} {:?}", row.id, row.expr));
                }
            }
            (Err(_), Err(_)) => both_rejected += 1,
            (Err(_), Ok(_)) => {
                core_rejected_text_accepted += 1;
                lines.push(format!("CORE_REJECT_TEXT_OK {} {:?}", row.id, row.expr));
            }
            (Ok(_), Err(_)) => {
                core_accepted_text_rejected += 1;
                lines.push(format!("CORE_OK_TEXT_REJECT {} {:?}", row.id, row.expr));
            }
        }
    }
    lines.push(format!(
        "both_accepted={both_accepted} both_rejected={both_rejected} \
         core_rejected_text_accepted={core_rejected_text_accepted} \
         core_accepted_text_rejected={core_accepted_text_rejected} mismatches={mismatches}"
    ));
    let directory = target_dir().join("chronotary");
    std::fs::create_dir_all(&directory).expect("create the report folder");
    let path = directory.join("div-parse.txt");
    std::fs::write(&path, format!("{}\n", lines.join("\n"))).expect("write the report");
    assert!(path.exists());
}
