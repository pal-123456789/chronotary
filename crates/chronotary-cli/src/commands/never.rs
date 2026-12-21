//! The `never` command: does a schedule fire at or after now?

use chronotary_core::{Evidence, ExitClass};
use chronotary_engine::ask::{DecideOut, PairQuestion, Question};
use std::io::Write;

use crate::args::{CommonOpts, Format, NeverArgs};
use crate::commands::{
    ask_decide, common_zone, format_instant, report_diagnostics, resolve_now, side_request,
    write_trace, write_warnings,
};
use crate::exit::Outcome;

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
    let mut result = if matches!(outcome.evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else if outcome.result {
        Outcome::of(ExitClass::NeverFires)
    } else {
        Outcome::of(ExitClass::Ok)
    };
    if let Some(path) = &args.emit_cert {
        crate::commands::cert::emit_and_report(&outcome, path, color, err, &mut result);
    }
    result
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
        "NEVER FIRES"
    } else {
        "FIRES"
    };
    let _ = writeln!(out, "{word}");
    let _ = writeln!(
        out,
        "evidence: {}",
        crate::commands::policy_evidence(common, &outcome.evidence.text())
    );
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
    crate::audit_render::write_audit(outcome.audit.as_ref(), out);
}
