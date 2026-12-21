//! T-18-300..302: the 20 determinism commands, the host zone and locale must
//! never leak into stdout.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn run(args: &[&str], tz: Option<&str>, c_locale: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_chronotary"));
    command
        .args(args)
        .current_dir(repo_root())
        .arg("--now")
        .arg("2026-12-18T18:00:00Z")
        .env_remove("CHRONOTARY_NOW")
        .env_remove("NO_COLOR");
    if let Some(zone) = tz {
        command.env("TZ", zone);
    }
    if c_locale {
        command.env("LANG", "C").env("LC_ALL", "C");
    }
    command.output().expect("the chronotary binary must start")
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the list is the exact 20-command table of MOD-18 section 18.3"
)]
fn commands() -> Vec<Vec<&'static str>> {
    vec![
        vec!["parse", "*/15 9-17 * * 1-5"],
        vec!["explain", "0 0 1-31 * 1"],
        vec![
            "next",
            "30 2 * * *",
            "--tz",
            "America/New_York",
            "--runtime",
            "cronie",
            "--count",
            "5",
        ],
        vec![
            "next",
            "30 2 * * *",
            "--tz",
            "America/New_York",
            "--dialect",
            "k8s",
            "--count",
            "5",
        ],
        vec![
            "list",
            "0 0 13 * 5",
            "--from",
            "2026-12-18T18:00:00Z",
            "--to",
            "2036-12-18T18:00:00Z",
        ],
        vec![
            "count",
            "* * * * *",
            "--from",
            "2026-12-18T18:00:00Z",
            "--to",
            "2027-12-18T18:00:00Z",
        ],
        vec!["eq", "*/15 * * * *", "0,15,30,45 * * * *"],
        vec![
            "eq",
            "0 * * * *",
            "0 0-23 * * *",
            "--tz",
            "America/New_York",
            "--runtime",
            "cronie",
        ],
        vec![
            "overlap",
            "0 3 * * *",
            "0 4 * * *",
            "--left-tz",
            "Etc/UTC",
            "--right-tz",
            "Europe/London",
        ],
        vec!["subset", "0 0 13 * 5", "0 0 * * 5"],
        vec!["never", "0 0 30 2 *"],
        vec!["rare", "0 0 29 2 1"],
        vec!["translate", "--from", "vixie", "--to", "k8s", "0 0 */2 * 1"],
        vec![
            "translate",
            "--from",
            "vixie",
            "--to",
            "quartz",
            "0 9 * * 1-5",
        ],
        vec![
            "why",
            "30 2 * * *",
            "--tz",
            "America/New_York",
            "--dialect",
            "k8s",
            "--at",
            "2027-03-14T07:30:00Z",
        ],
        vec!["lint", "--dialect", "gha", "0,10,12 9 15 * *"],
        vec![
            "lint",
            "30 1 * * *",
            "--tz",
            "America/New_York",
            "--runtime",
            "cronie",
        ],
        vec!["scan", "examples/trap-repo", "--format", "sarif"],
        vec!["selftest", "--checks", "200"],
        vec!["version", "--format", "json"],
    ]
}

/// T-18-300: each of the 20 commands prints identical stdout in all three envs.
#[test]
fn t_18_300_twenty_commands_are_byte_identical_under_host_env_variants() {
    let commands = commands();
    assert_eq!(commands.len(), 20);
    for args in &commands {
        let plain = run(args, None, false);
        let kolkata = run(args, Some("Asia/Kolkata"), false);
        let c_locale = run(args, None, true);
        assert_eq!(
            plain.stdout, kolkata.stdout,
            "{args:?}: TZ=Asia/Kolkata changed stdout"
        );
        assert_eq!(
            plain.stdout, c_locale.stdout,
            "{args:?}: LANG=C LC_ALL=C changed stdout"
        );
        assert_eq!(plain.status.code(), kolkata.status.code(), "{args:?}");
        assert_eq!(plain.status.code(), c_locale.status.code(), "{args:?}");
    }
}

/// EC-TST-005
/// T-18-301: the Asia/Kolkata host zone does not leak into the overlap output.
#[test]
fn t_18_301_asia_kolkata_host_zone_does_not_change_overlap() {
    let args = [
        "overlap",
        "0 3 * * *",
        "0 4 * * *",
        "--left-tz",
        "Etc/UTC",
        "--right-tz",
        "Europe/London",
    ];
    let plain = run(&args, None, false);
    let kolkata = run(&args, Some("Asia/Kolkata"), false);
    assert_eq!(plain.stdout, kolkata.stdout);
}

/// EC-TST-010
/// T-18-302: determinism command 9 is identical under TZ=Asia/Kolkata.
#[test]
fn t_18_302_command_nine_is_identical_under_asia_kolkata() {
    let args = commands()[8].clone();
    let plain = run(&args, None, false);
    let kolkata = run(&args, Some("Asia/Kolkata"), false);
    assert_eq!(plain.stdout, kolkata.stdout);
}
