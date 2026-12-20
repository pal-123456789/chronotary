//! Exact semantic difference of two calendar schedules (Lemma D).
//!
//! For product schedules `A = D_A x T_A` and `B = D_B x T_B` in UTC or one
//! shared fixed offset:
//!
//! `A \ B = ((D_A \ D_B) x T_A) | ((D_A & D_B) x (T_A \ T_B))`.
//!
//! Each piece is synthesised as a single target line only after that line is
//! re-parsed and its day set and time set are compared bit for bit.

use jiff::Timestamp;

use crate::cal::{CYCLE_DAYS, DaySet, civil_from_days, cycle_day, weekday_iso};
use crate::decide::{DecideCtx, Evidence, Witness, witness_at};
use crate::dialect::{Dialect, ParseOptions, parse};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::{CalendarSpec, Schedule, Trigger, YearSpec};
use crate::limits::Limits;
use crate::occur::{EvalCtx, SodSet, TimeSet};
use crate::synth::{Blocked, NoLine, find_line, time_rectangle};
use crate::tz::ZoneSpec;

/// How one difference piece was written back as a schedule, or why not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Synthesis {
    /// One target line whose day set and time set equal the piece.
    Expressed {
        /// The rendered target line.
        line: String,
        /// The target dialect of the line.
        dialect: Dialect,
    },
    /// No single line of the target dialect can express the piece.
    NotSingleLine {
        /// The target-scoped statement with its dates.
        scope: String,
    },
    /// The piece's times are not a product of hours, minutes and seconds.
    TimeNotProduct {
        /// Two firing instants and the missing corner of the rectangle.
        rect: [Witness; 3],
    },
}

/// One part of a semantic difference.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffPiece {
    /// Firings of this piece in one 400-year cycle.
    pub firings_per_400y: u64,
    /// How the piece was synthesised.
    pub synth: Synthesis,
}

/// The exact difference between two schedules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffVerdict {
    /// Instants where only the left schedule fires.
    pub left_only: Vec<DiffPiece>,
    /// Instants where only the right schedule fires.
    pub right_only: Vec<DiffPiece>,
    /// The first instant in either difference at or after the domain start.
    pub first: Option<Witness>,
    /// Why the answer is exact.
    pub evidence: Evidence,
}

/// One product piece as a day set and a time-of-day set.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PieceSets {
    pub(crate) days: DaySet,
    pub(crate) times: SodSet,
}

/// The shared fixed-offset algebra inputs.
struct Algebra {
    a_days: DaySet,
    a_times: SodSet,
    b_days: DaySet,
    b_times: SodSet,
    offset: i32,
    target: Dialect,
    local_from: i64,
}

fn e206() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::AlgebraZonedUnsupported);
    diagnostic.hint = Some(
        "diff works in UTC or one shared fixed offset; use `eq` for zoned schedules".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn e206_message(message: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::AlgebraZonedUnsupported);
    diagnostic.message = message.to_string();
    diagnostic.hint = Some(
        "diff works in UTC or one shared fixed offset; use `eq` for zoned schedules".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn invariant(why: &str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why))
}

fn fixed_offset(schedule: &Schedule) -> Result<i32, Diagnostics> {
    match &schedule.zone {
        None | Some(ZoneSpec::Utc) => Ok(0),
        Some(ZoneSpec::Fixed { offset_seconds }) => Ok(*offset_seconds),
        Some(ZoneSpec::Iana(_)) => Err(e206()),
    }
}

fn calendar(schedule: &Schedule) -> Result<&CalendarSpec, Diagnostics> {
    match &schedule.trigger {
        Trigger::Calendar(calendar) => {
            if !matches!(calendar.years, YearSpec::Any) {
                return Err(e206_message(
                    "diff supports only schedules without a year field",
                ));
            }
            if calendar.nondeterministic {
                return Err(e206_message("diff supports only deterministic schedules"));
            }
            Ok(calendar)
        }
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => {
            Err(e206_message("diff supports only calendar schedules"))
        }
    }
}

fn times_of(calendar: &CalendarSpec) -> SodSet {
    SodSet::from_times(&TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    })
}

fn algebra(
    a: &Schedule,
    b: &Schedule,
    to: Option<Dialect>,
    q: &DecideCtx<'_>,
) -> Result<Algebra, Diagnostics> {
    let left_offset = fixed_offset(a)?;
    let right_offset = fixed_offset(b)?;
    if left_offset != right_offset {
        return Err(e206());
    }
    let a_calendar = calendar(a)?;
    let b_calendar = calendar(b)?;
    let target = to.unwrap_or(b.dialect);
    if target == Dialect::Aws {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::DialectPairUnsupported,
        )));
    }
    let local_from = q
        .from
        .as_second()
        .checked_add(i64::from(left_offset))
        .ok_or_else(|| invariant("diff domain start is out of range"))?;
    Ok(Algebra {
        a_days: DaySet::build(&a_calendar.day, a_calendar.months),
        a_times: times_of(a_calendar),
        b_days: DaySet::build(&b_calendar.day, b_calendar.months),
        b_times: times_of(b_calendar),
        offset: left_offset,
        target,
        local_from,
    })
}

fn push_piece(pieces: &mut Vec<PieceSets>, days: DaySet, times: &SodSet) {
    if !days.is_empty() && !times.is_empty() {
        pieces.push(PieceSets {
            days,
            times: times.clone(),
        });
    }
}

impl Algebra {
    fn pieces(&self) -> (Vec<PieceSets>, Vec<PieceSets>) {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let common = self.a_days.and(&self.b_days);
        push_piece(&mut left, self.a_days.and_not(&self.b_days), &self.a_times);
        push_piece(
            &mut left,
            common.clone(),
            &self.a_times.and_not(&self.b_times),
        );
        push_piece(&mut right, self.b_days.and_not(&self.a_days), &self.b_times);
        push_piece(&mut right, common, &self.b_times.and_not(&self.a_times));
        (left, right)
    }
}

fn piece_firings(piece: &PieceSets) -> u64 {
    u64::from(piece.days.count()).saturating_mul(u64::from(piece.times.count()))
}

fn cyclic_delta(from: u32, to: u32) -> i64 {
    if to >= from {
        i64::from(to.saturating_sub(from))
    } else {
        i64::from(CYCLE_DAYS.saturating_sub(from)).saturating_add(i64::from(to))
    }
}

/// The first firing of one product at or after `local_from`, in local unix seconds.
fn first_local(piece: &PieceSets, local_from: i64) -> Option<i64> {
    if piece.days.is_empty() || piece.times.is_empty() {
        return None;
    }
    let start_day = local_from.div_euclid(86_400);
    let start_sod = u32::try_from(local_from.rem_euclid(86_400)).ok()?;
    let start_cycle = cycle_day(start_day);
    let first_cycle = piece.days.next_set_at_or_after(start_cycle)?;
    let mut delta = cyclic_delta(start_cycle, first_cycle);
    let sod = if delta == 0 {
        if let Some(sod) = piece.times.first_at_or_after(start_sod) {
            sod
        } else {
            let next_start = start_cycle.checked_add(1)?;
            let next = if next_start >= CYCLE_DAYS {
                piece.days.next_set_at_or_after(0)?
            } else {
                piece.days.next_set_at_or_after(next_start)?
            };
            delta = cyclic_delta(start_cycle, next);
            piece.times.first_at_or_after(0)?
        }
    } else {
        piece.times.first_at_or_after(0)?
    };
    start_day
        .checked_add(delta)?
        .checked_mul(86_400)?
        .checked_add(i64::from(sod))
}

fn weekday_name(weekday: u8) -> &'static str {
    match weekday {
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        6 => "Sat",
        _ => "Sun",
    }
}

fn date_text(unix_day: i64) -> String {
    let (year, month, day) = civil_from_days(unix_day);
    format!(
        "{} {year:04}-{month:02}-{day:02}",
        weekday_name(weekday_iso(unix_day))
    )
}

fn dialect_name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Vixie => "vixie",
        Dialect::Posix => "posix",
        Dialect::Gha => "gha",
        Dialect::K8s => "k8s",
        Dialect::Quartz => "quartz",
        Dialect::Aws => "aws",
        Dialect::Spring => "spring",
        Dialect::Systemd => "systemd",
    }
}

fn push_blocked(text: &mut String, atom: &str, blocked: &Blocked) {
    match blocked {
        Blocked::Adds(day) => {
            text.push_str("; ");
            text.push_str(atom);
            text.push_str(" would also run on ");
            text.push_str(&date_text(*day));
        }
        Blocked::Misses(day) => {
            text.push_str("; ");
            text.push_str(atom);
            text.push_str(" would miss ");
            text.push_str(&date_text(*day));
        }
    }
}

fn no_line_scope(no_line: &NoLine, dialect: Dialect) -> String {
    let mut text = format!("not expressible as a single {} line", dialect_name(dialect));
    match no_line {
        NoLine::Days { parts } => {
            for part in parts {
                if part.form == "cronie-and" {
                    let names: Vec<&str> = part
                        .blocked
                        .iter()
                        .map(|(atom, _)| atom.strip_prefix("with ").unwrap_or(atom.as_str()))
                        .collect();
                    let has_day_one = names.contains(&"day 1");
                    let has_sunday = names.contains(&"Sunday");
                    if names.len() == 2 && has_day_one && has_sunday {
                        text.push_str(": day 1 and Sunday are both missing");
                    } else {
                        for (atom, blocked) in &part.blocked {
                            push_blocked(&mut text, atom, blocked);
                        }
                    }
                } else {
                    text.push_str("; it runs on ");
                    text.push_str(&date_text(part.runs_on));
                    for (atom, blocked) in &part.blocked {
                        push_blocked(&mut text, atom, blocked);
                    }
                }
            }
        }
        NoLine::Times { .. } => {
            text.push_str(": its times are not a product of hours, minutes and seconds");
        }
    }
    text
}

fn verify_line(line: &str, target: Dialect, piece: &PieceSets) -> Result<(), Diagnostics> {
    let parsed = parse(
        line,
        &ParseOptions {
            dialect: target,
            runtime: Some(target.default_runtime()),
            zone: None,
            limits: Limits::default(),
        },
    )
    .map_err(|_| invariant("a synthesised diff line did not parse"))?;
    let Trigger::Calendar(calendar) = &parsed.trigger else {
        return Err(invariant(
            "a synthesised diff line is not a calendar schedule",
        ));
    };
    if !matches!(calendar.years, YearSpec::Any) {
        return Err(invariant("a synthesised diff line carries a year field"));
    }
    let days = DaySet::build(&calendar.day, calendar.months);
    if days.first_difference(&piece.days, 0).is_some() {
        return Err(invariant("a synthesised diff line has a different day set"));
    }
    if times_of(calendar) != piece.times {
        return Err(invariant(
            "a synthesised diff line has a different time set",
        ));
    }
    Ok(())
}

fn fires(days: &DaySet, times: &SodSet, offset: i32, utc: i64) -> bool {
    let local = utc.saturating_add(i64::from(offset));
    let day = local.div_euclid(86_400);
    let sod = u32::try_from(local.rem_euclid(86_400)).unwrap_or(0);
    days.contains(cycle_day(day)) && times.first_at_or_after(sod) == Some(sod)
}

fn witness_at_instant(
    instant: i64,
    left_fires: bool,
    right_fires: bool,
) -> Result<Witness, Diagnostics> {
    let instant =
        Timestamp::from_second(instant).map_err(|_| invariant("diff witness is out of range"))?;
    Ok(Witness {
        instant,
        left_fires,
        right_fires,
        certified: crate::decide::Certification::NotCertified,
    })
}

impl Algebra {
    fn rect_witnesses(&self, piece: &PieceSets) -> Result<[Witness; 3], Diagnostics> {
        let (a, b, missing) = time_rectangle(&piece.days, &piece.times, self.local_from)
            .ok_or_else(|| invariant("a non-product time piece has no rectangle"))?;
        let mut rect = Vec::with_capacity(3);
        for local in [a, b, missing] {
            let utc = local
                .checked_sub(i64::from(self.offset))
                .ok_or_else(|| invariant("a diff rectangle instant is out of range"))?;
            let left_fires = fires(&self.a_days, &self.a_times, self.offset, utc);
            let right_fires = fires(&self.b_days, &self.b_times, self.offset, utc);
            rect.push(witness_at_instant(utc, left_fires, right_fires)?);
        }
        match <[Witness; 3]>::try_from(rect) {
            Ok(array) => Ok(array),
            Err(_) => Err(invariant("a diff rectangle needs exactly three instants")),
        }
    }

    fn synthesize(&self, piece: &PieceSets) -> Result<Synthesis, Diagnostics> {
        if piece.times.as_product().is_none() {
            return Ok(Synthesis::TimeNotProduct {
                rect: self.rect_witnesses(piece)?,
            });
        }
        let runtime = self.target.default_runtime();
        match find_line(
            &piece.days,
            &piece.times,
            self.target,
            runtime,
            self.local_from,
        ) {
            Ok(line) => {
                verify_line(&line.text, self.target, piece)?;
                Ok(Synthesis::Expressed {
                    line: line.text,
                    dialect: self.target,
                })
            }
            Err(no_line) => Ok(Synthesis::NotSingleLine {
                scope: no_line_scope(&no_line, self.target),
            }),
        }
    }
}

/// Compute the exact difference of two product schedules.
pub fn diff(
    a: &Schedule,
    b: &Schedule,
    to: Option<Dialect>,
    q: &DecideCtx<'_>,
) -> Result<DiffVerdict, Diagnostics> {
    let algebra = algebra(a, b, to, q)?;
    let (left_sets, right_sets) = algebra.pieces();
    let mut left_only = Vec::new();
    for piece in &left_sets {
        left_only.push(DiffPiece {
            firings_per_400y: piece_firings(piece),
            synth: algebra.synthesize(piece)?,
        });
    }
    let mut right_only = Vec::new();
    for piece in &right_sets {
        right_only.push(DiffPiece {
            firings_per_400y: piece_firings(piece),
            synth: algebra.synthesize(piece)?,
        });
    }
    let mut best: Option<(i64, bool)> = None;
    for piece in &left_sets {
        if let Some(local) = first_local(piece, algebra.local_from)
            && let Some(at) = local.checked_sub(i64::from(algebra.offset))
            && best.is_none_or(|(current, _)| at < current)
        {
            best = Some((at, true));
        }
    }
    for piece in &right_sets {
        if let Some(local) = first_local(piece, algebra.local_from)
            && let Some(at) = local.checked_sub(i64::from(algebra.offset))
            && best.is_none_or(|(current, _)| at < current)
        {
            best = Some((at, false));
        }
    }
    let first = match best {
        Some((at, left_fires)) => {
            let left_ctx = EvalCtx::for_schedule(a, q.policies.left, q.anchor, q.limits)?;
            let right_ctx = EvalCtx::for_schedule(b, q.policies.right, q.anchor, q.limits)?;
            Some(witness_at(
                a,
                b,
                &left_ctx,
                &right_ctx,
                at,
                left_fires,
                !left_fires,
                q.certifier,
            )?)
        }
        None => None,
    };
    Ok(DiffVerdict {
        left_only,
        right_only,
        first,
        evidence: Evidence::ExactPeriodProof {
            tzdata: jiff_tzdb::VERSION,
            from: q.from,
        },
    })
}

// Test ids covered here: T-12-040 T-12-041 T-12-042 T-12-043 T-12-044 T-12-045 T-12-046.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::cal::CYCLE_ORIGIN_UNIX_DAY;
    use crate::decide::Pair;
    use crate::dialect::Runtime;
    use crate::limits::Limits;
    use crate::parse;
    use proptest::prelude::*;
    use proptest::strategy::ValueTree;

    const NOW: &str = "2026-12-18T18:00:00Z";

    fn demo_ctx() -> DecideCtx<'static> {
        DecideCtx {
            from: NOW.parse::<Timestamp>().expect("demo clock"),
            certifier: None,
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        }
    }

    fn schedule(expr: &str, dialect: Dialect, runtime: Runtime) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    fn vixie(expr: &str) -> Schedule {
        schedule(expr, Dialect::Vixie, Runtime::Cronie)
    }

    fn diff_verdict(left: &Schedule, right: &Schedule) -> DiffVerdict {
        diff(left, right, None, &demo_ctx()).expect("diff must answer")
    }

    /// EC-DEC-032 / T-12-042: the Quartz paste trap moves Sunday and Friday.
    #[test]
    fn t_12_042_diff_quartz_paste_trap_writes_sunday_and_friday() {
        let left = schedule("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz);
        let right = vixie("0 9 * * 1-5");
        let verdict = diff_verdict(&left, &right);
        assert_eq!(verdict.left_only.len(), 1);
        assert_eq!(verdict.right_only.len(), 1);
        assert_eq!(verdict.left_only[0].firings_per_400y, 20_871);
        assert_eq!(verdict.right_only[0].firings_per_400y, 20_871);
        assert_eq!(
            verdict.left_only[0].synth,
            Synthesis::Expressed {
                line: "0 9 * * 0".to_string(),
                dialect: Dialect::Vixie,
            }
        );
        assert_eq!(
            verdict.right_only[0].synth,
            Synthesis::Expressed {
                line: "0 9 * * 5".to_string(),
                dialect: Dialect::Vixie,
            }
        );
        let first = verdict.first.expect("a first difference");
        assert_eq!(first.instant.to_string(), "2026-12-20T09:00:00Z");
        assert!(first.left_fires);
        assert!(!first.right_fires);
        assert!(verdict.evidence.text().starts_with("exact (period proof;"));
    }

    /// EC-DEC-033 / T-12-043: a non-product time set carries its rectangle.
    #[test]
    fn t_12_043_diff_time_not_product_rectangle() {
        let left = vixie("0,30 9-10 * * *");
        let right = vixie("0 9 * * *");
        let verdict = diff_verdict(&left, &right);
        assert_eq!(verdict.right_only.len(), 0);
        assert_eq!(verdict.left_only.len(), 1);
        let piece = &verdict.left_only[0];
        assert_eq!(piece.firings_per_400y, 438_291);
        match &piece.synth {
            Synthesis::TimeNotProduct { rect } => {
                assert_eq!(rect[0].instant.to_string(), "2026-12-19T09:30:00Z");
                assert_eq!(rect[1].instant.to_string(), "2026-12-19T10:00:00Z");
                assert_eq!(rect[2].instant.to_string(), "2026-12-19T09:00:00Z");
                assert!(rect[0].left_fires && !rect[0].right_fires);
                assert!(rect[1].left_fires && !rect[1].right_fires);
                assert!(rect[2].left_fires && rect[2].right_fires);
            }
            other => panic!("expected TimeNotProduct, got {other:?}"),
        }
        assert_eq!(
            verdict.first.expect("first").instant.to_string(),
            "2026-12-19T09:30:00Z"
        );
    }

    /// EC-DEC-034 / T-12-044: a zoned side or two different fixed offsets is E206.
    #[test]
    fn t_12_044_diff_zoned_side_is_e206() {
        let left = parse(
            "0 9 * * *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: Some(ZoneSpec::Iana("America/New_York".to_string())),
                limits: Limits::default(),
            },
        )
        .expect("zoned expression parses");
        let right = vixie("0 9 * * *");
        let error = diff(&left, &right, None, &demo_ctx()).expect_err("zoned diff must refuse");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::AlgebraZonedUnsupported.into());
        assert_eq!(diagnostic.code.as_str(), "E206");
        assert_eq!(
            diagnostic.code.exit_class(),
            crate::error::ExitClass::Refused
        );
        let fixed_left = parse(
            "0 9 * * *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: Some(ZoneSpec::Fixed { offset_seconds: 0 }),
                limits: Limits::default(),
            },
        )
        .expect("fixed expression parses");
        let fixed_right = parse(
            "0 9 * * *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: Some(ZoneSpec::Fixed {
                    offset_seconds: 3_600,
                }),
                limits: Limits::default(),
            },
        )
        .expect("fixed expression parses");
        let error = diff(&fixed_left, &fixed_right, None, &demo_ctx())
            .expect_err("two fixed offsets must refuse");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code.as_str()),
            Some("E206")
        );
    }

    /// EC-DEC-035 / T-12-045: equal inputs have no pieces and no witness.
    #[test]
    fn t_12_045_diff_equal_inputs_have_no_pieces() {
        let left = vixie("0 9 * * 1-5");
        let right = vixie("0 9 * * 1-5");
        let verdict = diff_verdict(&left, &right);
        assert!(verdict.left_only.is_empty());
        assert!(verdict.right_only.is_empty());
        assert!(verdict.first.is_none());
        assert_eq!(
            verdict.evidence.text(),
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
    }

    /// EC-DEC-036 / T-12-046: the cronie AND line and the not-single-line scope.
    #[test]
    fn t_12_046_diff_cronie_and_line_and_not_single_line() {
        let left = vixie("0 0 1 * *");
        let right = vixie("0 0 * * 1");
        let verdict = diff_verdict(&left, &right);
        assert_eq!(verdict.left_only.len(), 1);
        assert_eq!(verdict.left_only[0].firings_per_400y, 4_116);
        assert_eq!(
            verdict.left_only[0].synth,
            Synthesis::Expressed {
                line: "0 0 */31 * 0,2-6".to_string(),
                dialect: Dialect::Vixie,
            }
        );
        assert_eq!(verdict.right_only.len(), 1);
        assert_eq!(verdict.right_only[0].firings_per_400y, 20_187);
        match &verdict.right_only[0].synth {
            Synthesis::NotSingleLine { scope } => {
                assert!(
                    scope.contains("day 1 and Sunday are both missing"),
                    "scope was {scope:?}"
                );
            }
            other => panic!("expected NotSingleLine, got {other:?}"),
        }
        let first = verdict.first.as_ref().expect("first");
        assert_eq!(first.instant.to_string(), "2026-12-21T00:00:00Z");
        assert!(!first.left_fires);
        assert!(first.right_fires);
        assert_eq!(
            verdict,
            diff_verdict(&left, &right),
            "diff must be deterministic"
        );
    }

    fn minute_choice() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec!["0", "30"])
    }

    fn hour_choice() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec!["9", "10"])
    }

    fn dom_choice() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec!["*", "1", "1-15", "*/2", "1,15"])
    }

    fn dow_choice() -> impl Strategy<Value = &'static str> {
        prop::sample::select(vec!["*", "1", "1-5", "0,6"])
    }

    fn vixie_expression() -> impl Strategy<Value = String> {
        (minute_choice(), hour_choice(), dom_choice(), dow_choice())
            .prop_map(|(minute, hour, dom, dow)| format!("{minute} {hour} {dom} * {dow}"))
    }

    fn oracle_day(bits: &[u64], index: usize) -> bool {
        bits.get(index / 64).is_some_and(|word| {
            word.checked_shr(u32::try_from(index % 64).unwrap_or(0))
                .unwrap_or(0)
                & 1
                == 1
        })
    }

    fn contains_time(times: &[u32], value: u32) -> bool {
        times.binary_search(&value).is_ok()
    }

    /// EC-DEC-037 / T-12-040: pieces plus the intersection equal the left set
    /// over the whole 400-year cycle, checked through the oracle's audit.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "INVARIANT: the property walks every cycle day and every time through the oracle audit in one test"
    )]
    fn t_12_040_diff_exact_set() {
        use chronotary_oracle::text::{ODialect, parse_text};
        use chronotary_oracle::{cycle_days, time_set};
        use proptest::test_runner::TestRunner;

        let mut runner = TestRunner::deterministic();
        let strategy = (vixie_expression(), vixie_expression());
        for _ in 0..8 {
            let (left_expr, right_expr) =
                strategy.new_tree(&mut runner).expect("strategy").current();
            let left = vixie(&left_expr);
            let right = vixie(&right_expr);
            let ctx = demo_ctx();
            let algebra = algebra(&left, &right, None, &ctx).expect("algebra");
            let (left_pieces, right_pieces) = algebra.pieces();
            let oracle_left = parse_text(ODialect::Cronie, &left_expr).expect("oracle parses left");
            let oracle_right =
                parse_text(ODialect::Cronie, &right_expr).expect("oracle parses right");
            let left_days = cycle_days(&oracle_left);
            let right_days = cycle_days(&oracle_right);
            let left_times = time_set(&oracle_left);
            let right_times = time_set(&oracle_right);
            let mut all_times: Vec<u32> = left_times
                .iter()
                .chain(right_times.iter())
                .copied()
                .collect();
            all_times.sort_unstable();
            all_times.dedup();
            let cycle = usize::try_from(CYCLE_DAYS).expect("cycle fits");
            let origin = usize::try_from(CYCLE_ORIGIN_UNIX_DAY).expect("origin fits");
            for day in 0..cycle {
                let oracle_index = origin.saturating_add(day).checked_rem(cycle).unwrap_or(0);
                let left_day = oracle_day(&left_days, oracle_index);
                let right_day = oracle_day(&right_days, oracle_index);
                let Ok(cycle_day) = u32::try_from(day) else {
                    continue;
                };
                for &time in &all_times {
                    let fires_left = left_day && contains_time(&left_times, time);
                    let fires_right = right_day && contains_time(&right_times, time);
                    let in_left_piece = left_pieces.iter().any(|piece| {
                        piece.days.contains(cycle_day)
                            && piece.times.first_at_or_after(time) == Some(time)
                    });
                    let in_right_piece = right_pieces.iter().any(|piece| {
                        piece.days.contains(cycle_day)
                            && piece.times.first_at_or_after(time) == Some(time)
                    });
                    assert_eq!(
                        in_left_piece,
                        fires_left && !fires_right,
                        "left piece membership differs for {left_expr:?} vs {right_expr:?} at cycle day {day} time {time}"
                    );
                    assert_eq!(
                        in_right_piece,
                        fires_right && !fires_left,
                        "right piece membership differs for {left_expr:?} vs {right_expr:?} at cycle day {day} time {time}"
                    );
                    assert_eq!(
                        in_left_piece || (fires_left && fires_right),
                        fires_left,
                        "left pieces plus intersection differ from the left set for {left_expr:?} vs {right_expr:?} at cycle day {day} time {time}"
                    );
                    assert_eq!(
                        in_right_piece || (fires_left && fires_right),
                        fires_right,
                        "right pieces plus intersection differ from the right set for {left_expr:?} vs {right_expr:?} at cycle day {day} time {time}"
                    );
                }
            }
        }
    }

    /// T-12-041: every Expressed line re-parses to the piece's day and time sets.
    #[test]
    fn t_12_041_diff_expressed_lines_reparse_to_the_piece() {
        use proptest::test_runner::TestRunner;

        let mut runner = TestRunner::deterministic();
        let strategy = (vixie_expression(), vixie_expression());
        let mut expressed = 0usize;
        for _ in 0..8 {
            let (left_expr, right_expr) =
                strategy.new_tree(&mut runner).expect("strategy").current();
            let left = vixie(&left_expr);
            let right = vixie(&right_expr);
            let ctx = demo_ctx();
            let algebra = algebra(&left, &right, None, &ctx).expect("algebra");
            let (left_pieces, right_pieces) = algebra.pieces();
            for piece in left_pieces.iter().chain(right_pieces.iter()) {
                let Synthesis::Expressed { line, dialect } =
                    algebra.synthesize(piece).expect("synthesis")
                else {
                    continue;
                };
                expressed = expressed.saturating_add(1);
                let parsed = parse(
                    &line,
                    &ParseOptions {
                        dialect,
                        runtime: Some(dialect.default_runtime()),
                        zone: None,
                        limits: Limits::default(),
                    },
                )
                .expect("an Expressed line parses");
                let Trigger::Calendar(calendar) = &parsed.trigger else {
                    panic!("an Expressed line is a calendar");
                };
                let days = DaySet::build(&calendar.day, calendar.months);
                assert_eq!(
                    days.first_difference(&piece.days, 0),
                    None,
                    "line {line:?} has a different day set"
                );
                assert!(
                    times_of(calendar) == piece.times,
                    "line {line:?} has a different time set"
                );
            }
        }
        assert!(expressed > 0, "the sample must express at least one piece");
    }
}
