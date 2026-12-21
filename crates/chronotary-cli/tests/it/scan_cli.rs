//! CLI tests for the `scan` command: trap/clean totals, formats, fail-on and output.

// Test ids covered here: T-16-012 T-16-008 T-16-124 CK-15-1 CK-15-2.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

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

fn repo_path(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "chronotary-cli-scan-{name}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self { root }
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("temp parent");
        }
        fs::write(path, content).expect("temp file");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn workflow(cron: &str) -> String {
    format!("name: test\non:\n  schedule:\n    - cron: '{cron}'\n")
}

/// EC-CLI-012: a missing scan root is E300 exit 66; JSON puts the error on stdout.
#[test]
fn t_16_012_scan_missing_path_is_e300_exit_66() {
    let text = run(&["scan", "/does/not/exist"]);
    assert_eq!(status(&text), Some(66));
    assert!(text.stdout.is_empty());
    let err = stderr(&text);
    assert!(err.contains("E300"), "{err}");

    let json = run(&["scan", "/does/not/exist", "--format", "json"]);
    assert_eq!(status(&json), Some(66));
    assert!(json.stderr.is_empty());
    let document: serde_json::Value = serde_json::from_slice(&json.stdout).expect("error document");
    assert_eq!(document["error"]["code"], "E300");
}

/// CK-15-1: the trap repo reports exactly the shipped P0+P1 total with exit 1.
#[test]
fn ck_15_1_scan_trap_repo_reports_the_p0_total() {
    let path = repo_path("examples/trap-repo");
    let output = run(&["scan", &path, "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains(
            "20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f"
        ),
        "{text}"
    );
    for rule in [
        "CP001", "CP003", "CP004", "CP005", "CP006", "CP007", "CP008", "CP009", "CP010", "CP011",
        "CP013", "CP016", "CP021", "CP022", "CP023", "CP026", "CP027", "CP029", "SC004", "SC010",
    ] {
        assert!(text.contains(rule), "missing {rule} in {text}");
    }
}

/// The clean control exits 0 with no errors or warnings and one SC012 note.
#[test]
fn scan_clean_repo_exits_zero_with_one_note() {
    let path = repo_path("examples/clean-repo");
    let output = run(&["scan", &path, "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(
        text.contains(
            "8 files, 7 schedules, 1 findings (0 errors, 0 warnings, 1 notes); tzdata 2026f"
        ),
        "{text}"
    );
    assert!(text.contains("SC012"));
}

/// EC-CLI-012/exit precedence: `--fail-on` gates warnings, errors and never.
#[test]
fn scan_fail_on_gates_findings_with_the_default_warning() {
    let tree = TempTree::new("fail-on");
    tree.write(".github/workflows/warn.yml", &workflow("17 6 1-31 * 1"));
    let root = tree.root.to_string_lossy().into_owned();
    let default = run(&["scan", &root, "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&default), Some(1), "{}", stdout(&default));
    let text = stdout(&default);
    assert!(text.contains("CP003"), "{text}");
    assert!(
        text.contains("1 findings (0 errors, 1 warnings, 0 notes)"),
        "{text}"
    );

    let errors = run(&[
        "scan",
        &root,
        "--now",
        "2026-12-18T18:00:00Z",
        "--fail-on",
        "error",
    ]);
    assert_eq!(status(&errors), Some(0), "{}", stderr(&errors));

    let never = run(&[
        "scan",
        &root,
        "--now",
        "2026-12-18T18:00:00Z",
        "--fail-on",
        "never",
    ]);
    assert_eq!(status(&never), Some(0));

    let notes = run(&[
        "scan",
        &root,
        "--now",
        "2026-12-18T18:00:00Z",
        "--fail-on",
        "note",
    ]);
    assert_eq!(status(&notes), Some(1));
}

/// The scan JSON document is scan/v1 with fingerprints and the 19-schedule inventory.
#[test]
fn t_16_008_scan_json_has_fingerprints_and_schedules() {
    let path = repo_path("examples/trap-repo");
    let output = run(&[
        "scan",
        &path,
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("scan JSON must parse");
    assert_eq!(document["schema"], "chronotary/scan/v1");
    assert_eq!(document["chronotary"], env!("CARGO_PKG_VERSION"));
    assert_eq!(document["tzdata"], "2026f");
    assert_eq!(document["files_scanned"], 20);
    assert_eq!(document["schedules_found"], 19);
    let findings = document["findings"].as_array().expect("findings");
    assert_eq!(findings.len(), 22);
    for finding in findings {
        let fingerprint = finding["fingerprint"].as_str().expect("fingerprint");
        assert_eq!(fingerprint.len(), 64);
        assert!(fingerprint.chars().all(|ch| ch.is_ascii_hexdigit()));
    }
    assert_eq!(document["schedules"].as_array().map(Vec::len), Some(19));
}

/// CK-15-2: `--format sarif --output` writes valid SARIF atomically.
#[test]
fn ck_15_2_scan_sarif_output_is_valid_and_atomic() {
    let path = repo_path("examples/clean-repo");
    let tree = TempTree::new("sarif-output");
    let output_path = tree.root.join("clean.sarif");
    let output_arg = output_path.to_string_lossy().into_owned();
    let output = run(&[
        "scan",
        &path,
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "sarif",
        "--output",
        &output_arg,
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    assert!(output.stdout.is_empty());
    let bytes = fs::read(&output_path).expect("output file");
    let sarif: serde_json::Value = serde_json::from_slice(&bytes).expect("SARIF JSON");
    assert_eq!(sarif["version"], "2.1.0");
    let runs = sarif["runs"].as_array().expect("runs");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0]["columnKind"], "utf16CodeUnits");
    let rules = runs[0]["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules");
    assert!(rules.iter().any(|rule| rule["id"] == "CP028"));
    assert!(rules.iter().any(|rule| rule["id"] == "SC012"));
    let tmp = tree.root.join("clean.sarif.chronotary-tmp");
    assert!(!tmp.exists(), "the temporary file must be renamed away");
}

/// EC-CLI-039
/// EC-CLI-049: a failed `--output` rename is E303 exit 74 and leaves no temp file.
#[test]
fn t_16_124_scan_output_failure_is_e303_exit_74() {
    let path = repo_path("examples/clean-repo");
    let tree = TempTree::new("output-failure");
    let target = tree.root.join("target.sarif");
    fs::create_dir_all(&target).expect("directory target");
    let target_arg = target.to_string_lossy().into_owned();
    let output = run(&[
        "scan",
        &path,
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "sarif",
        "--output",
        &target_arg,
    ]);
    assert_eq!(status(&output), Some(74), "{}", stderr(&output));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(err.contains("E303"), "{err}");
    assert!(target.is_dir(), "the existing target must be untouched");
    let tmp = tree.root.join("target.sarif.chronotary-tmp");
    assert!(!tmp.exists(), "the temporary file must be removed");
}

/// Debian and vixie4 crontab scans are accepted, report their runtime metadata and fire CP014/CP015.
#[test]
fn scan_accepts_debian_and_vixie4_crontab_runtime_metadata() {
    let tree = TempTree::new("debian-runtime");
    tree.write(
        "ops/cron/user.crontab",
        "CRON_TZ=UTC\n*x * * * * /bin/job\n",
    );
    let root = tree.root.to_string_lossy().into_owned();
    let debian = run(&[
        "scan",
        &root,
        "--runtime-crontab",
        "debian",
        "--format",
        "json",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&debian), Some(1), "{}", stderr(&debian));
    assert!(!stderr(&debian).contains("E204"), "{}", stderr(&debian));
    let document: serde_json::Value =
        serde_json::from_slice(&debian.stdout).expect("scan JSON parses");
    assert_eq!(document["schedules"][0]["runtime"], "debian");
    let rules: Vec<&str> = document["findings"]
        .as_array()
        .expect("findings")
        .iter()
        .filter_map(|finding| finding["rule"].as_str())
        .collect();
    assert!(rules.contains(&"CP014"), "{rules:?}");
    assert!(rules.contains(&"CP015"), "{rules:?}");

    let path = repo_path("examples/clean-repo");
    let vixie4 = run(&["scan", &path, "--runtime-crontab", "vixie4"]);
    assert!(!stderr(&vixie4).contains("E204"), "{}", stderr(&vixie4));

    let zone = run(&["scan", &path, "--tz-crontab", "Mars/Base"]);
    assert_eq!(status(&zone), Some(4), "{}", stderr(&zone));
    assert!(stderr(&zone).contains("E100"));
}

/// `--exclude` removes matching files from the scan.
#[test]
fn scan_exclude_pattern_skips_a_file() {
    let tree = TempTree::new("exclude");
    tree.write(".github/workflows/keep.yml", &workflow("0 9 1-7 * 1"));
    tree.write(
        ".github/workflows/skip.yml",
        "on:\n  schedule:\n    - cron: * * * * *\n",
    );
    let root = tree.root.to_string_lossy().into_owned();
    let without = run(&["scan", &root, "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&without), Some(1));
    assert!(stdout(&without).contains("SC004"));

    let with = run(&[
        "scan",
        &root,
        "--now",
        "2026-12-18T18:00:00Z",
        "--exclude",
        ".github/workflows/skip.yml",
    ]);
    assert_eq!(status(&with), Some(1), "{}", stdout(&with));
    let text = stdout(&with);
    assert!(!text.contains("SC004"), "{text}");
    assert!(text.contains("CP028"), "{text}");
}

/// Every scan and lint output stays printable ASCII.
#[test]
fn scan_output_is_printable_ascii() {
    let path = repo_path("examples/trap-repo");
    let text = run(&["scan", &path, "--now", "2026-12-18T18:00:00Z"]);
    for bytes in [&text.stdout, &text.stderr] {
        assert!(
            bytes
                .iter()
                .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte)),
            "non-ASCII output: {bytes:?}"
        );
    }
}
