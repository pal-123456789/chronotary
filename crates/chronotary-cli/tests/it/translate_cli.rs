//! Integration tests for the `translate` command.

// Test ids covered here: T-12-004 T-12-015 T-12-049 T-12-050 T-12-062.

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

/// CK-12-1: the weekday vixie line becomes the Quartz six-field line with a proof.
#[test]
fn t_12_004_translate_vixie_to_quartz_prints_the_proof() {
    let output = run(&[
        "translate",
        "--from",
        "vixie",
        "--to",
        "quartz",
        "0 9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.starts_with("quartz:  0 0 9 ? * 2-6\n"),
        "stdout was {text:?}"
    );
    assert!(text.contains("proof: equal - exact (period proof;"));
}

/// EC-TR-027: the first Monday is written with the cronie star-and trick and its note.
#[test]
fn t_12_049_translate_first_monday_to_vixie_prints_star_and_note() {
    let output = run(&[
        "translate",
        "--from",
        "quartz",
        "--to",
        "vixie",
        "0 0 9 ? * MON#1",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(
        text.contains("vixie:  0 9 */31,2-7 * 1"),
        "stdout was {text:?}"
    );
    assert!(text.contains("proof: equal - exact (period proof;"));
    assert!(text.contains("note:  cronie reads */31 as day 1"));
}

/// EC-TR-028: Kubernetes has no line for the first Monday, and the three dates are printed.
#[test]
fn t_12_050_translate_first_monday_to_k8s_refuses_with_three_dates() {
    let output = run(&[
        "translate",
        "--from",
        "quartz",
        "--to",
        "k8s",
        "0 0 9 ? * MON#1",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("cannot translate:"), "stdout was {text:?}");
    assert!(text.contains("no single Kubernetes cron line can say this"));
    assert!(text.contains("it runs on Mon 2027-01-04"));
    assert!(text.contains("\"day 4\" would also run on Thu 2027-02-04"));
    assert!(text.contains("\"Monday\" would also run on Mon 2026-12-21"));
    assert!(text.contains("every date above was re-checked by chronotary-oracle"));
}

/// EC-TR-015: a STRETCH target is E203 with exit 8 and nothing on stdout.
#[test]
fn t_12_015_translate_to_systemd_is_e203_exit_eight() {
    let output = run(&[
        "translate",
        "--from",
        "vixie",
        "--to",
        "systemd",
        "0 9 * * *",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(8));
    assert!(output.stdout.is_empty(), "stdout was {:?}", stdout(&output));
    assert!(
        stderr(&output).contains("E203"),
        "stderr was {:?}",
        stderr(&output)
    );
}

/// EC-TR-040: a refusal JSON carries one part per Quartz day form and its dates.
#[test]
fn t_12_062_translate_refusal_json_has_no_line_parts() {
    let output = run(&[
        "translate",
        "--from",
        "vixie",
        "--to",
        "quartz",
        "0 0 1,15 * 5",
        "--format",
        "json",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    let doc: serde_json::Value = serde_json::from_str(&text).expect("translate JSON must parse");
    assert_eq!(doc["schema"], "chronotary/translate/v1");
    assert_eq!(doc["outcome"], "refused");
    assert_eq!(doc["refusal"]["reason"], "no_line");
    assert_eq!(doc["refusal"]["no_line"]["kind"], "days");
    let parts = doc["refusal"]["no_line"]["parts"]
        .as_array()
        .expect("parts array");
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0]["form"], "quartz-weekday");
    assert_eq!(parts[0]["runs_on"], "2027-02-01");
    assert_eq!(parts[1]["form"], "quartz-day");
    assert_eq!(parts[1]["runs_on"], "2026-12-25");
    let blocked = parts[1]["blocked"].as_array().expect("blocked array");
    assert_eq!(blocked.len(), 6);
    assert_eq!(blocked[0]["atom"], "25");
    assert_eq!(blocked[0]["effect"], "adds");
    assert_eq!(blocked[0]["date"], "2027-01-25");
}

/// A fixed-offset shift with times that split across midnight has no single line.
#[test]
fn fixed_offset_shift_with_split_times_is_refused_with_instants() {
    let output = run(&[
        "translate",
        "--from",
        "vixie",
        "--to",
        "k8s",
        "--tz",
        "+05:30",
        "--to-tz",
        "UTC",
        "0 3,9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("no single Kubernetes cron line has this set of times"));
    assert!(text.contains("2026-12-20T21:30:00Z"));
    assert!(text.contains("2026-12-25T03:30:00Z"));
    assert!(text.contains("2026-12-20T03:30:00Z"));
}
