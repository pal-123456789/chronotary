//! INN-09: the three anti-law fixtures and their independent witness checks.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use chronotary_core::{Dialect, DstClass, Limits, ParseOptions, Runtime, ZoneSpec, parse};
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OZone, fires_at};
use jiff::Timestamp;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn decide_rows() -> toml::Table {
    let path = repo_root().join("fixtures/edge/decide.toml");
    let text = std::fs::read_to_string(&path).expect("decide.toml reads");
    toml::from_str(&text).expect("decide.toml parses")
}

fn case<'a>(table: &'a toml::Table, id: &str) -> &'a toml::Table {
    table
        .get("case")
        .and_then(toml::Value::as_array)
        .expect("case is an array")
        .iter()
        .find(|value| value.get("id").and_then(toml::Value::as_str) == Some(id))
        .and_then(toml::Value::as_table)
        .unwrap_or_else(|| panic!("fixture row {id} exists"))
}

fn assert_anti_law_row(row: &toml::Table, id: &str, witness: &str) {
    let _ = id;
    assert_eq!(
        row.get("evidence").and_then(toml::Value::as_str),
        Some("spec")
    );
    let cites = row
        .get("cites")
        .and_then(toml::Value::as_array)
        .expect("cites is an array");
    assert!(!cites.is_empty(), "the anti-law row needs cites");
    assert_eq!(
        row.get("now").and_then(toml::Value::as_str),
        Some("2026-12-18T18:00:00Z")
    );
    let expect = row
        .get("expect")
        .and_then(toml::Value::as_table)
        .expect("expect is a table");
    assert_eq!(
        expect.get("exit").and_then(toml::Value::as_integer),
        Some(1)
    );
    assert_eq!(
        expect.get("verdict").and_then(toml::Value::as_str),
        Some("not_equal")
    );
    assert_eq!(
        expect.get("witness").and_then(toml::Value::as_str),
        Some(witness)
    );
    assert_eq!(
        expect.get("certified").and_then(toml::Value::as_bool),
        Some(true)
    );
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

fn oracle_instant(text: &str) -> i64 {
    text.parse::<Timestamp>()
        .expect("witness parses as an instant")
        .as_second()
}

fn oracle_schedule(expr: &str, dialect: ODialect) -> chronotary_oracle::OracleSchedule {
    parse_text(dialect, expr).expect("oracle parses the anti-law expression")
}

/// T-18-125 / EC-DEC-029: AM-01 pins the vixie first-character star rule.
#[test]
fn t_18_125_anti_law_am01_vixie_star_rule_must_differ() {
    let table = decide_rows();
    let row = case(&table, "EC-DEC-029");
    assert_anti_law_row(row, "EC-DEC-029", "2026-12-18T18:00:00Z");
    let left = oracle_schedule("* * * * 1", ODialect::Cronie);
    let right = oracle_schedule("* * 1-31 * 1", ODialect::Cronie);
    let at = oracle_instant("2026-12-18T18:00:00Z");
    let left_fires = fires_at(&left, &OZone::Utc, "utc", at).expect("oracle left");
    let right_fires = fires_at(&right, &OZone::Utc, "utc", at).expect("oracle right");
    assert_ne!(
        left_fires, right_fires,
        "the oracle must see the difference"
    );

    let output = run(&[
        "eq",
        "* * * * 1",
        "* * 1-31 * 1",
        "--runtime",
        "cronie",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("NOT EQUAL\n"), "stdout was {stdout}");
    assert!(
        stdout.contains("2026-12-18T18:00:00Z"),
        "stdout was {stdout}"
    );
    assert!(
        stdout.contains("certified by chronotary-oracle"),
        "stdout was {stdout}"
    );
}

/// T-18-126 / EC-DEC-030: AM-02 pins the cronie wildcard fold class.
#[test]
fn t_18_126_anti_law_am02_cronie_wildcard_fold_must_differ() {
    let table = decide_rows();
    let row = case(&table, "EC-DEC-030");
    assert_anti_law_row(row, "EC-DEC-030", "2027-11-07T06:00:00Z");
    let left = oracle_schedule("0 * * * *", ODialect::Cronie);
    let right = oracle_schedule("0 0-23 * * *", ODialect::Cronie);
    let zone = OZone::Iana("America/New_York".to_owned());
    let at = oracle_instant("2027-11-07T06:00:00Z");
    let left_fires = fires_at(&left, &zone, "cronie.sys", at).expect("oracle left");
    let right_fires = fires_at(&right, &zone, "cronie.sys", at).expect("oracle right");
    assert!(left_fires, "the wildcard class fires on the second 01:00");
    assert!(
        !right_fires,
        "the fixed class fires only on the first 01:00"
    );

    let options = ParseOptions {
        dialect: Dialect::Vixie,
        runtime: Some(Runtime::Cronie),
        zone: Some(ZoneSpec::Iana("America/New_York".to_owned())),
        limits: Limits::default(),
    };
    let wildcard = parse("0 * * * *", &options).expect("core parses the wildcard side");
    let fixed = parse("0 0-23 * * *", &options).expect("core parses the fixed side");
    assert_eq!(wildcard.flags.dst_class(), DstClass::Wildcard);
    assert_eq!(fixed.flags.dst_class(), DstClass::Fixed);
}

/// T-18-127 / EC-DEC-031: AM-03 pins the Quartz/Vixie weekday paste trap.
#[test]
fn t_18_127_anti_law_am03_quartz_vixie_paste_trap_must_differ() {
    let table = decide_rows();
    let row = case(&table, "EC-DEC-031");
    assert_anti_law_row(row, "EC-DEC-031", "2026-12-20T09:00:00Z");
    let left = oracle_schedule("0 0 9 ? * 1-5", ODialect::Quartz);
    let right = oracle_schedule("0 9 * * 1-5", ODialect::Cronie);
    let at = oracle_instant("2026-12-20T09:00:00Z");
    let left_fires = fires_at(&left, &OZone::Utc, "utc", at).expect("oracle left");
    let right_fires = fires_at(&right, &OZone::Utc, "utc", at).expect("oracle right");
    assert!(left_fires, "Quartz 1-5 includes Sunday");
    assert!(!right_fires, "Vixie 1-5 excludes Sunday");

    let output = run(&[
        "eq",
        "0 0 9 ? * 1-5",
        "0 9 * * 1-5",
        "--left-dialect",
        "quartz",
        "--right-dialect",
        "vixie",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("NOT EQUAL\n"), "stdout was {stdout}");
    assert!(
        stdout.contains("2026-12-20T09:00:00Z"),
        "stdout was {stdout}"
    );
    assert!(
        stdout.contains("certified by chronotary-oracle"),
        "stdout was {stdout}"
    );
}
