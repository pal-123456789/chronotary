//! T-19-007: the wasm exports and the CLI JSON agree byte for byte.

use std::process::{Command, Output};

const PARITY_REQ: &str = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#;
const DEMO_NOW: &str = "2026-12-18T18:00:00Z";
const DEMO_NOW_MS: i64 = 1_797_616_800_000;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

fn json_stdout(args: &[&str], expected_code: i32) -> String {
    let output = run(args);
    assert_eq!(
        output.status.code(),
        Some(expected_code),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("the JSON response is UTF-8");
    text.strip_suffix('\n').unwrap_or(&text).to_string()
}

fn run_eq_json() -> String {
    json_stdout(
        &[
            "eq",
            "*/15 * * * *",
            "0,15,30,45 * * * *",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        0,
    )
}

/// The browser's eq answer must be the same bytes as `chronotary eq --format json`.
/// EC-WASM-007, EC-WASM-014
#[test]
fn t_19_007_wasm_decide_matches_the_cli_eq_json_byte_for_byte() {
    let cli = run_eq_json();
    let wasm = chronotary_wasm::decide(PARITY_REQ);
    assert_eq!(wasm, cli);
    let value: serde_json::Value = serde_json::from_str(&wasm).expect("wasm JSON must parse");
    assert_eq!(value["schema"], "chronotary/decide/v1");
    assert_eq!(value["question"], "eq");
    assert_eq!(value["result"], true);
}

/// The never export must use the same single-subject document bytes as the CLI.
#[test]
fn wasm_decide_never_matches_the_cli_never_json_byte_for_byte() {
    let cli = json_stdout(
        &["never", "0 0 30 2 *", "--now", DEMO_NOW, "--format", "json"],
        3,
    );
    let request =
        r#"{"op":"never","left":{"expr":"0 0 30 2 *","dialect":"vixie"},"now_ms":1797616800000}"#;
    let wasm = chronotary_wasm::decide(request);
    assert_eq!(wasm, cli);
    let value: serde_json::Value = serde_json::from_str(&wasm).expect("wasm JSON must parse");
    assert_eq!(value["schema"], "chronotary/decide/v1");
    assert_eq!(value["question"], "never");
    assert_eq!(value["result"], true);
}

/// The overlap export must match the CLI document bytes.
#[test]
fn wasm_decide_overlap_matches_the_cli_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "overlap",
            "0 0 * * *",
            "0 12 * * *",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        0,
    );
    let request = r#"{"op":"overlap","left":{"expr":"0 0 * * *","dialect":"vixie"},"right":{"expr":"0 12 * * *","dialect":"vixie"},"now_ms":1797616800000}"#;
    assert_eq!(chronotary_wasm::decide(request), cli);
}

/// The subset export must match the CLI document bytes.
#[test]
fn wasm_decide_subset_matches_the_cli_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "subset",
            "0 0 * * *",
            "0 0-23 * * *",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        0,
    );
    let request = r#"{"op":"subset","left":{"expr":"0 0 * * *","dialect":"vixie"},"right":{"expr":"0 0-23 * * *","dialect":"vixie"},"now_ms":1797616800000}"#;
    assert_eq!(chronotary_wasm::decide(request), cli);
}

/// The rare export must match the CLI document bytes.
#[test]
fn wasm_decide_rare_matches_the_cli_json_byte_for_byte() {
    let cli = json_stdout(
        &["rare", "0 0 29 2 *", "--now", DEMO_NOW, "--format", "json"],
        0,
    );
    let request =
        r#"{"op":"rare","left":{"expr":"0 0 29 2 *","dialect":"vixie"},"now_ms":1797616800000}"#;
    assert_eq!(chronotary_wasm::decide(request), cli);
}

/// The explain export must match the CLI document bytes.
#[test]
fn wasm_explain_matches_the_cli_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "explain",
            "0 9 * * MON-FRI/2",
            "--dialect",
            "k8s",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        0,
    );
    let request =
        r#"{"expr":"0 9 * * MON-FRI/2","dialect":"k8s","now_ms":1797616800000,"count":5}"#;
    assert_eq!(chronotary_wasm::explain(request), cli);
}

/// An explain parse error must use the same error document bytes as the CLI.
#[test]
fn wasm_explain_error_matches_the_cli_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "explain",
            "0 0 9 ? * MON-FRI/2",
            "--dialect",
            "quartz",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        2,
    );
    let request =
        r#"{"expr":"0 0 9 ? * MON-FRI/2","dialect":"quartz","now_ms":1797616800000,"count":5}"#;
    assert_eq!(chronotary_wasm::explain(request), cli);
}

/// The translate export must match the CLI document bytes for a proved line.
#[test]
fn wasm_translate_matches_the_cli_proved_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "translate",
            "0 0 9 ? * MON#1",
            "--from",
            "quartz",
            "--to",
            "vixie",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        0,
    );
    let request =
        r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"vixie","now_ms":1797616800000}"#;
    assert_eq!(chronotary_wasm::translate(request), cli);
}

/// The translate export must match the CLI document bytes for a refusal.
#[test]
fn wasm_translate_matches_the_cli_refused_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "translate",
            "0 0 9 ? * MON#1",
            "--from",
            "quartz",
            "--to",
            "k8s",
            "--now",
            DEMO_NOW,
            "--format",
            "json",
        ],
        1,
    );
    let request = r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"k8s","now_ms":1797616800000}"#;
    assert_eq!(chronotary_wasm::translate(request), cli);
}

/// The occurrences export must match `list --format json` byte for byte.
#[test]
fn wasm_occurrences_match_the_cli_list_json_byte_for_byte() {
    let cli = json_stdout(
        &[
            "list",
            "* * * * *",
            "--from",
            DEMO_NOW,
            "--to",
            "2027-01-17T18:00:00Z",
            "--count",
            "2000",
            "--format",
            "json",
        ],
        0,
    );
    let to_ms = DEMO_NOW_MS + 30 * 86_400_000;
    let request = format!(
        r#"{{"left":{{"expr":"* * * * *","dialect":"vixie"}},"from_ms":{DEMO_NOW_MS},"to_ms":{to_ms},"max":2000}}"#
    );
    let wasm = chronotary_wasm::occurrences(&request);
    assert_eq!(wasm, cli);
}
