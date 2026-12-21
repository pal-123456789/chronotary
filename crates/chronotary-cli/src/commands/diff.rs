//! The `diff` command: exact set difference with a synthesised cron line per part.

use std::io::Write;

use chronotary_core::dialect::Dialect;
use chronotary_core::{Diagnostics, Synthesis};
use chronotary_engine::ask::{DiffOut, DiffQuestion};
use jiff::Timestamp;

use crate::args::{CommonOpts, DiffArgs, Format};
use crate::commands::{common_zone, report_diagnostics, resolve_now, side_request, write_warnings};
use crate::exit::Outcome;

/// Run the `diff` command and return its outcome.
pub(crate) fn run(
    args: &DiffArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let (question, now) = match prepare(args, common) {
        Ok(prepared) => prepared,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let outcome = match chronotary_engine::ask::diff(&question, now, !common.no_certify) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif | Format::Github => write_json(&outcome, out),
        Format::Text => {
            write_warnings(&outcome.warnings, color, err);
            write_text(&outcome, common.no_certify, out, err);
        }
    }
    if outcome.verdict.left_only.is_empty() && outcome.verdict.right_only.is_empty() {
        Outcome::of(chronotary_core::ExitClass::Ok)
    } else {
        Outcome::of(chronotary_core::ExitClass::Finding)
    }
}

fn prepare(args: &DiffArgs, common: &CommonOpts) -> Result<(DiffQuestion, Timestamp), Diagnostics> {
    let zone = common_zone(args.tz.as_deref())?;
    let now = resolve_now(common, &zone)?;
    let left = side_request(
        &args.left,
        args.left_dialect.unwrap_or(args.dialect),
        args.left_runtime.or(args.runtime),
        args.left_tz.as_deref().or(args.tz.as_deref()),
        None,
    );
    let right = side_request(
        &args.right,
        args.right_dialect.unwrap_or(args.dialect),
        args.right_runtime.or(args.runtime),
        args.right_tz.as_deref().or(args.tz.as_deref()),
        None,
    );
    Ok((
        DiffQuestion {
            left,
            right,
            to: args.to.map(|arg| arg.resolve().0),
        },
        now,
    ))
}

fn step_size_note(line: &str) -> bool {
    line.split_ascii_whitespace()
        .nth(2)
        .is_some_and(|field| field.starts_with("*/31"))
}

fn write_piece(label: &str, piece: &chronotary_core::DiffPiece, out: &mut dyn Write) {
    match &piece.synth {
        Synthesis::Expressed { line, dialect } => {
            let _ = writeln!(
                out,
                "{label}: {line}  ({} per 400 years, proved)",
                piece.firings_per_400y
            );
            if *dialect == Dialect::Vixie && step_size_note(line) {
                let _ = writeln!(
                    out,
                    "note: cronie reads */31 as day 1 and logs \"Step size 31 higher than possible maximum of 30\""
                );
            }
        }
        Synthesis::NotSingleLine { scope } => {
            let _ = writeln!(
                out,
                "{label}: {} per 400 years; {scope}",
                piece.firings_per_400y
            );
        }
        Synthesis::TimeNotProduct { rect } => {
            let _ = writeln!(
                out,
                "{label}: {} per 400 years; times are not a product of hours, minutes and seconds: {} and {} are in the piece, {} is not",
                piece.firings_per_400y, rect[0].instant, rect[1].instant, rect[2].instant
            );
        }
    }
}

fn write_text(outcome: &DiffOut, no_certify: bool, out: &mut dyn Write, err: &mut dyn Write) {
    let verdict = &outcome.verdict;
    if verdict.left_only.is_empty() && verdict.right_only.is_empty() {
        let _ = writeln!(out, "no difference");
        let _ = writeln!(out, "evidence: {}", verdict.evidence.text());
        return;
    }
    for piece in &verdict.left_only {
        write_piece("left_only", piece, out);
    }
    for piece in &verdict.right_only {
        write_piece("right_only", piece, out);
    }
    if let Some(witness) = outcome.first_witness() {
        let phrase = match (witness.left_fires, witness.right_fires) {
            (true, true) => "both fire",
            (true, false) => "left fires, right does not",
            (false, true) => "right fires, left does not",
            (false, false) => "neither fires",
        };
        let certification = match witness.certified_by {
            Some(oracle) => format!("certified by {oracle}"),
            None => "not certified".to_string(),
        };
        let _ = writeln!(
            out,
            "first difference: {} ({phrase}; {certification})",
            witness.instant
        );
        if witness.certified_by.is_none() {
            if no_certify {
                let _ = writeln!(err, "warning: certification skipped (--no-certify)");
            } else {
                let _ = writeln!(
                    err,
                    "warning: witness not certified (the oracle could not check this schedule)"
                );
            }
        }
    }
    let _ = writeln!(out, "evidence: {}", verdict.evidence.text());
}

fn write_json(outcome: &DiffOut, out: &mut dyn Write) {
    match outcome.document(env!("CARGO_PKG_VERSION")) {
        Ok(document) => {
            if let Ok(text) = serde_json::to_string(&document) {
                let _ = writeln!(out, "{text}");
            }
        }
        Err(diagnostics) => {
            let _ = crate::render::write_json_error(&diagnostics, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_size_note_matches_only_the_cronie_star_and_line() {
        assert!(step_size_note("0 0 */31 * 0,2-6"));
        assert!(!step_size_note("0 0 1 * *"));
        assert!(!step_size_note("0 0 * * *"));
    }
}
