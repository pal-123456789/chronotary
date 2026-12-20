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

fn cli_json(args: &[&str], expected_code: i32) -> String {
    let output = run(args);
    assert_eq!(
        output.status.code(),
        Some(expected_code),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).expect("the JSON response is UTF-8");
    text.strip_suffix('\n').unwrap_or(&text).to_string()
}

fn assert_same_json(label: &str, wasm: &str, args: &[&str], expected_code: i32) {
    let cli = cli_json(args, expected_code);
    assert_eq!(wasm, cli, "{label}: wasm and CLI JSON differ");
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

/// The first playground example must give the CLI's translated JSON byte for byte.
#[test]
fn wasm_demo_first_monday_translation_matches_cli_json() {
    let request = r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"vixie","from_runtime":"quartz","to_runtime":"cronie","now_ms":1797616800000}"#;
    let args = [
        "translate",
        "0 0 9 ? * MON#1",
        "--from",
        "quartz",
        "--to",
        "vixie",
        "--from-runtime",
        "quartz",
        "--to-runtime",
        "cronie",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json("example 1", &chronotary_wasm::translate(request), &args, 0);
}

/// The second playground example must match the CLI's refusal JSON byte for byte.
#[test]
fn wasm_demo_first_monday_kubernetes_refusal_matches_cli_json() {
    let request = r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"k8s","from_runtime":"quartz","to_runtime":"k8s","now_ms":1797616800000}"#;
    let args = [
        "translate",
        "0 0 9 ? * MON#1",
        "--from",
        "quartz",
        "--to",
        "k8s",
        "--from-runtime",
        "quartz",
        "--to-runtime",
        "k8s",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json("example 2", &chronotary_wasm::translate(request), &args, 1);
}

/// The third playground example must match the CLI's two-runtime verdict JSON byte for byte.
#[test]
fn wasm_demo_runtime_difference_matches_cli_json() {
    let request = r#"{"op":"eq","left":{"expr":"0 0 */2 * 1","dialect":"vixie","runtime":"cronie"},"right":{"expr":"0 0 */2 * 1","dialect":"k8s","runtime":"k8s"},"now_ms":1797616800000}"#;
    let args = [
        "eq",
        "0 0 */2 * 1",
        "0 0 */2 * 1",
        "--left-dialect",
        "vixie",
        "--left-runtime",
        "cronie",
        "--right-dialect",
        "k8s",
        "--right-runtime",
        "k8s",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json("example 3", &chronotary_wasm::decide(request), &args, 1);
}

/// The fourth playground example must match the CLI's New York November JSON byte for byte.
#[test]
fn wasm_demo_new_york_november_matches_cli_json() {
    let request = r#"{"op":"eq","left":{"expr":"0 * * * *","dialect":"vixie","runtime":"cronie","tz":"America/New_York"},"right":{"expr":"0 0-23 * * *","dialect":"vixie","runtime":"cronie","tz":"America/New_York"},"now_ms":1797616800000}"#;
    let args = [
        "eq",
        "0 * * * *",
        "0 0-23 * * *",
        "--left-dialect",
        "vixie",
        "--left-runtime",
        "cronie",
        "--left-tz",
        "America/New_York",
        "--right-dialect",
        "vixie",
        "--right-runtime",
        "cronie",
        "--right-tz",
        "America/New_York",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json("example 4", &chronotary_wasm::decide(request), &args, 1);
}

/// The fifth playground example must match both CLI explain documents byte for byte.
#[test]
fn wasm_demo_mon_fri_explain_matches_cli_json() {
    let quartz_request = r#"{"expr":"0 0 9 ? * MON-FRI/2","dialect":"quartz","runtime":"quartz","now_ms":1797616800000,"count":5}"#;
    let quartz_args = [
        "explain",
        "0 0 9 ? * MON-FRI/2",
        "--dialect",
        "quartz",
        "--runtime",
        "quartz",
        "--next",
        "5",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json(
        "example 5 (quartz)",
        &chronotary_wasm::explain(quartz_request),
        &quartz_args,
        2,
    );
    let k8s_request = r#"{"expr":"0 9 * * MON-FRI/2","dialect":"k8s","runtime":"k8s","now_ms":1797616800000,"count":5}"#;
    let k8s_args = [
        "explain",
        "0 9 * * MON-FRI/2",
        "--dialect",
        "k8s",
        "--runtime",
        "k8s",
        "--next",
        "5",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json(
        "example 5 (k8s)",
        &chronotary_wasm::explain(k8s_request),
        &k8s_args,
        0,
    );
}

/// The sixth playground example must match the CLI's lint JSON byte for byte, span columns included.
#[test]
fn wasm_demo_either_day_lint_matches_cli_json() {
    let request =
        r#"{"expr":"0 9 1-7 * 1","dialect":"vixie","runtime":"cronie","now_ms":1797616800000}"#;
    let args = [
        "lint",
        "0 9 1-7 * 1",
        "--dialect",
        "vixie",
        "--runtime",
        "cronie",
        "--now",
        DEMO_NOW,
        "--format",
        "json",
    ];
    assert_same_json("example 6", &chronotary_wasm::lint(request), &args, 1);
}
