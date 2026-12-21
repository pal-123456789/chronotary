//! CLI tests for the measured engine bugs (W011), cronie catch-up starts (W012)
//! and the EC-DEC-051 warning on `eq`.

use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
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

/// EC-DST-051
/// T-08-062: the Lord Howe 30-minute fold is a robfig odd change and W011 names DIV-K8S-30.
#[test]
fn t_08_062_lord_howe_next_warns_w011() {
    let output = run(&[
        "next",
        "0 9 * * *",
        "--dialect",
        "k8s",
        "--runtime",
        "k8s",
        "--tz",
        "Australia/Lord_Howe",
        "--now",
        "2027-04-03T12:00:00Z",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was {:?}",
        stderr(&output)
    );
    assert!(
        stdout(&output).contains("2027-04-03T22:30:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-K8S-30"), "stderr was {err:?}");
}

/// EC-DST-052
/// T-08-063: Chatham's 45-minute offset is a robfig odd change; the skipped day is not run.
#[test]
fn t_08_063_chatham_next_warns_w011() {
    let output = run(&[
        "next",
        "45 2 * * *",
        "--dialect",
        "k8s",
        "--runtime",
        "k8s",
        "--tz",
        "Pacific/Chatham",
        "--now",
        "2027-09-25T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("2027-09-26T13:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-K8S-30"), "stderr was {err:?}");
}

/// EC-DST-053
/// T-08-064: Quartz Nuuk counts 24 runs and W011 names the midnight gap DIV-QZ-30.
#[test]
fn t_08_064_nuuk_count_warns_w011() {
    let output = run(&[
        "count",
        "0 0 * * * ?",
        "--dialect",
        "quartz",
        "--runtime",
        "quartz",
        "--tz",
        "America/Nuuk",
        "--from",
        "2027-03-28T01:00:00Z",
        "--to",
        "2027-03-29T01:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output).trim(), "24");
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-QZ-30"), "stderr was {err:?}");
}

/// EC-DST-054
/// T-08-065: Quartz Troll's two-hour gap is a long gap, W011 names DIV-QZ-31.
#[test]
fn t_08_065_troll_next_warns_w011() {
    let output = run(&[
        "next",
        "0 0 * * * ?",
        "--dialect",
        "quartz",
        "--runtime",
        "quartz",
        "--tz",
        "Antarctica/Troll",
        "--now",
        "2027-03-28T00:30:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("2027-03-28T01:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-QZ-31"), "stderr was {err:?}");
}

fn assert_no_w011(dialect: &str, expr: &str, zone: &str, now: &str) {
    let output = run(&[
        "next",
        expr,
        "--dialect",
        dialect,
        "--runtime",
        dialect,
        "--tz",
        zone,
        "--now",
        now,
    ]);
    assert!(
        output.stderr.is_empty(),
        "{zone} {expr}: {}",
        stderr(&output)
    );
    assert_eq!(output.status.code(), Some(0), "{zone} {expr}");
}

/// EC-DST-055
/// T-08-066: ordinary one-hour changes on the hour produce no W011.
#[test]
fn t_08_066_ordinary_changes_have_no_w011() {
    let cases = [
        ("America/New_York", "2027-03-13T12:00:00Z"),
        ("Europe/London", "2027-03-27T12:00:00Z"),
        ("America/Santiago", "2026-09-05T12:00:00Z"),
    ];
    for (zone, now) in cases {
        assert_no_w011("k8s", "0 9 * * *", zone, now);
        assert_no_w011("quartz", "0 0 9 * * ?", zone, now);
    }
}

/// EC-DST-057
/// T-08-068: with --strict, W011 becomes E205 and exit 8.
#[test]
fn t_08_068_strict_turns_w011_into_e205() {
    let output = run(&[
        "next",
        "0 9 * * *",
        "--dialect",
        "k8s",
        "--runtime",
        "k8s",
        "--tz",
        "Australia/Lord_Howe",
        "--now",
        "2027-04-03T12:00:00Z",
        "--strict",
    ]);
    assert_eq!(output.status.code(), Some(8));
    let err = stderr(&output);
    assert!(err.contains("E205"), "stderr was {err:?}");
}

/// EC-DST-056
/// T-08-067: Santiago's midnight gap is on the hour, so robfig has no W011.
#[test]
fn t_08_067_santiago_has_no_w011() {
    let output = run(&[
        "next",
        "30 0 * * *",
        "--dialect",
        "k8s",
        "--runtime",
        "k8s",
        "--tz",
        "America/Santiago",
        "--now",
        "2026-09-05T12:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("2026-09-07T03:30:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
}

/// EC-DST-058
/// T-08-071: cronie `0 2,3` prints 07:00Z once and W012 reports two starts.
#[test]
fn t_08_071_cronie_two_and_three_warns_w012() {
    let output = run(&[
        "next",
        "0 2,3 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2027-03-13T12:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("2027-03-14T07:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    assert!(err.contains("W012"), "stderr was {err:?}");
    assert!(
        err.contains("cronie starts this job 2 times at 2027-03-14T07:00Z"),
        "stderr was {err:?}"
    );
}

/// EC-DST-059
/// T-08-072: cronie `30 2` starts once, so there is no W012.
#[test]
fn t_08_072_cronie_single_run_has_no_w012() {
    let output = run(&[
        "next",
        "30 2 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2027-03-13T12:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("2027-03-14T07:00:00Z"));
    assert!(
        !stderr(&output).contains("W012"),
        "stderr was {:?}",
        stderr(&output)
    );
}

/// EC-DST-060
/// T-08-073: cronie `0,30 2` catches up two skipped times and warns W012.
#[test]
fn t_08_073_cronie_zero_and_thirty_warns_w012() {
    let output = run(&[
        "next",
        "0,30 2 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2027-03-13T12:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("2027-03-14T07:00:00Z"));
    let err = stderr(&output);
    assert!(err.contains("W012"), "stderr was {err:?}");
    assert!(
        err.contains("2 skipped times (02:00, 02:30)"),
        "stderr was {err:?}"
    );
}

/// EC-DST-061
/// T-08-074: a wildcard cronie job is not caught up and prints 05, 06, 07, 08Z.
#[test]
fn t_08_074_cronie_wildcard_has_no_w012() {
    let output = run(&[
        "next",
        "0 * * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2027-03-14T04:00:00Z",
        "--count",
        "4",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    for hour in ["05", "06", "07", "08"] {
        assert!(
            text.contains(&format!("2027-03-14T{hour}:00:00Z")),
            "stdout was {text:?}"
        );
    }
    assert!(
        !stderr(&output).contains("W012"),
        "stderr was {:?}",
        stderr(&output)
    );
}

/// T-05-110: quartz `0 0 9,17 15W * ?` counts 96 with W011 (DIV-QZ-32).
#[test]
fn t_05_110_quartz_nearest_weekday_counts_96_with_w011() {
    let output = run(&[
        "count",
        "0 0 9,17 15W * ?",
        "--dialect",
        "quartz",
        "--runtime",
        "quartz",
        "--from",
        "2026-01-01T00:00:00Z",
        "--to",
        "2030-01-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output).trim(), "96");
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-QZ-32"), "stderr was {err:?}");
}

/// T-05-111: quartz `0 0 9 15W,LW * ?` counts 24 over 2027 with W011.
#[test]
fn t_05_111_two_nearest_weekdays_count_24_with_w011() {
    let output = run(&[
        "count",
        "0 0 9 15W,LW * ?",
        "--dialect",
        "quartz",
        "--runtime",
        "quartz",
        "--from",
        "2027-01-01T00:00:00Z",
        "--to",
        "2028-01-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output).trim(), "24");
    let err = stderr(&output);
    assert!(err.contains("W011"), "stderr was {err:?}");
    assert!(err.contains("DIV-QZ-32"), "stderr was {err:?}");
}

/// EC-DEC-051 (T-10-001): the cronie fixed side warns W012 on stderr while stdout and exit 1 stay unchanged.
#[test]
fn t_10_001_ec_dec_051_cronie_eq_warns_w012_on_the_right_side() {
    let output = run(&[
        "eq",
        "0 * * * *",
        "0 0-23 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.starts_with("NOT EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("2027-11-07T06:00:00Z"), "stdout was {text:?}");
    let err = stderr(&output);
    assert!(
        err.contains("right: cronie starts this job 2 times at 2027-03-14T07:00Z"),
        "stderr was {err:?}"
    );
}
