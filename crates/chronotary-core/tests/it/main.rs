//! Integration tests for `chronotary-core`.

#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::missing_errors_doc,
        // The oracle comparator is a test-only reader of committed fixtures.
        clippy::disallowed_methods
    )
)]

#[path = "../common/mod.rs"]
mod common;

mod claims;
mod count;
mod deferred_classification;
mod differential;
mod dst_truth;
mod edge_driver;
mod fixture_evidence;
mod lint;
mod meta_edge_catalogue;
mod occur;
mod oracle_differential_parse;
mod oracle_fixtures;
mod oracle_membership;
mod oracle_rulings;
mod policy_cells;
mod policy_rows;
mod properties;
mod props;
mod props_metamorphic;
mod quartz_next;
mod replay;
mod small_scope;
mod support_matrix;
mod zoned;
