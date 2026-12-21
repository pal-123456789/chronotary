//! CLI tests for the full-cycle audit (`--audit`), `--timing`, W008 and E903.

use std::process::{Command, Output};

const NOW: &str = "2026-12-18T18:00:00Z";

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("CHRONOTARY_TEST_BRIDGE_SHIFT")
        .env_remove("CHRONOTARY_TEST_AUDIT_SHIFT")
        .output()
        .expect("the chronotary binary must start")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// An equal pair audited over the full cycle must print the audit line and exit 0.
/// T-16-100
#[test]
fn t_16_100_audit_equal_pair_prints_zero_differences() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty(), "stderr was {:?}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("evidence: exact (period proof;"));
    assert!(text.contains("audited: 146097 days, 0 differences"));
    assert!(!text.contains("audit: first differing day"));
}

/// The JSON audit object must carry the documented audit/v1 keys and counts.
/// T-16-100
#[test]
fn t_16_100_audit_json_has_the_audit_v1_keys() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--audit",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    let audit = &document["audit"];
    assert_eq!(audit["schema"], "chronotary/audit/v1");
    assert_eq!(audit["mode"], "cycle");
    assert_eq!(audit["days"], 146_097);
    assert_eq!(audit["differing_days"], 0);
    assert!(audit["first_differing_day"].is_null());
    assert_eq!(audit["firings_per_400y"]["left"], 104_355);
    assert_eq!(audit["firings_per_400y"]["right"], 104_355);
    assert_eq!(audit["relation_oracle"], "equal");
    assert_eq!(
        audit["oracle"],
        "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
    );
    assert_eq!(audit["tzdata"], "2026f");
    assert_eq!(audit["shared_assumptions"][0], "400-year Gregorian period");
}

/// The same flag must work on subset, overlap, never and rare.
/// T-16-100
#[test]
fn t_16_100_audit_flag_applies_to_all_five_questions() {
    let subset = run(&[
        "subset",
        "0 9 * * 1",
        "0 9 * * 1-5",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(subset.status.code(), Some(0));
    assert!(stdout(&subset).starts_with("SUBSET\n"));
    assert!(stdout(&subset).contains("audited: 146097 days,"));

    let overlap = run(&[
        "overlap",
        "0 9 * * 1",
        "0 9 * * 1-5",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(overlap.status.code(), Some(0));
    assert!(stdout(&overlap).starts_with("OVERLAP\n"));
    assert!(stdout(&overlap).contains("audited: 146097 days,"));

    let never = run(&["never", "0 0 30 2 *", "--audit", "--now", NOW]);
    assert_eq!(never.status.code(), Some(3));
    assert!(stdout(&never).starts_with("NEVER FIRES\n"));
    assert!(stdout(&never).contains("audited: 146097 days, 0 differences"));

    let rare = run(&["rare", "0 0 29 2 *", "--audit", "--now", NOW]);
    assert_eq!(rare.status.code(), Some(0));
    assert!(stdout(&rare).starts_with("RARE\n"));
    assert!(stdout(&rare).contains("audited: 146097 days, 97 differences"));
}

/// A not-equal audit must name the same day as the certified witness.
/// T-16-101
#[test]
fn t_16_101_audit_not_equal_names_the_witness_day() {
    let output = run(&[
        "eq",
        "0 0 1,15 * 5",
        "0 0 1,15 * *",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.starts_with("NOT EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("witness:  2026-12-25 00:00 UTC (2026-12-25T00:00:00Z)"));
    assert!(text.contains("audit: first differing day 2026-12-25"));
    assert!(text.contains("audited: 146097 days, 19497 differences"));
}

/// The JSON `first_differing_day` must equal the certified witness's UTC day.
/// T-16-101
#[test]
fn t_16_101_audit_json_first_day_equals_the_witness_day() {
    let output = run(&[
        "eq",
        "0 0 1,15 * 5",
        "0 0 1,15 * *",
        "--audit",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(1));
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["audit"]["relation_oracle"], "not_equal");
    assert_eq!(document["audit"]["differing_days"], 19_497);
    assert_eq!(document["audit"]["firings_per_400y"]["left"], 29_097);
    assert_eq!(document["audit"]["firings_per_400y"]["right"], 9_600);
    let witness = document["witness"]["utc"]
        .as_str()
        .expect("a not-equal answer has a witness");
    let witness_day = witness
        .parse::<jiff::Timestamp>()
        .expect("the witness is an instant")
        .as_second()
        .div_euclid(86_400);
    let audit_day = document["audit"]["first_differing_day"]
        .as_u64()
        .expect("a not-equal audit has a first differing day");
    assert_eq!(i64::try_from(audit_day).expect("day fits"), witness_day);
    assert_eq!(audit_day, 20_812);
}

/// Zoned, mixed-offset and year-field questions must warn W008 and keep the verdict.
/// T-16-102
#[test]
fn t_16_102_zoned_mixed_and_year_audits_warn_w008() {
    let zoned_args = [
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--tz",
        "America/New_York",
        "--now",
        NOW,
    ];
    let plain = run(&zoned_args);
    assert_eq!(plain.status.code(), Some(0));
    assert!(plain.stderr.is_empty());
    let mut audited_args = zoned_args.to_vec();
    audited_args.extend(["--audit"]);
    let audited = run(&audited_args);
    assert_eq!(audited.status.code(), Some(0));
    assert_eq!(audited.stdout, plain.stdout);
    assert!(stdout(&audited).starts_with("EQUAL\n"));
    assert!(!stdout(&audited).contains("audited:"));
    let err = stderr(&audited);
    assert!(err.contains("W008"), "stderr was {err:?}");
    assert!(err.contains("zoned: not audited"), "stderr was {err:?}");

    let mixed = run(&[
        "eq",
        "0 9 * * 1",
        "0 9 * * 1",
        "--left-tz",
        "+05:45",
        "--audit",
        "--now",
        NOW,
    ]);
    assert!(
        stderr(&mixed).contains("mixed-offset: not audited"),
        "stderr was {:?}",
        stderr(&mixed)
    );

    let year = run(&[
        "eq",
        "0 0 9 ? * MON 2027",
        "0 9 * * 1",
        "--left-dialect",
        "quartz",
        "--audit",
        "--now",
        NOW,
    ]);
    assert!(
        stderr(&year).contains("year-field: not audited"),
        "stderr was {:?}",
        stderr(&year)
    );
}

/// The JSON audit key must carry the `not_applicable` reason with an empty stderr.
/// T-16-102
#[test]
fn t_16_102_zoned_json_audit_is_not_applicable() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--tz",
        "America/New_York",
        "--audit",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["result"], true);
    assert_eq!(document["audit"]["not_applicable"], "zoned");
}

/// The audit codes must be the registered W008/E903 with stable exit classes.
/// T-16-103
#[test]
fn t_16_103_audit_codes_use_the_registry_exit_classes() {
    use chronotary_core::{ErrorCode, ExitClass, WarningCode};
    assert_eq!(WarningCode::AuditNotApplicable.as_str(), "W008");
    assert_eq!(WarningCode::AuditNotApplicable.exit_class(), ExitClass::Ok);
    assert_eq!(ErrorCode::AuditMismatch.as_str(), "E903");
    assert_eq!(
        ErrorCode::AuditMismatch.exit_class(),
        ExitClass::InternalMismatch
    );
}

/// A deliberately corrupted oracle relation must become E903 and exit 7.
/// T-16-103
#[test]
fn t_16_103_injected_wrong_verdict_is_e903_exit_seven() {
    if !cfg!(debug_assertions) {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args([
            "eq",
            "0 9 * * 1-5",
            "0 9 * * MON-FRI",
            "--audit",
            "--now",
            NOW,
        ])
        .env("CHRONOTARY_TEST_AUDIT_SHIFT", "1")
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(7));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(err.contains("E903"), "stderr was {err:?}");
    assert!(err.contains("audit mismatch"), "stderr was {err:?}");
    assert!(err.contains("core verdict equal"), "stderr was {err:?}");
    assert!(
        err.contains("oracle relation not_equal"),
        "stderr was {err:?}"
    );
    assert!(err.contains("firings left 104355, right 104355"));
}

/// The JSON error path must name E903 `AUDIT_MISMATCH` and keep stderr empty.
/// T-16-103
#[test]
fn t_16_103_injected_wrong_verdict_is_json_e903() {
    if !cfg!(debug_assertions) {
        return;
    }
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args([
            "eq",
            "0 9 * * 1-5",
            "0 9 * * MON-FRI",
            "--audit",
            "--format",
            "json",
            "--now",
            NOW,
        ])
        .env("CHRONOTARY_TEST_AUDIT_SHIFT", "1")
        .env_remove("CHRONOTARY_NOW")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(7));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("error JSON must parse");
    assert_eq!(document["error"]["code"], "E903");
    assert_eq!(document["error"]["name"], "AUDIT_MISMATCH");
    assert_eq!(document["error"]["severity"], "error");
    let message = document["error"]["message"]
        .as_str()
        .expect("an error message");
    assert!(message.contains("core verdict equal"));
    assert!(message.contains("oracle relation not_equal"));
    assert!(message.contains("firings left 104355, right 104355"));
}

/// Running the audited equality command twice must produce identical stdout bytes.
/// T-16-104
#[test]
fn t_16_104_audit_output_is_byte_identical_across_runs() {
    let args = [
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--audit",
        "--now",
        NOW,
    ];
    let first = run(&args);
    let second = run(&args);
    assert_eq!(first.status.code(), Some(0));
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(first.stdout, second.stdout);
    assert!(!first.stdout.is_empty());
    assert!(first.stderr.is_empty());
    assert!(second.stderr.is_empty());
}

/// The selftest must print the audit group line and count the 20 audit checks.
/// T-16-105
#[test]
fn t_16_105_selftest_reports_the_audit_group() {
    let output = run(&["selftest", "--checks", "0"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.contains(&"audit:        20/20 agree (146097 days each)"));
    assert!(lines.contains(&"selftest: OK (280 checks)"));
}

/// EC-CLI-023
/// `--timing` must print elapsed on stderr only and leave text stdout identical.
/// T-16-108
#[test]
fn t_16_108_timing_prints_elapsed_on_stderr_only() {
    let plain = run(&["eq", "0 9 * * 1-5", "0 9 * * MON-FRI", "--now", NOW]);
    let timed = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--timing",
        "--now",
        NOW,
    ]);
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(timed.status.code(), Some(0));
    assert_eq!(plain.stdout, timed.stdout);
    assert!(plain.stderr.is_empty());
    let err = stderr(&timed);
    assert!(err.contains("elapsed: "), "stderr was {err:?}");
    assert!(err.contains(" ms"), "stderr was {err:?}");
    assert!(!stdout(&timed).contains("elapsed:"));
}

/// `--timing` must not pollute the JSON document or its byte-identical output.
/// T-16-108
#[test]
fn t_16_108_timing_keeps_json_stdout_unchanged() {
    let plain = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    let timed = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * MON-FRI",
        "--timing",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(timed.status.code(), Some(0));
    assert_eq!(plain.stdout, timed.stdout);
    let _: serde_json::Value =
        serde_json::from_slice(&timed.stdout).expect("JSON stdout must stay one document");
    assert!(!stdout(&timed).contains("elapsed:"));
    assert!(stderr(&timed).contains("elapsed: "));
}

/// The first-Monday pair must audit equal over 146,097 days and exit 0.
/// T-16-125
#[test]
fn t_16_125_audited_first_monday_pair_is_equal() {
    let output = run(&[
        "eq",
        "0 9 */31,2-7 * 1",
        "0 0 9 ? * MON#1",
        "--right-dialect",
        "quartz",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("evidence: exact (period proof;"));
    assert!(text.contains("audited: 146097 days, 0 differences"));
    let err = stderr(&output);
    assert!(
        !err.contains("W010"),
        "the text oracle now reads Quartz MON#1: {err:?}"
    );
}

/// The first-Monday JSON audit must report the 4,800 firings per cycle per side.
/// T-16-125
#[test]
fn t_16_125_audited_first_monday_counts_are_four_thousand_eight_hundred() {
    let output = run(&[
        "eq",
        "0 9 */31,2-7 * 1",
        "0 0 9 ? * MON#1",
        "--right-dialect",
        "quartz",
        "--audit",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["result"], true);
    assert_eq!(document["audit"]["relation_oracle"], "equal");
    assert_eq!(document["audit"]["differing_days"], 0);
    assert_eq!(document["audit"]["firings_per_400y"]["left"], 4_800);
    assert_eq!(document["audit"]["firings_per_400y"]["right"], 4_800);
}

/// The twin without `*/31,` must stay NOT EQUAL with the 2026-12-21 witness.
/// T-16-126
#[test]
fn t_16_126_unaudited_twin_is_not_equal_with_witness() {
    let output = run(&[
        "eq",
        "0 9 1-7 * 1",
        "0 0 9 ? * MON#1",
        "--right-dialect",
        "quartz",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.starts_with("NOT EQUAL\n"), "stdout was {text:?}");
    assert!(
        text.contains(
            "witness:  2026-12-21 09:00 UTC (2026-12-21T09:00:00Z)  left fires, right does not"
        ),
        "stdout was {text:?}"
    );
    assert!(text.contains("certified by chronotary-oracle"));
    let err = stderr(&output);
    assert!(
        !err.contains("W010"),
        "the text oracle now reads Quartz MON#1: {err:?}"
    );
}

/// The twin's JSON witness must be left-only and certified from the text oracle.
/// T-16-126
#[test]
fn t_16_126_unaudited_twin_json_witness_is_left_only() {
    let output = run(&[
        "eq",
        "0 9 1-7 * 1",
        "0 0 9 ? * MON#1",
        "--right-dialect",
        "quartz",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["result"], false);
    assert_eq!(document["witness"]["utc"], "2026-12-21T09:00:00Z");
    assert_eq!(document["witness"]["left_fires"], true);
    assert_eq!(document["witness"]["right_fires"], false);
    assert_eq!(document["witness"]["certified_from"], "text");
    assert!(document.get("audit").is_none());
}

fn assert_quartz_json_witness_certifies_from_text(left: &str, right: &str) {
    let output = run(&[
        "eq",
        left,
        right,
        "--left-dialect",
        "quartz",
        "--right-dialect",
        "quartz",
        "--format",
        "json",
        "--now",
        NOW,
    ]);
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["witness"]["certified_from"], "text");
}

/// Quartz `L` and `W` pairs must audit and certify from the text oracle, with
/// no W010 fallback.
/// EC-ORA-021
#[test]
fn t_16_100_audit_handles_quartz_l_and_w_pairs() {
    let last_day = run(&[
        "eq",
        "0 0 9 L * ?",
        "0 0 9 31 * ?",
        "--left-dialect",
        "quartz",
        "--right-dialect",
        "quartz",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(last_day.status.code(), Some(1));
    let text = stdout(&last_day);
    assert!(text.contains("audited: 146097 days, 2000 differences"));
    assert!(text.contains("audit: first differing day 2027-02-28"));
    assert!(
        !stderr(&last_day).contains("W010"),
        "the text oracle now reads Quartz L"
    );
    assert_quartz_json_witness_certifies_from_text("0 0 9 L * ?", "0 0 9 31 * ?");

    let nearest = run(&[
        "eq",
        "0 0 9 15W * ?",
        "0 0 9 15 * ?",
        "--left-dialect",
        "quartz",
        "--right-dialect",
        "quartz",
        "--audit",
        "--now",
        NOW,
    ]);
    assert_eq!(nearest.status.code(), Some(1));
    let text = stdout(&nearest);
    assert!(text.contains("audited: 146097 days, 2744 differences"));
    assert!(text.contains("audit: first differing day 2027-05-14"));
    assert!(
        !stderr(&nearest).contains("W010"),
        "the text oracle now reads Quartz W"
    );
    assert_quartz_json_witness_certifies_from_text("0 0 9 15W * ?", "0 0 9 15 * ?");
}
