//! The `list` command.

use std::io::Write;

use chronotary_core::{
    Code, Diagnostic, Diagnostics, DstNote, ErrorCode, EvalCtx, ExitClass, Occurrence, count, iter,
};

use crate::args::{CommonOpts, Format, ListArgs};
use crate::commands::{self, Prepared};
use crate::exit::Outcome;
use crate::instant;

fn budget_error(count: u64, limit: u64) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::SearchBudget);
    diagnostic.message = format!("--count {count} exceeds the limit {limit}");
    diagnostic.hint = Some(format!("limit is {limit}"));
    Diagnostics::one(diagnostic)
}

fn list_budget_error(limit: u64) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::SearchBudget);
    diagnostic.message = format!("list would print more than {limit} instants");
    diagnostic.hint = Some("use count or a narrower window".to_string());
    Diagnostics::one(diagnostic)
}

fn is_window_error(diagnostics: &Diagnostics) -> bool {
    diagnostics.0.iter().any(|diagnostic| {
        matches!(
            diagnostic.code,
            Code::E(ErrorCode::WindowReversed | ErrorCode::SearchBudget)
        )
    })
}

fn has_runtime_dependent(occurrences: &[Occurrence]) -> bool {
    occurrences
        .iter()
        .any(|occurrence| matches!(occurrence.dst_note, Some(DstNote::RuntimeDependent { .. })))
}

fn runtime_dependent_error(occurrences: &[Occurrence]) -> Diagnostics {
    let reason = occurrences
        .iter()
        .find_map(|occurrence| match &occurrence.dst_note {
            Some(DstNote::RuntimeDependent { reason }) => Some(reason.clone()),
            _ => None,
        });
    let mut diagnostic = Diagnostic::new(ErrorCode::QuestionRuntimeDependent);
    if let Some(reason) = reason {
        diagnostic.hint = Some(reason);
    }
    Diagnostics::one(diagnostic)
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

fn engine_warnings(
    prepared: &Prepared,
    ctx: &EvalCtx<'_>,
    occurrences: &[Occurrence],
) -> Vec<Diagnostic> {
    match (occurrences.first(), occurrences.last()) {
        (Some(first), Some(last)) => {
            commands::engine_bug_warnings(&prepared.schedule, ctx, first.instant, last.instant)
        }
        _ => Vec::new(),
    }
}

fn validate_window(
    prepared: &Prepared,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
    ctx: &EvalCtx<'_>,
) -> Result<(), Diagnostics> {
    match count(&prepared.schedule, from, to, ctx) {
        Err(diagnostics) if is_window_error(&diagnostics) => Err(diagnostics),
        _ => Ok(()),
    }
}

fn collect(
    prepared: &Prepared,
    from: jiff::Timestamp,
    to: Option<jiff::Timestamp>,
    explicit_count: Option<usize>,
    limit: usize,
    ctx: &EvalCtx<'_>,
) -> Result<(Vec<Occurrence>, bool), Diagnostics> {
    let mut iterator = iter(&prepared.schedule, from, ctx)?;
    let mut occurrences = Vec::new();
    let mut truncated = false;
    if let Some(wanted) = explicit_count {
        for _ in 0..wanted {
            let Some(occurrence) = iterator.next() else {
                break;
            };
            if to.is_some_and(|to| occurrence.instant >= to) {
                break;
            }
            occurrences.push(occurrence);
        }
        if occurrences.len() == wanted
            && let Some(next) = iterator.next()
            && to.is_none_or(|to| next.instant < to)
        {
            truncated = true;
        }
    } else {
        for occurrence in iterator {
            if to.is_some_and(|to| occurrence.instant >= to) {
                break;
            }
            occurrences.push(occurrence);
            if occurrences.len() > limit {
                return Err(list_budget_error(u64::try_from(limit).unwrap_or(u64::MAX)));
            }
        }
    }
    Ok((occurrences, truncated))
}

fn render_text(prepared: &Prepared, occurrences: &[Occurrence], out: &mut dyn Write) {
    let show_local = commands::show_local(prepared.zone.as_ref());
    for occurrence in occurrences {
        let _ = writeln!(out, "{}", commands::occurrence_text(occurrence, show_local));
    }
}

struct Setup<'r> {
    prepared: Prepared,
    from: jiff::Timestamp,
    to: Option<jiff::Timestamp>,
    ctx: EvalCtx<'r>,
}

fn setup<'r>(
    args: &ListArgs,
    common: &'r CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<Setup<'r>, Outcome> {
    let prepared = match commands::prepare_schedule(&args.schedule) {
        Ok(prepared) => prepared,
        Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
    };
    commands::report_warnings(&prepared.warnings, common.format, color, err);
    let zone = prepared.zone.as_ref();
    let anchor = match instant::resolve_anchor(common, zone) {
        Ok(anchor) => anchor,
        Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
    };
    let now = match instant::resolve_now(common, zone) {
        Ok(now) => now,
        Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
    };
    let limits = commands::cli_limits();
    if let Some(count) = args.count
        && count > limits.max_count
    {
        return Err(fail(
            &budget_error(count, limits.max_count),
            common,
            color,
            out,
            err,
        ));
    }
    if args.to.is_none() && args.count.is_none() {
        let _ = writeln!(err, "error: list needs --to or --count");
        return Err(Outcome::of(ExitClass::Usage));
    }
    let from = match &args.from {
        Some(text) => match instant::parse_instant(text, zone, common.fold) {
            Ok(from) => from,
            Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
        },
        None => now,
    };
    let to = match &args.to {
        Some(text) => match instant::parse_instant(text, zone, common.fold) {
            Ok(to) => Some(to),
            Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
        },
        None => None,
    };
    let ctx = match commands::eval_ctx(&prepared.schedule, common, anchor, limits) {
        Ok(ctx) => ctx,
        Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
    };
    if commands::needs_zone_warning(&prepared.schedule, ctx.zone_assumed()) {
        commands::report_assumed_zone(common.format, color, err);
    }
    Ok(Setup {
        prepared,
        from,
        to,
        ctx,
    })
}

/// Run the `list` command.
pub(crate) fn run(
    args: &ListArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let Setup {
        prepared,
        from,
        to,
        ctx,
    } = match setup(args, common, color, out, err) {
        Ok(setup) => setup,
        Err(outcome) => return outcome,
    };
    if let Some(to) = to
        && let Err(diagnostics) = validate_window(&prepared, from, to, &ctx)
    {
        return fail(&diagnostics, common, color, out, err);
    }
    let explicit_count = args
        .count
        .map(|count| usize::try_from(count).unwrap_or(usize::MAX));
    let limit = usize::try_from(ctx.limits().max_list_instants).unwrap_or(usize::MAX);
    let (occurrences, truncated) = match collect(&prepared, from, to, explicit_count, limit, &ctx) {
        Ok(result) => result,
        Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
    };
    let warnings = engine_warnings(&prepared, &ctx, &occurrences);
    if let Some(outcome) =
        commands::report_engine_warnings(&warnings, common.strict, common.format, color, out, err)
    {
        return outcome;
    }
    if common.strict && has_runtime_dependent(&occurrences) {
        return fail(
            &runtime_dependent_error(&occurrences),
            common,
            color,
            out,
            err,
        );
    }
    match common.format {
        Format::Text => render_text(&prepared, &occurrences, out),
        Format::Json | Format::Sarif | Format::Github => {
            if let Some(text) = commands::occurrences_json(
                commands::dialect_label(prepared.dialect),
                commands::runtime_label(prepared.runtime),
                ctx.zone().name(),
                ctx.row().id,
                &occurrences,
                truncated,
            ) {
                let _ = writeln!(out, "{text}");
            }
        }
    }
    if has_runtime_dependent(&occurrences) {
        Outcome::of(ExitClass::Undecided)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}
