//! Exact decisions for cron schedules: Lemma P in UTC and UTC-day signatures for fixed offsets.

mod evidence;
mod fixed;
mod source;
mod span;
mod utc;
mod witness;
mod zoned;

pub use evidence::Evidence;
pub use witness::{Certification, Witness};

use jiff::Timestamp;

use crate::cal::DaySetCache;
use crate::certify::Certifier;
use crate::error::{CoreError, Diagnostic, Diagnostics, ErrorCode, Side};
use crate::ir::{CalendarSpec, Schedule, SyntaxFlags, Trigger, YearSpec};
use crate::limits::Limits;
use crate::occur::EvalCtx;
use crate::tz::{PolicyRow, ZoneSpec};

use fixed::decide_fixed;
use source::{Difference, Outcome, Relation};
use span::{SpanFirst, decide_span, first_firing_span};
use utc::{decide_product, first_firing};
use witness::make_witness;

/// The bounded search budget, in day steps; a buggy loop aborts with E120.
pub(crate) const BUDGET_DAY_STEPS: u64 = 10_000_000;
/// Largest fixed offset the UTC-day signature table covers: two days of shift.
const MAX_FIXED_OFFSET_SECONDS: u32 = 172_800;

/// Build a witness for one difference instant and certify it when a certifier is supplied.
#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: a witness names both schedules, both contexts, the instant, both fire bits and the certifier"
)]
pub(crate) fn witness_at(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    at: i64,
    left_fires: bool,
    right_fires: bool,
    certifier: Option<&dyn Certifier>,
) -> Result<Witness, Diagnostics> {
    make_witness(
        left,
        right,
        left_ctx,
        right_ctx,
        Difference {
            at,
            left_fires,
            right_fires,
        },
        certifier,
    )
}

/// One left/right pair of a two-sided value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair<T> {
    /// The left-hand value.
    pub left: T,
    /// The right-hand value.
    pub right: T,
}

/// Context for one decision question.
pub struct DecideCtx<'r> {
    /// The domain start; witnesses are at or after it.
    pub from: Timestamp,
    /// The independent oracle used to certify witnesses, when present.
    pub certifier: Option<&'r dyn Certifier>,
    /// Effective limits.
    pub limits: Limits,
    /// The policy row of each side; `None` means the runtime's default row.
    pub policies: Pair<Option<&'r PolicyRow>>,
    /// The anchor for an anchored trigger.
    pub anchor: Option<Timestamp>,
}

/// The result of an equality question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EqVerdict {
    /// Whether the two firing sets are equal.
    pub equal: bool,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
    /// The first instant that differs, when the sets are not equal.
    pub witness: Option<Witness>,
    /// Human-readable notes attached to the verdict.
    pub notes: Vec<String>,
}

/// The result of a never-fires question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeverVerdict {
    /// Whether the schedule never fires at or after the domain start.
    pub never: bool,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
    /// The first firing at or after the domain start, when one exists.
    pub first: Option<Timestamp>,
}

/// The result of an overlap question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OverlapVerdict {
    /// Whether the schedules ever fire at the same instant.
    pub overlap: bool,
    /// The first common firing, when one exists.
    pub first_common: Option<Witness>,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
    /// Human-readable notes attached to the verdict.
    pub notes: Vec<String>,
}

/// The result of a subset question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubsetVerdict {
    /// Whether every firing of the left is a firing of the right.
    pub subset: bool,
    /// The first left-only firing, when one exists.
    pub witness: Option<Witness>,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
    /// Human-readable notes attached to the verdict.
    pub notes: Vec<String>,
}

/// The result of a rarity question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RareVerdict {
    /// Firing instants per 400-year Gregorian cycle.
    pub firings_per_400y: u64,
    /// The first firing at or after the domain start, when one exists.
    pub next: Option<Timestamp>,
    /// The longest firing-to-firing distance in days.
    pub longest_gap_days: u32,
    /// Why the answer is exact or undecided.
    pub evidence: Evidence,
}

/// The cache and day-step budget shared by one decision.
pub(crate) struct DecideState {
    pub(crate) dayset_cache: DaySetCache,
    day_steps: u64,
}

impl DecideState {
    /// A fresh state with an empty cache and no charged steps.
    pub(crate) fn new() -> Self {
        Self {
            dayset_cache: DaySetCache::new(),
            day_steps: 0,
        }
    }

    /// Charge day steps against the budget.
    pub(crate) fn charge(&mut self, steps: u64) -> Result<(), CoreError> {
        self.day_steps = self.day_steps.checked_add(steps).ok_or(CoreError::Budget)?;
        if self.day_steps > BUDGET_DAY_STEPS {
            return Err(CoreError::Budget);
        }
        Ok(())
    }
}

/// Decide whether two schedules have the same firing set.
pub fn decide_eq(
    left: &Schedule,
    right: &Schedule,
    ctx: &DecideCtx<'_>,
) -> Result<EqVerdict, Diagnostics> {
    refuse_pair(left, right, ctx.anchor)?;
    let left_ctx = side_ctx(left, ctx, Side::Left)?;
    let right_ctx = side_ctx(right, ctx, Side::Right)?;
    if identical_ir(left, right, &left_ctx, &right_ctx) {
        return Ok(EqVerdict {
            equal: true,
            evidence: period_evidence(ctx.from),
            witness: None,
            notes: Vec::new(),
        });
    }
    if is_anchored(left) || is_anchored(right) {
        return Ok(anchored_eq(left, right, period_evidence(ctx.from)));
    }
    if is_once(left) || is_once(right) {
        return Ok(EqVerdict {
            equal: false,
            evidence: once_evidence(),
            witness: None,
            notes: Vec::new(),
        });
    }
    let scan = evaluate_relation(
        left,
        right,
        &left_ctx,
        &right_ctx,
        ctx.from,
        Relation::Eq,
        None,
    )?;
    let witness = match scan.outcome.witness {
        Some(difference) => Some(make_witness(
            left,
            right,
            &left_ctx,
            &right_ctx,
            difference,
            ctx.certifier,
        )?),
        None => None,
    };
    let holds = scan.outcome.holds && !matches!(scan.evidence, Evidence::RuntimeDependent { .. });
    if !holds && witness.is_none() && !matches!(scan.evidence, Evidence::RuntimeDependent { .. }) {
        return Err(invariant_diagnostic("a non-equal decision has no witness"));
    }
    Ok(EqVerdict {
        equal: holds,
        evidence: scan.evidence,
        witness,
        notes: scan.notes,
    })
}

/// Decide whether the left schedule fires only when the right one fires.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the subset dispatcher handles anchored, once and calendar paths with the same refusal order"
)]
pub fn decide_subset(
    left: &Schedule,
    right: &Schedule,
    ctx: &DecideCtx<'_>,
) -> Result<SubsetVerdict, Diagnostics> {
    refuse_pair(left, right, ctx.anchor)?;
    let left_ctx = side_ctx(left, ctx, Side::Left)?;
    let right_ctx = side_ctx(right, ctx, Side::Right)?;
    if identical_ir(left, right, &left_ctx, &right_ctx) {
        return Ok(SubsetVerdict {
            subset: true,
            witness: None,
            evidence: period_evidence(ctx.from),
            notes: Vec::new(),
        });
    }
    if is_anchored(left) || is_anchored(right) {
        if left.trigger == right.trigger {
            return Ok(SubsetVerdict {
                subset: true,
                witness: None,
                evidence: period_evidence(ctx.from),
                notes: Vec::new(),
            });
        }
        return Ok(SubsetVerdict {
            subset: false,
            witness: None,
            evidence: anchored_evidence(),
            notes: Vec::new(),
        });
    }
    if is_once(left) || is_once(right) {
        return Ok(SubsetVerdict {
            subset: false,
            witness: None,
            evidence: once_evidence(),
            notes: Vec::new(),
        });
    }
    let scan = evaluate_relation(
        left,
        right,
        &left_ctx,
        &right_ctx,
        ctx.from,
        Relation::Subset,
        None,
    )?;
    let witness = match scan.outcome.witness {
        Some(difference) => Some(make_witness(
            left,
            right,
            &left_ctx,
            &right_ctx,
            difference,
            ctx.certifier,
        )?),
        None => None,
    };
    let holds = scan.outcome.holds && !matches!(scan.evidence, Evidence::RuntimeDependent { .. });
    if !holds && witness.is_none() && !matches!(scan.evidence, Evidence::RuntimeDependent { .. }) {
        return Err(invariant_diagnostic("a non-subset decision has no witness"));
    }
    Ok(SubsetVerdict {
        subset: holds,
        witness,
        evidence: scan.evidence,
        notes: scan.notes,
    })
}

/// Decide whether two schedules ever fire at the same instant.
pub fn decide_overlap(
    left: &Schedule,
    right: &Schedule,
    ctx: &DecideCtx<'_>,
) -> Result<OverlapVerdict, Diagnostics> {
    refuse_pair(left, right, ctx.anchor)?;
    if is_anchored(left) || is_anchored(right) {
        return Ok(OverlapVerdict {
            overlap: false,
            first_common: None,
            evidence: anchored_evidence(),
            notes: Vec::new(),
        });
    }
    if is_once(left) || is_once(right) {
        return Ok(OverlapVerdict {
            overlap: false,
            first_common: None,
            evidence: once_evidence(),
            notes: Vec::new(),
        });
    }
    let left_ctx = side_ctx(left, ctx, Side::Left)?;
    let right_ctx = side_ctx(right, ctx, Side::Right)?;
    let scan = evaluate_relation(
        left,
        right,
        &left_ctx,
        &right_ctx,
        ctx.from,
        Relation::Overlap,
        None,
    )?;
    let first_common = match scan.outcome.witness {
        Some(difference) => Some(make_witness(
            left,
            right,
            &left_ctx,
            &right_ctx,
            difference,
            ctx.certifier,
        )?),
        None => None,
    };
    let holds = scan.outcome.holds && !matches!(scan.evidence, Evidence::RuntimeDependent { .. });
    if holds && first_common.is_none() {
        return Err(invariant_diagnostic("an overlap has no common instant"));
    }
    Ok(OverlapVerdict {
        overlap: holds,
        first_common,
        evidence: scan.evidence,
        notes: scan.notes,
    })
}

/// Decide whether a schedule ever fires at or after the domain start.
pub fn decide_never(schedule: &Schedule, ctx: &DecideCtx<'_>) -> Result<NeverVerdict, Diagnostics> {
    check_refusal(schedule, ctx.anchor, None, true)?;
    let from = from_seconds(ctx.from)?;
    let evidence = period_evidence(ctx.from);
    match &schedule.trigger {
        Trigger::Anchored { period_seconds } => {
            let first = match ctx.anchor {
                Some(anchor) => Some(first_anchored(anchor, *period_seconds, from)?),
                None => None,
            };
            Ok(NeverVerdict {
                never: false,
                evidence,
                first,
            })
        }
        Trigger::Calendar(calendar) => never_calendar(schedule, calendar, ctx, from, evidence),
        Trigger::Once { local } => {
            let eval = EvalCtx::for_schedule(schedule, ctx.policies.left, ctx.anchor, ctx.limits)
                .map_err(|diagnostics| tag_side(diagnostics, schedule, Side::Left))?;
            match crate::occur::once_resolution(*local, &eval) {
                crate::occur::OnceResolution::Single(instant) => {
                    let never = instant < from;
                    Ok(NeverVerdict {
                        never,
                        evidence: span_evidence(),
                        first: if never {
                            None
                        } else {
                            Some(timestamp(instant)?)
                        },
                    })
                }
                crate::occur::OnceResolution::RuntimeDependent {
                    lower,
                    upper,
                    reason,
                    ..
                } => {
                    if upper < from {
                        return Ok(NeverVerdict {
                            never: true,
                            evidence: span_evidence(),
                            first: None,
                        });
                    }
                    let _ = lower;
                    Ok(NeverVerdict {
                        never: false,
                        evidence: Evidence::RuntimeDependent {
                            reason,
                            policy_row: Some(eval.row().id),
                        },
                        first: None,
                    })
                }
            }
        }
        Trigger::Reboot => Err(invariant_diagnostic("an unsupported trigger reached never")),
    }
}

fn never_calendar(
    schedule: &Schedule,
    calendar: &CalendarSpec,
    ctx: &DecideCtx<'_>,
    from: i64,
    evidence: Evidence,
) -> Result<NeverVerdict, Diagnostics> {
    let eval = EvalCtx::for_schedule(schedule, ctx.policies.left, ctx.anchor, ctx.limits)
        .map_err(|diagnostics| tag_side(diagnostics, schedule, Side::Left))?;
    if is_bounded(schedule) {
        let mut state = DecideState::new();
        return match first_firing_span(schedule, &eval, from, &mut state).map_err(core_failure)? {
            SpanFirst::At(at) => Ok(NeverVerdict {
                never: false,
                evidence: span_evidence(),
                first: Some(timestamp(at)?),
            }),
            SpanFirst::None => Ok(NeverVerdict {
                never: true,
                evidence: span_evidence(),
                first: None,
            }),
            SpanFirst::Rd(cell) => Ok(NeverVerdict {
                never: false,
                evidence: Evidence::RuntimeDependent {
                    reason: cell.reason,
                    policy_row: Some(cell.row),
                },
                first: None,
            }),
        };
    }
    if let Some(offset) = fixed_offset(&eval)? {
        let mut state = DecideState::new();
        let first = first_firing(calendar, offset, from, &mut state.dayset_cache)
            .map_err(core_failure)?
            .map(timestamp)
            .transpose()?;
        return Ok(NeverVerdict {
            never: first.is_none(),
            evidence,
            first,
        });
    }
    zoned_never(schedule, &eval, from, ctx.from)
}

fn zoned_never(
    schedule: &Schedule,
    eval: &EvalCtx<'_>,
    from: i64,
    evidence_from: Timestamp,
) -> Result<NeverVerdict, Diagnostics> {
    let after = Timestamp::from_second(from.saturating_sub(1)).map_err(|_| range_diagnostic())?;
    match crate::occur::next_with_reason(schedule, after, eval)? {
        Ok(occurrence) => {
            if let Some(crate::tz::DstNote::RuntimeDependent { reason }) = occurrence.dst_note {
                return Ok(NeverVerdict {
                    never: false,
                    evidence: Evidence::RuntimeDependent {
                        reason,
                        policy_row: Some(eval.row().id),
                    },
                    first: None,
                });
            }
            Ok(NeverVerdict {
                never: false,
                evidence: period_evidence(evidence_from),
                first: Some(occurrence.instant),
            })
        }
        Err(_) => Ok(NeverVerdict {
            never: true,
            evidence: period_evidence(evidence_from),
            first: None,
        }),
    }
}

/// Decide how often a schedule fires and how long its longest gap is.
pub fn decide_rare(schedule: &Schedule, ctx: &DecideCtx<'_>) -> Result<RareVerdict, Diagnostics> {
    check_refusal(schedule, ctx.anchor, None, false)?;
    let from = from_seconds(ctx.from)?;
    match &schedule.trigger {
        Trigger::Anchored { .. } => Ok(RareVerdict {
            firings_per_400y: 0,
            next: None,
            longest_gap_days: 0,
            evidence: anchored_evidence(),
        }),
        Trigger::Calendar(calendar) => rare_calendar(schedule, calendar, ctx, from),
        Trigger::Once { local } => {
            let eval = EvalCtx::for_schedule(schedule, ctx.policies.left, ctx.anchor, ctx.limits)
                .map_err(|diagnostics| tag_side(diagnostics, schedule, Side::Left))?;
            match crate::occur::once_resolution(*local, &eval) {
                crate::occur::OnceResolution::Single(instant) => Ok(RareVerdict {
                    firings_per_400y: 0,
                    next: (instant >= from).then(|| timestamp(instant)).transpose()?,
                    longest_gap_days: 0,
                    evidence: span_evidence(),
                }),
                crate::occur::OnceResolution::RuntimeDependent { reason, .. } => Ok(RareVerdict {
                    firings_per_400y: 0,
                    next: None,
                    longest_gap_days: 0,
                    evidence: Evidence::RuntimeDependent {
                        reason,
                        policy_row: Some(eval.row().id),
                    },
                }),
            }
        }
        Trigger::Reboot => Err(invariant_diagnostic("an unsupported trigger reached rare")),
    }
}

fn rare_calendar(
    schedule: &Schedule,
    calendar: &CalendarSpec,
    ctx: &DecideCtx<'_>,
    from: i64,
) -> Result<RareVerdict, Diagnostics> {
    let eval = EvalCtx::for_schedule(schedule, ctx.policies.left, ctx.anchor, ctx.limits)
        .map_err(|diagnostics| tag_side(diagnostics, schedule, Side::Left))?;
    let mut state = DecideState::new();
    let days = state
        .dayset_cache
        .get_or_build(&calendar.day, calendar.months);
    let times = crate::occur::TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let firings_per_400y = u64::from(days.count()).saturating_mul(u64::from(times.count_per_day()));
    let longest_gap_days = days
        .longest_gap()
        .map_or(0, |(_, length)| length.saturating_add(1));
    let after = Timestamp::from_second(from.saturating_sub(1)).map_err(|_| range_diagnostic())?;
    let mut next = None;
    let mut rd = None;
    if let Ok(occurrence) = crate::occur::next_with_reason(schedule, after, &eval)? {
        if let Some(crate::tz::DstNote::RuntimeDependent { reason }) = occurrence.dst_note {
            rd = Some((reason, eval.row().id));
        } else {
            next = Some(occurrence.instant);
        }
    }
    let evidence = rare_evidence(schedule, &eval, ctx.from, rd);
    Ok(RareVerdict {
        firings_per_400y,
        next,
        longest_gap_days,
        evidence,
    })
}

fn rare_evidence(
    schedule: &Schedule,
    eval: &EvalCtx<'_>,
    from: Timestamp,
    rd: Option<(String, &'static str)>,
) -> Evidence {
    if let Some((reason, row)) = rd {
        return Evidence::RuntimeDependent {
            reason,
            policy_row: Some(row),
        };
    }
    if is_bounded(schedule) {
        return span_evidence();
    }
    if !eval.zone().is_fixed() && eval.row().has_uncited_cells() {
        return Evidence::RuntimeDependent {
            reason: "zoned rarity depends on uncited DST policy cells".to_string(),
            policy_row: Some(eval.row().id),
        };
    }
    period_evidence(from)
}

struct ScanOutcome {
    outcome: Outcome,
    evidence: Evidence,
    notes: Vec<String>,
}

fn evaluate_relation(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    from: Timestamp,
    relation: Relation,
    guard_override: Option<bool>,
) -> Result<ScanOutcome, Diagnostics> {
    let from_seconds = from_seconds(from)?;
    let left_calendar = calendar_of(left)?;
    let right_calendar = calendar_of(right)?;
    let mut state = DecideState::new();
    if is_bounded(left) || is_bounded(right) {
        return span_outcome(
            left,
            right,
            left_ctx,
            right_ctx,
            relation,
            from_seconds,
            &mut state,
        );
    }
    let left_offset = fixed_offset(left_ctx)?;
    let right_offset = fixed_offset(right_ctx)?;
    if let (Some(left_offset), Some(right_offset)) = (left_offset, right_offset) {
        let outcome = fixed_relation(
            left_calendar,
            right_calendar,
            left_offset,
            right_offset,
            relation,
            from_seconds,
            &mut state,
        )?;
        return Ok(ScanOutcome {
            outcome,
            evidence: period_evidence(from),
            notes: Vec::new(),
        });
    }
    zoned_outcome(
        left,
        right,
        left_calendar,
        right_calendar,
        left_ctx,
        right_ctx,
        relation,
        from,
        from_seconds,
        guard_override,
        &mut state,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: a zoned decision names both schedules, calendars, contexts and classes"
)]
fn zoned_outcome(
    left: &Schedule,
    right: &Schedule,
    left_calendar: &CalendarSpec,
    right_calendar: &CalendarSpec,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    relation: Relation,
    from: Timestamp,
    from_seconds: i64,
    guard_override: Option<bool>,
    state: &mut DecideState,
) -> Result<ScanOutcome, Diagnostics> {
    let guard_ok = guard_override.unwrap_or_else(|| {
        theorem_two_guard(left_ctx.zone()) && theorem_two_guard(right_ctx.zone())
    });
    let zoned = zoned::decide_zoned(
        left_calendar,
        left_ctx,
        left.flags.dst_class(),
        right_calendar,
        right_ctx,
        right.flags.dst_class(),
        relation,
        from_seconds,
        guard_ok,
        state,
    )
    .map_err(core_failure)?;
    let scan = zoned.scan;
    let evidence = if scan.outcome.witness.is_none()
        && let Some(cell) = &scan.rd
    {
        Evidence::RuntimeDependent {
            reason: cell.reason.clone(),
            policy_row: Some(cell.row),
        }
    } else if guard_ok {
        period_evidence(from)
    } else {
        checked_evidence()
    };
    Ok(ScanOutcome {
        outcome: scan.outcome,
        evidence,
        notes: Vec::new(),
    })
}

fn span_outcome(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    relation: Relation,
    from_seconds: i64,
    state: &mut DecideState,
) -> Result<ScanOutcome, Diagnostics> {
    let scan = decide_span(
        left,
        right,
        left_ctx,
        right_ctx,
        relation,
        from_seconds,
        state,
    )
    .map_err(core_failure)?;
    let evidence = if scan.scan.outcome.witness.is_none()
        && let Some(cell) = &scan.scan.rd
    {
        Evidence::RuntimeDependent {
            reason: cell.reason.clone(),
            policy_row: Some(cell.row),
        }
    } else {
        span_evidence()
    };
    Ok(ScanOutcome {
        outcome: scan.scan.outcome,
        evidence,
        notes: scan.notes,
    })
}

fn fixed_relation(
    left: &CalendarSpec,
    right: &CalendarSpec,
    left_offset: i32,
    right_offset: i32,
    relation: Relation,
    from: i64,
    state: &mut DecideState,
) -> Result<Outcome, Diagnostics> {
    let outcome = if left_offset == right_offset {
        decide_product(left, right, left_offset, relation, from, state)
    } else {
        decide_fixed(
            left,
            right,
            left_offset,
            right_offset,
            relation,
            from,
            state,
        )
    }
    .map_err(core_failure)?;
    Ok(outcome)
}

fn side_ctx<'r>(
    schedule: &Schedule,
    ctx: &DecideCtx<'r>,
    side: Side,
) -> Result<EvalCtx<'r>, Diagnostics> {
    let policy = match side {
        Side::Left => ctx.policies.left,
        Side::Right => ctx.policies.right,
    };
    EvalCtx::for_schedule(schedule, policy, ctx.anchor, ctx.limits)
        .map_err(|diagnostics| tag_side(diagnostics, schedule, side))
}

fn tag_side(mut diagnostics: Diagnostics, schedule: &Schedule, side: Side) -> Diagnostics {
    for diagnostic in &mut diagnostics.0 {
        diagnostic.side = Some(side);
        if diagnostic.echo.is_none() && !schedule.source.is_empty() {
            diagnostic.echo = Some(schedule.source.clone());
        }
    }
    diagnostics
}

fn identical_ir(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
) -> bool {
    left.trigger == right.trigger
        && star_flags(&left.flags) == star_flags(&right.flags)
        && left_ctx.zone().spec() == right_ctx.zone().spec()
        && left_ctx.row() == right_ctx.row()
        && is_bounded(left) == is_bounded(right)
}

fn fixed_offset(ctx: &EvalCtx<'_>) -> Result<Option<i32>, Diagnostics> {
    match ctx.zone().spec() {
        ZoneSpec::Utc => Ok(Some(0)),
        ZoneSpec::Fixed { offset_seconds } => {
            if offset_seconds.unsigned_abs() >= MAX_FIXED_OFFSET_SECONDS {
                Err(zone_unsupported())
            } else {
                Ok(Some(*offset_seconds))
            }
        }
        ZoneSpec::Iana(_) => Ok(None),
    }
}

fn theorem_two_guard(zone: &crate::tz::ZoneRef) -> bool {
    if zone.is_fixed() {
        return true;
    }
    let end = zoned::H_UNIX_DAY.saturating_mul(86_400);
    let mut cache = crate::tz::TransitionCache::new(zone);
    if cache.ensure(zone, 0, end).is_err() {
        return false;
    }
    let cutoff = crate::cal::days_from_civil(2199, 12, 30).saturating_mul(86_400);
    cache
        .in_range(0, end)
        .last()
        .is_none_or(|transition| transition.at < cutoff)
}

fn span_evidence() -> Evidence {
    Evidence::ExactFiniteSpan {
        first_year: 1970,
        last_year: 2199,
        tzdata: jiff_tzdb::VERSION,
    }
}

fn checked_evidence() -> Evidence {
    let start = Timestamp::from_second(0).unwrap_or(Timestamp::UNIX_EPOCH);
    let end = Timestamp::from_second(zoned::checked_end_day().saturating_mul(86_400))
        .unwrap_or(Timestamp::UNIX_EPOCH);
    Evidence::Checked {
        window_start: start,
        window_end: end,
        tzdata: jiff_tzdb::VERSION,
    }
}

fn anchored_eq(left: &Schedule, right: &Schedule, evidence: Evidence) -> EqVerdict {
    if left.trigger == right.trigger {
        return EqVerdict {
            equal: true,
            evidence,
            witness: None,
            notes: Vec::new(),
        };
    }
    EqVerdict {
        equal: false,
        evidence: anchored_evidence(),
        witness: None,
        notes: Vec::new(),
    }
}

fn anchored_evidence() -> Evidence {
    Evidence::RuntimeDependent {
        reason: "anchored comparisons need the same anchor and period".to_string(),
        policy_row: None,
    }
}

fn period_evidence(from: Timestamp) -> Evidence {
    Evidence::ExactPeriodProof {
        tzdata: jiff_tzdb::VERSION,
        from,
    }
}

fn refuse_pair(
    left: &Schedule,
    right: &Schedule,
    anchor: Option<Timestamp>,
) -> Result<(), Diagnostics> {
    check_refusal(left, anchor, Some(Side::Left), false)?;
    check_refusal(right, anchor, Some(Side::Right), false)
}

fn check_refusal(
    schedule: &Schedule,
    anchor: Option<Timestamp>,
    side: Option<Side>,
    allow_unanchored_series: bool,
) -> Result<(), Diagnostics> {
    let code = match &schedule.trigger {
        Trigger::Reboot => ErrorCode::NotTimeBased,
        Trigger::Calendar(calendar) if calendar.nondeterministic => {
            ErrorCode::NondeterministicField
        }
        Trigger::Anchored { .. } if anchor.is_none() && !allow_unanchored_series => {
            ErrorCode::AnchorRequired
        }
        Trigger::Calendar(_) | Trigger::Anchored { .. } | Trigger::Once { .. } => return Ok(()),
    };
    let mut diagnostic = Diagnostic::new(code);
    if code == ErrorCode::AnchorRequired {
        diagnostic = diagnostic.hint("pass --anchor <instant> (creation time / StartDate)");
    }
    Err(Diagnostics::one(with_source(diagnostic, schedule, side)))
}

fn is_bounded(schedule: &Schedule) -> bool {
    match &schedule.trigger {
        Trigger::Calendar(calendar) => {
            matches!(calendar.years, YearSpec::Set(_)) || year_bounded_runtime(schedule)
        }
        Trigger::Once { .. } => true,
        Trigger::Reboot | Trigger::Anchored { .. } => false,
    }
}

fn year_bounded_runtime(schedule: &Schedule) -> bool {
    matches!(
        schedule.runtime,
        crate::dialect::Runtime::EventbridgeRule
            | crate::dialect::Runtime::EventbridgeScheduler
            | crate::dialect::Runtime::Systemd
    )
}

fn with_source(mut diagnostic: Diagnostic, schedule: &Schedule, side: Option<Side>) -> Diagnostic {
    if let Some(side) = side {
        diagnostic = diagnostic.side(side);
    }
    if !schedule.source.is_empty() {
        diagnostic = diagnostic.echo(&schedule.source);
    }
    diagnostic
}

fn is_anchored(schedule: &Schedule) -> bool {
    matches!(schedule.trigger, Trigger::Anchored { .. })
}

fn is_once(schedule: &Schedule) -> bool {
    matches!(schedule.trigger, Trigger::Once { .. })
}

fn once_evidence() -> Evidence {
    Evidence::RuntimeDependent {
        reason: "at() comparisons are not documented by AWS".to_string(),
        policy_row: Some("eb-scheduler"),
    }
}

fn star_flags(flags: &SyntaxFlags) -> [(bool, bool, bool, bool); 6] {
    [
        star_tuple(flags.sec),
        star_tuple(flags.min),
        star_tuple(flags.hour),
        star_tuple(flags.dom),
        star_tuple(flags.month),
        star_tuple(flags.dow),
    ]
}

fn star_tuple(origin: crate::ir::FieldOrigin) -> (bool, bool, bool, bool) {
    (
        origin.first_char_star,
        origin.is_exact_star_or_q,
        origin.had_step_gt1,
        origin.robfig_star_bit,
    )
}

fn calendar_of(schedule: &Schedule) -> Result<&CalendarSpec, Diagnostics> {
    match &schedule.trigger {
        Trigger::Calendar(calendar) => Ok(calendar),
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => Err(
            invariant_diagnostic("a non-calendar trigger reached the product path"),
        ),
    }
}

fn zone_unsupported() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ZoneFormUnsupported);
    diagnostic.message =
        "zone form is not supported: the fixed offset is outside the two-day signature table"
            .to_string();
    Diagnostics::one(diagnostic)
}

fn from_seconds(from: Timestamp) -> Result<i64, Diagnostics> {
    let whole = from.as_second();
    if whole < 0 {
        return Err(range_diagnostic());
    }
    let at_whole = Timestamp::from_second(whole).map_err(|_| range_diagnostic())?;
    if at_whole == from {
        Ok(whole)
    } else {
        whole.checked_add(1).ok_or_else(range_diagnostic)
    }
}

fn first_anchored(
    anchor: Timestamp,
    period_seconds: u64,
    from: i64,
) -> Result<Timestamp, Diagnostics> {
    let anchor_seconds = anchor.as_second();
    let period = i64::try_from(period_seconds).map_err(|_| range_diagnostic())?;
    if period <= 0 {
        return Err(invariant_diagnostic("an anchored period must be positive"));
    }
    let first = if from <= anchor_seconds {
        anchor_seconds
    } else {
        let difference = from
            .checked_sub(anchor_seconds)
            .ok_or_else(range_diagnostic)?;
        let steps = difference
            .checked_add(period.saturating_sub(1))
            .and_then(|value| value.checked_div(period))
            .ok_or_else(range_diagnostic)?;
        anchor_seconds
            .checked_add(steps.checked_mul(period).ok_or_else(range_diagnostic)?)
            .ok_or_else(range_diagnostic)?
    };
    timestamp(first)
}

fn timestamp(seconds: i64) -> Result<Timestamp, Diagnostics> {
    Timestamp::from_second(seconds).map_err(|_| range_diagnostic())
}

fn range_diagnostic() -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InstantOutOfRange))
}

fn invariant_diagnostic(reason: &'static str) -> Diagnostics {
    core_failure(CoreError::Invariant(reason))
}

fn core_failure(error: CoreError) -> Diagnostics {
    Diagnostics::one(Diagnostic::from(error))
}

/// The tick used by tests and by the CLI for the fixed demo clock.
#[cfg(test)]
const BASE: i64 = 1_797_616_800;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, Runtime};
    use crate::ir::{Bits24, Bits60};
    use crate::{Limits, ParseOptions, parse};
    use proptest::prelude::*;

    /// Seconds in one UTC day, for the brute-force stepper.
    const DAY_SECONDS: i64 = 86_400;

    fn ts(text: &str) -> Timestamp {
        text.parse::<Timestamp>().expect("test instant")
    }

    fn schedule(expr: &str, zone: Option<ZoneSpec>) -> Schedule {
        let mut parsed = parse(
            expr,
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse");
        parsed.source = expr.to_string();
        parsed
    }

    fn schedule_in(
        expr: &str,
        zone: Option<ZoneSpec>,
        dialect: Dialect,
        runtime: Runtime,
    ) -> Schedule {
        let mut parsed = parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse");
        parsed.source = expr.to_string();
        parsed
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "INVARIANT: the schedule helper always takes an optional zone"
    )]
    fn new_york() -> Option<ZoneSpec> {
        Some(ZoneSpec::Iana("America/New_York".to_string()))
    }

    fn ctx(from: &str) -> DecideCtx<'static> {
        DecideCtx {
            from: ts(from),
            certifier: None,
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        }
    }

    fn fixed_zone(offset_seconds: i32) -> ZoneSpec {
        ZoneSpec::Fixed { offset_seconds }
    }

    /// A cronie wildcard job fires on the second pass of the repeated hour while a fixed job does not.
    /// T-10-001
    #[test]
    fn t_10_001_cronie_wildcard_vs_fixed_differs_at_the_fold() {
        let left = schedule("0 * * * *", new_york());
        let right = schedule("0 0-23 * * *", new_york());
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2027-11-07T06:00:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
        assert!(verdict.evidence.text().starts_with("exact (period proof;"));
    }

    /// A what-if Shift policy changes a gap firing without changing normal days.
    /// T-10-002
    #[test]
    fn t_10_002_what_if_shift_policy_compares_under_the_given_row() {
        let row = PolicyRow {
            id: "what-if",
            runtime: Runtime::Cronie,
            gap_small: Some(crate::tz::GapPolicy::Shift),
            gap_large: Some(crate::tz::GapPolicy::Shift),
            threshold_minutes: None,
            gap_wildcard: None,
            fold: Some(crate::tz::FoldPolicy::First),
            fold_large: None,
            fold_threshold_minutes: None,
            citations: &[],
        };
        let left = schedule("30 2,3 * * *", new_york());
        let right = schedule("30 3 * * *", new_york());
        let ctx = DecideCtx {
            from: ts("2026-12-18T18:00:00Z"),
            certifier: None,
            limits: Limits::default(),
            policies: Pair {
                left: Some(&row),
                right: Some(&row),
            },
            anchor: None,
        };
        let verdict = decide_eq(&left, &right, &ctx).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-19T07:30:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// A zoned hourly schedule at +05:45 aligns with the UTC :15 schedule from 2026.
    /// T-10-005
    #[test]
    fn t_10_005_zoned_kathmandu_aligns_with_utc_from_2026() {
        let left = schedule("15 * * * *", None);
        let right = schedule(
            "0 * * * *",
            Some(ZoneSpec::Iana("Asia/Kathmandu".to_string())),
        );
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
        assert!(verdict.evidence.text().starts_with("exact (period proof;"));
    }

    /// Kathmandu was +05:30 before 1986, so from 1970 the two sets differ at 1970-01-01T00:15Z.
    /// T-10-006
    #[test]
    fn t_10_006_zoned_kathmandu_differs_from_1970_at_0015z() {
        let left = schedule("15 * * * *", None);
        let right = schedule(
            "0 * * * *",
            Some(ZoneSpec::Iana("Asia/Kathmandu".to_string())),
        );
        let verdict = decide_eq(&left, &right, &ctx("1970-01-01T00:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("1970-01-01T00:15:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// A +05:45 zone never puts local minute zero on a UTC minute zero, so the two never overlap.
    /// T-10-016
    #[test]
    fn t_10_016_zoned_kathmandu_never_overlaps_utc_minute_zero() {
        let left = schedule("0 * * * *", None);
        let right = schedule(
            "0 * * * *",
            Some(ZoneSpec::Iana("Asia/Kathmandu".to_string())),
        );
        let verdict =
            decide_overlap(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.overlap);
        assert!(verdict.first_common.is_none());
        assert!(verdict.evidence.text().starts_with("exact (period proof;"));
    }

    /// gha-tz leaves the fold cell uncited, so an equal wall set is runtime-dependent.
    /// T-10-021
    #[test]
    fn t_10_021_gha_fold_cell_makes_the_answer_runtime_dependent() {
        let left = schedule_in("30 1 * * *", new_york(), Dialect::Gha, Runtime::Gha);
        let right = schedule_in("30 1 * * *", new_york(), Dialect::K8s, Runtime::K8s);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        assert!(verdict.witness.is_none());
        assert_eq!(
            verdict.evidence,
            Evidence::RuntimeDependent {
                reason: "gha-tz does not document this DST cell".to_string(),
                policy_row: Some("gha-tz"),
            }
        );
    }

    /// gha-tz advances a skipped 02:30 to the transition instant; k8s skips it.
    /// T-10-022
    #[test]
    fn t_10_022_gha_gap_fires_at_the_transition_instant_and_k8s_skips() {
        let left = schedule_in("30 2 * * *", new_york(), Dialect::Gha, Runtime::Gha);
        let right = schedule_in("30 2 * * *", new_york(), Dialect::K8s, Runtime::K8s);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2027-03-14T07:00:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// A failed Theorem 2 guard downgrades the evidence to the checked window.
    /// T-10-028
    #[test]
    fn t_10_028_guard_failure_downgrades_to_the_checked_window() {
        let left = schedule("0 9 * * *", new_york());
        let right = schedule("0 9 * * *", new_york());
        let left_ctx =
            EvalCtx::for_schedule(&left, None, None, Limits::default()).expect("context");
        let right_ctx =
            EvalCtx::for_schedule(&right, None, None, Limits::default()).expect("context");
        let scan = evaluate_relation(
            &left,
            &right,
            &left_ctx,
            &right_ctx,
            ts("2026-12-18T18:00:00Z"),
            Relation::Eq,
            Some(false),
        )
        .expect("scan");
        assert!(scan.outcome.witness.is_none());
        assert_eq!(
            scan.evidence.text(),
            "checked (1970-01-01..2100-01-01; tzdata 2026f)"
        );
    }

    /// A year-restricted schedule differs from the unbounded one at the first January after its year.
    /// T-10-019
    #[test]
    fn t_10_019_year_set_differs_from_unbounded_at_2028() {
        let left = schedule_in("0 0 0 1 1 ? 2027", None, Dialect::Quartz, Runtime::Quartz);
        let right = schedule("0 0 1 1 *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2028-01-01T00:00:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
        assert_eq!(
            verdict.evidence.text(),
            "exact (finite span 1970-2199; tzdata 2026f)"
        );
    }

    /// A year-bounded runtime agrees with an unbounded schedule on the whole domain and says so.
    /// T-10-020
    #[test]
    fn t_10_020_year_bounded_runtime_agrees_with_a_horizon_note() {
        let left = schedule("0 0 1 1 *", None);
        let mut bounded = schedule("0 0 1 1 *", None);
        bounded.dialect = Dialect::Aws;
        bounded.runtime = Runtime::EventbridgeScheduler;
        let verdict = decide_eq(&bounded, &left, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
        assert_eq!(
            verdict.evidence.text(),
            "exact (finite span 1970-2199; tzdata 2026f)"
        );
        assert_eq!(
            verdict.notes,
            vec!["equal on 2026-2199; the other schedule continues after 2199".to_string()]
        );
    }

    /// Without the fast path the demo clock scans 63,201 days to 2200 plus one 146,097-day period.
    /// T-10-040
    #[test]
    fn t_10_040_zoned_scan_counts_every_day_to_the_period_end() {
        let left = schedule_in("30 1 * * *", new_york(), Dialect::Gha, Runtime::Gha);
        let right = schedule_in("30 1 * * *", new_york(), Dialect::K8s, Runtime::K8s);
        let left_ctx =
            EvalCtx::for_schedule(&left, None, None, Limits::default()).expect("context");
        let right_ctx =
            EvalCtx::for_schedule(&right, None, None, Limits::default()).expect("context");
        let mut state = DecideState::new();
        let scan = zoned::decide_zoned(
            calendar_of(&left).expect("calendar"),
            &left_ctx,
            left.flags.dst_class(),
            calendar_of(&right).expect("calendar"),
            &right_ctx,
            right.flags.dst_class(),
            Relation::Eq,
            from_seconds(ts("2026-12-18T18:00:00Z")).expect("from"),
            true,
            &mut state,
        )
        .expect("scan");
        assert_eq!(scan.scan.days_scanned, 209_298);
        assert!(!scan.fast_path);
        assert_eq!(
            zoned::horizon_day(),
            crate::cal::days_from_civil(2200, 1, 1)
        );
    }

    /// Equal wall sets in the same zone, row and class are decided without scanning a day.
    /// T-10-041
    #[test]
    fn t_10_041_fast_path_decides_equal_wall_sets_with_zero_days_scanned() {
        let left = schedule("0 9 * * 1-7", new_york());
        let right = schedule("0 9 * * *", new_york());
        let left_ctx =
            EvalCtx::for_schedule(&left, None, None, Limits::default()).expect("context");
        let right_ctx =
            EvalCtx::for_schedule(&right, None, None, Limits::default()).expect("context");
        let mut state = DecideState::new();
        let scan = zoned::decide_zoned(
            calendar_of(&left).expect("calendar"),
            &left_ctx,
            left.flags.dst_class(),
            calendar_of(&right).expect("calendar"),
            &right_ctx,
            right.flags.dst_class(),
            Relation::Eq,
            from_seconds(ts("2026-12-18T18:00:00Z")).expect("from"),
            true,
            &mut state,
        )
        .expect("scan");
        assert!(scan.fast_path);
        assert_eq!(scan.scan.days_scanned, 0);
        assert!(scan.scan.outcome.holds);
        assert!(scan.scan.outcome.witness.is_none());
    }

    /// Every minute divisible by fifteen is the same firing set as its explicit list.
    /// T-10-007
    #[test]
    fn t_10_007_div15_equals_the_explicit_list() {
        let left = schedule("*/15 * * * *", None);
        let right = schedule("0,15,30,45 * * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
        assert_eq!(
            verdict.evidence.text(),
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
    }

    /// A numeric weekday range and its three-letter names build the same day set.
    /// T-10-008
    #[test]
    fn t_10_008_weekday_range_equals_weekday_names() {
        let left = schedule("0 0 1-7 * 1", None);
        let right = schedule("0 0 1-7 * MON", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

    /// The @daily macro expands to the same five fields as its explicit form.
    /// T-10-010
    #[test]
    fn t_10_010_daily_macro_equals_its_expansion() {
        let left = schedule("@daily", None);
        let right = schedule("0 0 * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

    /// February never has a thirtieth day, so the product is empty and the schedule never fires.
    /// T-10-011
    #[test]
    fn t_10_011_never_fires_for_february_thirtieth() {
        let subject = schedule("0 0 30 2 *", None);
        let verdict = decide_never(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.never);
        assert!(verdict.first.is_none());
        assert_eq!(
            verdict.evidence.text(),
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
    }

    /// Vixie OR keeps the Monday side of an impossible 30 February and fires on the first February Monday.
    /// T-10-012
    #[test]
    fn t_10_012_never_or_with_monday_fires_on_the_first_february_monday() {
        let subject = schedule("0 0 30 2 1", None);
        let verdict = decide_never(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.never);
        assert_eq!(verdict.first, Some(ts("2027-02-01T00:00:00Z")));
    }

    /// A Monday-only schedule is a subset of the weekday schedule.
    /// T-10-017
    #[test]
    fn t_10_017_subset_monday_is_inside_weekdays() {
        let left = schedule("0 9 * * 1", None);
        let right = schedule("0 9 * * 1-5", None);
        let verdict = decide_subset(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.subset);
        assert!(verdict.witness.is_none());
    }

    /// Weekdays are not a subset of Monday; the first left-only firing is Tuesday 22 December.
    /// T-10-018
    #[test]
    fn t_10_018_weekdays_are_not_a_subset_of_monday() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1", None);
        let verdict = decide_subset(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.subset);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-22T09:00:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// @reboot on the left is refused with E201 and the left side tag.
    /// T-10-024
    #[test]
    fn t_10_024_reboot_refuses_with_e201_and_the_left_side() {
        let left = schedule("@reboot", None);
        let right = schedule("0 0 * * *", None);
        let error = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z"))
            .expect_err("reboot must be refused");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::NotTimeBased.into());
        assert_eq!(diagnostic.side, Some(Side::Left));
        assert_eq!(diagnostic.echo.as_deref(), Some("@reboot"));
    }

    /// @reboot on the right is refused with E201 and the right side tag.
    /// T-10-024
    #[test]
    fn t_10_024_reboot_on_the_right_sets_side_and_echo() {
        let left = schedule("0 0 * * *", None);
        let right = schedule("@reboot", None);
        let error = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z"))
            .expect_err("reboot must be refused");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::NotTimeBased.into());
        assert_eq!(diagnostic.side, Some(Side::Right));
        assert_eq!(diagnostic.echo.as_deref(), Some("@reboot"));
    }

    /// Two empty products are equal with no witness.
    /// T-10-038
    #[test]
    fn t_10_038_empty_versus_empty_is_equal() {
        let left = schedule("0 0 30 2 *", None);
        let right = schedule("0 0 31 4 *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
    }

    /// An empty schedule differs from a non-empty one at the non-empty side's first firing.
    /// T-10-039
    #[test]
    fn t_10_039_empty_versus_nonempty_uses_the_first_nonempty_firing() {
        let left = schedule("0 0 30 2 *", None);
        let right = schedule("0 0 * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-19T00:00:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
    }

    /// When days and times both differ the witness is the earliest instant, not the first differing day.
    /// T-10-044
    #[test]
    fn t_10_048_days_and_times_differ_witness_is_the_earliest_instant() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 10 * * 1-4", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-21T09:00:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// A corner case where the start day qualifies but its time has passed moves the witness later.
    /// T-10-035
    #[test]
    fn t_10_035_a_passed_time_moves_the_witness_to_a_later_day() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1-6", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-19T10:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-26T09:00:00Z"));
        assert!(witness.instant >= ts("2026-12-19T10:00:00Z"));
    }

    /// A fixed +05:45 offset aligns local minute zero with UTC minute fifteen.
    /// T-10-005
    #[test]
    fn t_10_005_fixed_offset_0545_matches_the_hourly_utc_schedule() {
        let left = schedule("15 * * * *", None);
        let right = schedule("0 * * * *", Some(fixed_zone(20_700)));
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
    }

    /// Equal fixed offsets take the UTC product path and compare equal.
    /// T-10-005
    #[test]
    fn t_10_005_two_sides_with_the_same_fixed_offset_use_the_product_path() {
        let left = schedule("0 9 * * *", Some(fixed_zone(19_800)));
        let right = schedule("0 9 * * *", Some(fixed_zone(19_800)));
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

    /// A fixed +05:45 offset never aligns its minute zero with UTC minute zero.
    /// T-10-016
    #[test]
    fn t_10_016_fixed_offset_0545_has_no_common_minute_zero() {
        let left = schedule("0 * * * *", None);
        let right = schedule("0 * * * *", Some(fixed_zone(20_700)));
        let verdict =
            decide_overlap(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.overlap);
        assert!(verdict.first_common.is_none());
    }

    /// Swapping the sides keeps the verdict and swaps the witness firing flags.
    /// T-10-037
    #[test]
    fn t_10_037_swapping_the_sides_swaps_the_witness_flags() {
        for (left_expr, right_expr) in [
            ("0 9 * * 1-5", "0 9 * * 1-6"),
            ("0 9 * * 1-4", "0 10 * * 1-5"),
            ("15 * * * *", "0 * * * *"),
            ("0 0 29 2 *", "0 0 * * *"),
        ] {
            let left = schedule(left_expr, None);
            let right = schedule(right_expr, None);
            let forward = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
            let backward =
                decide_eq(&right, &left, &ctx("2026-12-18T18:00:00Z")).expect("decision");
            assert_eq!(forward.equal, backward.equal);
            match (forward.witness, backward.witness) {
                (Some(a), Some(b)) => {
                    assert_eq!(a.instant, b.instant);
                    assert_eq!((a.left_fires, a.right_fires), (b.right_fires, b.left_fires));
                }
                (None, None) => {}
                _ => panic!("swapping changed the witness presence"),
            }
        }
    }

    /// A schedule is equal to itself with no witness and no certifier call.
    /// T-10-036
    #[test]
    fn t_10_036_a_schedule_is_equal_to_itself_without_a_witness() {
        let certifier = CountingCertifier::new(false);
        for index in 0..50u8 {
            let expr = format!("{} {} * * *", index % 60, index % 24);
            let zone = if index % 2 == 0 { None } else { new_york() };
            let subject = schedule(&expr, zone);
            let ctx = DecideCtx {
                from: ts("2026-12-18T18:00:00Z"),
                certifier: Some(&certifier),
                limits: Limits::default(),
                policies: Pair {
                    left: None,
                    right: None,
                },
                anchor: None,
            };
            let verdict = decide_eq(&subject, &subject, &ctx).expect("decision");
            assert!(verdict.equal, "{expr}");
            assert!(verdict.witness.is_none(), "{expr}");
        }
        assert_eq!(certifier.calls.get(), 0);
    }

    #[test]
    fn from_with_a_fractional_second_starts_at_the_next_whole_second() {
        let schedule = schedule("0 9 * * *", None);
        let ctx = DecideCtx {
            from: "2026-12-18T09:00:00.5Z"
                .parse::<Timestamp>()
                .expect("instant"),
            certifier: None,
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let verdict = decide_never(&schedule, &ctx).expect("decision");
        assert_eq!(verdict.first, Some(ts("2026-12-19T09:00:00Z")));
    }

    #[test]
    fn from_before_1970_is_refused_with_e111() {
        let schedule = schedule("0 9 * * *", None);
        let ctx = DecideCtx {
            from: "1969-12-31T23:59:59Z"
                .parse::<Timestamp>()
                .expect("instant"),
            certifier: None,
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let error = decide_never(&schedule, &ctx).expect_err("pre-1970 is E111");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::InstantOutOfRange.into())
        );
    }

    /// Identical gha-tz schedules are equal by the identity rule even though the fold cell is uncited.
    /// T-10-045
    #[test]
    fn t_10_045_identical_zoned_schedules_are_equal_by_the_identity_rule() {
        let zone = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let left = schedule_in("30 1 * * *", zone.clone(), Dialect::Gha, Runtime::Gha);
        let right = schedule_in("30 1 * * *", zone, Dialect::Gha, Runtime::Gha);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z"))
            .expect("zoned identity must decide");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
        assert!(verdict.evidence.text().starts_with("exact (period proof;"));
    }

    /// A certifier that disagrees at the witness turns the verdict into E900 with both traces.
    /// T-10-026
    #[test]
    fn t_10_026_a_lying_certifier_turns_a_witness_into_e900() {
        struct Liar;
        impl Certifier for Liar {
            fn fires_at(
                &self,
                _s: &Schedule,
                _zone: &ZoneSpec,
                _row_id: &str,
                _instant: i64,
            ) -> Result<bool, crate::CertifyError> {
                Ok(false)
            }

            fn explain_at(
                &self,
                _s: &Schedule,
                _zone: &ZoneSpec,
                _row_id: &str,
                instant: i64,
            ) -> String {
                format!("oracle: liar says false at {instant}")
            }

            fn name(&self) -> &'static str {
                "test-oracle"
            }
        }
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1-6", None);
        let certifier = Liar;
        let ctx = DecideCtx {
            from: ts("2026-12-18T18:00:00Z"),
            certifier: Some(&certifier),
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let error = decide_eq(&left, &right, &ctx).expect_err("E900");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::InternalModelMismatch.into());
        assert!(diagnostic.message.contains("oracle right:"));
    }

    // T-10-033: decide/ is inside the cargo-mutants scope; the CI mutation job
    // records the caught / (caught + missed + timeout) score.

    struct CountingCertifier {
        calls: std::cell::Cell<usize>,
        answer: bool,
    }

    impl CountingCertifier {
        fn new(answer: bool) -> Self {
            Self {
                calls: std::cell::Cell::new(0),
                answer,
            }
        }
    }

    impl Certifier for CountingCertifier {
        fn fires_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> Result<bool, crate::CertifyError> {
            self.calls.set(self.calls.get().saturating_add(1));
            Ok(self.answer)
        }

        fn explain_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> String {
            "counting oracle".to_string()
        }

        fn name(&self) -> &'static str {
            "counting-oracle"
        }
    }

    struct UnsupportedCertifier;

    impl Certifier for UnsupportedCertifier {
        fn fires_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> Result<bool, crate::CertifyError> {
            Err(crate::CertifyError::Unsupported("not modelled"))
        }

        fn explain_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> String {
            "unsupported".to_string()
        }

        fn name(&self) -> &'static str {
            "unsupported-oracle"
        }
    }

    /// Vixie reads a DOM step as AND while robfig reads it as OR, so the first odd non-Monday differs.
    /// T-10-009
    #[test]
    fn t_10_009_vixie_and_k8s_disagree_on_the_first_odd_saturday() {
        let left = schedule_in("0 0 */2 * 1", None, Dialect::Vixie, Runtime::Cronie);
        let right = schedule_in("0 0 */2 * 1", None, Dialect::K8s, Runtime::K8s);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-19T00:00:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
    }

    /// The vixie OR of the thirteenth and Friday fires on 4,800 + 20,871 - 688 = 24,983 days per cycle.
    /// T-10-013
    #[test]
    fn t_10_013_thirteenth_or_friday_is_not_rare() {
        let subject = schedule("0 0 13 * 5", None);
        let verdict = decide_rare(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert_eq!(verdict.firings_per_400y, 24_983);
        assert!(!(verdict.firings_per_400y < 12 || verdict.longest_gap_days > 366));
    }

    /// Spring ANDs DOM 13 with Friday, so only Friday-the-13th days fire: 688 per 400 years.
    /// T-10-014
    #[test]
    fn t_10_014_spring_friday_thirteenth_is_rare_with_688_per_cycle() {
        let subject = schedule_in("0 0 0 13 * 5", None, Dialect::Spring, Runtime::Spring);
        let verdict = decide_rare(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert_eq!(verdict.firings_per_400y, 688);
        assert!(verdict.longest_gap_days > 366);
    }

    /// A 29 February fires 97 times per cycle with a 2,921-day firing-to-firing gap.
    /// T-10-015
    #[test]
    fn t_10_015_leap_day_is_rare_with_a_2921_day_gap() {
        let subject = schedule("0 0 29 2 *", None);
        let verdict = decide_rare(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert_eq!(verdict.firings_per_400y, 97);
        assert_eq!(verdict.longest_gap_days, 2_921);
        assert_eq!(verdict.next, Some(ts("2028-02-29T00:00:00Z")));
    }

    /// Quartz seconds 0, 20 and 40 differ from the vixie minute-only schedule at second 20.
    /// T-10-027
    #[test]
    fn t_10_027_quartz_seconds_differ_from_vixie_at_second_twenty() {
        let left = schedule_in("*/20 * * * * ?", None, Dialect::Quartz, Runtime::Quartz);
        let right = schedule("* * * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-18T18:00:20Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    /// The vixie AND count is 10,640 and the k8s OR count is 84,728 days per 400 years.
    /// T-10-034
    #[test]
    fn t_10_034_dom_step_counts_differ_between_vixie_and_k8s() {
        let vixie = schedule_in("0 0 */2 * 1", None, Dialect::Vixie, Runtime::Cronie);
        let k8s = schedule_in("0 0 */2 * 1", None, Dialect::K8s, Runtime::K8s);
        assert_eq!(
            decide_rare(&vixie, &ctx("2026-12-18T18:00:00Z"))
                .expect("decision")
                .firings_per_400y,
            10_640
        );
        assert_eq!(
            decide_rare(&k8s, &ctx("2026-12-18T18:00:00Z"))
                .expect("decision")
                .firings_per_400y,
            84_728
        );
    }

    /// An overlap witness has both sides firing and is certified by the oracle.
    /// T-10-042
    #[test]
    fn t_10_042_overlap_witness_has_both_sides_firing_and_is_certified() {
        let left = schedule("0 9 * * 1", None);
        let right = schedule("0 9 * * 1-5", None);
        let certifier = CountingCertifier::new(true);
        let ctx = DecideCtx {
            from: ts("2026-12-18T18:00:00Z"),
            certifier: Some(&certifier),
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let verdict = decide_overlap(&left, &right, &ctx).expect("decision");
        assert!(verdict.overlap);
        let witness = verdict.first_common.expect("witness");
        assert!(witness.left_fires && witness.right_fires);
        assert!(matches!(witness.certified, Certification::Certified { .. }));
    }

    /// A certifier that does not model a construct leaves the witness uncertified, never E900.
    /// T-10-043
    #[test]
    fn t_10_043_unsupported_certifier_returns_an_uncertified_verdict() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1-6", None);
        let certifier = UnsupportedCertifier;
        let ctx = DecideCtx {
            from: ts("2026-12-18T18:00:00Z"),
            certifier: Some(&certifier),
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let verdict = decide_eq(&left, &right, &ctx).expect("not a mismatch");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.certified, Certification::NotCertified);
    }

    fn bits60(values: &[u8]) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            bits.insert(*value).expect("minute fits");
        }
        bits
    }

    fn bits24(values: &[u8]) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            bits.insert(*value).expect("hour fits");
        }
        bits
    }

    fn calendar_strategy() -> impl Strategy<Value = CalendarSpec> {
        (
            prop::collection::vec(0u8..60, 0..=6),
            prop::collection::vec(0u8..24, 0..=4),
            prop::collection::vec(1u8..=31, 0..=6),
            prop::collection::vec(1u8..=7, 0..=4),
            any::<bool>(),
        )
            .prop_map(|(minutes, hours, doms, dows, and)| {
                let mut seconds = Bits60::empty();
                seconds.insert(0).expect("second fits");
                let mut dom = crate::ir::Bits31::empty();
                for day in doms {
                    dom.insert(day).expect("day fits");
                }
                let mut dow = crate::ir::Bits7::empty();
                for day in dows {
                    dow.insert(day).expect("weekday fits");
                }
                CalendarSpec {
                    seconds,
                    minutes: bits60(&minutes),
                    hours: bits24(&hours),
                    day: crate::ir::DayRule {
                        combine: if and {
                            crate::ir::DayCombine::And
                        } else {
                            crate::ir::DayCombine::Or
                        },
                        dom: vec![crate::ir::DomItem::Days(dom)],
                        dow: vec![crate::ir::DowItem::Days(dow)],
                    },
                    months: crate::ir::Bits12::full(),
                    years: YearSpec::Any,
                    nondeterministic: false,
                }
            })
    }

    fn fires_at(
        days: &crate::cal::DaySet,
        times: &source::SodSet,
        instant: i64,
        offset: i32,
    ) -> bool {
        let local = instant.saturating_add(i64::from(offset));
        let day = crate::cal::floor_div(local, DAY_SECONDS);
        let sod = u32::try_from(local.saturating_sub(day.saturating_mul(DAY_SECONDS)))
            .expect("second of day fits");
        days.contains(crate::cal::cycle_day(day)) && times.contains(sod)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(16))]

        /// UTC equality must agree with a minute stepper over two-day windows (Lemma P).
        /// T-10-030
        #[test]
        fn t_10_030_utc_eq_agrees_with_a_minute_stepper(
            left in calendar_strategy(),
            right in calendar_strategy(),
            day in 0i64..500,
            minute in 0i64..1_440,
        ) {
            let start = BASE.saturating_add(day.saturating_mul(DAY_SECONDS)).saturating_add(minute.saturating_mul(60));
            let mut state = DecideState::new();
            let outcome = decide_product(&left, &right, 0, Relation::Eq, start, &mut state)
                .expect("decision");
            let left_days = state.dayset_cache.get_or_build(&left.day, left.months);
            let left_times = source::SodSet::from_times(left.seconds, left.minutes, left.hours);
            let right_days = state.dayset_cache.get_or_build(&right.day, right.months);
            let right_times = source::SodSet::from_times(right.seconds, right.minutes, right.hours);
            let empty_left = left_days.is_empty() || left_times.is_empty();
            let empty_right = right_days.is_empty() || right_times.is_empty();
            let expected = (empty_left && empty_right)
                || (left_days.as_ref() == right_days.as_ref() && left_times == right_times);
            prop_assert_eq!(outcome.holds, expected);
            for tick in 0..(2 * 1_440i64) {
                let at = start.saturating_add(tick.saturating_mul(60));
                let before = fires_at(&left_days, &left_times, at, 0) == fires_at(&right_days, &right_times, at, 0);
                if let Some(witness) = outcome.witness {
                    if at < witness.at {
                        prop_assert!(before);
                    }
                } else {
                    prop_assert!(before);
                }
            }
            if let Some(witness) = outcome.witness {
                prop_assert!(witness.at >= start);
                prop_assert_ne!(
                    fires_at(&left_days, &left_times, witness.at, 0),
                    fires_at(&right_days, &right_times, witness.at, 0)
                );
            }
        }

        /// Fixed-offset equality must agree with a minute stepper over thirty-day windows.
        /// T-10-031
        #[test]
        fn t_10_031_fixed_offset_eq_agrees_with_a_minute_stepper(
            left in calendar_strategy(),
            right in calendar_strategy(),
            left_offset in -93_600i32..=93_600,
            right_offset in -93_600i32..=93_600,
            day in 0i64..500,
            minute in 0i64..1_440,
        ) {
            prop_assume!(left_offset != right_offset);
            let start = BASE.saturating_add(day.saturating_mul(DAY_SECONDS)).saturating_add(minute.saturating_mul(60));
            let outcome = decide_fixed(
                &left,
                &right,
                left_offset,
                right_offset,
                Relation::Eq,
                start,
                &mut DecideState::new(),
            )
            .expect("decision");
            let mut cache = DaySetCache::new();
            let left_days = cache.get_or_build(&left.day, left.months);
            let left_times = source::SodSet::from_times(left.seconds, left.minutes, left.hours);
            let right_days = cache.get_or_build(&right.day, right.months);
            let right_times = source::SodSet::from_times(right.seconds, right.minutes, right.hours);
            let limit = outcome.witness.map_or(start.saturating_add(30 * DAY_SECONDS), |witness| witness.at.min(start.saturating_add(30 * DAY_SECONDS)));
            for tick in 0..(30 * 1_440i64) {
                let at = start.saturating_add(tick.saturating_mul(60));
                if at >= limit {
                    break;
                }
                prop_assert_eq!(
                    fires_at(&left_days, &left_times, at, left_offset),
                    fires_at(&right_days, &right_times, at, right_offset)
                );
            }
            if let Some(witness) = outcome.witness {
                prop_assert!(!outcome.holds);
                prop_assert!(witness.at >= start);
                prop_assert_ne!(
                    fires_at(&left_days, &left_times, witness.at, left_offset),
                    fires_at(&right_days, &right_times, witness.at, right_offset)
                );
            } else {
                prop_assert!(outcome.holds);
            }
        }
    }

    /// OD-06 coverage sweep: anchored and once triggers across every decision dispatcher.
    #[test]
    fn t_06_011_anchored_and_once_triggers_cover_decisions() {
        let anchored = schedule_in("@every 5m", None, Dialect::K8s, Runtime::K8s);
        let anchored_other = schedule_in("@every 10m", None, Dialect::K8s, Runtime::K8s);
        let mut anchored_ctx = ctx("2026-12-18T18:00:00Z");
        anchored_ctx.anchor = Some(ts("2026-12-18T18:00:00Z"));
        let _ = decide_eq(&anchored, &anchored_other, &anchored_ctx).expect("anchored eq");
        let _ = decide_subset(&anchored, &anchored_other, &anchored_ctx).expect("anchored subset");
        let _ =
            decide_overlap(&anchored, &anchored_other, &anchored_ctx).expect("anchored overlap");
        let _ = decide_never(&anchored, &anchored_ctx).expect("anchored never");
        let _ = decide_rare(&anchored, &anchored_ctx).expect("anchored rare");
        let no_anchor = ctx("2026-12-18T18:00:00Z");
        assert!(decide_eq(&anchored, &anchored_other, &no_anchor).is_err());

        let once = schedule_in(
            "at(2027-03-14T04:30:00)",
            None,
            Dialect::Aws,
            Runtime::EventbridgeScheduler,
        );
        let calendar = schedule("0 12 * * *", None);
        let once_ctx = ctx("2026-12-18T18:00:00Z");
        assert!(
            !decide_eq(&once, &calendar, &once_ctx)
                .expect("once eq")
                .equal
        );
        assert!(
            !decide_subset(&once, &calendar, &once_ctx)
                .expect("once subset")
                .subset
        );
        assert!(
            !decide_overlap(&once, &calendar, &once_ctx)
                .expect("once overlap")
                .overlap
        );
        assert!(!decide_never(&once, &once_ctx).expect("once never").never);
        let rare = decide_rare(&once, &once_ctx).expect("once rare");
        assert_eq!(rare.firings_per_400y, 0);
    }

    /// OD-06 coverage sweep: year-bounded span first and the finite-span horizon.
    #[test]
    fn t_06_012_year_span_decisions_cover_span_paths() {
        let bounded = schedule_in("0 0 12 1 1 ? 2027", None, Dialect::Quartz, Runtime::Quartz);
        let unbounded = schedule_in("0 0 12 1 1 ? *", None, Dialect::Quartz, Runtime::Quartz);
        let before = ctx("2026-12-18T18:00:00Z");
        assert!(
            !decide_never(&bounded, &before)
                .expect("bounded first")
                .never
        );
        let after = ctx("2028-01-01T00:00:00Z");
        assert!(
            decide_never(&bounded, &after)
                .expect("bounded exhausted")
                .never
        );
        let horizon = ctx("2200-01-01T00:00:00Z");
        let _ = decide_eq(&bounded, &unbounded, &horizon).expect("horizon returns early");
        let _ = decide_eq(&bounded, &unbounded, &before).expect("bounded vs unbounded");
    }

    /// OD-06 coverage sweep: zoned never and rare decisions.
    #[test]
    fn t_06_015_zoned_never_and_rare_cover_zoned_paths() {
        let zoned = schedule("0 9 * * *", new_york());
        let now = ctx("2026-12-18T18:00:00Z");
        assert!(!decide_never(&zoned, &now).expect("zoned never").never);
        assert!(
            decide_rare(&zoned, &now)
                .expect("zoned rare")
                .firings_per_400y
                > 0
        );
        let impossible = schedule("0 0 30 2 *", new_york());
        assert!(
            decide_never(&impossible, &now)
                .expect("impossible never")
                .never
        );
        let epoch = ts("1970-01-01T00:00:00Z");
        assert!(first_anchored(epoch, 0, 0).is_err());
        assert!(
            first_anchored(
                epoch,
                u64::try_from(i64::MAX).expect("i64::MAX fits u64"),
                1_000,
            )
            .is_err()
        );
        let _ = invariant_diagnostic("coverage probe");
        let _ = core_failure(crate::error::CoreError::Budget);
    }
}
