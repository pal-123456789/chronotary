//! The `next` and `prev` commands.

use std::io::Write;

use chronotary_core::{
    Diagnostic, Diagnostics, DstNote, ErrorCode, EvalCtx, ExitClass, NoNextReason, Occurrence,
    next_with_reason, prev,
};

use crate::args::{CommonOpts, Format, OccurrenceArgs};
use crate::commands::{self, Prepared};
use crate::exit::Outcome;
use crate::instant;

/// Which direction to search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Strictly after now.
    Next,
    /// Strictly before now.
    Prev,
}

fn budget_error(count: u64, limit: u64) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::SearchBudget);
    diagnostic.message = format!("--count {count} exceeds the limit {limit}");
    diagnostic.hint = Some(format!("limit is {limit}"));
    Diagnostics::one(diagnostic)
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

fn collect_next(
    prepared: &Prepared,
    now: jiff::Timestamp,
    count: usize,
    ctx: &EvalCtx<'_>,
) -> Result<(Vec<Occurrence>, Option<NoNextReason>), Diagnostics> {
    let mut occurrences = Vec::new();
    let mut cursor = now;
    let mut reason = None;
    for _ in 0..count {
        match next_with_reason(&prepared.schedule, cursor, ctx)? {
            Ok(occurrence) => {
                cursor = occurrence.instant;
                occurrences.push(occurrence);
            }
            Err(end) => {
                reason = Some(end);
                break;
            }
        }
    }
    Ok((occurrences, reason))
}

fn collect_prev(
    prepared: &Prepared,
    now: jiff::Timestamp,
    count: usize,
    ctx: &EvalCtx<'_>,
) -> Result<Vec<Occurrence>, Diagnostics> {
    let mut occurrences = Vec::new();
    let mut cursor = now;
    for _ in 0..count {
        match prev(&prepared.schedule, cursor, ctx)? {
            Some(occurrence) => {
                cursor = occurrence.instant;
                occurrences.push(occurrence);
            }
            None => break,
        }
    }
    Ok(occurrences)
}

fn is_truncated(
    prepared: &Prepared,
    now: jiff::Timestamp,
    count: usize,
    occurrences: &[Occurrence],
    ctx: &EvalCtx<'_>,
    direction: Direction,
) -> bool {
    if count == 0 || occurrences.len() != count {
        return false;
    }
    let cursor = occurrences
        .last()
        .map_or(now, |occurrence| occurrence.instant);
    match direction {
        Direction::Next => matches!(next_with_reason(&prepared.schedule, cursor, ctx), Ok(Ok(_))),
        Direction::Prev => matches!(prev(&prepared.schedule, cursor, ctx), Ok(Some(_))),
    }
}

fn never_text(
    direction: Direction,
    now: jiff::Timestamp,
    reason: Option<NoNextReason>,
) -> &'static str {
    match direction {
        Direction::Prev => {
            if now.as_second() <= 0 {
                "never fires: before the supported range"
            } else {
                "never fires"
            }
        }
        Direction::Next => match reason {
            Some(NoNextReason::EmptySet) | None => "never fires",
            Some(NoNextReason::SpanExhausted | NoNextReason::HorizonProof) => "never fires again",
        },
    }
}

struct TextView<'a> {
    prepared: &'a Prepared,
    common: &'a CommonOpts,
    occurrences: &'a [Occurrence],
    reason: Option<NoNextReason>,
    now: jiff::Timestamp,
    direction: Direction,
    count: usize,
}

fn render_text(view: &TextView<'_>, out: &mut dyn Write) {
    let prepared = view.prepared;
    let common = view.common;
    let occurrences = view.occurrences;
    let reason = view.reason;
    let now = view.now;
    let direction = view.direction;
    let count = view.count;
    let show_local = commands::show_local(prepared.zone.as_ref());
    for occurrence in occurrences {
        let _ = writeln!(out, "{}", commands::occurrence_text(occurrence, show_local));
    }
    let has_reason = reason.is_some() || direction == Direction::Prev;
    if occurrences.is_empty() && count > 0 && has_reason {
        let message = never_text(direction, now, reason);
        let _ = writeln!(out, "{message}");
        let evidence = match reason {
            Some(reason) => commands::evidence_for_reason(&prepared.schedule, reason, now),
            None => commands::evidence_period(now),
        };
        let _ = writeln!(
            out,
            "evidence: {}",
            commands::policy_evidence(common, &evidence)
        );
    }
}

fn render_json(
    prepared: &Prepared,
    ctx: &EvalCtx<'_>,
    occurrences: &[Occurrence],
    truncated: bool,
    out: &mut dyn Write,
) {
    if let Some(text) = commands::occurrences_json(
        commands::dialect_label(prepared.dialect),
        commands::runtime_label(prepared.runtime),
        ctx.zone().name(),
        ctx.row().id,
        occurrences,
        truncated,
    ) {
        let _ = writeln!(out, "{text}");
    }
}

struct Setup<'r> {
    prepared: Prepared,
    now: jiff::Timestamp,
    ctx: EvalCtx<'r>,
}

fn setup<'r>(
    args: &OccurrenceArgs,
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
    if args.count > limits.max_count {
        return Err(fail(
            &budget_error(args.count, limits.max_count),
            common,
            color,
            out,
            err,
        ));
    }
    let ctx = match commands::eval_ctx(&prepared.schedule, common, anchor, limits) {
        Ok(ctx) => ctx,
        Err(diagnostics) => return Err(fail(&diagnostics, common, color, out, err)),
    };
    if commands::needs_zone_warning(&prepared.schedule, ctx.zone_assumed()) {
        commands::report_assumed_zone(common.format, color, err);
    }
    Ok(Setup { prepared, now, ctx })
}

fn warning_window(
    now: jiff::Timestamp,
    occurrences: &[Occurrence],
    direction: Direction,
) -> (jiff::Timestamp, jiff::Timestamp) {
    match direction {
        Direction::Next => (
            now,
            occurrences
                .last()
                .map_or(now, |occurrence| occurrence.instant),
        ),
        Direction::Prev => (
            occurrences
                .last()
                .map_or(now, |occurrence| occurrence.instant),
            now,
        ),
    }
}

/// Run the `next` or `prev` command.
pub(crate) fn run(
    args: &OccurrenceArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    direction: Direction,
) -> Outcome {
    let Setup { prepared, now, ctx } = match setup(args, common, color, out, err) {
        Ok(setup) => setup,
        Err(outcome) => return outcome,
    };
    let count = usize::try_from(args.count).unwrap_or(usize::MAX);
    let (occurrences, reason) = match direction {
        Direction::Next => match collect_next(&prepared, now, count, &ctx) {
            Ok(result) => result,
            Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
        },
        Direction::Prev => match collect_prev(&prepared, now, count, &ctx) {
            Ok(occurrences) => (occurrences, None),
            Err(diagnostics) => return fail(&diagnostics, common, color, out, err),
        },
    };
    let (warn_from, warn_to) = warning_window(now, &occurrences, direction);
    let warnings = commands::engine_bug_warnings(&prepared.schedule, &ctx, warn_from, warn_to);
    if common.strict
        && let Some(diagnostics) = commands::strict_changeover_error(&warnings)
    {
        return fail(&diagnostics, common, color, out, err);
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
    commands::report_warnings(&warnings, common.format, color, err);
    let truncated = is_truncated(&prepared, now, count, &occurrences, &ctx, direction);
    match common.format {
        Format::Text => {
            let view = TextView {
                prepared: &prepared,
                common,
                occurrences: &occurrences,
                reason,
                now,
                direction,
                count,
            };
            render_text(&view, out);
        }
        Format::Json | Format::Sarif | Format::Github => {
            render_json(&prepared, &ctx, &occurrences, truncated, out);
        }
    }
    if occurrences.is_empty() && (direction == Direction::Prev || reason.is_some()) && count > 0 {
        Outcome::of(ExitClass::NeverFires)
    } else {
        Outcome::of(ExitClass::Ok)
    }
}
