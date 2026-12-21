//! The `count` command.

use std::io::Write;

use chronotary_core::{Code, Diagnostics, ErrorCode, ExitClass, count};

use crate::args::{CommonOpts, CountArgs, Format};
use crate::commands;
use crate::exit::Outcome;
use crate::instant;

fn runtime_dependent(diagnostics: &Diagnostics) -> bool {
    diagnostics.0.iter().any(|diagnostic| {
        matches!(
            diagnostic.code,
            Code::E(ErrorCode::QuestionRuntimeDependent)
        )
    })
}

fn fail(
    diagnostics: &Diagnostics,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    commands::emit_diagnostics(diagnostics, common.format, color, out, err)
}

fn resolve_count(
    result: Result<u64, Diagnostics>,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<u64, Outcome> {
    match result {
        Ok(count) => Ok(count),
        Err(diagnostics) if runtime_dependent(&diagnostics) && !common.strict => {
            match common.format {
                Format::Text => {
                    let _ = writeln!(out, "RUNTIME-DEPENDENT");
                }
                Format::Json | Format::Sarif | Format::Github => {
                    let _ = crate::render::write_json_error(&diagnostics, out);
                }
            }
            Err(Outcome::of(ExitClass::Undecided))
        }
        Err(diagnostics) => Err(fail(&diagnostics, common, color, out, err)),
    }
}

/// Run the `count` command.
pub(crate) fn run(
    args: &CountArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let prepared = match commands::prepare_schedule(&args.schedule) {
        Ok(prepared) => prepared,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    commands::report_warnings(&prepared.warnings, common.format, color, err);
    let zone = prepared.zone.as_ref();
    let anchor = match instant::resolve_anchor(common, zone) {
        Ok(anchor) => anchor,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    let from = match instant::parse_instant(&args.from, zone, common.fold) {
        Ok(from) => from,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    let to = match instant::parse_instant(&args.to, zone, common.fold) {
        Ok(to) => to,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    let limits = commands::cli_limits();
    let ctx = match commands::eval_ctx(&prepared.schedule, common, anchor, limits) {
        Ok(ctx) => ctx,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    if commands::needs_zone_warning(&prepared.schedule, ctx.zone_assumed()) {
        commands::report_assumed_zone(common.format, color, err);
    }
    let count = match resolve_count(
        count(&prepared.schedule, from, to, &ctx),
        common,
        color,
        out,
        err,
    ) {
        Ok(count) => count,
        Err(outcome) => return outcome,
    };
    let warnings = commands::engine_bug_warnings(&prepared.schedule, &ctx, from, to);
    if let Some(outcome) =
        commands::report_engine_warnings(&warnings, common.strict, common.format, color, out, err)
    {
        return outcome;
    }
    match common.format {
        Format::Text => {
            let _ = writeln!(out, "{count}");
        }
        Format::Json | Format::Sarif | Format::Github => {
            if let Some(text) = commands::count_json(
                commands::dialect_label(prepared.dialect),
                commands::runtime_label(prepared.runtime),
                ctx.zone().name(),
                from,
                to,
                count,
            ) {
                let _ = writeln!(out, "{text}");
            }
        }
    }
    Outcome::of(ExitClass::Ok)
}
