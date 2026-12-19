//! Zoned decisions over `[from, 2200-01-01)` plus one 400-year period.

use crate::cal::{civil_from_days, days_from_civil, floor_div};
use crate::error::CoreError;
use crate::ir::{CalendarSpec, DstClass};
use crate::occur::EvalCtx;

use super::DecideState;
use super::source::{
    DaySource, Difference, Outcome, RdCell, Relation, ZonedSource, requires_seconds,
};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;
/// The first unix day of the Theorem 2 horizon (2200-01-01).
pub(crate) const H_UNIX_DAY: i64 = 84_006;
/// One Gregorian 400-year cycle in days.
pub(crate) const P_DAYS: i64 = 146_097;
/// The first unix day of the `checked` fallback window (2100-01-01).
const CHECKED_END_DAY: i64 = 47_482;

/// The result of a day-by-day scan.
pub(crate) struct ScanResult {
    /// Whether the relation holds and the first settling instant, when any.
    pub(crate) outcome: Outcome,
    /// The first uncited policy cell met, if any.
    pub(crate) rd: Option<RdCell>,
    /// The number of UTC days scanned.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "INVARIANT: the scan length is asserted by the Theorem 2 tests"
        )
    )]
    pub(crate) days_scanned: u64,
}

/// The result of a zoned decision, with its fast-path flag.
pub(crate) struct ZonedScan {
    /// The scan result.
    pub(crate) scan: ScanResult,
    /// Whether the constant-wall-set fast path decided the question.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "INVARIANT: the fast path is asserted by the Theorem 2 tests"
        )
    )]
    pub(crate) fast_path: bool,
}

/// Scan UTC days `[floor_div(from, 86400), u_end)` and compare both sources.
pub(crate) fn scan_sources(
    left: &mut dyn DaySource,
    right: &mut dyn DaySource,
    relation: Relation,
    from: i64,
    u_end: i64,
    state: &mut DecideState,
) -> Result<ScanResult, CoreError> {
    let u0 = floor_div(from, DAY_SECONDS);
    let resolution = left.resolution();
    if resolution != right.resolution() {
        return Err(CoreError::Invariant("mixed scan resolutions"));
    }
    let unit = resolution.unit();
    let low = from.saturating_sub(u0.saturating_mul(DAY_SECONDS));
    let mut days_scanned = 0u64;
    for unix_day in u0..u_end {
        state.charge(2)?;
        days_scanned = days_scanned.saturating_add(1);
        let left_day = left.day(unix_day)?;
        let right_day = right.day(unix_day)?;
        if left_day.unknown || right_day.unknown {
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
        if let Some((bit, left_fires, right_fires)) =
            left_day.bits.first_for(&right_day.bits, relation, low_bits)
        {
            let at = unix_day
                .checked_mul(DAY_SECONDS)
                .and_then(|base| base.checked_add(i64::from(bit).checked_mul(unit)?))
                .ok_or(CoreError::Invariant("witness instant out of range"))?;
            return Ok(ScanResult {
                outcome: Outcome {
                    holds: relation.seeks_meeting(),
                    witness: Some(Difference {
                        at,
                        left_fires,
                        right_fires,
                    }),
                },
                rd: left.rd_cell().or_else(|| right.rd_cell()),
                days_scanned,
            });
        }
    }
    Ok(ScanResult {
        outcome: Outcome {
            holds: !relation.seeks_meeting(),
            witness: None,
        },
        rd: left.rd_cell().or_else(|| right.rd_cell()),
        days_scanned,
    })
}

/// Decide `relation` for a zoned pair; `guard_ok` selects exact period or checked fallback.
#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: a zoned question carries both calendars, contexts, classes and the guard state"
)]
pub(crate) fn decide_zoned(
    left: &CalendarSpec,
    left_ctx: &EvalCtx<'_>,
    left_class: DstClass,
    right: &CalendarSpec,
    right_ctx: &EvalCtx<'_>,
    right_class: DstClass,
    relation: Relation,
    from: i64,
    guard_ok: bool,
    state: &mut DecideState,
) -> Result<ZonedScan, CoreError> {
    if relation != Relation::Overlap
        && fast_path_eligible(
            left,
            left_ctx,
            left_class,
            right,
            right_ctx,
            right_class,
            state,
        )
    {
        return Ok(ZonedScan {
            scan: ScanResult {
                outcome: Outcome {
                    holds: true,
                    witness: None,
                },
                rd: None,
                days_scanned: 0,
            },
            fast_path: true,
        });
    }
    let u0 = floor_div(from, DAY_SECONDS);
    let u_end = domain_end(u0, guard_ok);
    let force_seconds = requires_seconds(left, left_ctx, from, u_end)?
        || requires_seconds(right, right_ctx, from, u_end)?;
    let mut left_source = ZonedSource::new(
        left,
        left_ctx,
        left_class,
        from,
        u_end,
        force_seconds,
        state,
    )?;
    let mut right_source = ZonedSource::new(
        right,
        right_ctx,
        right_class,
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
    Ok(ZonedScan {
        scan,
        fast_path: false,
    })
}

fn domain_end(u0: i64, guard_ok: bool) -> i64 {
    if guard_ok {
        u0.max(H_UNIX_DAY).saturating_add(P_DAYS)
    } else {
        u0.max(CHECKED_END_DAY)
    }
}

fn fast_path_eligible(
    left: &CalendarSpec,
    left_ctx: &EvalCtx<'_>,
    left_class: DstClass,
    right: &CalendarSpec,
    right_ctx: &EvalCtx<'_>,
    right_class: DstClass,
    state: &mut DecideState,
) -> bool {
    left_ctx.zone().spec() == right_ctx.zone().spec()
        && left_ctx.row() == right_ctx.row()
        && left_class == right_class
        && !left_ctx.row().has_uncited_cells()
        && wall_sets_equal(left, right, state)
}

fn wall_sets_equal(left: &CalendarSpec, right: &CalendarSpec, state: &mut DecideState) -> bool {
    if left.seconds != right.seconds || left.minutes != right.minutes || left.hours != right.hours {
        return false;
    }
    let left_days = state.dayset_cache.get_or_build(&left.day, left.months);
    let right_days = state.dayset_cache.get_or_build(&right.day, right.months);
    left_days.as_ref() == right_days.as_ref()
}

/// The year of the domain start, used by the finite-span horizon note.
#[expect(
    dead_code,
    reason = "INVARIANT: the finite-span horizon note names the year of the domain start"
)]
pub(crate) fn from_year(from: i64) -> i32 {
    let day = floor_div(from, DAY_SECONDS);
    civil_from_days(day).0
}

/// The unix day of 2100-01-01, exposed for the checked fallback tests.
pub(crate) fn checked_end_day() -> i64 {
    let computed = days_from_civil(2100, 1, 1);
    debug_assert_eq!(computed, CHECKED_END_DAY);
    computed
}

/// The unix day of 2200-01-01, exposed for Theorem 2 tests.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "INVARIANT: the Theorem 2 horizon is asserted by the zoned tests"
    )
)]
pub(crate) fn horizon_day() -> i64 {
    let computed = days_from_civil(2200, 1, 1);
    debug_assert_eq!(computed, H_UNIX_DAY);
    computed
}
