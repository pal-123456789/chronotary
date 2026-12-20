//! Integration tests for the `diff` command.

// Test ids covered here: T-12-040 T-12-041 T-12-042 T-12-043 T-12-044 T-12-045
// T-12-046.

use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn status(output: &Output) -> Option<i32> {
    output.status.code()
}

const NOW: &str = "2026-12-18T18:00:00Z";

/// EC-DEC-032: the Quartz paste trap prints Sunday and Friday lines and the first witness.
#[test]
fn t_12_042_diff_cli_quartz_paste_trap() {
    let output = run(&[
        "diff",
        "--left-dialect",
        "quartz",
        "0 0 9 ? * 1-5",
        "0 9 * * 1-5",
        "--now",
        NOW,
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("left_only: 0 9 * * 0  (20871 per 400 years, proved)"),
        "stdout was {text:?}"
    );
    assert!(
        text.contains("right_only: 0 9 * * 5  (20871 per 400 years, proved)"),
        "stdout was {text:?}"
    );
    assert!(
        text.contains("first difference: 2026-12-20T09:00:00Z"),
        "stdout was {text:?}"
    );
    assert!(text.contains("certified by chronotary-oracle"));
    assert!(text.contains("evidence: exact (period proof; tzdata 2026f;"));
}

/// EC-DEC-032: the JSON document has the chronotary/diff/v1 shape.
#[test]
fn t_12_040_diff_cli_json_document() {
    let output = run(&[
        "diff",
        "--left-dialect",
        "quartz",
        "0 0 9 ? * 1-5",
        "0 9 * * 1-5",
        "--now",
        NOW,
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let value: serde_json::Value =
        serde_json::from_str(&stdout(&output)).expect("JSON output must parse");
    assert_eq!(value["schema"], "chronotary/diff/v1");
    assert_eq!(value["left"]["dialect"], "quartz");
    assert_eq!(value["right"]["dialect"], "vixie");
    assert_eq!(value["left_only"][0]["firings_per_400y"], 20871);
    assert_eq!(value["left_only"][0]["synth"]["kind"], "expressed");
    assert_eq!(value["left_only"][0]["synth"]["line"], "0 9 * * 0");
    assert_eq!(value["right_only"][0]["synth"]["line"], "0 9 * * 5");
    assert_eq!(value["first"]["utc"], "2026-12-20T09:00:00Z");
    assert_eq!(value["first"]["left_fires"], true);
    assert_eq!(value["first"]["right_fires"], false);
    assert_eq!(value["first"]["certified_from"], "text");
    assert_eq!(value["evidence"]["kind"], "exact-period-proof");
    let keys: Vec<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    for key in [
        "schema",
        "chronotary",
        "tzdata",
        "left",
        "right",
        "left_only",
        "right_only",
        "first",
        "evidence",
    ] {
        assert!(keys.contains(&key), "missing key {key} in {keys:?}");
    }
}

/// EC-DEC-033: a non-product time set prints the rectangle.
#[test]
fn t_12_043_diff_cli_time_not_product() {
    let output = run(&["diff", "0,30 9-10 * * *", "0 9 * * *", "--now", NOW]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("left_only: 438291 per 400 years; times are not a product"),
        "stdout was {text:?}"
    );
    assert!(text.contains("2026-12-19T09:30:00Z"));
    assert!(text.contains("2026-12-19T10:00:00Z"));
    assert!(text.contains("2026-12-19T09:00:00Z"));
    assert!(text.contains("first difference: 2026-12-19T09:30:00Z"));
}

/// EC-DEC-034: a zoned side is E206 with exit 8.
#[test]
fn t_12_044_diff_cli_zoned_is_e206() {
    let output = run(&[
        "diff",
        "0 9 * * *",
        "0 9 * * *",
        "--tz",
        "America/New_York",
        "--now",
        NOW,
    ]);
    assert_eq!(status(&output), Some(8));
    assert!(
        stdout(&output).is_empty(),
        "stdout was {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    assert!(err.contains("error[E206]"), "stderr was {err:?}");
    assert!(err.contains("use `eq` for zoned schedules"));
    let json = run(&[
        "diff",
        "0 9 * * *",
        "0 9 * * *",
        "--tz",
        "America/New_York",
        "--now",
        NOW,
        "--format",
        "json",
    ]);
    assert_eq!(status(&json), Some(8));
    let value: serde_json::Value =
        serde_json::from_str(&stdout(&json)).expect("JSON error must parse");
    assert_eq!(value["error"]["code"], "E206");
    assert_eq!(value["error"]["name"], "ALGEBRA_ZONED_UNSUPPORTED");
}

/// EC-DEC-035: equal inputs print no pieces and exit 0.
#[test]
fn t_12_045_diff_cli_equal_exits_zero() {
    let output = run(&["diff", "0 9 * * 1-5", "0 9 * * 1-5", "--now", NOW]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("no difference\n"), "stdout was {text:?}");
    assert!(!text.contains("left_only"));
    assert!(!text.contains("right_only"));
    assert!(!text.contains("first difference"));
}

/// EC-DEC-036: the cronie AND line has its step-size note; the other side is not single-line.
#[test]
fn t_12_046_diff_cli_cronie_and_and_not_single_line() {
    let output = run(&["diff", "0 0 1 * *", "0 0 * * 1", "--now", NOW]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("left_only: 0 0 */31 * 0,2-6  (4116 per 400 years, proved)"),
        "stdout was {text:?}"
    );
    assert!(text.contains("note: cronie reads */31 as day 1"));
    assert!(
        text.contains("right_only: 20187 per 400 years; not expressible as a single vixie line"),
        "stdout was {text:?}"
    );
    assert!(text.contains("day 1 and Sunday are both missing"));
    assert!(text.contains("first difference: 2026-12-21T00:00:00Z"));
    let again = run(&["diff", "0 0 1 * *", "0 0 * * 1", "--now", NOW]);
    assert_eq!(output.stdout, again.stdout);
    assert_eq!(output.stderr, again.stderr);
    assert_eq!(status(&again), Some(1));
}

/// The target dialect override renders pieces for the requested target.
#[test]
fn t_12_041_diff_cli_target_dialect_override() {
    let output = run(&[
        "diff",
        "--left-dialect",
        "quartz",
        "--to",
        "k8s",
        "0 0 9 ? * 1-5",
        "0 9 * * 1-5",
        "--now",
        NOW,
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("left_only: 0 9 * * 0  (20871 per 400 years, proved)"),
        "stdout was {text:?}"
    );
    let json = run(&[
        "diff",
        "--left-dialect",
        "quartz",
        "--to",
        "k8s",
        "0 0 9 ? * 1-5",
        "0 9 * * 1-5",
        "--now",
        NOW,
        "--format",
        "json",
    ]);
    let value: serde_json::Value =
        serde_json::from_str(&stdout(&json)).expect("JSON output must parse");
    assert_eq!(value["left_only"][0]["synth"]["dialect"], "k8s");
}
