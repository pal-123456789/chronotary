//! The `rare` command: how often does a schedule fire, and how long is its longest gap?

use chronotary_core::{Evidence, ExitClass};
use chronotary_engine::ask::{DecideOut, PairQuestion, Question};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, RareArgs};
use crate::commands::{
    EvidenceJson, SideJson, ask_decide, common_zone, dialect_label, format_instant,
    report_diagnostics, resolve_now, runtime_label, side_request, write_trace, write_warnings,
    zone_label,
};
use crate::exit::Outcome;

#[derive(Serialize)]
struct RareDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    question: &'a str,
    subject: SideJson<'a>,
    result: bool,
    evidence: EvidenceJson,
    next: Option<String>,
    firings_per_400y: Option<u64>,
    longest_gap_days: Option<u32>,
}

/// Run the `rare` command and return its outcome.
pub(crate) fn run(
    args: &RareArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let zone = match common_zone(args.tz.as_deref()) {
        Ok(zone) => zone,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let now = match resolve_now(common, &zone) {
        Ok(now) => now,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let question = PairQuestion {
        op: Question::Rare,
        left: side_request(&args.expr, args.dialect, args.runtime, args.tz.as_deref()),
        right: None,
        anchor: None,
        audit: false,
        strict: common.strict,
    };
    let outcome = match ask_decide(&question, now, !common.no_certify) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif => write_json(&outcome, out),
        Format::Text => {
            write_warnings(&outcome.warnings, color, err);
            write_text(&outcome, args.certify_trace, out);
        }
    }
    if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}

fn write_json(outcome: &DecideOut, out: &mut dyn Write) {
    let subject_zone = zone_label(&outcome.left.zone);
    let document = RareDocument {
        schema: "chronotary/decide/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        question: "rare",
        subject: SideJson {
            expr: &outcome.left.expr,
            dialect: dialect_label(outcome.left.dialect),
            runtime: runtime_label(outcome.left.runtime),
            zone: &subject_zone,
        },
        result: outcome.result,
        evidence: EvidenceJson::from_evidence(&outcome.evidence),
        next: outcome.next.map(|instant| instant.to_string()),
        firings_per_400y: outcome.firings_per_400y,
        longest_gap_days: outcome.longest_gap_days,
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(outcome: &DecideOut, certify_trace: bool, out: &mut dyn Write) {
    let word = if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if outcome.result {
        "RARE"
    } else {
        "NOT RARE"
    };
    let _ = writeln!(out, "{word}");
    let _ = writeln!(out, "evidence: {}", outcome.evidence.text());
    if let Some(firings) = outcome.firings_per_400y {
        let _ = writeln!(out, "firings:  {firings} per 400 years");
    }
    if let Some(gap) = outcome.longest_gap_days {
        let _ = writeln!(out, "longest gap: {gap} days");
    }
    if let Some(next) = outcome.next {
        let _ = writeln!(
            out,
            "next:     {}",
            format_instant(next, &outcome.left.zone)
        );
    }
    if certify_trace {
        write_trace(&outcome.trace, out);
    }
}
