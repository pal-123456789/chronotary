//! The `eq` command: exact equality of two schedules with a certified witness.

use chronotary_core::{
    Certification, DecideCtx, Diagnostics, Evidence, Limits, Schedule, Side, Witness, decide_eq,
};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, EqArgs, Format};
use crate::commands::{
    EvidenceJson, SideJson, WitnessJson, common_zone, decided_outcome, dialect_label,
    format_instant, oracle_certifier, parse_side, report_diagnostics, resolve_now, runtime_label,
    schedule_zone, zone_label,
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

struct Prepared {
    left: Schedule,
    right: Schedule,
    from: jiff::Timestamp,
}

/// Run the `eq` command and return its outcome.
pub(crate) fn run(
    args: &EqArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let prepared = match prepare(args, common) {
        Ok(prepared) => prepared,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let certifier = oracle_certifier(common.no_certify);
    let ctx = DecideCtx {
        from: prepared.from,
        certifier: certifier
            .as_ref()
            .map(|value| value as &dyn chronotary_core::Certifier),
        limits: Limits::default(),
        anchor: None,
    };
    let verdict = match decide_eq(&prepared.left, &prepared.right, &ctx) {
        Ok(verdict) => verdict,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json => write_json(&verdict, &prepared.left, &prepared.right, out),
        Format::Text => write_text(&verdict, &prepared.left, common.no_certify, out, err),
    }
    decided_outcome(&verdict.evidence, verdict.equal)
}

fn prepare(args: &EqArgs, common: &CommonOpts) -> Result<Prepared, Diagnostics> {
    let left = parse_side(
        &args.left,
        args.left_dialect.unwrap_or(args.dialect),
        args.left_runtime.or(args.runtime),
        args.left_tz.as_deref().or(args.tz.as_deref()),
        Side::Left,
    )?;
    let right = parse_side(
        &args.right,
        args.right_dialect.unwrap_or(args.dialect),
        args.right_runtime.or(args.runtime),
        args.right_tz.as_deref().or(args.tz.as_deref()),
        Side::Right,
    )?;
    let zone = common_zone(args.tz.as_deref())?;
    let now = resolve_now(common, &zone)?;
    let from = match &args.since {
        Some(text) => crate::instant::parse_instant(text, &zone)?,
        None => now,
    };
    Ok(Prepared { left, right, from })
}

fn write_json(
    verdict: &chronotary_core::EqVerdict,
    left: &Schedule,
    right: &Schedule,
    out: &mut dyn Write,
) {
    let left_zone = zone_label(&schedule_zone(left));
    let right_zone = zone_label(&schedule_zone(right));
    let document = DecideDocument {
        schema: "chronotary/decide/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        question: "eq",
        left: SideJson {
            expr: &left.source,
            dialect: dialect_label(left.dialect),
            runtime: runtime_label(left.runtime),
            zone: &left_zone,
        },
        right: SideJson {
            expr: &right.source,
            dialect: dialect_label(right.dialect),
            runtime: runtime_label(right.runtime),
            zone: &right_zone,
        },
        result: verdict.equal,
        evidence: EvidenceJson::from_evidence(&verdict.evidence),
        witness: verdict.witness.as_ref().map(WitnessJson::from_witness),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(
    verdict: &chronotary_core::EqVerdict,
    left: &Schedule,
    no_certify: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) {
    let verdict_word = if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if verdict.equal {
        "EQUAL"
    } else {
        "NOT EQUAL"
    };
    let _ = writeln!(out, "{verdict_word}");
    let _ = writeln!(out, "evidence: {}", verdict.evidence.text());
    if let Some(witness) = &verdict.witness {
        write_witness(witness, &schedule_zone(left), out);
        match &witness.certified {
            Certification::Certified { .. } => {}
            Certification::NotCertified if no_certify => {
                let _ = writeln!(err, "warning: certification skipped (--no-certify)");
            }
            Certification::NotCertified => {
                let _ = writeln!(
                    err,
                    "warning: witness not certified (the oracle could not check this schedule)"
                );
            }
        }
    }
}

fn write_witness(witness: &Witness, zone: &chronotary_core::ZoneSpec, out: &mut dyn Write) {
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
