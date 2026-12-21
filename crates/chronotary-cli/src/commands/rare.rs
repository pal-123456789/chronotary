//! The `rare` command: how often does a schedule fire, and how long is its longest gap?

use chronotary_core::{Evidence, ExitClass};
use chronotary_engine::ask::{DecideOut, PairQuestion, Question};
use std::io::Write;

use crate::args::{CommonOpts, Format, RareArgs};
use crate::commands::{
    ask_decide, common_zone, format_instant, report_diagnostics, resolve_now, side_request,
    write_trace, write_warnings,
};
use crate::exit::Outcome;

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
        left: side_request(
            &args.expr,
            args.dialect,
            args.runtime,
            args.tz.as_deref(),
            common.policy.as_deref(),
        ),
        right: None,
        anchor: None,
        audit: args.audit,
        strict: common.strict,
    };
    let outcome = match ask_decide(&question, now, !common.no_certify) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif | Format::Github => write_json(&outcome, common, out),
        Format::Text => {
            write_warnings(&outcome.warnings, color, err);
            write_text(&outcome, common, args.certify_trace, out);
        }
    }
    if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}

fn write_json(outcome: &DecideOut, common: &CommonOpts, out: &mut dyn Write) {
    match outcome.document(env!("CARGO_PKG_VERSION")) {
        Ok(document) => {
            if let Ok(text) = serde_json::to_string(&document) {
                let text = crate::commands::policy_json(common, &outcome.evidence, text);
                let _ = writeln!(out, "{text}");
            }
        }
        Err(diagnostics) => {
            let _ = crate::render::write_json_error(&diagnostics, out);
        }
    }
}

fn write_text(outcome: &DecideOut, common: &CommonOpts, certify_trace: bool, out: &mut dyn Write) {
    let word = if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        "RUNTIME-DEPENDENT"
    } else if outcome.result {
        "RARE"
    } else {
        "NOT RARE"
    };
    let _ = writeln!(out, "{word}");
    let _ = writeln!(
        out,
        "evidence: {}",
        crate::commands::policy_evidence(common, &outcome.evidence.text())
    );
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
    crate::audit_render::write_audit(outcome.audit.as_ref(), out);
}
