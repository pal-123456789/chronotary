//! CLI tests for the full `selftest` report.

// Test ids covered here: T-16-107.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

/// EC-CLI-022: `selftest --checks 5` reports the judge groups and the total.
///
/// MOD-16 18.3 gives 60 + 5 + 200 + 20 = 285 with the audit group.
#[test]
fn t_16_107_selftest_small_run_prints_the_judge_groups() {
    let output = run(&["selftest", "--checks", "5"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.get(1).copied(), Some("cases:        60/60 ok"));
    assert_eq!(
        lines.get(2).copied(),
        Some("differential: 5/5 agree (seed 0xC0FFEE2026)")
    );
    assert_eq!(
        lines.get(3).copied(),
        Some("witnesses:    200/200 certified")
    );
    assert_eq!(
        lines.get(4).copied(),
        Some("audit:        20/20 agree (146097 days each)")
    );
    assert_eq!(lines.get(5).copied(), Some("selftest: OK (285 checks)"));
    assert!(
        lines
            .last()
            .is_some_and(|line| line.starts_with("selftest: OK ("))
    );
}
