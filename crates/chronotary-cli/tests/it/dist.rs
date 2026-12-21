//! Distribution commands: shell completions and man pages (`completions`, `man`).

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Output, Stdio};

const MAN_DATE: &str = "2026-12-21";

fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_chronotary")
}

fn run(args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .output()
        .expect("the chronotary binary must start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The subcommand names listed in the `Commands:` and `Setup:` help sections.
fn help_subcommands(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_section = false;
    for line in help.lines() {
        let trimmed = line.trim();
        if trimmed == "Commands:" || trimmed == "Setup:" {
            in_section = true;
            continue;
        }
        if !in_section {
            continue;
        }
        if trimmed.is_empty() || !line.starts_with("  ") {
            in_section = false;
            continue;
        }
        let Some(name) = trimmed.split_whitespace().next() else {
            continue;
        };
        if name != "help"
            && name
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
            && !names.iter().any(|seen| seen == name)
        {
            names.push(name.to_string());
        }
    }
    names
}

fn dates_in(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut dates = Vec::new();
    let mut index = 0;
    while index + 10 <= bytes.len() {
        let window = &bytes[index..index + 10];
        let is_date = window[4] == b'-'
            && window[7] == b'-'
            && window[..4].iter().all(u8::is_ascii_digit)
            && window[5..7].iter().all(u8::is_ascii_digit)
            && window[8..].iter().all(u8::is_ascii_digit);
        if is_date {
            dates.push(String::from_utf8_lossy(window).into_owned());
            index += 10;
        } else {
            index += 1;
        }
    }
    dates
}

fn has_hex12(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.windows(12).any(|window| {
        window
            .iter()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte))
    })
}

/// T1: every shell script is ASCII and names every subcommand the help lists.
/// OD-11.E1
/// EC-REL-024
#[test]
fn t_16_210_completions_cover_every_subcommand_for_every_shell() {
    let help = stdout(&run(&["--help"]));
    assert!(help.contains("\nSetup:\n"), "{help}");
    let names = help_subcommands(&help);
    assert!(names.contains(&"completions".to_string()), "{names:?}");
    assert!(names.contains(&"man".to_string()), "{names:?}");
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let output = run(&["completions", shell]);
        assert_eq!(output.status.code(), Some(0), "{shell}: {output:?}");
        assert!(output.stderr.is_empty(), "{shell}: {}", stderr(&output));
        assert!(!output.stdout.is_empty(), "{shell} wrote no script");
        assert!(
            output.stdout.iter().all(u8::is_ascii),
            "{shell} wrote non-ASCII bytes"
        );
        let script = stdout(&output);
        for name in &names {
            assert!(script.contains(name), "{shell} script lacks {name}");
        }
    }
    let unknown = run(&["completions", "tcsh"]);
    assert_eq!(unknown.status.code(), Some(64), "{unknown:?}");
    assert!(unknown.stdout.is_empty(), "{unknown:?}");
    assert!(
        stderr(&unknown).contains("bash, zsh, fish, powershell"),
        "{}",
        stderr(&unknown)
    );
}

/// E13: `--format json` is refused with the fixed message and empty stdout.
/// EC-REL-036
#[test]
fn t_16_211_completions_reject_format_json_with_the_fixed_message() {
    let output = run(&["completions", "powershell", "--format", "json"]);
    assert_eq!(output.status.code(), Some(64), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        stderr(&output).trim(),
        "error: completions prints a shell script; --format does not apply"
    );
}

/// T2/E3/E14: man pages carry only the fixed date, never the commit, and `eq` is renamed.
/// EC-REL-026
/// EC-REL-037
#[test]
fn t_16_212_man_pages_are_dated_and_never_name_the_build_commit() {
    let first = run(&["man"]);
    let second = run(&["man"]);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(
        first.stdout, second.stdout,
        "man output must be deterministic"
    );
    let text = stdout(&first);
    let header = text
        .lines()
        .find(|line| line.starts_with(".TH "))
        .expect("man output has a .TH line");
    assert!(header.starts_with(".TH chronotary 1 "), "{header}");
    assert!(header.contains(MAN_DATE), "{header}");
    assert!(text.contains("\n.SH NAME\nchronotary \\- "), "{text}");
    assert!(!text.contains("commit"), "{text}");
    assert!(!has_hex12(&text), "man output contains a 12-hex commit");
    let dates = dates_in(&text);
    assert!(!dates.is_empty(), "man output has no date");
    assert!(
        dates.iter().all(|date| date == MAN_DATE),
        "man output has a date other than {MAN_DATE}: {dates:?}"
    );
    let eq = run(&["man", "eq"]);
    assert_eq!(eq.status.code(), Some(0), "{eq:?}");
    let eq = stdout(&eq);
    assert!(eq.contains(".TH chronotary-eq 1 "), "{eq}");
    assert!(eq.contains(MAN_DATE), "{eq}");
    assert!(eq.contains("\n.SH NAME\nchronotary\\-eq \\- "), "{eq}");
    assert!(!eq.contains("\n.TH eq "), "{eq}");
}

/// T3/E4: every help subcommand has a page; an unknown name lists the valid ones.
/// EC-REL-027
#[test]
fn t_16_213_man_pages_exist_for_every_subcommand_and_unknown_names_fail() {
    let help = stdout(&run(&["--help"]));
    let names = help_subcommands(&help);
    assert!(names.len() >= 20, "{names:?}");
    for name in &names {
        let output = run(&["man", name]);
        assert_eq!(output.status.code(), Some(0), "man {name}: {output:?}");
        let text = stdout(&output);
        assert!(
            text.contains(&format!(".TH chronotary-{name} 1 ")),
            "man {name} has no renamed .TH line:\n{text}"
        );
        assert!(
            text.contains(&format!("\n.SH NAME\nchronotary\\-{name} \\- ")),
            "man {name} has no renamed NAME line:\n{text}"
        );
    }
    let unknown = run(&["man", "nosuch"]);
    assert_eq!(unknown.status.code(), Some(64), "{unknown:?}");
    assert!(unknown.stdout.is_empty(), "{unknown:?}");
    let message = stderr(&unknown);
    for name in ["parse", "eq", "completions", "man"] {
        assert!(message.contains(name), "stderr lacks {name}: {message}");
    }
    let help_page = run(&["man", "help"]);
    assert_eq!(help_page.status.code(), Some(64), "{help_page:?}");
    assert!(help_page.stdout.is_empty(), "{help_page:?}");
}

/// E2/E15: closing the read end after one line still exits 0 with no error text.
/// EC-REL-025
/// EC-REL-038
#[test]
fn t_16_214_completions_survive_a_closed_stdout_pipe() {
    let mut child = Command::new(binary())
        .args(["completions", "bash"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the chronotary binary must start");
    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut first = String::new();
    reader.read_line(&mut first).expect("read the first line");
    drop(reader);
    let output = child.wait_with_output().expect("the child must finish");
    assert!(!first.trim().is_empty(), "no first line was printed");
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
}

/// The committed dist/ man pages and completions cover every help subcommand.
#[test]
fn t_16_215_committed_dist_covers_every_help_subcommand() {
    let help = stdout(&run(&["--help"]));
    let names = help_subcommands(&help);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bash = std::fs::read_to_string(root.join("dist/completions/chronotary.bash"))
        .expect("committed bash completion");
    for name in &names {
        assert!(
            root.join(format!("dist/man/chronotary-{name}.1")).is_file(),
            "dist/man/chronotary-{name}.1 is missing; run cargo xtask dist"
        );
        assert!(
            bash.contains(name),
            "dist/completions/chronotary.bash lacks {name}; run cargo xtask dist"
        );
    }
}
