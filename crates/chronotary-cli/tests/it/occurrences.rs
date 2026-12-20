//! CLI integration tests for next, prev, list and count.

use std::process::{Command, Output};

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

fn is_printable_ascii(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte))
}

/// The next leap day after 2096 is 2104 because 2100 is not a leap year.
#[test]
fn ck_09_1_next_leap_day_after_2096_is_2104() {
    let output = run(&["next", "0 0 29 2 *", "--now", "2096-03-01T00:00:00Z"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    assert!(
        stdout(&output).contains("2104-02-29T00:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// The Quartz second Sunday of March never exists in New York and must be proved.
#[test]
fn ck_09_2_quartz_never_again_prints_the_period_proof() {
    let output = run(&[
        "next",
        "--dialect",
        "quartz",
        "0 30 2 ? 3 1#2",
        "--tz",
        "America/New_York",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(
        output.status.code(),
        Some(3),
        "stderr was {:?}",
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(text.contains("never fires again"), "stdout was {text:?}");
    assert!(
        text.contains("evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"),
        "stdout was {text:?}"
    );
}

/// Cronie wildcard and fixed jobs differ on the fall-back fold through the CLI.
#[test]
fn ck_09_3_cronie_fold_rows_have_the_derived_instants() {
    let wildcard = run(&[
        "next",
        "30 * * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2026-11-01T04:00:00Z",
        "--count",
        "4",
    ]);
    assert_eq!(wildcard.status.code(), Some(0));
    let wild = stdout(&wildcard);
    for instant in [
        "2026-11-01T04:30:00Z",
        "2026-11-01T05:30:00Z",
        "2026-11-01T06:30:00Z",
        "2026-11-01T07:30:00Z",
    ] {
        assert!(wild.contains(instant), "wildcard output was {wild:?}");
    }
    let fixed = run(&[
        "next",
        "30 0-23 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2026-11-01T04:00:00Z",
        "--count",
        "4",
    ]);
    assert_eq!(fixed.status.code(), Some(0));
    let fixed_out = stdout(&fixed);
    for instant in [
        "2026-11-01T04:30:00Z",
        "2026-11-01T05:30:00Z",
        "2026-11-01T07:30:00Z",
        "2026-11-01T08:30:00Z",
    ] {
        assert!(
            fixed_out.contains(instant),
            "fixed output was {fixed_out:?}"
        );
    }
    assert!(!fixed_out.contains("2026-11-01T06:30:00Z"));
}

/// The Quartz third Friday of December 2026 is the 18th through the CLI.
#[test]
fn ck_05_1_quartz_third_friday_is_december_eighteenth() {
    let output = run(&[
        "next",
        "--dialect",
        "quartz",
        "0 0 0 ? * 6#3",
        "--now",
        "2026-12-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).contains("2026-12-18T00:00:00Z"));
}

/// A GHA fold is runtime-dependent; --strict turns it into E205.
#[test]
fn ck_08_3_gha_fold_is_runtime_dependent_and_strict_refuses() {
    let normal = run(&[
        "next",
        "30 1 * * *",
        "--dialect",
        "gha",
        "--tz",
        "America/New_York",
        "--now",
        "2027-11-06T12:00:00Z",
    ]);
    assert_eq!(normal.status.code(), Some(0));
    assert!(
        stdout(&normal).contains("runtime-dependent"),
        "stdout was {:?}",
        stdout(&normal)
    );
    let strict = run(&[
        "next",
        "30 1 * * *",
        "--dialect",
        "gha",
        "--tz",
        "America/New_York",
        "--now",
        "2027-11-06T12:00:00Z",
        "--strict",
    ]);
    assert_eq!(strict.status.code(), Some(8));
    assert!(
        stderr(&strict).contains("E205"),
        "stderr was {:?}",
        stderr(&strict)
    );
}

/// A next result is never printed with the old JSON schema.
#[test]
fn next_json_reports_occurrences_and_truncation() {
    let output = run(&[
        "next",
        "0 0 29 2 *",
        "--now",
        "2096-03-01T00:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    assert!(text.starts_with("{\"schema\":\"chronotary/occurrences/v1\""));
    let doc: serde_json::Value = serde_json::from_str(&text).expect("occurrences JSON parses");
    assert_eq!(doc["zone"], "UTC");
    assert_eq!(doc["policy_row"], "utc");
    assert_eq!(doc["occurrences"][0]["utc"], "2104-02-29T00:00:00Z");
    assert_eq!(doc["occurrences"][0]["offset"], 0);
    assert_eq!(doc["truncated"], true);
}

/// The list --count cap is E120 and exit 6.
/// T-09-041
#[test]
fn t_09_041_list_count_over_the_cap_is_e120() {
    let output = run(&["list", "* * * * *", "--count", "100001"]);
    assert_eq!(output.status.code(), Some(6));
    assert!(
        output.stdout.is_empty(),
        "E120 must not print a partial list"
    );
    let err = stderr(&output);
    assert!(err.contains("E120"), "stderr was {err:?}");
}

/// The next --count cap is E120 and exit 6.
#[test]
fn next_count_over_the_cap_is_e120() {
    let output = run(&["next", "* * * * *", "--count", "100001"]);
    assert_eq!(output.status.code(), Some(6));
    assert!(stderr(&output).contains("E120"));
}

/// An empty day rule exits 3 with "never fires".
#[test]
fn next_empty_day_rule_exits_three() {
    let output = run(&["next", "0 0 31 2 *", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("never fires"));
}

/// A reversed list window is E113 and exit 5.
#[test]
fn list_reversed_window_is_e113() {
    let output = run(&[
        "list",
        "0 * * * *",
        "--from",
        "2027-01-02T00:00:00Z",
        "--to",
        "2027-01-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E113"));
}

/// A reversed count window is E113 and exit 5.
#[test]
fn count_reversed_window_is_e113() {
    let output = run(&[
        "count",
        "0 * * * *",
        "--from",
        "2027-01-02T00:00:00Z",
        "--to",
        "2027-01-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E113"));
}

/// A 400-year count window exceeds the CLI's 100-year cap.
#[test]
fn count_four_hundred_year_window_is_e120() {
    let output = run(&[
        "count",
        "0 0 29 2 *",
        "--from",
        "2000-03-01T00:00:00Z",
        "--to",
        "2400-03-01T00:00:00Z",
    ]);
    assert_eq!(output.status.code(), Some(6));
    assert!(stderr(&output).contains("E120"));
}

/// Equal window bounds are allowed and produce an empty list or zero count.
#[test]
fn equal_window_bounds_are_empty_success() {
    let count = run(&[
        "count",
        "0 * * * *",
        "--from",
        "2027-01-01T00:00:00Z",
        "--to",
        "2027-01-01T00:00:00Z",
    ]);
    assert_eq!(count.status.code(), Some(0));
    assert_eq!(stdout(&count).trim(), "0");
    let list = run(&[
        "list",
        "0 * * * *",
        "--from",
        "2027-01-01T00:00:00Z",
        "--to",
        "2027-01-01T00:00:00Z",
    ]);
    assert_eq!(list.status.code(), Some(0));
    assert!(list.stdout.is_empty());
}

/// The list command accepts --count and starts at the demo clock.
#[test]
fn list_count_mode_lists_the_next_five_weekday_mornings() {
    let output = run(&[
        "list",
        "0 9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
        "--count",
        "5",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    for day in ["21", "22", "23", "24", "25"] {
        assert!(
            text.contains(&format!("2026-12-{day}T09:00:00Z")),
            "stdout was {text:?}"
        );
    }
}

/// Prev before 1970 exits 3 with the supported-range reason.
#[test]
fn prev_before_1970_reports_the_supported_range() {
    let output = run(&["prev", "0 0 1 1 *", "--now", "1970-01-01T00:00:00Z"]);
    assert_eq!(output.status.code(), Some(3));
    assert!(stdout(&output).contains("before the supported range"));
}

/// A local date-only --now is resolved in --tz.
#[test]
fn local_date_only_now_uses_the_zone() {
    let output = run(&[
        "next",
        "0 0 * * *",
        "--tz",
        "America/New_York",
        "--now",
        "2027-03-14",
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("2027-03-15T04:00:00Z"),
        "stdout was {:?}",
        stdout(&output)
    );
}

/// A local fold without --fold is E112.
#[test]
fn local_fold_without_choice_is_e112() {
    let output = run(&[
        "next",
        "0 9 * * *",
        "--tz",
        "America/New_York",
        "--now",
        "2027-11-07T01:30",
    ]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E112"));
}

/// A local gap is E112 with a suggestion.
#[test]
fn local_gap_is_e112_with_a_suggestion() {
    let output = run(&[
        "next",
        "0 9 * * *",
        "--tz",
        "America/New_York",
        "--now",
        "2027-03-14T02:30",
    ]);
    assert_eq!(output.status.code(), Some(5));
    let err = stderr(&output);
    assert!(err.contains("E112"));
    assert!(err.contains("03:00"), "stderr was {err:?}");
}

/// Seconds 60 must be refused with E110, never clamped.
#[test]
fn now_with_seconds_sixty_is_e110() {
    let output = run(&["next", "* * * * *", "--now", "2026-12-18T18:00:60Z"]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E110"));
}

/// Instants before 1970 are E111.
#[test]
fn now_before_1970_is_e111() {
    let output = run(&["next", "* * * * *", "--now", "1969-12-31T23:59:59Z"]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E111"));
}

/// Instants beyond the supported maximum are E111.
#[test]
fn now_after_the_maximum_is_e111() {
    let output = run(&["next", "* * * * *", "--now", "9999-12-31T00:00:00Z"]);
    assert_eq!(output.status.code(), Some(5));
    assert!(stderr(&output).contains("E111"));
}

/// An anchored @every schedule uses --anchor and rejects its absence with E202.
#[test]
fn every_uses_the_anchor_and_refuses_without_one() {
    let ok = run(&[
        "next",
        "@every 90m",
        "--dialect",
        "k8s",
        "--anchor",
        "2026-12-18T18:00:00Z",
        "--now",
        "2026-12-18T19:00:00Z",
    ]);
    assert_eq!(ok.status.code(), Some(0));
    assert!(stdout(&ok).contains("2026-12-18T19:30:00Z"));
    let refused = run(&[
        "next",
        "@every 90m",
        "--dialect",
        "k8s",
        "--now",
        "2026-12-18T19:00:00Z",
    ]);
    assert_eq!(refused.status.code(), Some(8));
    assert!(stderr(&refused).contains("E202"));
}

/// Every output byte of the new commands is ASCII, including errors.
#[test]
fn occurrence_outputs_are_printable_ascii() {
    let invocations: &[&[&str]] = &[
        &["next", "0 0 29 2 *", "--now", "2096-03-01T00:00:00Z"],
        &["next", "0 0 31 2 *", "--now", "2026-12-18T18:00:00Z"],
        &[
            "next",
            "--dialect",
            "quartz",
            "0 30 2 ? 3 1#2",
            "--tz",
            "America/New_York",
            "--now",
            "2026-12-18T18:00:00Z",
        ],
        &[
            "next",
            "30 * * * *",
            "--tz",
            "America/New_York",
            "--now",
            "2026-11-01T04:00:00Z",
            "--count",
            "4",
        ],
        &[
            "count",
            "0 * * * *",
            "--from",
            "2027-01-01T00:00:00Z",
            "--to",
            "2028-01-01T00:00:00Z",
        ],
        &[
            "list",
            "0 9 * * 1-5",
            "--now",
            "2026-12-18T18:00:00Z",
            "--count",
            "5",
        ],
    ];
    for args in invocations {
        let output = run(args);
        assert!(is_printable_ascii(&output.stdout), "stdout for {args:?}");
        assert!(is_printable_ascii(&output.stderr), "stderr for {args:?}");
    }
}

/// CK-06-3: the systemd Saturday range next fires on 2027-01-02T18:00:00Z.
#[test]
fn ck_06_3_systemd_saturday_range_next_is_january_second() {
    let output = run(&[
        "next",
        "--dialect",
        "systemd",
        "Sat *-*-1..7 18:00",
        "--tz",
        "UTC",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was {:?}",
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(text.contains("2027-01-02T18:00:00Z"), "stdout was {text:?}");
}

/// The systemd parser prints the normal form `systemd-analyze calendar` prints.
#[test]
fn systemd_parse_prints_the_normal_form() {
    let output = run(&["parse", "--dialect", "systemd", "Mon..Fri 09:00 Asia/Tokyo"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr was {:?}",
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(
        text.contains("Mon..Fri *-*-* 09:00:00 Asia/Tokyo"),
        "stdout was {text:?}"
    );
}
