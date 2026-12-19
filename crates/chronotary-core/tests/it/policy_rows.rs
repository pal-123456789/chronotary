//! The two independent DST policy tables must stay field-for-field equal.

use chronotary_core::{
    FoldPolicy as CoreFold, GapPolicy as CoreGap, PolicyRow as CoreRow, ROWS as CORE_ROWS,
};
use chronotary_oracle::{
    FoldPolicy as OracleFold, GapPolicy as OracleGap, PolicyRow as OracleRow, ROWS as ORACLE_ROWS,
};

fn map_gap(policy: Option<CoreGap>) -> Option<OracleGap> {
    policy.map(|policy| match policy {
        CoreGap::Skip => OracleGap::Skip,
        CoreGap::Shift => OracleGap::Shift,
        CoreGap::AtTransition => OracleGap::AtTransition,
        CoreGap::ShiftBack => OracleGap::ShiftBack,
    })
}

fn map_fold(policy: Option<CoreFold>) -> Option<OracleFold> {
    policy.map(|policy| match policy {
        CoreFold::First => OracleFold::First,
        CoreFold::Second => OracleFold::Second,
        CoreFold::Both => OracleFold::Both,
        CoreFold::None => OracleFold::None,
        CoreFold::FirstFixedBothWildcard => OracleFold::FirstFixedBothWildcard,
    })
}

fn oracle_row(id: &str) -> &'static OracleRow {
    ORACLE_ROWS
        .iter()
        .find(|row| row.id == id)
        .expect("the oracle has a row with the core id")
}

fn assert_rows_match(core: &CoreRow, oracle: &OracleRow) {
    assert_eq!(oracle.runtime, format!("{:?}", core.runtime));
    assert_eq!(map_gap(core.gap_small), oracle.gap_small, "gap_small");
    assert_eq!(map_gap(core.gap_large), oracle.gap_large, "gap_large");
    assert_eq!(core.threshold_minutes, oracle.threshold_minutes);
    assert_eq!(map_gap(core.gap_wildcard), oracle.gap_wildcard);
    assert_eq!(map_fold(core.fold), oracle.fold, "fold");
    assert_eq!(map_fold(core.fold_large), oracle.fold_large, "fold_large");
    assert_eq!(core.fold_threshold_minutes, oracle.fold_threshold_minutes);
    assert_eq!(core.citations, oracle.citations, "citations");
}

/// T-11-030: the core and oracle policy rows must agree field by field.
#[test]
fn t_11_030_policy_rows_agree_between_core_and_oracle() {
    assert_eq!(CORE_ROWS.len(), ORACLE_ROWS.len());
    for core in CORE_ROWS {
        assert_rows_match(core, oracle_row(core.id));
    }
}
