//! Integration tests for `eq`, `never` and the `selftest` skeleton.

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

fn is_printable_ascii(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|byte| *byte == b'\n' || (0x20..=0x7e).contains(byte))
}

/// The first acceptance pair must be an exact period proof with exit 0.
#[test]
fn t_10_001_equality_pair_prints_equal_with_exact_evidence() {
    let output = run(&[
        "eq",
        "0 0 1-7 * 1",
        "0 0 1-7 * MON",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    assert!(text.starts_with("EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"));
    assert!(!text.contains("witness:"));
}

/// CK-10-1: the quarter-hour list and the expanded list are equal.
#[test]
fn t_10_007_equality_pair_div15_equals_the_explicit_list() {
    let output = run(&[
        "eq",
        "*/15 * * * *",
        "0,15,30,45 * * * *",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    let text = stdout(&output);
    assert!(text.starts_with("EQUAL\n"));
    assert!(text.contains("evidence: exact (period proof; tzdata 2026f;"));
}

/// A not-equal pair must name the first difference and the certifying oracle.
#[test]
fn t_10_041_not_equal_pair_has_a_certified_witness() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-6",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    assert!(text.starts_with("NOT EQUAL\n"));
    assert!(text.contains("witness:  2026-12-19 09:00 UTC (2026-12-19T09:00:00Z)"));
    assert!(text.contains("certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"));
}

/// A fixed offset of +05:45 aligns local hour zero with UTC minute 15.
#[test]
fn t_10_005_fixed_offset_pair_uses_the_signature_path() {
    let output = run(&[
        "eq",
        "15 * * * *",
        "0 * * * *",
        "--right-tz",
        "+05:45",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(stdout(&output).starts_with("EQUAL\n"));
}

/// The never command distinguishes a never-firing schedule (exit 3) from a firing one.
#[test]
fn t_10_011_never_command_uses_exit_three_for_never_firing() {
    let never = run(&["never", "0 0 30 2 *", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&never), Some(3));
    assert!(stdout(&never).starts_with("NEVER FIRES\n"));
    assert!(never.stderr.is_empty());

    let fires = run(&["never", "0 0 30 2 1", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&fires), Some(0));
    let text = stdout(&fires);
    assert!(text.starts_with("FIRES\n"));
    assert!(text.contains("first:    2027-02-01 00:00 UTC (2027-02-01T00:00:00Z)"));
}

/// A right-hand parse error must be prefixed right: and echo the right-hand text.
/// EC-CLI-021
#[test]
fn t_01_074_right_side_parse_error_has_side_and_echo() {
    let output = run(&[
        "eq",
        "0 0 * * *",
        "60 * * * *",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(2));
    assert!(output.stdout.is_empty());
    let text = stderr(&output);
    assert!(
        text.starts_with("error[E010]: right: "),
        "stderr was {text:?}"
    );
    assert!(text.contains("1 | 60 * * * *\n"));
    assert!(text.contains("  | ^^\n"));
}

/// A right-hand refusal must also carry the side marker and the right-hand echo.
#[test]
fn t_10_024_right_side_refusal_has_side_and_echo() {
    let output = run(&[
        "eq",
        "0 0 * * *",
        "@reboot",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&output), Some(8));
    assert!(output.stdout.is_empty());
    let text = stderr(&output);
    assert!(
        text.starts_with("error[E201]: right: "),
        "stderr was {text:?}"
    );
    assert!(text.contains("1 | @reboot\n"));
}

/// JSON equality answers must use the decide/v1 shape with the witness object.
#[test]
fn t_16_008_eq_json_has_the_decide_v1_shape_and_witness_fields() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-6",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert_eq!(document["schema"], "chronotary/decide/v1");
    assert_eq!(document["question"], "eq");
    assert_eq!(document["result"], false);
    assert_eq!(document["evidence"]["kind"], "exact-period-proof");
    assert_eq!(document["left"]["expr"], "0 9 * * 1-5");
    assert_eq!(document["left"]["dialect"], "vixie");
    assert_eq!(document["left"]["runtime"], "cronie");
    assert_eq!(document["left"]["zone"], "UTC");
    assert_eq!(document["witness"]["utc"], "2026-12-19T09:00:00Z");
    assert_eq!(document["witness"]["left_fires"], false);
    assert_eq!(document["witness"]["right_fires"], true);
    assert_eq!(
        document["witness"]["certified_by"],
        "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
    );
    assert_eq!(document["witness"]["certified_from"], "text");
    // serde_json's default map is a BTreeMap, so a parsed Value exposes keys in
    // sorted order; compare the key set, not an object-order guarantee.
    let mut key_order: Vec<&str> = document
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    key_order.sort_unstable();
    let mut expected = vec![
        "schema",
        "chronotary",
        "tzdata",
        "question",
        "left",
        "right",
        "result",
        "evidence",
        "witness",
    ];
    expected.sort_unstable();
    assert_eq!(key_order, expected);
}

/// JSON never answers must use the decide/v1 shape with a single subject.
#[test]
fn t_16_008_never_json_has_the_decide_v1_shape() {
    let output = run(&[
        "never",
        "0 0 30 2 1",
        "--now",
        "2026-12-18T18:00:00Z",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("never JSON must parse");
    assert_eq!(document["schema"], "chronotary/decide/v1");
    assert_eq!(document["question"], "never");
    assert_eq!(document["result"], false);
    assert_eq!(document["subject"]["expr"], "0 0 30 2 1");
    assert_eq!(document["first"], "2027-02-01T00:00:00Z");
    assert_eq!(document["evidence"]["kind"], "exact-period-proof");
}

/// --no-certify leaves the witness in the document but marks it uncertified.
#[test]
fn t_10_047_no_certify_marks_the_witness_uncertified() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-6",
        "--now",
        "2026-12-18T18:00:00Z",
        "--no-certify",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(1));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert!(document["witness"]["certified_by"].is_null());
    assert!(document["witness"]["certified_from"].is_null());
    assert_eq!(document["witness"]["utc"], "2026-12-19T09:00:00Z");
}

/// --since moves the domain start and the witness with it.
#[test]
fn t_10_039_since_moves_the_domain_start_and_the_witness() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-6",
        "--now",
        "2026-12-18T18:00:00Z",
        "--since",
        "2026-12-19T10:00:00Z",
    ]);
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.contains("from 2026-12-19T10:00Z"));
    assert!(text.contains("2026-12-26T09:00:00Z"));
}

/// EC-CLI-018
/// `CHRONOTARY_NOW` must be the fallback when `--now` is absent.
#[test]
fn t_16_017_chronotary_now_matches_the_now_flag() {
    let flag = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-6",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    let env = Command::new(binary())
        .args(["eq", "0 9 * * 1-5", "0 9 * * 1-6"])
        .env("CHRONOTARY_NOW", "2026-12-18T18:00:00Z")
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(env.status.code(), flag.status.code());
    assert_eq!(env.stdout, flag.stdout);
}

/// EC-CLI-048
/// A bad `CHRONOTARY_NOW` is E110 exit 5 and names the variable on both paths.
#[test]
fn t_16_017_bad_chronotary_now_is_e110_exit_5() {
    for args in [
        vec!["next", "* * * * *"],
        vec!["eq", "0 9 * * 1-5", "0 9 * * 1-6"],
    ] {
        let output = Command::new(binary())
            .args(&args)
            .env("CHRONOTARY_NOW", "yesterday")
            .output()
            .expect("the chronotary binary must start");
        assert_eq!(output.status.code(), Some(5), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let err = stderr(&output);
        assert!(err.contains("E110"), "{args:?}: {err:?}");
        assert!(err.contains("CHRONOTARY_NOW"), "{args:?}: {err:?}");
    }
}

/// A non-Unicode `CHRONOTARY_NOW` is E110 exit 5, never a panic.
#[cfg(unix)]
#[test]
fn t_16_017_non_unicode_chronotary_now_is_e110_exit_5() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let output = Command::new(binary())
        .args(["next", "* * * * *"])
        .env("CHRONOTARY_NOW", OsStr::from_bytes(b"\xFF"))
        .output()
        .expect("the chronotary binary must start");
    assert_eq!(output.status.code(), Some(5));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(err.contains("E110"), "{err:?}");
    assert!(err.contains("CHRONOTARY_NOW"), "{err:?}");
}

/// The Unix-only non-Unicode environment test has a platform stub so `--list` counts match.
#[cfg(not(unix))]
#[test]
fn t_16_017_non_unicode_chronotary_now_is_e110_exit_5() {
    println!("skipped: non-Unicode environment variables are Unix-only");
}

/// The what-if policy reaches a decision and marks its evidence as what-if.
#[test]
fn ec_occ_013_shift_policy_has_no_duplicate_at_apia() {
    let output = run(&[
        "next",
        "0 12 * * *",
        "--tz",
        "Pacific/Apia",
        "--policy",
        "gap=shift",
        "--now",
        "2011-12-29T00:00:00Z",
        "--count",
        "3",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert_eq!(text.matches("2011-12-30T22:00:00Z").count(), 1, "{text}");
    assert!(text.contains("shifted_from_gap"), "{text}");
    assert!(text.contains("row what-if"), "{text}");
    let err = stderr(&output);
    assert!(
        err.contains("policy what-if (gap=shift, fold=both): not a documented runtime"),
        "{err:?}"
    );
}

/// A what-if policy changes the equality witness and prints its note.
#[test]
fn policy_what_if_changes_the_decision_witness() {
    let output = run(&[
        "eq",
        "30 2,3 * * *",
        "30 3 * * *",
        "--tz",
        "America/New_York",
        "--now",
        "2026-12-18T18:00:00Z",
        "--policy",
        "gap=shift",
    ]);
    assert_eq!(status(&output), Some(1), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("NOT EQUAL"), "{text}");
    assert!(text.contains("2026-12-19T07:30:00Z"), "{text}");
    assert!(text.contains("row what-if"), "{text}");
    let err = stderr(&output);
    assert!(
        err.contains("policy what-if (gap=shift, fold=both)"),
        "{err:?}"
    );
}

/// A shipped policy row id is accepted and does not print the what-if note.
#[test]
fn policy_row_id_selects_the_shipped_row() {
    let output = run(&[
        "next",
        "0 12 * * *",
        "--tz",
        "Pacific/Apia",
        "--policy",
        "cronie.sys",
        "--now",
        "2011-12-29T00:00:00Z",
        "--count",
        "2",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    assert!(!stderr(&output).contains("policy what-if"));
}

/// Unknown policy text is a usage error (exit 64).
#[test]
fn unknown_policy_is_a_usage_error() {
    let output = run(&[
        "next",
        "* * * * *",
        "--now",
        "2026-12-18T18:00:00Z",
        "--policy",
        "gap=sideways",
    ]);
    assert_eq!(status(&output), Some(64));
    assert!(output.stdout.is_empty());
    let err = stderr(&output);
    assert!(err.contains("unknown policy"), "{err:?}");
}

/// A what-if decision's JSON evidence text names the synthetic row.
#[test]
fn policy_what_if_marks_json_evidence_text() {
    let output = run(&[
        "eq",
        "0 9 * * 1-5",
        "0 9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
        "--policy",
        "gap=shift",
        "--format",
        "json",
    ]);
    assert_eq!(status(&output), Some(0), "{}", stderr(&output));
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("eq JSON must parse");
    assert!(
        document["evidence"]["text"]
            .as_str()
            .is_some_and(|text| text.contains("; row what-if")),
        "{document}"
    );
}

/// EC-CLI-013
/// The full selftest must print the judge groups and end with the contract OK line.
/// T-16-105
#[test]
fn t_16_013_selftest_skeleton_ends_with_the_ok_line() {
    let output = run(&["selftest"]);
    assert_eq!(status(&output), Some(0), "selftest must exit 0");
    assert!(output.stderr.is_empty());
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines.first().is_some_and(|line| {
        line.starts_with("chronotary ")
            && line.contains("tzdata 2026f (jiff-tzdb) = 2026f (tzdb_data)")
    }));
    assert_eq!(lines.get(1).copied(), Some("cases:        60/60 ok"));
    assert_eq!(
        lines.get(2).copied(),
        Some("differential: 20000/20000 agree (seed 0xC0FFEE2026)")
    );
    assert_eq!(
        lines.get(3).copied(),
        Some("witnesses:    200/200 certified")
    );
    assert_eq!(
        lines.get(4).copied(),
        Some("audit:        20/20 agree (146097 days each)")
    );
    assert_eq!(lines.get(5).copied(), Some("selftest: OK (20280 checks)"));
    assert!(
        lines
            .last()
            .is_some_and(|line| line.starts_with("selftest: OK ("))
    );
}

/// The selftest JSON form must be one valid document with the skeleton fields.
#[test]
fn t_16_008_selftest_json_has_the_skeleton_fields() {
    let output = run(&["selftest", "--format", "json", "--checks", "4"]);
    assert_eq!(status(&output), Some(0));
    assert!(output.stderr.is_empty());
    let document: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("selftest JSON must parse");
    assert_eq!(document["schema"], "chronotary/selftest/v1");
    assert_eq!(document["ok"], true);
    assert_eq!(document["seed"], "0xC0FFEE2026");
    assert_eq!(document["cases_failed"], 0);
    assert_eq!(document["differential_checks"], 4);
    assert!(
        document["cases_run"]
            .as_u64()
            .is_some_and(|count| count > 0)
    );
    assert_eq!(document["mismatches"].as_array().map(Vec::len), Some(0));
    assert_eq!(document["audit"]["pairs"], 20);
    assert_eq!(document["audit"]["agreed"], 20);
}

/// All decision and selftest output must be printable ASCII.
#[test]
fn t_16_021_decision_output_is_printable_ascii() {
    let invocations: &[&[&str]] = &[
        &[
            "eq",
            "0 9 * * 1-5",
            "0 9 * * 1-6",
            "--now",
            "2026-12-18T18:00:00Z",
        ],
        &[
            "eq",
            "0 0 * * *",
            "@reboot",
            "--now",
            "2026-12-18T18:00:00Z",
        ],
        &["never", "0 0 30 2 *", "--now", "2026-12-18T18:00:00Z"],
        &["selftest"],
    ];
    for args in invocations {
        let output = run(args);
        assert!(is_printable_ascii(&output.stdout), "stdout for {args:?}");
        assert!(is_printable_ascii(&output.stderr), "stderr for {args:?}");
    }
}

/// CK-10-2: the cronie wildcard job differs from the fixed job at the 2027 fold.
#[test]
fn t_10_001_ck_10_2_cronie_wildcard_differs_at_the_fold() {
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
    assert_eq!(status(&output), Some(1));
    let text = stdout(&output);
    assert!(text.starts_with("NOT EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("2027-11-07T06:00:00Z"), "stdout was {text:?}");
    assert!(text.contains("2027-11-07 01:00 EST"), "stdout was {text:?}");
    assert!(text.contains("left fires, right does not"));
    assert!(text.contains("certified by chronotary-oracle"));
}

/// CK-10-3: Kathmandu's +05:45 aligns with UTC :15 from 2026 but not from 1970.
#[test]
fn t_10_005_ck_10_3_kathmandu_zone_is_equal_from_2026_and_not_from_1970() {
    let equal = run(&[
        "eq",
        "15 * * * *",
        "0 * * * *",
        "--right-tz",
        "Asia/Kathmandu",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&equal), Some(0));
    assert!(stdout(&equal).starts_with("EQUAL\n"));
    let unequal = run(&[
        "eq",
        "15 * * * *",
        "0 * * * *",
        "--right-tz",
        "Asia/Kathmandu",
        "--since",
        "1970-01-01T00:00:00Z",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&unequal), Some(1));
    let text = stdout(&unequal);
    assert!(text.starts_with("NOT EQUAL\n"), "stdout was {text:?}");
    assert!(text.contains("1970-01-01T00:15:00Z"), "stdout was {text:?}");
}

/// A runtime-dependent verdict exits 9; --strict turns it into E205 exit 8.
#[test]
fn t_10_023_runtime_dependent_exits_nine_and_strict_exits_eight() {
    let lenient = run(&[
        "eq",
        "30 1 * * *",
        "30 1 * * *",
        "--left-dialect",
        "gha",
        "--right-dialect",
        "k8s",
        "--tz",
        "America/New_York",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&lenient), Some(9));
    let text = stdout(&lenient);
    assert!(
        text.starts_with("RUNTIME-DEPENDENT\n"),
        "stdout was {text:?}"
    );
    assert!(text.contains("row gha-tz"), "stdout was {text:?}");
    let strict = run(&[
        "eq",
        "30 1 * * *",
        "30 1 * * *",
        "--left-dialect",
        "gha",
        "--right-dialect",
        "k8s",
        "--tz",
        "America/New_York",
        "--strict",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&strict), Some(8));
    assert!(strict.stdout.is_empty());
    assert!(
        stderr(&strict).contains("E205"),
        "stderr was {:?}",
        stderr(&strict)
    );
}

/// The overlap command reports the first common instant and honours --fail-on-overlap.
#[test]
fn overlap_command_reports_common_instants_and_its_flag() {
    let overlap = run(&[
        "overlap",
        "0 9 * * 1",
        "0 9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&overlap), Some(0));
    let text = stdout(&overlap);
    assert!(text.starts_with("OVERLAP\n"), "stdout was {text:?}");
    assert!(text.contains("2026-12-21T09:00:00Z"), "stdout was {text:?}");
    let failing = run(&[
        "overlap",
        "0 9 * * 1",
        "0 9 * * 1-5",
        "--fail-on-overlap",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&failing), Some(1));
    let disjoint = run(&[
        "overlap",
        "0 * * * *",
        "0 * * * *",
        "--right-tz",
        "Asia/Kathmandu",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&disjoint), Some(0));
    assert!(stdout(&disjoint).starts_with("never overlap\n"));
}

/// The subset command reports true or a certified left-only witness.
#[test]
fn subset_command_reports_true_and_the_first_left_only_witness() {
    let inside = run(&[
        "subset",
        "0 9 * * 1",
        "0 9 * * 1-5",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&inside), Some(0));
    assert!(stdout(&inside).starts_with("SUBSET\n"));
    let outside = run(&[
        "subset",
        "0 9 * * 1-5",
        "0 9 * * 1",
        "--now",
        "2026-12-18T18:00:00Z",
    ]);
    assert_eq!(status(&outside), Some(1));
    let text = stdout(&outside);
    assert!(text.starts_with("NOT SUBSET\n"), "stdout was {text:?}");
    assert!(text.contains("2026-12-22T09:00:00Z"), "stdout was {text:?}");
}

/// The rare command prints the per-cycle density, longest gap and next firing.
#[test]
fn rare_command_reports_density_gap_and_next() {
    let leap = run(&["rare", "0 0 29 2 *", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&leap), Some(0));
    let text = stdout(&leap);
    assert!(text.starts_with("RARE\n"), "stdout was {text:?}");
    assert!(text.contains("97 per 400 years"), "stdout was {text:?}");
    assert!(
        text.contains("longest gap: 2921 days"),
        "stdout was {text:?}"
    );
    assert!(text.contains("2028-02-29T00:00:00Z"), "stdout was {text:?}");
    let frequent = run(&["rare", "0 0 13 * 5", "--now", "2026-12-18T18:00:00Z"]);
    assert_eq!(status(&frequent), Some(0));
    let text = stdout(&frequent);
    assert!(text.starts_with("NOT RARE\n"), "stdout was {text:?}");
    assert!(text.contains("24983 per 400 years"), "stdout was {text:?}");
}
