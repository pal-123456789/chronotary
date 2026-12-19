//! CLI assertions for the text oracle cross-parse (T-11-036 and T-11-037).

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

/// The judge drill pair must be equal and show that the text oracle read it
/// the same way as core.
/// T-11-036
#[test]
fn t_11_036_quartz_certify_trace_reports_bridge_ir_agreement() {
    let output = run(&[
        "eq",
        "--left-dialect",
        "quartz",
        "0 0 9 ? * 2-6",
        "0 9 * * 1-5",
        "--certify-trace",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("bridge IR agrees"), "stdout was {text:?}");
    assert!(text.contains("certify-trace: oracle parsed from text: left:"));
}

/// A deliberately shifted bridge must be refused as E902 with exit 7, never
/// certified as an answer.
/// T-11-036
#[test]
fn t_11_036_shifted_bridge_is_e902_exit_seven() {
    if !cfg!(debug_assertions) {
        return;
    }
    let output = Command::new(binary())
        .args([
            "eq",
            "0 0 * * 1",
            "0 0 * * 1",
            "--certify-trace",
            "--now",
            "2026-12-18T18:00:00Z",
        ])
        .env("CHRONOTARY_TEST_BRIDGE_SHIFT", "1")
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(7));
    assert!(output.stdout.is_empty(), "stdout was {:?}", stdout(&output));
    let err = stderr(&output);
    assert!(err.contains("E902"), "stderr was {err:?}");
    assert!(err.contains("bridge IR"), "stderr was {err:?}");
    assert!(err.contains("text IR"), "stderr was {err:?}");
}

/// An unmodelled text must warn W010 in text mode and fall back to the IR,
/// while the JSON witness still names what it was certified from.
/// T-11-037
#[test]
fn t_11_037_unmodelled_text_warns_w010_and_certifies_from_ir() {
    let args = [
        "eq",
        "--left-dialect",
        "robfig",
        "CRON_TZ=UTC 0 9 * * *",
        "0 10 * * *",
        "--now",
        "2026-12-18T18:00:00Z",
    ];
    let text = run(&args);
    assert_eq!(text.status.code(), Some(1));
    let out = stdout(&text);
    assert!(out.starts_with("NOT EQUAL\n"), "stdout was {out:?}");
    assert!(out.contains("certified by chronotary-oracle"));
    let err = stderr(&text);
    assert!(err.contains("W010"), "stderr was {err:?}");
    assert!(err.contains("CRON_TZ=UTC 0 9 * * *"), "stderr was {err:?}");

    let mut json_args = args.to_vec();
    json_args.extend(["--format", "json"]);
    let json = run(&json_args);
    assert_eq!(json.status.code(), Some(1));
    assert!(json.stderr.is_empty(), "stderr was {:?}", stderr(&json));
    let document: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("eq JSON must parse");
    assert_eq!(document["witness"]["certified_from"], "ir");
}

/// The never command must use the same cross-parse path and W010 warning.
/// T-11-037
#[test]
fn t_11_037_never_unmodelled_text_warns_w010() {
    let output = run(&[
        "never",
        "--dialect",
        "robfig",
        "CRON_TZ=UTC 0 9 * * *",
        "--certify-trace",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("FIRES\n"), "stdout was {text:?}");
    assert!(text.contains("bridge IR used"), "stdout was {text:?}");
    let err = stderr(&output);
    assert!(err.contains("W010"), "stderr was {err:?}");
}
