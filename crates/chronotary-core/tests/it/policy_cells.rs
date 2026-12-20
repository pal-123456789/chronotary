//! The committed DST policy truth table against the P-016 policy rows.

use super::dst_truth::{expect_zone, instant};
use chronotary_core::dialect::Runtime;
use chronotary_core::ir::origin::DstClass;
use chronotary_core::tz::{
    DstNote, FoldPolicy, GapPolicy, PolicyRow, Resolved, TransitionCache, policy_table, resolve,
    row,
};
use serde::Deserialize;
use std::collections::BTreeSet;

const POLICY_CELLS: &str = include_str!("../../../../fixtures/dst/policy_cells.toml");

const REQUIRED_CELLS: [(&str, &[&str]); 11] = [
    ("utc", &["normal", "gap_small", "fold_small"]),
    (
        "cronie.sys",
        &[
            "gap_small",
            "gap_wildcard",
            "gap_large",
            "fold_small",
            "fold_large",
        ],
    ),
    (
        "debian.sys",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    (
        "vixie4.sys",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    (
        "cronie.tz",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    (
        "k8s",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    (
        "gha-tz",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    (
        "quartz",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
    ("systemd", &["gap_small", "fold_small"]),
    ("eb-scheduler", &["gap_small", "fold_small"]),
    (
        "spring",
        &["gap_small", "gap_wildcard", "gap_large", "fold_small"],
    ),
];

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year);
    let m = i64::from(month);
    let d = i64::from(day);
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn wall_secs(text: &str) -> i64 {
    let (date, time) = text.split_once('T').expect("wall time has a T");
    let mut date_parts = date.split('-');
    let year: i32 = date_parts
        .next()
        .expect("wall time has a year")
        .parse()
        .expect("year parses");
    let month: u8 = date_parts
        .next()
        .expect("wall time has a month")
        .parse()
        .expect("month parses");
    let day: u8 = date_parts
        .next()
        .expect("wall time has a day")
        .parse()
        .expect("day parses");
    let mut time_parts = time.split(':');
    let hour: i64 = time_parts
        .next()
        .expect("wall time has an hour")
        .parse()
        .expect("hour parses");
    let minute: i64 = time_parts
        .next()
        .expect("wall time has a minute")
        .parse()
        .expect("minute parses");
    let second: i64 = time_parts
        .next()
        .expect("wall time has a second")
        .parse()
        .expect("second parses");
    days_from_civil(year, month, day) * 86_400 + hour * 3_600 + minute * 60 + second
}

#[derive(Debug, Deserialize)]
struct PolicyFixture {
    version: String,
    row: Vec<RowSpec>,
    case: Vec<CaseSpec>,
}

#[derive(Debug, Deserialize)]
struct RowSpec {
    id: String,
    runtime: String,
    gap_small: String,
    gap_wildcard: String,
    gap_large: String,
    #[serde(default)]
    threshold_minutes: Option<u32>,
    fold: String,
    fold_large: String,
    #[serde(default)]
    fold_threshold_minutes: Option<u32>,
    citations: Vec<String>,
    evidence: String,
    derivation: String,
    source: String,
}

#[derive(Debug, Deserialize)]
struct CaseSpec {
    id: String,
    row: String,
    zone: String,
    wall: String,
    class: String,
    cell: String,
    result: String,
    #[serde(default)]
    instants: Vec<String>,
    #[serde(default)]
    note: String,
    #[serde(default)]
    reason_contains: Option<String>,
    evidence: String,
    source: String,
    derivation: String,
}

fn load_policy_fixture() -> PolicyFixture {
    toml::from_str(POLICY_CELLS).expect("policy_cells.toml parses")
}

fn parse_runtime(text: &str) -> Runtime {
    match text {
        "cronie" => Runtime::Cronie,
        "debian" => Runtime::Debian,
        "vixie4" => Runtime::Vixie4,
        "gha" => Runtime::Gha,
        "k8s" => Runtime::K8s,
        "quartz" => Runtime::Quartz,
        "systemd" => Runtime::Systemd,
        "eventbridge-scheduler" => Runtime::EventbridgeScheduler,
        "spring" => Runtime::Spring,
        other => panic!("unknown runtime {other}"),
    }
}

fn parse_gap(text: &str) -> Option<GapPolicy> {
    match text {
        "none" => None,
        "skip" => Some(GapPolicy::Skip),
        "shift" => Some(GapPolicy::Shift),
        "at_transition" => Some(GapPolicy::AtTransition),
        "shift_back" => Some(GapPolicy::ShiftBack),
        other => panic!("unknown gap policy {other}"),
    }
}

fn parse_fold(text: &str) -> Option<FoldPolicy> {
    match text {
        "none" => None,
        "first" => Some(FoldPolicy::First),
        "second" => Some(FoldPolicy::Second),
        "both" => Some(FoldPolicy::Both),
        "first_fixed_both_wildcard" => Some(FoldPolicy::FirstFixedBothWildcard),
        other => panic!("unknown fold policy {other}"),
    }
}

fn check_evidence(kind: &str, derivation: &str, source: &str) {
    assert!(
        matches!(kind, "hand" | "iana" | "spec"),
        "unknown evidence {kind}"
    );
    assert!(
        !derivation.trim().is_empty(),
        "derivation must not be empty"
    );
    assert!(!source.trim().is_empty(), "source must not be empty");
    for phrase in [
        "chronotary prints",
        "as observed",
        "output is",
        "the tool says",
        "copied from",
    ] {
        assert!(
            !derivation.contains(phrase),
            "derivation must not use the transcript phrase {phrase:?}: {derivation}"
        );
    }
    if kind == "hand" {
        assert!(
            derivation
                .chars()
                .any(|character| character.is_ascii_digit()),
            "hand derivation must show arithmetic: {derivation}"
        );
    }
}

fn expected_resolved(case: &CaseSpec, row: &PolicyRow) -> Resolved {
    match case.result.as_str() {
        "none" => Resolved::None,
        "one" => {
            assert_eq!(case.instants.len(), 1, "{}: one instant", case.id);
            let note = match case.note.as_str() {
                "" => None,
                "at_transition" => Some(DstNote::AtTransition { row: row.id }),
                "fold_first" => Some(DstNote::FoldFirst { row: row.id }),
                "fold_second" => Some(DstNote::FoldSecond { row: row.id }),
                other => panic!("{}: unknown note {other}", case.id),
            };
            Resolved::One(instant(&case.instants[0]), note)
        }
        "two" => {
            assert_eq!(case.instants.len(), 2, "{}: two instants", case.id);
            Resolved::Two(instant(&case.instants[0]), instant(&case.instants[1]))
        }
        "runtime_dependent" => Resolved::RuntimeDependent(
            case.reason_contains
                .clone()
                .expect("runtime-dependent case names its reason"),
        ),
        other => panic!("{}: unknown result {other}", case.id),
    }
}

#[test]
/// The shipped policy rows must equal the literal cells of the DST truth table.
fn policy_rows_match_the_cell_truth_table() {
    let fixture = load_policy_fixture();
    assert_eq!(fixture.version, "2026f");
    assert_eq!(fixture.row.len(), policy_table().len());
    for (expected, actual) in fixture.row.iter().zip(policy_table()) {
        assert_eq!(expected.id, actual.id);
        assert_eq!(parse_runtime(&expected.runtime), actual.runtime);
        assert_eq!(parse_gap(&expected.gap_small), actual.gap_small);
        assert_eq!(parse_gap(&expected.gap_wildcard), actual.gap_wildcard);
        assert_eq!(parse_gap(&expected.gap_large), actual.gap_large);
        assert_eq!(expected.threshold_minutes, actual.threshold_minutes);
        assert_eq!(parse_fold(&expected.fold), actual.fold);
        assert_eq!(parse_fold(&expected.fold_large), actual.fold_large);
        assert_eq!(
            expected.fold_threshold_minutes,
            actual.fold_threshold_minutes
        );
        let citations: Vec<&str> = expected.citations.iter().map(String::as_str).collect();
        assert_eq!(citations, actual.citations);
        check_evidence(&expected.evidence, &expected.derivation, &expected.source);
    }
}

#[test]
/// Every shipped runtime row and every DST cell must resolve to its tabulated value.
fn policy_cases_resolve_to_the_tabulated_value() {
    let fixture = load_policy_fixture();
    let mut covered: BTreeSet<(String, String)> = BTreeSet::new();
    for case in &fixture.case {
        check_evidence(&case.evidence, &case.derivation, &case.source);
        let policy = row(&case.row).unwrap_or_else(|| panic!("{}: unknown row", case.id));
        let zone = expect_zone(&case.zone);
        let class = match case.class.as_str() {
            "fixed" => DstClass::Fixed,
            "wildcard" => DstClass::Wildcard,
            other => panic!("{}: unknown class {other}", case.id),
        };
        let mut cache = TransitionCache::new(&zone);
        let actual = resolve(wall_secs(&case.wall), &zone, policy, class, &mut cache);
        match (actual, expected_resolved(case, policy)) {
            (Resolved::RuntimeDependent(reason), Resolved::RuntimeDependent(needle)) => {
                assert!(
                    reason.contains(&needle),
                    "{}: reason {reason:?} must contain {needle:?}",
                    case.id
                );
            }
            (actual, expected) => assert_eq!(actual, expected, "case {}", case.id),
        }
        covered.insert((case.row.clone(), case.cell.clone()));
    }
    for (row_id, cells) in REQUIRED_CELLS {
        for cell in cells {
            assert!(
                covered.contains(&(row_id.to_string(), (*cell).to_string())),
                "the truth table has no {cell} case for row {row_id}"
            );
        }
    }
}
