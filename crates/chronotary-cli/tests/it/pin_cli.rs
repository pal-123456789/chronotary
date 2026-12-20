//! Integration tests for the `pin` command.

// Test ids covered here: T-16-110 T-16-111 T-16-112 T-16-113 T-16-114.

#[path = "../../../chronotary-core/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("CHRONOTARY_TEST_PIN_SHIFT")
        .output()
        .expect("the chronotary binary must start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const NOW_001: &str = "2027-01-04T14:00:00Z";

const ROW_001: &str = "[[case]]\n\
id = \"EC-JDG-001\"\n\
op = \"why\"\n\
expr = \"0 9 * * 1-5\"\n\
dialect = \"vixie\"\n\
runtime = \"cronie\"\n\
tz = \"America/New_York\"\n\
at = \"2027-01-04T14:00:00Z\"\n\
expect = { fired = true }\n\
evidence = \"oracle\"\n\
source = \"oracle:chronotary-oracle\"\n\
derivation = \"chronotary-oracle fires_at = true (tz-rs 0.7.3, tzdata 2026f, row cronie.sys); core why agrees\"\n";

fn worked_pin_001() -> Vec<&'static str> {
    vec![
        "pin",
        "0 9 * * 1-5",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        NOW_001,
        "--id",
        "EC-JDG-001",
    ]
}

fn worked_pin_002() -> Vec<&'static str> {
    vec![
        "pin",
        "30 2 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        "2027-03-14T07:00:00Z",
        "--id",
        "EC-JDG-002",
    ]
}

fn worked_pin_003() -> Vec<&'static str> {
    vec![
        "pin",
        "30 2 * * *",
        "--tz",
        "America/New_York",
        "--dialect",
        "k8s",
        "--at",
        "2027-03-14T07:00:00Z",
        "--id",
        "EC-JDG-003",
    ]
}

/// EC-CLI-025: the first worked pin prints the documented row byte for byte.
#[test]
fn t_16_110_pin_first_worked_row_is_exact() {
    // Expected: exit 0 and the row from MOD-16 §18.10 byte for byte.
    let output = run(&worked_pin_001());
    assert_eq!(output.status.code(), Some(0), "exit 0");
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    assert_eq!(stdout(&output), ROW_001);
}

/// EC-CLI-026: the gap job fires under cronie and is skipped under Kubernetes.
#[test]
fn t_16_111_pin_gap_policy_rows() {
    let cronie = run(&worked_pin_002());
    assert_eq!(cronie.status.code(), Some(0), "exit 0");
    assert!(cronie.stderr.is_empty(), "stderr was {:?}", stderr(&cronie));
    let text = stdout(&cronie);
    assert!(text.contains("id = \"EC-JDG-002\""), "stdout was {text:?}");
    assert!(
        text.contains("expect = { fired = true }"),
        "stdout was {text:?}"
    );
    assert!(text.contains("runtime = \"cronie\""), "stdout was {text:?}");
    assert!(text.contains("row cronie.sys"), "stdout was {text:?}");

    let k8s = run(&worked_pin_003());
    assert_eq!(k8s.status.code(), Some(0), "exit 0");
    assert!(k8s.stderr.is_empty(), "stderr was {:?}", stderr(&k8s));
    let text = stdout(&k8s);
    assert!(text.contains("id = \"EC-JDG-003\""), "stdout was {text:?}");
    assert!(
        text.contains("expect = { fired = false }"),
        "stdout was {text:?}"
    );
    assert!(text.contains("dialect = \"k8s\""), "stdout was {text:?}");
    assert!(text.contains("runtime = \"k8s\""), "stdout was {text:?}");
    assert!(text.contains("row k8s"), "stdout was {text:?}");
}

/// EC-CLI-027: every printed row deserialises with `deny_unknown_fields` and passes the MOD-18 driver.
#[test]
fn t_16_112_pin_rows_load_and_pass_the_driver() {
    let fixed_offset = vec![
        "pin",
        "0 9 * * *",
        "--tz",
        "+05:30",
        "--runtime",
        "cronie",
        "--at",
        "2027-01-04T03:30:00Z",
        "--id",
        "EC-JDG-004",
    ];
    for args in [
        worked_pin_001(),
        worked_pin_002(),
        worked_pin_003(),
        fixed_offset,
    ] {
        let output = run(&args);
        assert_eq!(output.status.code(), Some(0), "args {args:?}");
        assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
        let text = stdout(&output);
        let judge = common::parse_file(&text, Path::new("fixtures/edge/judges.toml"))
            .unwrap_or_else(|error| panic!("judge row must load: {error}\n{text}"));
        assert_eq!(judge.len(), 1);
        common::run_case(&judge[0].case)
            .unwrap_or_else(|failure| panic!("judge row must pass run_case: {failure:?}\n{text}"));
        let full = common::parse_file(&text, Path::new("fixtures/edge/pin.toml"))
            .unwrap_or_else(|error| panic!("row must carry full metadata: {error}\n{text}"));
        assert_eq!(full.len(), 1);
        common::run_case(&full[0].case)
            .unwrap_or_else(|failure| panic!("row must pass run_case: {failure:?}\n{text}"));
    }
}

/// EC-CLI-028: an id that is not EC-JDG- plus three digits is a usage error.
#[test]
fn t_16_113_pin_id_must_match_ec_jdg_three_digits() {
    for id in ["JDG-1", "EC-JDG-1", "EC-JDG-0001", "EC-JDG-abc"] {
        let output = run(&[
            "pin",
            "0 9 * * 1-5",
            "--tz",
            "America/New_York",
            "--at",
            NOW_001,
            "--id",
            id,
        ]);
        assert_eq!(output.status.code(), Some(64), "exit 64 for {id}");
        assert!(output.stdout.is_empty(), "stdout was {:?}", stdout(&output));
        let err = stderr(&output);
        assert!(err.contains("EC-JDG-"), "stderr was {err:?}");
    }
    let accepted = run(&worked_pin_001());
    assert_eq!(accepted.status.code(), Some(0), "valid id is accepted");
}

/// EC-CLI-029: a test-only certifier injection that disagrees is E900, exit 7, with no row.
#[test]
fn t_16_114_pin_injected_disagreement_is_e900_exit_7() {
    if !cfg!(debug_assertions) {
        return;
    }
    let text = Command::new(binary())
        .args(worked_pin_001())
        .env("CHRONOTARY_TEST_PIN_SHIFT", "1")
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(text.status.code(), Some(7), "exit 7");
    assert!(
        text.stdout.is_empty(),
        "no row on stdout, got {:?}",
        stdout(&text)
    );
    let err = stderr(&text);
    assert!(err.contains("E900"), "stderr was {err:?}");
    assert!(err.contains("core why: fired=true"), "stderr was {err:?}");
    assert!(err.contains("oracle: fires_at=false"), "stderr was {err:?}");
    assert!(err.contains("injected disagreement"), "stderr was {err:?}");
    assert!(!err.contains("[[case]]"), "stderr was {err:?}");

    let json = Command::new(binary())
        .args(worked_pin_001())
        .args(["--format", "json"])
        .env("CHRONOTARY_TEST_PIN_SHIFT", "1")
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(json.status.code(), Some(7), "exit 7");
    assert!(json.stderr.is_empty(), "stderr was {:?}", stderr(&json));
    let value: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("error JSON must parse");
    assert_eq!(value["error"]["code"], "E900");
    assert_eq!(value["error"]["name"], "INTERNAL_MODEL_MISMATCH");
    let message = value["error"]["message"].as_str().expect("a message");
    assert!(message.contains("core why: fired=true"));
    assert!(message.contains("oracle: fires_at=false"));
}

/// The JSON document has the pin/v1 keys in order and quotes the expression.
#[test]
fn pin_json_document_has_pin_v1_shape() {
    let mut args = worked_pin_001();
    args.extend(["--format", "json"]);
    let output = run(&args);
    assert_eq!(output.status.code(), Some(0), "exit 0");
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    let value: serde_json::Value = serde_json::from_str(&text).expect("JSON output must parse");
    let keys: Vec<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    let mut ordered = keys.clone();
    ordered.sort_unstable();
    assert_eq!(
        ordered,
        vec!["agree", "chronotary", "command", "row", "schema", "tzdata"]
    );
    let positions: Vec<usize> = [
        "\"schema\"",
        "\"chronotary\"",
        "\"tzdata\"",
        "\"command\"",
        "\"row\"",
        "\"agree\"",
    ]
    .iter()
    .map(|key| {
        text.find(key)
            .unwrap_or_else(|| panic!("missing {key} in {text}"))
    })
    .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "keys out of order: {positions:?}"
    );
    assert_eq!(value["schema"], "chronotary/pin/v1");
    assert_eq!(value["tzdata"], "2026f");
    assert_eq!(value["agree"], true);
    assert_eq!(value["row"], ROW_001.trim_end_matches('\n'));
    assert_eq!(
        value["command"],
        "pin \"0 9 * * 1-5\" --tz America/New_York --runtime cronie --at 2027-01-04T14:00:00Z --id EC-JDG-001 --format json"
    );
}

/// `pin` never writes files.
#[test]
fn pin_never_writes_files() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "chronotary-pin-test-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let output = Command::new(binary())
        .args(worked_pin_001())
        .args(["--no-config"])
        .current_dir(&dir)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("CHRONOTARY_TEST_PIN_SHIFT")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(0), "exit 0");
    let entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("read temp dir")
        .collect::<Result<_, _>>()
        .expect("read entries");
    assert!(entries.is_empty(), "pin wrote files: {entries:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
