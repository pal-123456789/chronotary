//! Integration tests for `chronotary-verify` (T-11-050..057, EC-ORA-035..042).

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

const EQUAL_CERT: &str = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"eq","left":{"expr":"0 9 * * 1-5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 9 * * MON-FRI","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"claim":"equal","witness":null,"counts":{"left_days":104355,"right_days":104355,"left_times":1,"right_times":1}}"#;

const NOT_EQUAL_CERT: &str = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"eq","left":{"expr":"0 0 1,15 * 5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 0 1,15 * *","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"claim":"not_equal","witness":{"utc":"2026-12-25T00:00:00Z","left_fires":true,"right_fires":false},"counts":{"left_days":29097,"right_days":9600,"left_times":1,"right_times":1}}"#;

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary-verify")
}

fn temp_path(name: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "chronotary-verify-{}-{}-{name}",
        std::process::id(),
        id
    ))
}

fn write_temp(name: &str, text: &str) -> PathBuf {
    let path = temp_path(name);
    fs::write(&path, text).expect("write the certificate");
    path
}

fn run_path(path: &Path) -> Output {
    Command::new(binary())
        .arg(path)
        .output()
        .expect("the verify binary must start")
}

fn run_text(name: &str, text: &str) -> Output {
    let path = write_temp(name, text);
    let output = run_path(&path);
    let _ = fs::remove_file(&path);
    output
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The hand-counted Mon-Fri certificate must verify over the 146,097-day cycle.
/// EC-ORA-035
#[test]
fn t_11_050_equal_certificate_verifies_with_the_hand_count() {
    let output = run_text("equal.json", EQUAL_CERT);
    assert_eq!(output.status.code(), Some(0), "exit 0");
    assert!(
        stdout(&output).contains("verified: eq equal (146097-day audit; tzdata 2026f)"),
        "stdout was {:?}",
        stdout(&output)
    );
    assert!(
        stderr(&output).is_empty(),
        "stderr was {:?}",
        stderr(&output)
    );
}

/// A negative claim without its witness must be rejected as a missing witness.
/// EC-ORA-036
#[test]
fn t_11_051_missing_witness_is_rejected() {
    let text = EQUAL_CERT.replace("\"claim\":\"equal\"", "\"claim\":\"not_equal\"");
    let output = run_text("missing-witness.json", &text);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: missing witness"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// A wrong day count must name the field, the stated value and the recomputed value.
/// EC-ORA-037
#[test]
fn t_11_052_wrong_count_names_the_field() {
    let text = EQUAL_CERT.replace("\"left_days\":104355", "\"left_days\":104354");
    let output = run_text("wrong-count.json", &text);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: counts.left_days is 104354, recomputed 104355"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// The hand-derived not-equal certificate with its Friday witness must verify.
/// EC-ORA-038
#[test]
fn t_11_053_not_equal_certificate_verifies() {
    let output = run_text("not-equal.json", NOT_EQUAL_CERT);
    assert_eq!(output.status.code(), Some(0), "exit 0");
    assert!(
        stdout(&output).contains("verified: eq not_equal (146097-day audit; tzdata 2026f)"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// A witness moved to a Saturday where neither side fires must be rejected.
/// EC-ORA-039
#[test]
fn t_11_054_moved_witness_is_rejected() {
    let text = NOT_EQUAL_CERT.replace("2026-12-25T00:00:00Z", "2026-12-26T00:00:00Z");
    let output = run_text("moved-witness.json", &text);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: witness: neither side fires at 2026-12-26T00:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// A certificate from another tzdata release must be rejected before any parsing.
/// EC-ORA-040
#[test]
fn t_11_055_wrong_tzdata_is_rejected() {
    let text = EQUAL_CERT.replace("\"tzdata\":\"2026f\"", "\"tzdata\":\"2025b\"");
    let output = run_text("wrong-tzdata.json", &text);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: tzdata 2025b != 2026f"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// An unknown key must be refused as a bad certificate file, not as a rejected claim.
/// EC-ORA-042
#[test]
fn t_11_057_unknown_key_is_not_a_certificate() {
    let text = EQUAL_CERT.replacen('{', "{\"note\":\"x\",", 1);
    let output = run_text("unknown-key.json", &text);
    assert_eq!(output.status.code(), Some(64), "exit 64");
    assert!(
        stderr(&output).contains("error: not a chronotary/cert/v1 file"),
        "stderr was {:?}",
        stderr(&output)
    );
    assert!(
        stdout(&output).is_empty(),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// Usage and a missing path must map to exit 64 and exit 66.
#[test]
fn t_11_058_usage_and_missing_file_exit_codes() {
    let no_args = Command::new(binary())
        .output()
        .expect("the verify binary must start");
    assert_eq!(no_args.status.code(), Some(64));
    assert!(!stderr(&no_args).is_empty());
    let missing = run_path(&temp_path("does-not-exist.json"));
    assert_eq!(missing.status.code(), Some(66));
    assert!(stdout(&missing).is_empty());
}

/// Oversize, invalid JSON, a wrong schema and a missing schema field are bad files.
#[test]
fn t_11_059_oversize_and_malformed_files_are_bad_files() {
    let big = format!("{}\n", "x".repeat(64 * 1024));
    let invalid = "{not json".to_string();
    let schema = EQUAL_CERT.replace("chronotary/cert/v1", "chronotary/cert/v2");
    let missing = "{}".to_string();
    for (name, text) in [
        ("big.json", big.as_str()),
        ("invalid.json", invalid.as_str()),
        ("schema.json", schema.as_str()),
        ("missing.json", missing.as_str()),
    ] {
        let output = run_text(name, text);
        assert_eq!(output.status.code(), Some(64), "{name}");
        assert!(
            stderr(&output).contains("error: not a chronotary/cert/v1 file"),
            "{name}: stderr was {:?}",
            stderr(&output)
        );
        assert!(stdout(&output).is_empty(), "{name}");
    }
}

/// A certificate read from stdin with `-` must verify like a file.
#[test]
fn t_11_060_stdin_certificate_verifies() {
    let mut child = Command::new(binary())
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the verify binary must start");
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(EQUAL_CERT.as_bytes())
            .expect("write the certificate");
    }
    let output = child.wait_with_output().expect("wait for verify");
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("verified: eq equal"));
}

/// A false claimed-equal certificate must name the first differing cycle day.
#[test]
fn t_11_061_false_claim_names_the_first_differing_day() {
    let text = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"eq","left":{"expr":"0 0 1,15 * 5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 0 1,15 * *","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"claim":"equal","witness":null,"counts":{"left_days":29097,"right_days":9600,"left_times":1,"right_times":1}}"#;
    let output = run_text("false-claim.json", text);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains(
            "rejected: claim equal, audit says not_equal (first differing cycle day 1 = 1970-01-02)"
        ),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// Different offsets and texts the oracle cannot read must be rejected.
#[test]
fn t_11_062_offsets_differ_and_unreadable_text_are_rejected() {
    let offsets = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"eq","left":{"expr":"0 9 * * 1-5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 9 * * MON-FRI","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":19800},"claim":"equal","witness":null,"counts":{"left_days":104355,"right_days":104355,"left_times":1,"right_times":1}}"#;
    let output = run_text("offsets.json", offsets);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: offsets differ"),
        "stdout was {:?}",
        stdout(&output)
    );
    let unreadable = EQUAL_CERT.replace("\"0 9 * * 1-5\"", "\"not a cron line\"");
    let output = run_text("unreadable.json", &unreadable);
    assert_eq!(output.status.code(), Some(1), "exit 1");
    assert!(
        stdout(&output).contains("rejected: cannot read left:"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// Subset and never certificates with their positive and negative claims must verify.
#[test]
fn t_11_063_subset_and_never_certificates_verify() {
    let subset = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"subset","left":{"expr":"0 9 * * 1-5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 9 * * *","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"claim":"subset","witness":null,"counts":{"left_days":104355,"right_days":146097,"left_times":1,"right_times":1}}"#;
    let never = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"never","left":{"expr":"0 0 30 2 *","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":null,"claim":"never","witness":null,"counts":{"left_days":0,"right_days":0,"left_times":1,"right_times":0}}"#;
    let fires = r#"{"schema":"chronotary/cert/v1","chronotary":"1.0.0","tzdata":"2026f","question":"never","left":{"expr":"0 0 1 * *","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":null,"claim":"fires","witness":{"utc":"2027-01-01T00:00:00Z","left_fires":true,"right_fires":null},"counts":{"left_days":4800,"right_days":0,"left_times":1,"right_times":0}}"#;
    for (name, text, expected) in [
        ("subset.json", subset, "verified: subset subset"),
        ("never.json", never, "verified: never never"),
        ("fires.json", fires, "verified: never fires"),
    ] {
        let output = run_text(name, text);
        assert_eq!(output.status.code(), Some(0), "{name}");
        assert!(
            stdout(&output).contains(expected),
            "{name}: stdout was {:?}",
            stdout(&output)
        );
    }
}
