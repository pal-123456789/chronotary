//! The `never` command: does a schedule fire at or after now?

use chronotary_core::{DecideCtx, Evidence, ExitClass, Limits, decide_never};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, NeverArgs};
use crate::commands::{
    EvidenceJson, SideJson, common_zone, dialect_label, format_instant, parse_subject,
    report_diagnostics, resolve_now, runtime_label, schedule_zone, zone_label,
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
    let subject = match parse_subject(&args.expr, args.dialect, args.runtime, args.tz.as_deref()) {
        Ok(schedule) => schedule,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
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
    let ctx = DecideCtx {
        from: now,
        certifier: None,
        limits: Limits::default(),
        anchor: None,
    };
    let verdict = match decide_never(&subject, &ctx) {
        Ok(verdict) => verdict,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json => write_json(&verdict, &subject, out),
        Format::Text => write_text(&verdict, &subject, out),
    }
    if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else if verdict.never {
        Outcome::of(ExitClass::NeverFires)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}

fn write_json(
    verdict: &chronotary_core::NeverVerdict,
    subject: &chronotary_core::Schedule,
    out: &mut dyn Write,
) {
    let subject_zone = zone_label(&schedule_zone(subject));
    let document = NeverDocument {
        schema: "chronotary/decide/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        question: "never",
        subject: SideJson {
            expr: &subject.source,
            dialect: dialect_label(subject.dialect),
            runtime: runtime_label(subject.runtime),
            zone: &subject_zone,
        },
        result: verdict.never,
        evidence: EvidenceJson::from_evidence(&verdict.evidence),
        first: verdict.first.map(|instant| instant.to_string()),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(
    verdict: &chronotary_core::NeverVerdict,
    subject: &chronotary_core::Schedule,
    out: &mut dyn Write,
) {
    let word = if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if verdict.never {
        "NEVER FIRES"
    } else {
        "FIRES"
    };
    let _ = writeln!(out, "{word}");
    let _ = writeln!(out, "evidence: {}", verdict.evidence.text());
    if let Some(first) = verdict.first {
        let _ = writeln!(
            out,
            "first:    {}",
            format_instant(first, &schedule_zone(subject))
        );
    }
}
