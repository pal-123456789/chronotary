//! CLI-level tests for the clap shell: exit codes, streams and the panic hook.

use std::ffi::OsString;
use std::process::{Command, Output};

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
