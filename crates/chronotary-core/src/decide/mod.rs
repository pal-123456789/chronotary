//! Exact decisions for cron schedules: Lemma P in UTC and UTC-day signatures for fixed offsets.

mod evidence;
mod fixed;
mod source;
mod utc;
mod witness;

pub use evidence::Evidence;
pub use witness::{Certification, Witness};

use jiff::Timestamp;

use crate::cal::DaySetCache;
use crate::certify::Certifier;
use crate::error::{CoreError, Diagnostic, Diagnostics, ErrorCode, Side};
use crate::ir::{CalendarSpec, Schedule, SyntaxFlags, Trigger, YearSpec};
use crate::limits::Limits;
use crate::tz::ZoneSpec;

use fixed::decide_fixed;
use source::Relation;
use utc::{decide_product, first_firing};
use witness::{effective_zone, make_witness};

/// The bounded search budget, in day steps; a buggy loop aborts with E120.
pub(crate) const BUDGET_DAY_STEPS: u64 = 10_000_000;
/// Largest fixed offset the UTC-day signature table covers: two days of shift.
const MAX_FIXED_OFFSET_SECONDS: u32 = 172_800;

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
    check_supported_pair(left, right)?;
    let from = from_seconds(ctx.from)?;
    let evidence = period_evidence(ctx.from);
    if is_anchored(left) || is_anchored(right) {
        return Ok(anchored_eq(left, right, evidence));
    }
    zone_offset(left)?;
    zone_offset(right)?;
    if same_identity(left, right) {
        return Ok(EqVerdict {
            equal: true,
            evidence,
            witness: None,
            notes: Vec::new(),
        });
    }
    let outcome = run_relation(left, right, from, Relation::Eq)?;
    let witness = match outcome.witness {
        Some(difference) => Some(make_witness(left, right, difference, ctx.certifier)?),
        None => None,
    };
    if !outcome.holds && witness.is_none() {
        return Err(invariant_diagnostic("a non-equal decision has no witness"));
    }
    Ok(EqVerdict {
        equal: outcome.holds,
        evidence,
        witness,
        notes: Vec::new(),
    })
}

/// Decide whether the left schedule fires only when the right one fires.
pub fn decide_subset(
    left: &Schedule,
    right: &Schedule,
    ctx: &DecideCtx<'_>,
) -> Result<SubsetVerdict, Diagnostics> {
    refuse_pair(left, right, ctx.anchor)?;
    check_supported_pair(left, right)?;
    let from = from_seconds(ctx.from)?;
    let evidence = period_evidence(ctx.from);
    if is_anchored(left) || is_anchored(right) {
        if left.trigger == right.trigger {
            return Ok(SubsetVerdict {
                subset: true,
                witness: None,
                evidence,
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
    zone_offset(left)?;
    zone_offset(right)?;
    if same_identity(left, right) {
        return Ok(SubsetVerdict {
            subset: true,
            witness: None,
            evidence,
            notes: Vec::new(),
        });
    }
    let outcome = run_relation(left, right, from, Relation::Subset)?;
    let witness = match outcome.witness {
        Some(difference) => Some(make_witness(left, right, difference, ctx.certifier)?),
        None => None,
    };
    if !outcome.holds && witness.is_none() {
        return Err(invariant_diagnostic("a non-subset decision has no witness"));
    }
    Ok(SubsetVerdict {
        subset: outcome.holds,
        witness,
        evidence,
        notes: Vec::new(),
    })
}

/// Decide whether two schedules ever fire at the same instant.
pub fn decide_overlap(
    left: &Schedule,
    right: &Schedule,
    ctx: &DecideCtx<'_>,
) -> Result<OverlapVerdict, Diagnostics> {
    refuse_pair(left, right, ctx.anchor)?;
    check_supported_pair(left, right)?;
    let from = from_seconds(ctx.from)?;
    let evidence = period_evidence(ctx.from);
    if is_anchored(left) || is_anchored(right) {
        return Ok(OverlapVerdict {
            overlap: false,
            first_common: None,
            evidence: anchored_evidence(),
            notes: Vec::new(),
        });
    }
    let outcome = run_relation(left, right, from, Relation::Overlap)?;
    let first_common = match outcome.witness {
        Some(difference) => Some(make_witness(left, right, difference, ctx.certifier)?),
        None => None,
    };
    if outcome.holds && first_common.is_none() {
        return Err(invariant_diagnostic("an overlap has no common instant"));
    }
    Ok(OverlapVerdict {
        overlap: outcome.holds,
        first_common,
        evidence,
        notes: Vec::new(),
    })
}

/// Decide whether a schedule ever fires at or after the domain start.
pub fn decide_never(schedule: &Schedule, ctx: &DecideCtx<'_>) -> Result<NeverVerdict, Diagnostics> {
    check_refusal(schedule, ctx.anchor, None, true)?;
    check_supported(schedule, None)?;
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
        Trigger::Calendar(calendar) => {
            let offset = zone_offset(schedule)?;
            let mut state = DecideState::new();
            let first = first_firing(calendar, offset, from, &mut state.dayset_cache)
                .map_err(core_failure)?
                .map(timestamp)
                .transpose()?;
            Ok(NeverVerdict {
                never: first.is_none(),
                evidence,
                first,
            })
        }
        Trigger::Reboot | Trigger::Once { .. } => {
            Err(invariant_diagnostic("an unsupported trigger reached never"))
        }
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

fn run_relation(
    left: &Schedule,
    right: &Schedule,
    from: i64,
    relation: Relation,
) -> Result<source::Outcome, Diagnostics> {
    let left_offset = zone_offset(left)?;
    let right_offset = zone_offset(right)?;
    let left_calendar = calendar_of(left)?;
    let right_calendar = calendar_of(right)?;
    let mut state = DecideState::new();
    if left_offset == right_offset {
        decide_product(
            left_calendar,
            right_calendar,
            left_offset,
            relation,
            from,
            &mut state,
        )
    } else {
        decide_fixed(
            left_calendar,
            right_calendar,
            left_offset,
            right_offset,
            relation,
            from,
            &mut state,
        )
    }
    .map_err(core_failure)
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

fn check_supported_pair(left: &Schedule, right: &Schedule) -> Result<(), Diagnostics> {
    check_supported(left, Some(Side::Left))?;
    check_supported(right, Some(Side::Right))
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

fn check_supported(schedule: &Schedule, side: Option<Side>) -> Result<(), Diagnostics> {
    let bounded = match &schedule.trigger {
        Trigger::Calendar(calendar) => {
            matches!(calendar.years, YearSpec::Set(_)) || year_bounded_runtime(schedule)
        }
        Trigger::Once { .. } => true,
        Trigger::Reboot | Trigger::Anchored { .. } => false,
    };
    if bounded {
        let diagnostic = with_source(
            Diagnostic::new(ErrorCode::DialectNotEnabled),
            schedule,
            side,
        );
        return Err(Diagnostics::one(diagnostic));
    }
    Ok(())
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

fn same_identity(left: &Schedule, right: &Schedule) -> bool {
    left.trigger == right.trigger
        && effective_zone(left) == effective_zone(right)
        && star_flags(&left.flags) == star_flags(&right.flags)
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

fn zone_offset(schedule: &Schedule) -> Result<i32, Diagnostics> {
    match &schedule.zone {
        None | Some(ZoneSpec::Utc) => Ok(0),
        Some(ZoneSpec::Fixed { offset_seconds }) => {
            if offset_seconds.unsigned_abs() >= MAX_FIXED_OFFSET_SECONDS {
                Err(zone_unsupported())
            } else {
                Ok(*offset_seconds)
            }
        }
        Some(ZoneSpec::Iana(_)) => Err(zone_unsupported()),
    }
}

fn zone_unsupported() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ZoneFormUnsupported);
    diagnostic.message =
        "zone form is not supported: this build decides UTC and fixed offsets only".to_string();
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

    fn ctx(from: &str) -> DecideCtx<'static> {
        DecideCtx {
            from: ts(from),
            certifier: None,
            limits: Limits::default(),
            anchor: None,
        }
    }

    fn fixed_zone(offset_seconds: i32) -> ZoneSpec {
        ZoneSpec::Fixed { offset_seconds }
    }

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

    #[test]
    fn t_10_008_weekday_range_equals_weekday_names() {
        let left = schedule("0 0 1-7 * 1", None);
        let right = schedule("0 0 1-7 * MON", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

    #[test]
    fn t_10_010_daily_macro_equals_its_expansion() {
        let left = schedule("@daily", None);
        let right = schedule("0 0 * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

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

    #[test]
    fn t_10_012_never_or_with_monday_fires_on_the_first_february_monday() {
        let subject = schedule("0 0 30 2 1", None);
        let verdict = decide_never(&subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.never);
        assert_eq!(verdict.first, Some(ts("2027-02-01T00:00:00Z")));
    }

    #[test]
    fn t_10_017_subset_monday_is_inside_weekdays() {
        let left = schedule("0 9 * * 1", None);
        let right = schedule("0 9 * * 1-5", None);
        let verdict = decide_subset(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.subset);
        assert!(verdict.witness.is_none());
    }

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

    #[test]
    fn t_10_042_empty_versus_empty_is_equal() {
        let left = schedule("0 0 30 2 *", None);
        let right = schedule("0 0 31 4 *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
    }

    #[test]
    fn t_10_043_empty_versus_nonempty_uses_the_first_nonempty_firing() {
        let left = schedule("0 0 30 2 *", None);
        let right = schedule("0 0 * * *", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-19T00:00:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
    }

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

    #[test]
    fn t_10_039_a_passed_time_moves_the_witness_to_a_later_day() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1-6", None);
        let verdict = decide_eq(&left, &right, &ctx("2026-12-19T10:00:00Z")).expect("decision");
        assert!(!verdict.equal);
        let witness = verdict.witness.expect("witness");
        assert_eq!(witness.instant, ts("2026-12-26T09:00:00Z"));
        assert!(witness.instant >= ts("2026-12-19T10:00:00Z"));
    }

    #[test]
    fn t_10_005_fixed_offset_0545_matches_the_hourly_utc_schedule() {
        let left = schedule("15 * * * *", None);
        let right = schedule("0 * * * *", Some(fixed_zone(20_700)));
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
        assert!(verdict.witness.is_none());
    }

    #[test]
    fn t_10_005_two_sides_with_the_same_fixed_offset_use_the_product_path() {
        let left = schedule("0 9 * * *", Some(fixed_zone(19_800)));
        let right = schedule("0 9 * * *", Some(fixed_zone(19_800)));
        let verdict = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(verdict.equal);
    }

    #[test]
    fn t_10_016_fixed_offset_0545_has_no_common_minute_zero() {
        let left = schedule("0 * * * *", None);
        let right = schedule("0 * * * *", Some(fixed_zone(20_700)));
        let verdict =
            decide_overlap(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert!(!verdict.overlap);
        assert!(verdict.first_common.is_none());
    }

    #[test]
    fn t_10_041_swapping_the_sides_swaps_the_witness_flags() {
        let left = schedule("0 9 * * 1-5", None);
        let right = schedule("0 9 * * 1-6", None);
        let forward = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        let backward = decide_eq(&right, &left, &ctx("2026-12-18T18:00:00Z")).expect("decision");
        assert_eq!(forward.equal, backward.equal);
        let a = forward.witness.expect("witness");
        let b = backward.witness.expect("witness");
        assert_eq!(a.instant, b.instant);
        assert_eq!((a.left_fires, a.right_fires), (b.right_fires, b.left_fires));
    }

    #[test]
    fn t_10_040_a_schedule_is_equal_to_itself_without_a_witness() {
        for expr in ["* * * * *", "0 9 * * 1-5", "*/15 * * * *", "0 0 30 2 *"] {
            let subject = schedule(expr, None);
            let verdict =
                decide_eq(&subject, &subject, &ctx("2026-12-18T18:00:00Z")).expect("decision");
            assert!(verdict.equal, "{expr}");
            assert!(verdict.witness.is_none(), "{expr}");
        }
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
            anchor: None,
        };
        let error = decide_never(&schedule, &ctx).expect_err("pre-1970 is E111");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::InstantOutOfRange.into())
        );
    }

    #[test]
    fn a_zoned_schedule_is_refused_until_the_zoned_decider_exists() {
        let left = schedule(
            "0 9 * * *",
            Some(ZoneSpec::Iana("America/New_York".to_string())),
        );
        let right = schedule(
            "0 9 * * *",
            Some(ZoneSpec::Iana("America/New_York".to_string())),
        );
        let error = decide_eq(&left, &right, &ctx("2026-12-18T18:00:00Z"))
            .expect_err("zoned decisions are P-019");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::ZoneFormUnsupported.into())
        );
    }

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
            anchor: None,
        };
        let error = decide_eq(&left, &right, &ctx).expect_err("E900");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::InternalModelMismatch.into());
        assert!(diagnostic.message.contains("oracle right:"));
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
}
