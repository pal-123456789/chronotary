//! Integration tests for `chronotary lint --fix` (OD-01.T1..T14).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

const TICK: &[u8] = include_bytes!("../../../../examples/fix-demo/tick.yaml");
const ODD_DAYS: &[u8] = include_bytes!("../../../../examples/fix-demo/odd-days.yaml");
const TWO_JOBS: &[u8] = include_bytes!("../../../../examples/fix-demo/two-jobs.yaml");
const PLAIN_EMPTY: &[u8] = include_bytes!("../../../../examples/fix-demo/plain-empty.yaml");
const CRLF: &[u8] = include_bytes!("../../../../examples/fix-demo/crlf.yaml");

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

fn printable_ascii(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte))
}

struct TempDir {
    root: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "chronotary-lint-fix-{name}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("temp root");
        Self { root }
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("temp parent");
        }
        fs::write(&path, bytes).expect("temp file");
        path
    }

    fn path(&self, rel: &str) -> String {
        self.root.join(rel).to_string_lossy().into_owned()
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn modified(path: &Path) -> SystemTime {
    fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("mtime")
}

fn json(output: &Output) -> serde_json::Value {
    serde_json::from_slice(&output.stdout).expect("JSON output")
}

fn no_tmp_left(dir: &Path) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().all(|entry| {
            !entry
                .file_name()
                .to_string_lossy()
                .ends_with(".chronotary-tmp")
        })
    })
}

/// OD-01.T1 / E1: exact bytes, prefix/suffix equality, exit 0, exact proof line.
#[test]
fn t_01_001_tick_yaml_is_fixed_byte_for_byte_with_the_exact_proof_line() {
    let dir = TempDir::new("tick");
    let path = dir.write("tick.yaml", TICK);
    let before = String::from_utf8(TICK.to_vec()).expect("tick is UTF-8");
    let output = run(&[
        "lint",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let expected = before.replacen("\"*-5 * * * *\"", "\"* * * * *\"", 1);
    let after = fs::read(&path).expect("read fixed file");
    assert_eq!(after, expected.as_bytes());
    let prefix = before.find("\"*-5").expect("prefix") + 1;
    assert_eq!(&after[..prefix], &expected.as_bytes()[..prefix]);
    let suffix = before.len().saturating_sub(prefix);
    assert_eq!(
        &after[after.len().saturating_sub(suffix)..],
        &expected.as_bytes()[expected.len().saturating_sub(suffix)..]
    );
    let text = stdout(&output);
    assert!(
        text.contains("tick.yaml:6:14  fixed      CP016  \"*-5 * * * *\" -> \"* * * * *\""),
        "{text}"
    );
    assert!(
        text.contains(
            "    proof: EQUAL under k8s; evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z); audit: agreed (146097 days)"
        ),
        "{text}"
    );
    assert!(printable_ascii(&output.stdout));
}

/// OD-01.T2 / E9 and E10: two documents, single and double quotes, CRLF,
/// trailing comments, and every byte outside the schedule strings unchanged.
#[test]
fn t_01_002_two_jobs_and_crlf_splices_preserve_quotes_comments_and_line_endings() {
    let dir = TempDir::new("splices");
    let two = dir.write("two-jobs.yaml", TWO_JOBS);
    let crlf = dir.write("crlf.yaml", CRLF);
    let output = run(&[
        "lint",
        "--path",
        &dir.root.to_string_lossy(),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let before = String::from_utf8(TWO_JOBS.to_vec()).expect("two-jobs UTF-8");
    let expected_two = before
        .replacen("\"*-5 * * * *\"", "\"* * * * *\"", 1)
        .replacen("'1,,2 * * * *'", "'1,2 * * * *'", 1);
    assert_eq!(fs::read(&two).expect("read two"), expected_two.as_bytes());
    assert!(expected_two.contains("---\n"));
    let before_crlf = CRLF.to_vec();
    let mut expected_crlf = before_crlf.clone();
    let needle = b"'+5 * * * *'";
    let replacement = b"'5 * * * *'";
    let index = expected_crlf
        .windows(needle.len())
        .position(|window| window == needle)
        .expect("quoted schedule");
    expected_crlf.splice(index..index + needle.len(), replacement.iter().copied());
    assert_eq!(fs::read(&crlf).expect("read crlf"), expected_crlf);
    assert!(expected_crlf.windows(2).any(|window| window == b"\r\n"));
}

/// OD-01.T3 / E2, E3, E4, E5, E15: exact witnesses, certification and
/// untouched files.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the five not-equal edge cases and their JSON shapes are pinned in one test"
)]
fn t_01_003_refused_suggestions_print_witnesses_and_leave_files_untouched() {
    let dir = TempDir::new("refused");
    let file = dir.write(
        "user.crontab",
        b"0 0 1-31 * 1 /usr/bin/backup\n* 3 * * * /bin/job\n",
    );
    let before = fs::read(&file).expect("read crontab");
    let mtime = modified(&file);
    let output = run(&[
        "lint",
        "--path",
        &dir.path("user.crontab"),
        "--fix",
        "--tz-crontab",
        "Etc/UTC",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    assert_eq!(fs::read(&file).expect("read after"), before);
    assert_eq!(modified(&file), mtime);
    let text = stdout(&output);
    assert!(
        text.contains("CP003  \"0 0 1-31 * 1\" -> \"0 0 * * 1\" is NOT EQUAL under cronie"),
        "{text}"
    );
    assert!(
        text.contains(
            "witness: 2026-12-19T00:00:00Z  left fires, right does not; certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
        ),
        "{text}"
    );
    assert!(
        text.contains("CP026  \"* 3 * * *\" -> \"0 3 * * *\" is NOT EQUAL under cronie"),
        "{text}"
    );
    assert!(
        text.contains(
            "witness: 2026-12-19T03:01:00Z  left fires, right does not; certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
        ),
        "{text}"
    );

    let json_output = run(&[
        "lint",
        "--path",
        &dir.path("user.crontab"),
        "--fix",
        "--tz-crontab",
        "Etc/UTC",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&json_output), Some(1));
    let document = json(&json_output);
    let cp003 = document["fixes"]
        .as_array()
        .expect("fixes")
        .iter()
        .find(|fix| fix["rule"] == "CP003")
        .expect("CP003 fix");
    assert_eq!(cp003["outcome"], "not-equal");
    assert_eq!(cp003["witness"]["utc"], "2026-12-19T00:00:00Z");
    assert_eq!(cp003["witness"]["left_fires"], true);
    assert_eq!(cp003["witness"]["right_fires"], false);
    assert_eq!(
        cp003["witness"]["certified_by"],
        "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
    );

    // E5: crontab */2 is AND under cronie; the OR candidate is not equal.
    let star = dir.write("star.crontab", b"0 0 */2 * 1 /b\n");
    let json_output = run(&[
        "lint",
        "--path",
        &dir.path("star.crontab"),
        "--fix",
        "--tz-crontab",
        "Etc/UTC",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&json_output), Some(1));
    let document = json(&json_output);
    let fix = &document["fixes"][0];
    assert_eq!(fix["rule"], "CP004");
    assert_eq!(fix["outcome"], "not-equal");
    assert_eq!(fix["witness"]["utc"], "2026-12-19T00:00:00Z");
    assert_eq!(fix["witness"]["left_fires"], false);
    assert_eq!(fix["witness"]["right_fires"], true);
    assert_eq!(
        fs::read(&star).expect("star unchanged"),
        b"0 0 */2 * 1 /b\n"
    );

    // E4: Quartz 1-5 is SUN-THU; the Vixie reading MON-FRI differs on Sunday.
    let quartz = run(&[
        "lint",
        "--dialect",
        "quartz",
        "--tz",
        "Etc/UTC",
        "--now",
        "2026-12-18T18:00:00Z",
        "--fix",
        "--format",
        "json",
        "0 0 9 ? * 1-5",
    ]);
    assert_eq!(status(&quartz), Some(1));
    let document = json(&quartz);
    assert_eq!(document["schema"], "chronotary/lint/v1");
    assert_eq!(document["fix"]["rule"], "CP012");
    assert_eq!(document["fix"]["outcome"], "not-equal");
    assert_eq!(document["fix"]["to"], "0 0 9 ? * MON-FRI");
    assert_eq!(document["fix"]["witness"]["utc"], "2026-12-20T09:00:00Z");
    assert_eq!(
        document["fix"]["witness"]["certified_by"],
        "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
    );

    // E15: cronie 0 9 1-7 * 1 runs on days 1-7 OR Mondays.
    let first_monday = run(&[
        "lint",
        "--now",
        "2026-12-18T18:00:00Z",
        "--fix",
        "--format",
        "json",
        "0 9 1-7 * 1",
    ]);
    assert_eq!(status(&first_monday), Some(1));
    let document = json(&first_monday);
    assert_eq!(document["fix"]["rule"], "CP028");
    assert_eq!(document["fix"]["to"], "0 9 */31,2-7 * 1");
    assert_eq!(document["fix"]["witness"]["utc"], "2026-12-21T09:00:00Z");
    assert_eq!(document["fix"]["witness"]["left_fires"], true);
    assert_eq!(document["fix"]["witness"]["right_fires"], false);
}

/// OD-01.T4 / E6: --portable prints three proofs and `also_cleared: [CP027]`.
#[test]
fn t_01_004_portable_prints_three_proofs_and_also_cleared_cp027() {
    let dir = TempDir::new("portable");
    dir.write("odd-days.yaml", ODD_DAYS);
    let output = run(&[
        "lint",
        "--path",
        &dir.path("odd-days.yaml"),
        "--fix",
        "--dry-run",
        "--portable",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("proof: EQUAL under k8s;"), "{text}");
    assert!(text.contains("proof: EQUAL under robfig;"), "{text}");
    assert!(text.contains("proof: EQUAL under cronie;"), "{text}");
    assert!(
        text.contains(
            "also_cleared: [CP027] CP027 reads the literal `*/2`; the 31 -> 1 gap is unchanged"
        ),
        "{text}"
    );
    let json_output = run(&[
        "lint",
        "--path",
        &dir.path("odd-days.yaml"),
        "--fix",
        "--dry-run",
        "--portable",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    let document = json(&json_output);
    let fix = &document["fixes"][0];
    assert_eq!(fix["outcome"], "would-fix");
    assert_eq!(fix["proofs"].as_array().expect("proofs").len(), 3);
    assert_eq!(fix["also_cleared"], serde_json::json!(["CP027"]));
}

/// OD-01.T5 / E7 and E8: quoting and not-addressable never write.
#[test]
fn t_01_005_quoting_and_not_addressable_never_write() {
    let dir = TempDir::new("quoting");
    let plain = dir.write("plain-empty.yaml", PLAIN_EMPTY);
    let before = fs::read(&plain).expect("read plain");
    let output = run(&[
        "lint",
        "--path",
        &dir.path("plain-empty.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    let document = json(&output);
    let fix = &document["fixes"][0];
    assert_eq!(fix["rule"], "CP016");
    assert_eq!(fix["outcome"], "quoting");
    assert_eq!(
        fix["reason"],
        "`* * * * *` starts with `*` (a YAML alias in a plain scalar); quote it by hand"
    );
    assert_eq!(fs::read(&plain).expect("read plain after"), before);

    let block = dir.write(
        "block.yaml",
        b"apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: block\nspec:\n  schedule: |\n    *-5 * * * *\n  timeZone: \"Etc/UTC\"\n  concurrencyPolicy: Forbid\n",
    );
    let before = fs::read(&block).expect("read block");
    let output = run(&[
        "lint",
        "--path",
        &dir.path("block.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    let document = json(&output);
    let fix = &document["fixes"][0];
    assert_eq!(fix["outcome"], "not-addressable");
    assert_eq!(fix["reason"], "block scalar: position approximate");
    assert_eq!(fs::read(&block).expect("read block after"), before);
}

/// OD-01.T7 / E11: --dry-run writes nothing and prints unified diff headers.
#[test]
fn t_01_007_dry_run_writes_nothing_and_prints_diff_headers() {
    let dir = TempDir::new("dry-run");
    let file = dir.write("tick.yaml", TICK);
    let before = fs::read(&file).expect("read");
    let mtime = modified(&file);
    let output = run(&[
        "lint",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
        "--dry-run",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    assert_eq!(fs::read(&file).expect("read after"), before);
    assert_eq!(modified(&file), mtime);
    let text = stdout(&output);
    assert!(text.contains("would fix"), "{text}");
    assert!(text.contains("--- a/tick.yaml"), "{text}");
    assert!(text.contains("+++ b/tick.yaml"), "{text}");
    assert!(text.contains("@@ -6,1 +6,1 @@"), "{text}");
    assert!(no_tmp_left(&dir.root));
}

/// OD-01.T8 / E12: a read-only target is E303, exit 74 and untouched.
#[test]
#[allow(
    clippy::permissions_set_readonly_false,
    reason = "the test restores the seeded temp file before removing it"
)]
fn t_01_008_read_only_file_is_e303_exit_74() {
    let dir = TempDir::new("read-only");
    let file = dir.write("tick.yaml", TICK);
    let before = fs::read(&file).expect("read");
    let mut permissions = fs::metadata(&file).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&file, permissions).expect("read-only");
    let output = run(&[
        "lint",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    let mut restore = fs::metadata(&file).expect("metadata").permissions();
    restore.set_readonly(false);
    let _ = fs::set_permissions(&file, restore);
    assert_eq!(status(&output), Some(74));
    assert!(
        stderr(&output).contains("error[E303]"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("cannot write to tick.yaml: read-only"),
        "{}",
        stderr(&output)
    );
    assert!(stdout(&output).contains("write-failed: read-only"));
    assert_eq!(fs::read(&file).expect("read after"), before);
    assert!(no_tmp_left(&dir.root));
}

/// OD-01.T9: running E1's --fix twice is idempotent.
#[test]
fn t_01_009_fixing_tick_twice_is_idempotent() {
    let dir = TempDir::new("idempotent");
    let file = dir.write("tick.yaml", TICK);
    let first = run(&[
        "lint",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&first), Some(0), "{}", stderr(&first));
    let after_first = fs::read(&file).expect("read");
    let mtime = modified(&file);
    let second = run(&[
        "lint",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&second), Some(0), "{}", stderr(&second));
    let text = stdout(&second);
    assert!(
        text.contains(
            "fixes: 0 applied, 0 would apply, 0 refused (not equal), 0 skipped; 0 files changed"
        ),
        "{text}"
    );
    assert_eq!(fs::read(&file).expect("read"), after_first);
    assert_eq!(modified(&file), mtime);
}

/// OD-01.T14: every usage combination exits 64.
#[test]
fn t_01_014_usage_errors_exit_64() {
    let dir = TempDir::new("usage");
    let file = dir.write("tick.yaml", TICK);
    let dry_without_fix = run(&["lint", "0 9 * * *", "--dry-run"]);
    assert_eq!(status(&dry_without_fix), Some(64));
    let path_without_fix = run(&["lint", "--path", &dir.path("tick.yaml")]);
    assert_eq!(status(&path_without_fix), Some(64));
    assert!(
        stderr(&path_without_fix)
            .contains("hint: use `chronotary scan PATH` to report without fixing"),
        "{}",
        stderr(&path_without_fix)
    );
    let expr_with_path = run(&[
        "lint",
        "0 9 * * *",
        "--path",
        &dir.path("tick.yaml"),
        "--fix",
    ]);
    assert_eq!(status(&expr_with_path), Some(64));
    let output_with_fix = run(&["lint", "0 9 * * *", "--fix", "--output", "out.json"]);
    assert_eq!(status(&output_with_fix), Some(64));
    let dry_without_path = run(&["lint", "0 9 * * *", "--fix", "--dry-run"]);
    assert_eq!(status(&dry_without_path), Some(64));
    assert_eq!(fs::read(&file).expect("unchanged"), TICK);
}

/// OD-01.E14: a --path that names a symlink directly is skipped, target unchanged.
#[cfg(unix)]
#[test]
fn t_01_008_symlink_path_is_skipped_and_target_unchanged() {
    use std::os::unix::fs::symlink;
    let dir = TempDir::new("symlink");
    let target = dir.write("tick.yaml", TICK);
    let link = dir.root.join("link.yaml");
    symlink(&target, &link).expect("symlink");
    let output = run(&[
        "lint",
        "--path",
        &link.to_string_lossy(),
        "--fix",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(
        stdout(&output).contains("skipped-symlink"),
        "{}",
        stdout(&output)
    );
    assert_eq!(fs::read(&target).expect("target unchanged"), TICK);
}

/// OD-01.T14/E16 cross-check: the scan hint matches without --fix too.
#[test]
fn t_01_016_path_requires_fix_and_the_scan_hint() {
    let dir = TempDir::new("hint");
    dir.write("tick.yaml", TICK);
    let output = run(&["lint", "--path", &dir.path("tick.yaml")]);
    assert_eq!(status(&output), Some(64));
    assert!(stderr(&output).contains("--path requires --fix"));
    assert!(stderr(&output).contains("`chronotary scan PATH`"));
}
