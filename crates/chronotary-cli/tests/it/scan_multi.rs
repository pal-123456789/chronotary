//! CLI tests for multi-path scan and GitHub annotations (OD-07).

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .current_dir(repo_root())
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

fn status(output: &Output) -> Option<i32> {
    output.status.code()
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn od_07_multi_scan_merges_paths_and_json_roots() {
    let output = run(&[
        "scan",
        "examples/trap-repo",
        "examples/clean-repo",
        "--format",
        "json",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1), "{}", stderr(&output));
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("valid JSON report");
    assert_eq!(document["root"], ".");
    assert_eq!(
        document["roots"],
        serde_json::json!(["examples/clean-repo", "examples/trap-repo"])
    );
    let findings = document["findings"].as_array().expect("findings array");
    assert!(!findings.is_empty());
    for finding in findings {
        let file = finding["file"].as_str().expect("file string");
        assert!(
            file.starts_with("examples/trap-repo/") || file.starts_with("examples/clean-repo/"),
            "multi path output is not relative to the current folder: {file}"
        );
    }
}

#[test]
fn od_07_multi_path_outside_cwd_is_e305_usage() {
    let output = run(&["scan", "examples/trap-repo", ".."]);
    assert_eq!(status(&output), Some(64));
    assert!(stdout(&output).is_empty());
    let err = stderr(&output);
    assert!(err.contains("E305"), "{err}");
}

#[test]
fn od_07_multi_missing_path_is_e300_but_other_roots_still_scan() {
    let output = run(&[
        "scan",
        "examples/trap-repo",
        "missing-dir",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(66));
    assert!(
        stdout(&output).contains("examples/trap-repo/"),
        "{}",
        stdout(&output)
    );
    assert!(stderr(&output).contains("E300"), "{}", stderr(&output));
}

#[test]
fn od_07_lint_github_has_no_file_and_expected_title() {
    let output = run(&["lint", "0 9 1-7 * 1", "--format", "github"]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    let first = text.lines().next().unwrap_or("");
    assert!(
        first.starts_with("::warning title=CP028 either-day-trap::"),
        "{first}"
    );
    assert!(!first.contains("file="), "{first}");
}

#[test]
fn od_07_github_format_is_rejected_for_other_commands() {
    let output = run(&["next", "0 9 * * *", "--format", "github"]);
    assert_eq!(status(&output), Some(64));
    assert!(
        stderr(&output).contains("sarif or github"),
        "{}",
        stderr(&output)
    );
}
