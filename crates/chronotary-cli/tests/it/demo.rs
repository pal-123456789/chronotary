//! CLI tests for the guided `demo` tour.
//!
//! T-16-014 (a temp-directory run with the embedded trap repository) belongs
//! to P-032D; these tests cover the P-032 beats and the partial-demo rule.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn run_in(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .arg("demo")
        .current_dir(dir)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

/// The demo beats are the real command outputs, not canned text.
#[test]
fn demo_from_the_repo_root_prints_the_real_beats() {
    let output = run_in(&repo_root());
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    for needle in [
        "chronotary lint \"0 9 1-7 * 1\"",
        "CP028",
        "runs on 124 days in 2027, not 12",
        "0 9 */31,2-7 * 1",
        "cannot translate",
        "2026-12-21T09:00:00Z",
        "NOT EQUAL",
        "certified",
        "2026-12-19T00:00:00Z",
        "22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f",
    ] {
        assert!(
            text.contains(needle),
            "demo output lacks {needle:?}:\n{text}"
        );
    }
}

/// A partial demo skips the P-032D embedded-trap beat and still exits 0.
#[test]
fn demo_from_a_temp_dir_skips_the_p032d_beat() {
    let dir = std::env::temp_dir().join(format!("chronotary-cli-demo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let output = run_in(&dir);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(
        text.contains("(skipped: the embedded trap repository is P-032D"),
        "demo output lacks the P-032D skip note:\n{text}"
    );
    assert!(text.contains("CP028"), "the earlier beats must still run");
    assert!(
        text.contains("certified"),
        "the earlier beats must still run"
    );
}
