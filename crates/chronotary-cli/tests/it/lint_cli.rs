//! CLI tests for the `lint` command: findings, filters, formats and exit codes.

// Test ids covered here: T-14-039 T-14-041 T-16-008 T-16-109 CK-14-1 CK-14-2.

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

fn printable_ascii(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte))
}

/// CK-14-1: the OR trap is reported as CP003 with exit 1.
#[test]
fn ck_14_1_lint_reports_cp003_and_exits_one() {
    let output = run(&["lint", "0 0 1-31 * 1"]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("warning"), "{text}");
    assert!(text.contains("CP003"), "{text}");
    assert!(
        text.contains("day-of-month 1-31 makes this every day"),
        "{text}"
    );
    assert!(text.contains("help: Restrict only one day field"), "{text}");
}

/// CK-14-2: CP007 reports the 2-minute gap at the exact pair.
#[test]
fn ck_14_2_lint_reports_cp007_with_the_pair() {
    let output = run(&[
        "lint",
        "--dialect",
        "gha",
        "0,10,12 9 15 * *",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("error"), "{text}");
    assert!(text.contains("CP007"), "{text}");
    assert!(
        text.contains("2 minutes apart at 2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z"),
        "{text}"
    );
    assert!(text.contains("CP008"), "{text}");
}

/// EC-LINT-035: `--disable CP008` leaves no findings and exit 0.
#[test]
fn t_14_041_disable_cp008_removes_the_only_finding() {
    let output = run(&[
        "lint",
        "--dialect",
        "gha",
        "0 * * * *",
        "--disable",
        "CP008",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("0 findings"), "{text}");
    assert!(!text.contains("CP008"), "{text}");

    let plain = run(&["lint", "--dialect", "gha", "0 * * * *"]);
    assert_eq!(status(&plain), Some(0));
    assert!(stdout(&plain).contains("CP008"));

    let failing = run(&["lint", "--dialect", "gha", "0 * * * *", "--fail-on", "note"]);
    assert_eq!(status(&failing), Some(1));
}

/// EC-LINT-033: a bare k8s expression warns W007 on stderr and emits no CP009.
#[test]
fn t_14_039_bare_k8s_lint_warns_w007_without_cp009() {
    let output = run(&["lint", "--dialect", "k8s", "0 0 * * *"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(!text.contains("CP009"), "{text}");
    let err = stderr(&output);
    assert!(err.contains("W007"), "{err}");

    let zoned = run(&["lint", "--dialect", "k8s", "0 0 * * *", "--tz", "Etc/UTC"]);
    assert_eq!(status(&zoned), Some(0));
    assert!(!stderr(&zoned).contains("W007"));
}

/// EC-LINT-035 family: `--rules` keeps only the named rule and `--fail-on never` never fails.
#[test]
fn lint_rules_filter_and_fail_on_never_behave_as_documented() {
    let filtered = run(&[
        "lint",
        "--dialect",
        "gha",
        "0,10,12 9 15 * *",
        "--rules",
        "CP007",
    ]);
    assert_eq!(status(&filtered), Some(1));
    let text = stdout(&filtered);
    assert!(text.contains("CP007"), "{text}");
    assert!(!text.contains("CP008"), "{text}");

    let never = run(&["lint", "0 0 1-31 * 1", "--fail-on", "never"]);
    assert_eq!(status(&never), Some(0));
    assert!(stdout(&never).contains("CP003"));

    let errors_only = run(&["lint", "0 0 1-31 * 1", "--fail-on", "error"]);
    assert_eq!(status(&errors_only), Some(0));
    assert!(stdout(&errors_only).contains("CP003"));
}

/// An unknown rule id is a usage error, never a silent no-op.
#[test]
fn lint_unknown_rule_id_is_a_usage_error() {
    let output = run(&["lint", "0 9 * * *", "--rules", "CP999"]);
    assert_eq!(status(&output), Some(64));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(err.contains("unknown rule id"), "{err}");
    assert!(err.contains("CP999"), "{err}");
}

/// The lint/v1 JSON document carries the planned finding keys, span and help.
#[test]
fn t_16_008_lint_json_has_lint_v1_shape_with_span_and_help() {
    let output = run(&[
        "lint",
        "0 9 1-7 * 1",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("lint JSON must parse");
    assert_eq!(document["schema"], "chronotary/lint/v1");
    assert_eq!(document["chronotary"], env!("CARGO_PKG_VERSION"));
    assert_eq!(document["tzdata"], "2026f");
    let findings = document["findings"].as_array().expect("findings");
    assert_eq!(findings.len(), 1);
    let finding = &findings[0];
    assert_eq!(finding["rule"], "CP028");
    assert_eq!(finding["slug"], "either-day-trap");
    assert_eq!(finding["severity"], "warning");
    assert_eq!(finding["confidence"], "High");
    assert!(
        finding["message"]
            .as_str()
            .is_some_and(|text| text.contains("runs on 124 days in 2027, not 12"))
    );
    assert!(
        finding["help"]
            .as_str()
            .is_some_and(|text| text.contains("Restrict one day field"))
    );
    assert!(finding["span"]["start"].as_u64().is_some());
    assert!(finding["span"]["end"].as_u64().is_some());
    assert!(finding["span"]["col_utf16"].as_u64().is_some());
    assert!(finding["span"]["col_char"].as_u64().is_some());
    assert_eq!(finding["evidence"]["kind"], "exact-period-proof");
}

/// The lint SARIF document has one run, stable rules and one located result.
#[test]
fn lint_sarif_has_one_run_and_a_located_result() {
    let output = run(&[
        "lint",
        "0 9 1-7 * 1",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "sarif",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let sarif: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("SARIF JSON must parse");
    assert_eq!(sarif["version"], "2.1.0");
    let runs = sarif["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["columnKind"], "utf16CodeUnits");
    let rules = runs[0]["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules");
    assert!(rules.iter().any(|rule| rule["id"] == "CP028"));
    let results = runs[0]["results"].as_array().expect("results");
    assert_eq!(results.len(), 1);
    let result = &results[0];
    assert_eq!(result["ruleId"], "CP028");
    assert_eq!(result["level"], "warning");
    let location = &result["locations"][0]["physicalLocation"];
    assert_eq!(location["artifactLocation"]["uri"], "chronotary:lint");
    assert!(location["region"]["startColumn"].as_u64().is_some());
    assert_eq!(
        result["partialFingerprints"]["chronotary/v1"]
            .as_str()
            .map(str::len),
        Some(64)
    );
}

/// An invalid expression keeps the caret on stderr and exits 2.
#[test]
fn t_16_109_lint_parse_error_is_json_on_stdout_and_exit_two() {
    let text = run(&["lint", "60 * * * *"]);
    assert_eq!(status(&text), Some(2));
    assert!(text.stdout.is_empty());
    let err = stderr(&text);
    assert!(err.contains("error[E010]"), "{err}");
    assert!(err.contains("^^"), "{err}");

    let json = run(&["lint", "60 * * * *", "--format", "json"]);
    assert_eq!(status(&json), Some(2));
    assert!(json.stderr.is_empty());
    let document: serde_json::Value = serde_json::from_slice(&json.stdout).expect("error document");
    assert_eq!(document["error"]["code"], "E010");
}

/// Lint output is deterministic and printable ASCII.
#[test]
fn lint_text_is_deterministic_and_ascii() {
    let first = run(&["lint", "0 9 1-7 * 1", "--now", "2026-12-18T18:00:00Z"]);
    let second = run(&["lint", "0 9 1-7 * 1", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(first.stdout, second.stdout);
    assert!(printable_ascii(&first.stdout));
    assert!(printable_ascii(&first.stderr));
}

/// `--format sarif` is only a lint/scan format; other commands reject it with exit 64.
#[test]
fn sarif_format_on_another_command_is_a_usage_error() {
    let output = run(&["parse", "0 9 * * *", "--format", "sarif"]);
    assert_eq!(status(&output), Some(64));
    assert!(output.stdout.is_empty());
    assert!(!output.stderr.is_empty());
}
