//! CLI tests for the guided `demo` tour, including T-16-014.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn spawn_in(dir: &Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .arg("demo")
        .current_dir(dir)
        .env_remove("CHRONOTARY_NOW")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the chronotary binary must start")
}

fn run_in(dir: &Path) -> Output {
    spawn_in(dir)
        .wait_with_output()
        .expect("the chronotary binary must finish")
}

fn demo_folder(pid: u32) -> PathBuf {
    std::env::temp_dir().join(format!("chronotary-demo-{pid}"))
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
        "20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f",
    ] {
        assert!(
            text.contains(needle),
            "demo output lacks {needle:?}:\n{text}"
        );
    }
    assert!(
        !text.contains("(skipped:"),
        "every beat must run in this build:\n{text}"
    );
}

/// EC-CLI-014: the embedded trap repository makes beat 5 work outside the checkout.
#[test]
fn t_16_014_demo_from_a_temp_dir_scans_the_embedded_trap_repo() {
    let dir = std::env::temp_dir().join(format!("chronotary-cli-demo-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let child = spawn_in(&dir);
    let pid = child.id();
    let output = child
        .wait_with_output()
        .expect("the chronotary binary must finish");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let text = String::from_utf8_lossy(&output.stdout);
    for needle in [
        "certified",
        "cannot translate",
        "20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f",
        ".github/workflows/poll.yml:4:14",
        "ops/cron/user.crontab:1:1",
    ] {
        assert!(
            text.contains(needle),
            "demo output lacks {needle:?}:\n{text}"
        );
    }
    assert!(
        !text.contains("(skipped:"),
        "beat 5 must run from a temporary current directory:\n{text}"
    );
    assert!(
        !text.contains(&format!("chronotary-demo-{pid}")),
        "the temporary folder path must not leak into the report:\n{text}"
    );
    assert!(
        !demo_folder(pid).exists(),
        "the temporary demo folder must be removed after the scan"
    );
}
