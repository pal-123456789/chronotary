//! T-19-007: the wasm `decide` export and the CLI JSON agree byte for byte.

use std::process::Command;

const PARITY_REQ: &str = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#;

fn run_eq_json() -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args([
            "eq",
            "*/15 * * * *",
            "0,15,30,45 * * * *",
            "--now",
            "2026-12-18T18:00:00Z",
            "--format",
            "json",
        ])
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).expect("the JSON response is UTF-8");
    text.strip_suffix('\n').unwrap_or(&text).to_string()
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
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args([
            "never",
            "0 0 30 2 *",
            "--now",
            "2026-12-18T18:00:00Z",
            "--format",
            "json",
        ])
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stderr.is_empty());
    let cli = String::from_utf8(output.stdout).expect("the JSON response is UTF-8");
    let cli = cli.strip_suffix('\n').unwrap_or(&cli);
    let request =
        r#"{"op":"never","left":{"expr":"0 0 30 2 *","dialect":"vixie"},"now_ms":1797616800000}"#;
    let wasm = chronotary_wasm::decide(request);
    assert_eq!(wasm, cli);
    let value: serde_json::Value = serde_json::from_str(&wasm).expect("wasm JSON must parse");
    assert_eq!(value["schema"], "chronotary/decide/v1");
    assert_eq!(value["question"], "never");
    assert_eq!(value["result"], true);
}
