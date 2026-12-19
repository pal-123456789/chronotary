//! The `overlap` command: do two schedules ever fire at the same instant?

use chronotary_core::{Diagnostics, Evidence, ExitClass};
use chronotary_engine::ask::{DecideOut, PairQuestion, Question, WitnessOut};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, OverlapArgs};
use crate::commands::{
    EvidenceJson, SideJson, WitnessJson, ask_decide, common_zone, dialect_label, format_instant,
    report_diagnostics, resolve_now, runtime_label, side_request, write_trace, write_warnings,
    zone_label,
};
use crate::exit::Outcome;

#[derive(Serialize)]
struct DecideDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    question: &'a str,
    left: SideJson<'a>,
    right: SideJson<'a>,
    result: bool,
    evidence: EvidenceJson,
    witness: Option<WitnessJson>,
}

/// Run the `overlap` command and return its outcome.
pub(crate) fn run(
    args: &OverlapArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let (question, from) = match prepare(args, common) {
        Ok(prepared) => prepared,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let outcome = match ask_decide(&question, from, !common.no_certify) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif => write_json(&outcome, out),
        Format::Text => {
            write_warnings(&outcome.warnings, color, err);
            write_text(&outcome, common.no_certify, args.certify_trace, out, err);
        }
    }
    if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else if outcome.result && args.fail_on_overlap {
        Outcome::of(ExitClass::Finding)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}

fn prepare(
    args: &OverlapArgs,
    common: &CommonOpts,
) -> Result<(PairQuestion, jiff::Timestamp), Diagnostics> {
    let zone = common_zone(args.tz.as_deref())?;
    let now = resolve_now(common, &zone)?;
    let from = match &args.since {
        Some(text) => crate::instant::parse_fixed_instant(text, &zone)?,
        None => now,
    };
    let left = side_request(
        &args.left,
        args.left_dialect.unwrap_or(args.dialect),
        args.left_runtime.or(args.runtime),
        args.left_tz.as_deref().or(args.tz.as_deref()),
    );
    let right = side_request(
        &args.right,
        args.right_dialect.unwrap_or(args.dialect),
        args.right_runtime.or(args.runtime),
        args.right_tz.as_deref().or(args.tz.as_deref()),
    );
    Ok((
        PairQuestion {
            op: Question::Overlap,
            left,
            right: Some(right),
            anchor: None,
            audit: false,
            strict: common.strict,
        },
        from,
    ))
}

fn write_json(outcome: &DecideOut, out: &mut dyn Write) {
    let Some(right) = &outcome.right else {
        return;
    };
    let left_zone = zone_label(&outcome.left.zone);
    let right_zone = zone_label(&right.zone);
    let document = DecideDocument {
        schema: "chronotary/decide/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        question: "overlap",
        left: SideJson {
            expr: &outcome.left.expr,
            dialect: dialect_label(outcome.left.dialect),
            runtime: runtime_label(outcome.left.runtime),
            zone: &left_zone,
        },
        right: SideJson {
            expr: &right.expr,
            dialect: dialect_label(right.dialect),
            runtime: runtime_label(right.runtime),
            zone: &right_zone,
        },
        result: outcome.result,
        evidence: EvidenceJson::from_evidence(&outcome.evidence),
        witness: outcome.witness.as_ref().map(WitnessJson::from_out),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(
    outcome: &DecideOut,
    no_certify: bool,
    certify_trace: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) {
    let verdict_word = if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if outcome.result {
        "OVERLAP"
    } else {
        "never overlap"
    };
    let _ = writeln!(out, "{verdict_word}");
    let _ = writeln!(out, "evidence: {}", outcome.evidence.text());
    if let Some(witness) = &outcome.witness {
        write_witness(witness, &outcome.left.zone, out);
        match witness.certified_by {
            Some(_) => {}
            None if no_certify => {
                let _ = writeln!(err, "warning: certification skipped (--no-certify)");
            }
            None => {
                let _ = writeln!(
                    err,
                    "warning: witness not certified (the oracle could not check this schedule)"
                );
            }
        }
    }
    if certify_trace {
        write_trace(&outcome.trace, out);
    }
}

fn write_witness(witness: &WitnessOut, zone: &chronotary_core::ZoneSpec, out: &mut dyn Write) {
    let _ = writeln!(
        out,
        "witness:  {}  {}",
        format_instant(witness.instant, zone),
        crate::commands::fires_phrase(witness)
    );
    match crate::commands::certified_name(witness) {
        Some(oracle) => {
            let _ = writeln!(out, "          certified by {oracle}");
        }
        None => {
            let _ = writeln!(out, "          not certified");
        }
    }
}
