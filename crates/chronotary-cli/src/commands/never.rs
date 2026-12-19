//! The `never` command: does a schedule fire at or after now?

use chronotary_core::{Evidence, ExitClass};
use chronotary_engine::ask::{DecideOut, PairQuestion, Question};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, NeverArgs};
use crate::commands::{
    EvidenceJson, SideJson, ask_decide, common_zone, dialect_label, format_instant,
    report_diagnostics, resolve_now, runtime_label, side_request, write_trace, write_warnings,
    zone_label,
};
use crate::exit::Outcome;

#[derive(Serialize)]
struct NeverDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    question: &'a str,
    subject: SideJson<'a>,
    result: bool,
    evidence: EvidenceJson,
    first: Option<String>,
}

/// Run the `never` command and return its outcome.
pub(crate) fn run(
    args: &NeverArgs,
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
        op: Question::Never,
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
    } else if outcome.result {
        Outcome::of(ExitClass::NeverFires)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}

fn write_json(outcome: &DecideOut, out: &mut dyn Write) {
    let subject_zone = zone_label(&outcome.left.zone);
    let document = NeverDocument {
        schema: "chronotary/decide/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        question: "never",
        subject: SideJson {
            expr: &outcome.left.expr,
            dialect: dialect_label(outcome.left.dialect),
            runtime: runtime_label(outcome.left.runtime),
            zone: &subject_zone,
        },
        result: outcome.result,
        evidence: EvidenceJson::from_evidence(&outcome.evidence),
        first: outcome.first.map(|instant| instant.to_string()),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(outcome: &DecideOut, certify_trace: bool, out: &mut dyn Write) {
    let word = if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if outcome.result {
        "NEVER FIRES"
    } else {
        "FIRES"
    };
    let _ = writeln!(out, "{word}");
    let _ = writeln!(out, "evidence: {}", outcome.evidence.text());
    if let Some(first) = outcome.first {
        let _ = writeln!(
            out,
            "first:    {}",
            format_instant(first, &outcome.left.zone)
        );
    }
    if certify_trace {
        write_trace(&outcome.trace, out);
    }
}
