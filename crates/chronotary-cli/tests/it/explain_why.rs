//! Integration tests for the `explain` and `why` commands.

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

fn status(output: &Output) -> Option<i32> {
    output.status.code()
}

/// A quarter-hour job in office hours prints the three key phrases and next runs.
#[test]
fn explain_quarter_hour_office_schedule_prints_key_phrases() {
    let output = run(&[
        "explain",
        "*/15 9-17 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("every 15 minutes"), "{text}");
    assert!(text.contains("from 09:00 to 17:45"), "{text}");
    assert!(text.contains("Monday to Friday"), "{text}");
    assert!(text.contains("Next 5 (UTC):"), "{text}");
}

/// CK-13-1: `explain '0 0 1-31 * 1'` shows the CP003 trap and the suggestion.
#[test]
fn ck_13_1_explain_prints_the_cp003_trap_and_suggestion() {
    let output = run(&["explain", "0 0 1-31 * 1", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("[CP003]"), "{text}");
    assert!(text.contains("0 0 * * 1"), "{text}");
    assert!(text.contains("Mondays"), "{text}");
}

/// Quartz `1-5` says Sunday to Thursday and prints the CP012 numbering note.
#[test]
fn explain_quartz_weekday_numbering_prints_cp012() {
    let output = run(&[
        "explain",
        "0 0 9 ? * 1-5",
        "--dialect",
        "quartz",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("Sunday to Thursday"), "{text}");
    assert!(text.contains("[CP012]"), "{text}");
    assert!(
        text.contains(
            "Quartz numbers weekdays SUN=1: \"1-5\" is Sunday to Thursday, not Monday to Friday."
        ),
        "{text}"
    );
}

/// Quartz specials print their exact English phrases.
#[test]
fn explain_quartz_specials_use_their_templates() {
    let output = run(&[
        "explain",
        "0 0 0 ? * 6#3",
        "--dialect",
        "quartz",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(
        stdout(&output).contains("on the third Friday"),
        "{}",
        stdout(&output)
    );

    let output = run(&[
        "explain",
        "0 0 0 LW * ?",
        "--dialect",
        "quartz",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(
        stdout(&output).contains("on the last weekday of the month"),
        "{}",
        stdout(&output)
    );
}

/// Day 31 explains the five short months as a CP011 note.
#[test]
fn explain_month_end_skip_prints_cp011() {
    let output = run(&["explain", "0 0 31 * *", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("[CP011]"), "{text}");
    assert!(
        text.contains("skips months with fewer than 31 days (Feb, Apr, Jun, Sep, Nov)"),
        "{text}"
    );
}

/// `@hourly` in New York notes the wildcard DST behaviour.
#[test]
fn explain_hourly_new_york_notes_wildcard_dst() {
    let output = run(&[
        "explain",
        "@hourly",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("every hour at :00"), "{text}");
    assert!(
        text.contains("wildcard job for DST (both passes at fall-back)"),
        "{text}"
    );
}

/// Explain JSON carries the schema, text, notes, next and traps.
#[test]
fn explain_json_document_has_schema_and_traps() {
    let output = run(&[
        "explain",
        "0 0 1-31 * 1",
        "--format",
        "json",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(value["schema"], "chronotary/explain/v1");
    assert_eq!(value["tzdata"], "2026f");
    assert!(value["text"].as_str().is_some_and(|text| !text.is_empty()));
    assert_eq!(value["next"].as_array().map(Vec::len), Some(5));
    let traps = value["traps"].as_array().expect("traps array");
    let cp003 = traps
        .iter()
        .find(|trap| trap["rule"] == "CP003")
        .expect("CP003 trap");
    assert_eq!(cp003["severity"], "warning");
    assert!(cp003["help"].as_str().is_some_and(|help| !help.is_empty()));
    assert!(cp003["span"]["start"].is_u64());
    assert!(cp003["span"]["end"].is_u64());
}

/// Quartz's last day of the month renders through the CLI.
#[test]
fn explain_quartz_last_day_prints_last_day_phrase() {
    let output = run(&[
        "explain",
        "0 0 0 L * ?",
        "--dialect",
        "quartz",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(
        stdout(&output).contains("on the last day of the month"),
        "{}",
        stdout(&output)
    );
}

/// CK-13-2: the incident `why` command prints the whole gap trace.
#[test]
fn ck_13_2_why_prints_the_k8s_gap_trace() {
    let output = run(&[
        "why",
        "30 2 * * *",
        "--tz",
        "America/New_York",
        "--dialect",
        "k8s",
        "--at",
        "2027-03-14T07:30:00Z",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("2027-03-14T07:30:00Z is 03:30 EDT (-04:00) in America/New_York."),
        "{text}"
    );
    assert!(text.contains("minute 30 ok"), "{text}");
    assert!(text.contains("hour 3 no (allowed: 2)"), "{text}");
    assert!(
        text.contains("02:30 does not exist on 2027-03-14"),
        "{text}"
    );
    assert!(
        text.contains("runtime k8s (row k8s): gap policy SKIP -> the 02:30 run does not happen"),
        "{text}"
    );
    assert!(text.contains("CIT-ROBFIG-06"), "{text}");
    assert!(
        text.contains("Did not fire. Previous: 2027-03-13T07:30:00Z. Next: 2027-03-15T06:30:00Z."),
        "{text}"
    );
    assert!(
        text.contains("other runtimes: cronie 07:00Z, gha-tz 07:00Z"),
        "{text}"
    );
}

/// The cronie fixed-job fold did not fire on the second pass.
#[test]
fn why_cronie_fixed_job_fold_prints_first_only() {
    let output = run(&[
        "why",
        "30 1 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        "2027-11-07T06:30:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("happens twice on 2027-11-07"), "{text}");
    assert!(text.contains("First only for a fixed job"), "{text}");
    assert!(text.contains("CIT-CRONIE-04"), "{text}");
    assert!(
        text.contains("Did not fire. Previous: 2027-11-07T05:30:00Z. Next: 2027-11-08T06:30:00Z."),
        "{text}"
    );
}

/// The OR day rule fired on a Friday even though day 8 was rejected.
#[test]
fn why_day_rule_or_fires_on_a_friday() {
    let output = run(&["why", "0 0 1,15 * 5", "--at", "2027-01-08T00:00:00Z"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("day-of-month 8 no"), "{text}");
    assert!(text.contains("day-of-week 5 ok"), "{text}");
    assert!(
        text.contains("day rule: OR, day-of-month no, day-of-week ok"),
        "{text}"
    );
    assert!(text.contains("Fired."), "{text}");
}

/// The gha fold is runtime-dependent; `--strict` turns it into E205 exit 8.
#[test]
fn why_gha_fold_is_runtime_dependent_and_strict_refuses() {
    let output = run(&[
        "why",
        "30 1 * * *",
        "--dialect",
        "gha",
        "--tz",
        "America/New_York",
        "--at",
        "2027-11-07T06:30:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(
        text.contains("runtime-dependent: GitHub does not document fall-back"),
        "{text}"
    );
    let strict = run(&[
        "why",
        "30 1 * * *",
        "--dialect",
        "gha",
        "--tz",
        "America/New_York",
        "--strict",
        "--at",
        "2027-11-07T06:30:00Z",
    ]);
    assert_eq!(status(&strict), Some(8));
    assert!(stderr(&strict).contains("E205"), "{}", stderr(&strict));
}

/// T-13-014 / EC-WHY-005: a naive `--at` without an offset is E112 with the hint.
#[test]
fn t_13_014_why_naive_local_at_is_e112_with_hint() {
    let output = run(&[
        "why",
        "30 1 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        "2027-11-07T01:30",
    ]);
    assert_eq!(status(&output), Some(5));
    let text = stderr(&output);
    assert!(text.contains("E112"), "{text}");
    assert!(
        text.contains("add Z or an offset, e.g. 2027-11-07T01:30:00-05:00"),
        "{text}"
    );
}

/// EC-WHY-006: the cronie fold JSON carries the surrounding real firings.
#[test]
fn why_fold_json_has_prev_and_next() {
    let output = run(&[
        "why",
        "30 1 * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        "2027-11-07T06:30:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(0));
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("valid JSON");
    assert_eq!(value["schema"], "chronotary/why/v1");
    assert_eq!(value["instant"], "2027-11-07T06:30:00Z");
    assert_eq!(value["fired"], false);
    assert_eq!(value["prev"]["utc"], "2027-11-07T05:30:00Z");
    assert_eq!(value["next"]["utc"], "2027-11-08T06:30:00Z");
    assert!(
        value["steps"]
            .as_array()
            .is_some_and(|steps| !steps.is_empty())
    );
}

/// EC-WHY-007: cronie's wildcard job fires on the second pass of the fold.
#[test]
fn why_cronie_wildcard_fold_fires_on_both_passes() {
    let output = run(&[
        "why",
        "30 * * * *",
        "--tz",
        "America/New_York",
        "--runtime",
        "cronie",
        "--at",
        "2027-11-07T06:30:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("Fired."), "{text}");
    assert!(text.contains("both passes"), "{text}");
}

/// EC-WHY-008: a never-firing schedule prints no neighbours and the exact note.
#[test]
fn why_never_firing_schedule_prints_none_and_exact_note() {
    let output = run(&["why", "0 0 30 2 *", "--at", "2027-01-01T00:00:00Z"]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.contains("day-of-month 1 no (allowed: 30)"), "{text}");
    assert!(
        text.contains("Did not fire. Previous: none. Next: none."),
        "{text}"
    );
    assert!(text.contains("note: never fires (exact)"), "{text}");
}

/// Every byte of both commands' output is printable ASCII.
#[test]
fn explain_and_why_output_is_printable_ascii() {
    for args in [
        vec!["explain", "0 0 1-31 * 1", "--now", "2026-12-18T18:00:00Z"],
        vec![
            "why",
            "30 2 * * *",
            "--tz",
            "America/New_York",
            "--runtime",
            "k8s",
            "--at",
            "2027-03-14T07:30:00Z",
        ],
    ] {
        let output = run(&args);
        for bytes in [&output.stdout, &output.stderr] {
            assert!(
                bytes
                    .iter()
                    .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte)),
                "{args:?} emitted non-ASCII bytes: {bytes:?}"
            );
        }
    }
}
