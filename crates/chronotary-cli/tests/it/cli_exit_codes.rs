//! CLI-level tests for the clap shell: exit codes, streams and the panic hook.

use std::ffi::OsString;
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("the chronotary binary must start")
}

fn run_without_no_color(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .env_remove("NO_COLOR")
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

fn is_printable_ascii(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte))
}

/// Bare invocations and help must never hide the usage text or use exit 2.
/// EC-CLI-001
/// EC-CLI-040
/// EC-CLI-041
#[test]
fn t_16_001_bare_invocation_and_help_use_the_required_streams() {
    // Expected: bare invocation exit 64, help exit 0.
    let bare = run(&[]);
    assert_eq!(status(&bare), Some(64));
    assert!(
        bare.stdout.is_empty(),
        "bare invocation must not use stdout"
    );
    let bare_err = stderr(&bare);
    assert!(bare_err.contains("Usage:"), "bare stderr was {bare_err:?}");

    let help = run(&["--help"]);
    assert_eq!(status(&help), Some(0));
    assert!(help.stderr.is_empty(), "help must not use stderr");
    let help_out = stdout(&help);
    assert!(help_out.contains("Usage:"));
    assert!(help_out.contains("parse"));
    assert!(help_out.contains("version"));

    let parse_help = run(&["parse", "--help"]);
    assert_eq!(status(&parse_help), Some(0));
    assert!(parse_help.stderr.is_empty());
    assert!(stdout(&parse_help).contains("--dialect"));
}

/// The version flag, the version command and the JSON form must agree.
/// EC-CLI-042
/// EC-CLI-015
/// EC-CLI-008
#[test]
fn t_16_015_version_flag_and_command_agree() {
    // Expected: version flag and command exit 0.
    let flag = run(&["--version"]);
    assert_eq!(status(&flag), Some(0));
    assert!(flag.stderr.is_empty(), "version must not use stderr");
    let flag_text = stdout(&flag);
    let line = flag_text.trim_end();
    assert!(line.starts_with(&format!("chronotary {}", env!("CARGO_PKG_VERSION"))));
    assert!(line.contains("tzdata 2026f"), "version line was {line:?}");
    assert!(line.contains("jiff 1.1.0"));
    assert!(line.contains("tz-rs 0.7.3"));
    let expected_commit: String = option_env!("CHRONOTARY_COMMIT")
        .filter(|value| !value.is_empty())
        .unwrap_or("dev")
        .chars()
        .take(12)
        .collect();
    assert!(line.contains(&format!("commit {expected_commit}")));

    let short = run(&["-V"]);
    assert_eq!(stdout(&short), flag_text);

    let subcommand = run(&["version"]);
    assert_eq!(status(&subcommand), Some(0));
    assert_eq!(stdout(&subcommand), flag_text);

    let json = run(&["version", "--format", "json"]);
    assert_eq!(status(&json), Some(0));
    assert!(json.stderr.is_empty(), "JSON output must keep stderr empty");
    let json_text = stdout(&json);
    assert!(json_text.starts_with("{\"schema\":\"chronotary/version/v1\""));
    let doc: serde_json::Value = serde_json::from_str(&json_text).expect("version JSON must parse");
    assert_eq!(doc["schema"], "chronotary/version/v1");
    assert_eq!(doc["chronotary"], env!("CARGO_PKG_VERSION"));
    assert_eq!(doc["tzdata"], "2026f");
    assert_eq!(doc["jiff"], "1.1.0");
    assert_eq!(doc["tz_rs"], "0.7.3");
    assert_eq!(doc["tzdb_data"], "2026f");
    assert_eq!(doc["commit"], expected_commit);
}

/// An argument that is not valid Unicode must be a usage error, never a panic.
/// EC-CLI-043
#[test]
fn t_16_002_invalid_unicode_argument_exits_64_without_panicking() {
    // Expected: exit 64.
    let bad = bad_unicode_argument();
    let output = Command::new(binary())
        .arg("parse")
        .arg(&bad)
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(status(&output), Some(64));
    assert!(
        output.stdout.is_empty(),
        "a usage error must stay on stderr"
    );
    let err = stderr(&output);
    assert!(!err.is_empty());
    assert!(!err.contains("panicked at"), "clap must not panic: {err:?}");
}

#[cfg(windows)]
fn bad_unicode_argument() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0xD800])
}

#[cfg(unix)]
fn bad_unicode_argument() -> OsString {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    OsStr::from_bytes(b"\xFF").to_os_string()
}

#[cfg(not(any(unix, windows)))]
fn bad_unicode_argument() -> OsString {
    OsString::from("unsupported platform")
}

/// A debug-build panic trigger must print only the E901 line and exit 7.
/// EC-CLI-044
#[test]
fn t_16_121_panic_trigger_prints_only_e901() {
    if !cfg!(debug_assertions) {
        return;
    }
    let output = Command::new(binary())
        .arg("version")
        .env("CHRONOTARY_TEST_PANIC", "1")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(status(&output), Some(7));
    assert!(output.stdout.is_empty(), "a panic must not write to stdout");
    let err = stderr(&output);
    assert!(err.contains("E901"), "stderr was {err:?}");
    assert!(
        !err.contains("panicked at"),
        "the panic hook must hide the default panic text: {err:?}"
    );
}

/// `NO_COLOR` must beat `--color always` so logs stay plain even on a terminal.
/// EC-CLI-009
#[test]
fn t_16_009_no_color_environment_removes_ansi() {
    let output = Command::new(binary())
        .args(["parse", "--color", "always", "60 * * * *"])
        .env("NO_COLOR", "1")
        .output()
        .expect("the chronotary binary must start");
    assert!(!output.stdout.contains(&0x1b));
    assert!(!output.stderr.contains(&0x1b));

    let coloured = run_without_no_color(&["parse", "--color", "always", "60 * * * *"]);
    assert!(
        coloured.stderr.contains(&0x1b),
        "--color always must colour when NO_COLOR is absent"
    );
}

/// Piped output uses no colour unless the user explicitly forces it.
/// EC-CLI-010
#[test]
fn t_16_010_piped_output_has_no_colour_by_default() {
    let output = run(&["parse", "60 * * * *"]);
    assert!(!output.stdout.contains(&0x1b));
    assert!(!output.stderr.contains(&0x1b));
}

/// All bytes the CLI prints must be printable ASCII or a newline.
/// EC-CLI-016
/// EC-CLI-021
#[test]
fn t_16_021_output_bytes_are_printable_ascii() {
    let invocations: &[&[&str]] = &[
        &["--help"],
        &["--version"],
        &["version", "--format", "json"],
        &["parse", "60 * * * *"],
        &["parse", "--format", "json", "60 * * * *"],
        &["parse", "\u{1b}[31m0 * * * *"],
        &["parse", "٥ * * * *"],
        &["--bogus-flag"],
    ];
    for args in invocations {
        let output = run(args);
        assert!(
            is_printable_ascii(&output.stdout),
            "non-ASCII stdout for {args:?}: {:?}",
            output.stdout
        );
        assert!(
            is_printable_ascii(&output.stderr),
            "non-ASCII stderr for {args:?}: {:?}",
            output.stderr
        );
    }
}

/// Without --, an expression starting with - must be treated as a bad flag.
/// EC-CLI-037
#[test]
fn t_16_122_hyphen_expression_without_separator_needs_the_hint() {
    let output = run(&["parse", "-1 * * * *"]);
    assert_eq!(status(&output), Some(64));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(
        err.contains("put -- before the expression"),
        "missing hint in {err:?}"
    );
    // With the separator the parser would return E014, exit 2; this call never
    // reaches it because clap rejects the expression before parsing.
    assert!(!err.contains("E014"));
    assert_ne!(status(&output), Some(2));
}

/// A shell that passes a leading single quote must be told how to quote.
/// EC-CLI-034
#[test]
fn t_16_119_single_quote_argument_gets_the_cmd_exe_hint() {
    let output = run(&["eq", "'0", "*", "*", "*", "*", "'0", "0-23", "*", "*", "*"]);
    assert_eq!(status(&output), Some(64));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(
        err.contains("cmd.exe does not treat ' as a quote"),
        "missing cmd.exe hint in {err:?}"
    );
}

/// Unknown flags and missing expressions are usage errors with exit 64.
#[test]
fn unknown_flag_and_missing_expression_exit_64() {
    let unknown = run(&["--bogus-flag"]);
    assert_eq!(status(&unknown), Some(64));
    assert!(unknown.stdout.is_empty());
    assert!(!unknown.stderr.is_empty());

    let missing = run(&["parse"]);
    assert_eq!(status(&missing), Some(64));
    assert!(missing.stdout.is_empty());
    assert!(!missing.stderr.is_empty());
}

/// The parse command connects `core::parse` and reports the canonical IR document.
#[test]
fn parse_connects_and_reports_success() {
    let text = run(&["parse", "0 * * * *"]);
    assert_eq!(status(&text), Some(0));
    assert!(
        text.stderr.is_empty(),
        "successful text parse must keep stderr empty, got {:?}",
        String::from_utf8_lossy(&text.stderr)
    );
    let stdout = String::from_utf8_lossy(&text.stdout);
    assert!(stdout.contains("canonical:"), "stdout was {stdout:?}");
    assert!(stdout.contains("flags:"), "stdout was {stdout:?}");

    let json = run(&["parse", "0 * * * *", "--format", "json"]);
    assert_eq!(status(&json), Some(0));
    assert!(json.stderr.is_empty(), "JSON mode must keep stderr empty");
    let doc: serde_json::Value =
        serde_json::from_slice(&json.stdout).expect("the parse document must be JSON");
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["ir"]["trigger"], "calendar");
    assert_eq!(doc["ir"]["day"]["combine"], "and");
    assert_eq!(doc["ir"]["minutes"][0], 0);
    assert_eq!(doc["ir"]["flags"]["min"], "0");
    assert_eq!(doc["diagnostics"].as_array().map(Vec::len), Some(0));
}

/// ST-4: `--runtime debian` and `--runtime vixie4` are accepted by the parse command.
#[test]
fn parse_accepts_debian_and_vixie4_runtimes() {
    let debian = run(&[
        "parse",
        "*x * * * *",
        "--runtime",
        "debian",
        "--format",
        "json",
    ]);
    assert_eq!(
        status(&debian),
        Some(0),
        "{}",
        String::from_utf8_lossy(&debian.stderr)
    );
    let doc: serde_json::Value =
        serde_json::from_slice(&debian.stdout).expect("parse JSON document");
    assert_eq!(doc["runtime"], "debian");
    assert_eq!(doc["ir"]["minutes"].as_array().map(Vec::len), Some(60));

    let vixie4 = run(&[
        "parse",
        "*/60 * * * *",
        "--runtime",
        "vixie4",
        "--format",
        "json",
    ]);
    assert_eq!(
        status(&vixie4),
        Some(0),
        "{}",
        String::from_utf8_lossy(&vixie4.stderr)
    );
    let doc: serde_json::Value =
        serde_json::from_slice(&vixie4.stdout).expect("parse JSON document");
    assert_eq!(doc["runtime"], "vixie4");
    assert_eq!(doc["ir"]["minutes"].as_array().map(Vec::len), Some(60));

    let refused = run(&["parse", "0 0 * * *", "--runtime", "k8s"]);
    assert_eq!(status(&refused), Some(2));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("E204"));
}

static TEMP_ID: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("chronotary-cli-{name}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp directory");
        Self { path }
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("temp parent");
        }
        fs::write(path, text).expect("temp file");
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run_in(directory: &Path, args: &[&str]) -> Output {
    Command::new(binary())
        .current_dir(directory)
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start")
}

fn run_with_stdin(args: &[&str], input: &[u8]) -> Output {
    let mut child = Command::new(binary())
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the chronotary binary must start");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    child
        .wait_with_output()
        .expect("the chronotary binary must finish")
}

/// EC-CLI-011: an invalid config file is E301 exit 64; --no-config ignores it.
#[test]
fn t_16_011_invalid_config_is_e301_exit_64() {
    let cases = [
        "[defaults]\ndialect = \"nope\"\n",
        "[defaults\n",
        "[defaults]\nbogus = 1\n",
        "[defaults]\ntz = \"Mars/Base\"\n",
        "[lint]\ndisable = [\"CP999\"]\n",
        "[scan]\ncollision_limit = 0\n",
    ];
    for (index, text) in cases.iter().enumerate() {
        let directory = TempDir::new(&format!("bad-config-{index}"));
        directory.write(".git/keep", "");
        directory.write(".chronotary.toml", text);
        let output = run_in(directory.path(), &["parse", "0 9 * * *"]);
        assert_eq!(
            status(&output),
            Some(64),
            "case {index}: {}",
            stderr(&output)
        );
        assert!(output.stdout.is_empty(), "case {index}");
        assert!(
            stderr(&output).contains("E301"),
            "case {index}: {}",
            stderr(&output)
        );
        let ignored = run_in(directory.path(), &["parse", "0 9 * * *", "--no-config"]);
        assert_eq!(
            status(&ignored),
            Some(0),
            "case {index}: {}",
            stderr(&ignored)
        );
    }
}

/// Config defaults apply to commands, and a CLI flag overrides each default.
#[test]
fn config_defaults_apply_and_cli_flags_override_them() {
    let directory = TempDir::new("valid-config");
    directory.write(".git/keep", "");
    directory.write(
        ".chronotary.toml",
        "[defaults]\ndialect = \"gha\"\ntz = \"America/New_York\"\n[lint]\nfail_on = \"error\"\ndisable = [\"CP028\"]\n[gha]\nghes = \"3.22\"\n",
    );
    let defaulted = run_in(directory.path(), &["parse", "0 9 * * *"]);
    assert_eq!(status(&defaulted), Some(0), "{}", stderr(&defaulted));
    assert!(stdout(&defaulted).contains("dialect: gha"));
    let overridden = run_in(
        directory.path(),
        &["parse", "0 9 * * *", "--dialect", "vixie"],
    );
    assert!(stdout(&overridden).contains("dialect: vixie"));
    let local = run_in(
        directory.path(),
        &["next", "0 9 * * *", "--now", "2026-12-18T18:00:00Z"],
    );
    assert_eq!(status(&local), Some(0), "{}", stderr(&local));
    assert!(stdout(&local).contains("2026-12-19T14:00:00Z"));
    let disabled = run_in(directory.path(), &["lint", "0 9 1-7 * 1"]);
    assert_eq!(status(&disabled), Some(0), "{}", stdout(&disabled));
    assert!(!stdout(&disabled).contains("CP028"));
    let cli_wins = run_in(
        directory.path(),
        &["lint", "0 9 1-7 * 1", "--disable", "CP003"],
    );
    assert!(stdout(&cli_wins).contains("CP028"), "{}", stdout(&cli_wins));
}

/// `[scan] exclude` in the config file skips matching files.
#[test]
fn config_scan_exclude_removes_matching_files() {
    let directory = TempDir::new("scan-config");
    directory.write(".git/keep", "");
    directory.write(
        ".chronotary.toml",
        "[scan]\nexclude = [\".github/workflows/skip.yml\"]\n",
    );
    directory.write(
        ".github/workflows/skip.yml",
        "on:\n  schedule:\n    - cron: * * * * *\n",
    );
    directory.write(
        ".github/workflows/keep.yml",
        "on:\n  schedule:\n    - cron: \"0 9 1-7 * 1\"\n",
    );
    let output = run_in(
        directory.path(),
        &[
            "scan",
            ".",
            "--now",
            "2026-12-18T18:00:00Z",
            "--format",
            "json",
        ],
    );
    assert_eq!(status(&output), Some(1), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("skip.yml"), "{text}");
    assert!(text.contains("keep.yml"), "{text}");
}

/// EC-CLI-008: policies JSON has the policies/v1 shape and shipped row ids.
#[test]
fn t_16_008_policies_json_has_the_policies_v1_shape() {
    let output = run(&["policies", "--format", "json"]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("policies JSON must parse");
    assert_eq!(document["schema"], "chronotary/policies/v1");
    assert_eq!(document["chronotary"], env!("CARGO_PKG_VERSION"));
    assert_eq!(document["tzdata"], "2026f");
    let rows = document["rows"].as_array().expect("rows");
    let ids: Vec<&str> = rows.iter().filter_map(|row| row["id"].as_str()).collect();
    assert_eq!(
        ids,
        [
            "utc",
            "cronie.sys",
            "debian.sys",
            "vixie4.sys",
            "cronie.tz",
            "k8s",
            "gha-tz",
            "quartz",
            "systemd",
            "eb-scheduler",
            "spring"
        ]
    );
    assert_eq!(rows[1]["gap"], "at-transition");
    assert_eq!(rows[1]["fold"], "first-fixed-both-wildcard");
    assert_eq!(rows[1]["gap_wildcard"], "skip");
    assert_eq!(rows[1]["fold_large"], "both");
    assert_eq!(rows[1]["citations"][0], "CIT-CRONIE-03");
}

/// The policies text table names every row and its citations.
#[test]
fn policies_text_lists_every_shipped_row() {
    let output = run(&["policies"]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    for id in [
        "utc",
        "cronie.sys",
        "debian.sys",
        "vixie4.sys",
        "cronie.tz",
        "k8s",
        "gha-tz",
        "quartz",
        "systemd",
        "eb-scheduler",
        "spring",
    ] {
        assert!(text.contains(id), "missing {id} in {text}");
    }
    assert!(text.contains("CIT-CRONIE-03"), "{text}");
    let cronie = run(&["policies", "--runtime", "cronie"]);
    let text = stdout(&cronie);
    assert!(text.contains("cronie.sys"), "{text}");
    assert!(text.contains("cronie.tz"), "{text}");
    assert!(!text.contains("quartz"), "{text}");
}

/// EC-CLI-045: 4,097 bytes on stdin is E002 exit 6; empty stdin is E001 exit 2.
#[test]
fn t_16_122_stdin_size_limit_and_empty_input() {
    let mut over = vec![b' '; 4097];
    over[0] = b'*';
    let too_long = run_with_stdin(&["parse", "-"], &over);
    assert_eq!(status(&too_long), Some(6), "{}", stderr(&too_long));
    assert!(too_long.stdout.is_empty());
    assert!(stderr(&too_long).contains("E002"));

    let empty = run_with_stdin(&["parse", "-"], b"");
    assert_eq!(status(&empty), Some(2), "{}", stderr(&empty));
    assert!(stderr(&empty).contains("E001"));
}

/// EC-CLI-046: exactly one trailing line break is stripped from stdin.
#[test]
fn t_16_122_stdin_strips_exactly_one_line_break() {
    let crlf = run_with_stdin(&["parse", "-"], b"0 9 * * 1-5\r\n");
    assert_eq!(status(&crlf), Some(0), "{}", stderr(&crlf));
    assert!(stdout(&crlf).contains("canonical:"));
    let two = run_with_stdin(&["parse", "-"], b"0 9 * * 1-5\n\n");
    assert_eq!(status(&two), Some(2), "{}", stderr(&two));
    assert!(stderr(&two).contains("E003"));
}

/// EC-CLI-047: a terminal on stdin is refused with exit 64 and the hint.
#[cfg(target_os = "linux")]
#[test]
fn t_16_122_terminal_stdin_is_refused_with_exit_64() {
    // exit 64 and the pipe hint
    let quoted = binary().replace('\'', "'\\''");
    let command = format!("'{quoted}' parse -");
    let output = Command::new("script")
        .args(["-qec", &command, "/dev/null"])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            println!("skipped: the pseudo-terminal test needs `script`: {error}");
            return;
        }
    };
    assert_eq!(
        status(&output),
        Some(64),
        "stdout {:?} stderr {:?}",
        stdout(&output),
        stderr(&output)
    );
    let combined = format!("{}{}", stdout(&output), stderr(&output));
    assert!(
        combined.contains("pipe an expression or pass it as an argument"),
        "combined output was {combined:?}"
    );
}

/// EC-CLI-047 is a pseudo-terminal test and runs on the Linux CI leg only.
#[cfg(not(target_os = "linux"))]
#[test]
fn t_16_122_terminal_stdin_is_refused_with_exit_64() {
    println!("skipped: the pseudo-terminal stdin test runs on the Linux CI leg");
}
