//! The `policies` command: the shipped DST policy rows with their citations.

use std::io::Write;

use chronotary_core::{FoldPolicy, GapPolicy, PolicyRow, Runtime, policy_table};
use serde::Serialize;

use crate::args::{CommonOpts, Format, PoliciesArgs, RuntimeArg};
use crate::commands::runtime_label;
use crate::exit::Outcome;

fn gap_name(policy: Option<GapPolicy>) -> &'static str {
    match policy {
        Some(GapPolicy::Skip) => "skip",
        Some(GapPolicy::Shift) => "shift",
        Some(GapPolicy::AtTransition) => "at-transition",
        Some(GapPolicy::ShiftBack) => "shift-back",
        None => "-",
    }
}

fn fold_name(policy: Option<FoldPolicy>) -> &'static str {
    match policy {
        Some(FoldPolicy::First) => "first",
        Some(FoldPolicy::Second) => "second",
        Some(FoldPolicy::Both) => "both",
        Some(FoldPolicy::FirstFixedBothWildcard) => "first-fixed-both-wildcard",
        Some(FoldPolicy::None) | None => "-",
    }
}

fn matches_runtime(row: &PolicyRow, wanted: Option<Runtime>) -> bool {
    let Some(wanted) = wanted else {
        return true;
    };
    if wanted == Runtime::Robfig {
        return row.runtime == Runtime::K8s;
    }
    row.runtime == wanted
}

#[derive(Serialize)]
struct PolicyRowOut {
    id: &'static str,
    gap: &'static str,
    fold: &'static str,
    gap_wildcard: &'static str,
    fold_large: &'static str,
    citations: Vec<&'static str>,
}

#[derive(Serialize)]
struct PoliciesDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    rows: Vec<PolicyRowOut>,
}

fn row_out(row: &PolicyRow) -> PolicyRowOut {
    PolicyRowOut {
        id: row.id,
        gap: gap_name(row.gap_small),
        fold: fold_name(row.fold),
        gap_wildcard: gap_name(row.gap_wildcard),
        fold_large: fold_name(row.fold_large),
        citations: row.citations.to_vec(),
    }
}

fn write_json(rows: &[&PolicyRow], out: &mut dyn Write) {
    let document = PoliciesDocument {
        schema: "chronotary/policies/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        rows: rows.iter().map(|row| row_out(row)).collect(),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(rows: &[&PolicyRow], out: &mut dyn Write) {
    let _ = writeln!(
        out,
        "{:<12} {:<8} {:<14} {:<13} {:<13} {:<28} {:<12} citations",
        "id", "runtime", "gap", "gap_wildcard", "gap_large", "fold", "fold_large"
    );
    for row in rows {
        let _ = writeln!(
            out,
            "{:<12} {:<8} {:<14} {:<13} {:<13} {:<28} {:<12} {}",
            row.id,
            runtime_label(row.runtime),
            gap_name(row.gap_small),
            gap_name(row.gap_wildcard),
            gap_name(row.gap_large),
            fold_name(row.fold),
            fold_name(row.fold_large),
            row.citations.join(", ")
        );
    }
}

/// Run the `policies` command and return its outcome.
pub(crate) fn run(args: &PoliciesArgs, common: &CommonOpts, out: &mut dyn Write) -> Outcome {
    let wanted = args.runtime.map(RuntimeArg::runtime);
    let rows: Vec<&PolicyRow> = policy_table()
        .iter()
        .filter(|row| matches_runtime(row, wanted))
        .collect();
    match common.format {
        Format::Json => write_json(&rows, out),
        Format::Text | Format::Sarif | Format::Github => write_text(&rows, out),
    }
    Outcome::ok()
}
