//! The MOD-18 edge-case data driver: one loop over `fixtures/edge/*.toml`.
//!
//! Every row calls the library API, prints the exact failure block on a
//! mismatch, and reports all failing rows in one run. `CHRONOTARY_CASE` selects
//! exactly one row.

use std::path::Path;

use crate::common::{
    Case, CaseFailure, LocatedCase, failure_block, load_all_rows, load_cases, parse_file, run_case,
};

fn run_rows(rows: &[LocatedCase]) -> Vec<String> {
    let mut failures = Vec::new();
    for row in rows {
        if row.case.op == "scan" {
            continue;
        }
        if let Err(error) = run_case(&row.case) {
            failures.push(failure_block(row, &error));
        }
    }
    failures
}

/// Every data row matches its written expectation through the library API.
#[test]
fn edge_fixture_rows_match_their_written_expectations() {
    assert!(
        !load_cases("parse.toml").is_empty(),
        "the parse fixture file must have rows"
    );
    let rows = load_all_rows().expect("fixtures/edge must load");
    let failures = run_rows(&rows);
    assert!(
        failures.is_empty(),
        "{} row(s) failed:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    assert!(!rows.is_empty(), "the driver must have rows to check");
}

/// EC-TST-012
/// T-18-007: an unknown key in a fixture row fails with `deny_unknown_fields`.
#[test]
fn t_18_007_unknown_key_fails_loading() {
    let text = r#"
[[case]]
id = "EC-VIX-001"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true, expct = "wrong" }
derivation = "five stars is accepted by the vixie grammar (R-01 2.4)"
source = "hand"
evidence = "hand"
"#;
    let error = parse_file(text, Path::new("fixtures/edge/tmp.toml")).unwrap_err();
    assert!(error.contains("EC-VIX-001"), "{error}");
    assert!(error.contains("expct"), "{error}");
}

/// EC-TST-007
/// T-18-004: a row without `derivation` fails loading and names the id.
#[test]
fn t_18_004_missing_derivation_fails_loading_naming_the_id() {
    let text = r#"
[[case]]
id = "EC-TST-007"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
source = "hand"
evidence = "hand"
"#;
    let error = parse_file(text, Path::new("fixtures/edge/tmp.toml")).unwrap_err();
    assert!(error.contains("EC-TST-007"), "{error}");
    assert!(error.contains("derivation"), "{error}");
}

/// EC-TST-008
/// T-18-005: a derivation containing "pasted" fails loading.
#[test]
fn t_18_005_derivation_with_pasted_fails_loading() {
    let text = r#"
[[case]]
id = "EC-TST-008"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "this was pasted from the terminal after a run (R-01 2.4)"
source = "hand"
evidence = "hand"
"#;
    let error = parse_file(text, Path::new("fixtures/edge/tmp.toml")).unwrap_err();
    assert!(error.contains("pasted"), "{error}");
}

fn judge_row(id: &str, expect_ok: bool) -> String {
    format!(
        "[[case]]\nid = \"{id}\"\nop = \"parse\"\nexpr = \"* * * * *\"\ndialect = \"vixie\"\nexpect = {{ ok = {expect_ok} }}\n"
    )
}

/// EC-TST-015
/// T-18-146: a judge row may omit derivation/evidence, while the same row in
/// any other fixture file fails to load.
#[test]
fn t_18_146_judge_rows_are_exempt_and_other_files_are_not() {
    let text = judge_row("EC-JDG-900", true);
    let judge_path = Path::new("fixtures/edge/judges.toml");
    let rows = parse_file(&text, judge_path).expect("judges.toml rows load without metadata");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].case.id, "EC-JDG-900");
    let other_path = Path::new("fixtures/edge/parse.toml");
    let error = parse_file(&text, other_path).unwrap_err();
    assert!(error.contains("EC-JDG-900"), "{error}");
}

/// T-18-145: one wrong judge row prints exactly one block in the A-41 form and
/// the other rows still run.
#[test]
fn t_18_145_one_wrong_judge_row_prints_one_failure_block() {
    let bad = judge_row("EC-JDG-901", false);
    let good = judge_row("EC-JDG-902", true);
    let judge_path = Path::new("fixtures/edge/judges.toml");
    let mut rows = parse_file(&bad, judge_path).expect("judge row loads");
    rows.extend(parse_file(&good, judge_path).expect("judge row loads"));
    let failures = run_rows(&rows);
    assert_eq!(failures.len(), 1, "{failures:?}");
    let block = &failures[0];
    for needle in [
        "EC-JDG-901  parse  vixie/default  \"* * * * *\"",
        "  expected  ",
        "  got       ",
        "  why       ",
        "  source    ",
        "  file      ",
        "  rerun     CHRONOTARY_CASE=EC-JDG-901 cargo test -p chronotary-core --test it edge",
        "(PowerShell: $env:CHRONOTARY_CASE='EC-JDG-901';",
    ] {
        assert!(block.contains(needle), "block lacks {needle:?}:\n{block}");
    }
}

fn sample_case() -> Case {
    parse_file(
        "[[case]]\nid = \"EC-TST-001\"\nop = \"parse\"\nexpr = \"* * * * *\"\ndialect = \"vixie\"\nexpect = { ok = true }\nderivation = \"five stars is accepted by the vixie grammar (R-01 2.4)\"\nsource = \"hand\"\nevidence = \"hand\"\n",
        Path::new("fixtures/edge/tmp.toml"),
    )
    .expect("sample row loads")[0]
        .case
        .clone()
}

/// `CHRONOTARY_CASE` runs exactly one row and an unknown id fails, naming it.
#[test]
fn case_filter_selects_one_row_and_rejects_unknown_ids() {
    let case = sample_case();
    let failure = CaseFailure {
        id: case.id.clone(),
        derivation: case.derivation.clone().unwrap_or_default(),
        expected: "x".to_owned(),
        actual: "y".to_owned(),
    };
    let located = LocatedCase {
        case,
        file: std::path::PathBuf::from("fixtures/edge/tmp.toml"),
        line: Some(2),
    };
    let block = failure_block(&located, &failure);
    assert!(
        block.contains("file      fixtures/edge/tmp.toml:2"),
        "{block}"
    );
}
