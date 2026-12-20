//! Integration tests for the `replay` command (T-16-106).

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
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

const GAP: [&str; 8] = [
    "replay",
    "30 2 * * *",
    "--tz",
    "America/New_York",
    "--runtimes",
    "cronie,k8s,gha-tz,quartz",
    "--now",
    "2026-12-18T18:00:00Z",
];

fn with_json(mut args: Vec<&str>) -> Vec<&str> {
    args.push("--format");
    args.push("json");
    args
}

/// T-16-106: the gap replay prints the four-runtime table, citations and divergence; JSON carries it.
#[test]
fn t_16_106_replay_cli_json() {
    let output = run(&GAP);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
    let text = stdout(&output);
    for needle in [
        "first divergence: 2027-03-14T07:00:00Z",
        "2027-03-14 02:30",
        "Gap",
        "Moved -> 07:00Z",
        "Skipped",
        "cronie.sys",
        "k8s",
        "gha-tz",
        "quartz",
        "CIT-CRONIE-03",
        "CIT-ROBFIG-06",
        "CIT-GHA-05",
        "CIT-QUARTZ-10",
        "certified by chronotary-oracle",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    let output = run(&with_json(GAP.to_vec()));
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
    let value: serde_json::Value =
        serde_json::from_str(&stdout(&output)).expect("replay JSON parses");
    assert_eq!(value["schema"], "chronotary/replay/v1");
    assert_eq!(value["tzdata"], "2026f");
    assert_eq!(value["zone"], "America/New_York");
    assert_eq!(value["transition"], "2027-03-14T07:00:00Z");
    let runtimes = value["runtimes"].as_array().expect("runtimes array");
    assert_eq!(runtimes.len(), 4);
    assert_eq!(runtimes[0]["runtime"], "cronie");
    assert_eq!(runtimes[0]["policy_row"], "cronie.sys");
    assert!(
        runtimes[0]["citation"]
            .as_str()
            .expect("citation string")
            .contains("CIT-CRONIE-03")
    );
    assert_eq!(runtimes[1]["policy_row"], "k8s");
    assert_eq!(runtimes[2]["runtime"], "gha");
    assert_eq!(runtimes[2]["policy_row"], "gha-tz");
    assert_eq!(runtimes[3]["policy_row"], "quartz");
    assert_eq!(value["rows"][0]["wall"], "2027-03-14T02:30:00");
    assert_eq!(value["rows"][0]["class"], "gap");
    assert_eq!(value["rows"][0]["cells"][0]["kind"], "moved");
    assert_eq!(value["rows"][0]["cells"][0]["to"], "2027-03-14T07:00:00Z");
    assert_eq!(value["rows"][0]["cells"][1]["kind"], "skipped");
    assert_eq!(value["rows"][0]["cells"][2]["kind"], "moved");
    assert_eq!(value["rows"][0]["cells"][3]["kind"], "skipped");
    assert_eq!(value["first_divergence"]["utc"], "2027-03-14T07:00:00Z");
    assert!(
        value["first_divergence"]["certified_by"]
            .as_str()
            .expect("certifier name")
            .contains("chronotary-oracle")
    );
}

/// T-13-041 CLI shape: the fold table includes `Fires` and `RuntimeDependent` cells.
#[test]
fn replay_cli_fold_table_and_cells() {
    let output = run(&[
        "replay",
        "30 1 * * *",
        "--tz",
        "America/New_York",
        "--runtimes",
        "cronie,k8s,gha-tz,quartz",
        "--around",
        "2027-11-07",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    for needle in [
        "first divergence: 2027-11-07T05:30:00Z",
        "2027-11-07 01:30",
        "Fold",
        "Fires [05:30Z]",
        "Fires [05:30Z, 06:30Z]",
        "RuntimeDependent",
        "Fires [06:30Z]",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in:\n{text}");
    }
    let output = run(&with_json(vec![
        "replay",
        "30 1 * * *",
        "--tz",
        "America/New_York",
        "--runtimes",
        "cronie,k8s,gha-tz,quartz",
        "--around",
        "2027-11-07",
        "--now",
        "2026-12-18T18:00:00Z",
    ]));
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let value: serde_json::Value =
        serde_json::from_str(&stdout(&output)).expect("fold JSON parses");
    assert_eq!(value["rows"][0]["class"], "fold");
    assert_eq!(value["rows"][0]["cells"][2]["kind"], "runtime_dependent");
    assert_eq!(value["first_divergence"]["utc"], "2027-11-07T05:30:00Z");
}

/// EC-DST-037 CLI: Tokyo has no transition; W009 is on stderr and the exit is 0.
#[test]
fn replay_cli_no_transition_warns_w009() {
    let output = run(&[
        "replay",
        "0 12 * * *",
        "--tz",
        "Asia/Tokyo",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stderr(&output).contains("W009"), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("no affected runs"), "{text}");
    assert!(text.contains("first divergence: none"), "{text}");
}

/// EC-DST-038 CLI: 09:00 in New York is never in a gap or fold.
#[test]
fn replay_cli_no_affected_runs() {
    let output = run(&[
        "replay",
        "0 9 * * *",
        "--tz",
        "America/New_York",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("no affected runs"), "{text}");
    assert!(text.contains("first divergence: none"), "{text}");
}
