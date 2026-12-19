//! Finite-span decisions for year fields and year-bounded runtimes.

use crate::cal::floor_div;
use crate::error::CoreError;
use crate::ir::{CalendarSpec, Schedule};
use crate::occur::EvalCtx;

use super::DecideState;
use super::source::{DaySource, Outcome, RdCell, Relation, SpanSource, requires_seconds};
use super::zoned::{H_UNIX_DAY, ScanResult, from_year, scan_sources};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;
/// The last year of the finite comparison domain.
const LAST_YEAR: u16 = 2199;

/// The result of a finite-span decision.
pub(crate) struct SpanScan {
    /// The day scan result.
    pub(crate) scan: ScanResult,
    /// Notes attached to the verdict, such as the horizon note.
    pub(crate) notes: Vec<String>,
}

/// The first firing of a finite-span schedule at or after `from`.
pub(crate) enum SpanFirst {
    /// The first firing, in unix seconds.
    At(i64),
    /// The schedule does not fire inside the span.
    None,
    /// A policy cell on the only possible firing day is uncited.
    Rd(RdCell),
}

/// Decide `relation` over the finite domain `[from, 2200-01-01)` for both sides.
pub(crate) fn decide_span(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    relation: Relation,
    from: i64,
    state: &mut DecideState,
) -> Result<SpanScan, CoreError> {
    let left_calendar = calendar(left)?;
    let right_calendar = calendar(right)?;
    let u0 = floor_div(from, DAY_SECONDS);
    let u_end = H_UNIX_DAY;
    if u0 >= u_end {
        return Ok(SpanScan {
            scan: ScanResult {
                outcome: Outcome {
                    holds: !relation.seeks_meeting(),
                    witness: None,
                },
                rd: None,
                days_scanned: 0,
            },
            notes: Vec::new(),
        });
    }
    let force_seconds = requires_seconds(left_calendar, left_ctx, from, u_end)?
        || requires_seconds(right_calendar, right_ctx, from, u_end)?;
    let mut left_source = SpanSource::new(
        left_calendar,
        left_ctx,
        left.flags.dst_class(),
        from,
        u_end,
        force_seconds,
        state,
    )?;
    let mut right_source = SpanSource::new(
        right_calendar,
        right_ctx,
        right.flags.dst_class(),
        from,
        u_end,
        force_seconds,
        state,
    )?;
    let scan = scan_sources(
        &mut left_source,
        &mut right_source,
        relation,
        from,
        u_end,
        state,
    )?;
    let mut notes = Vec::new();
    if scan.outcome.witness.is_none()
        && relation == Relation::Eq
        && super::is_bounded(left) != super::is_bounded(right)
    {
        // WHY: a question with a year field is asked up to the end of 2199; the note
        // tells the user the other schedule continues after that horizon.
        notes.push(format!(
            "equal on {}-{LAST_YEAR}; the other schedule continues after {LAST_YEAR}",
            from_year(from)
        ));
    }
    Ok(SpanScan { scan, notes })
}

/// Find the first firing of a finite-span schedule, or explain why there is none.
pub(crate) fn first_firing_span(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    from: i64,
    state: &mut DecideState,
) -> Result<SpanFirst, CoreError> {
    let calendar = calendar(schedule)?;
    let u0 = floor_div(from, DAY_SECONDS);
    let u_end = H_UNIX_DAY;
    if u0 >= u_end {
        return Ok(SpanFirst::None);
    }
    let force_seconds = requires_seconds(calendar, ctx, from, u_end)?;
    let mut source = SpanSource::new(
        calendar,
        ctx,
        schedule.flags.dst_class(),
        from,
        u_end,
        force_seconds,
        state,
    )?;
    let unit = source.resolution().unit();
    let low = from.saturating_sub(u0.saturating_mul(DAY_SECONDS));
    let mut rd = None;
    for unix_day in u0..u_end {
        state.charge(1)?;
        let day = source.day(unix_day)?;
        if day.unknown {
            if rd.is_none() {
                rd = source.rd_cell();
            }
            continue;
        }
        if day.bits.is_empty() {
            continue;
        }
        let low_bits = if unix_day == u0 {
            low.checked_add(unit.saturating_sub(1))
                .and_then(|value| value.checked_div(unit))
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(86_400)
        } else {
            0
        };
        if let Some(bit) = day.bits.first_at_or_after(low_bits) {
            let at = unix_day
                .checked_mul(DAY_SECONDS)
                .and_then(|base| base.checked_add(i64::from(bit).checked_mul(unit)?))
                .ok_or(CoreError::Invariant("span firing out of range"))?;
            return Ok(SpanFirst::At(at));
        }
    }
    Ok(match rd {
        Some(cell) => SpanFirst::Rd(cell),
        None => SpanFirst::None,
    })
}

fn calendar(schedule: &Schedule) -> Result<&CalendarSpec, CoreError> {
    match &schedule.trigger {
        crate::ir::Trigger::Calendar(calendar) => Ok(calendar),
        crate::ir::Trigger::Reboot
        | crate::ir::Trigger::Anchored { .. }
        | crate::ir::Trigger::Once { .. } => Err(CoreError::Invariant(
            "a non-calendar trigger reached the span path",
        )),
    }
}
