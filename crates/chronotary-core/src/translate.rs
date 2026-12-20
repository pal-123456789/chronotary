//! Translate a schedule to another dialect by rendering, re-parsing and proving.
//!
//! A translation is printed only after `decide_eq` proved it equal to the source.

use std::collections::BTreeMap;

use crate::cal::{CYCLE_DAYS, DaySet, cycle_day};
use crate::decide::{DecideCtx, Evidence, Witness, decide_eq};
use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
use crate::error::{Diagnostic, Diagnostics, ErrorCode, Side};
use crate::ir::{
    Bits7, Bits12, Bits31, Bits60, CalendarSpec, DayCombine, DayRule, DomItem, DowItem,
    NearestWeekdayBase, RenderError, Schedule, Trigger, YearSpec, to_dialect_text,
};
use crate::occur::{SodSet, TimeSet};
use crate::synth::{NoLine, find_line};
use crate::tz::{ZoneSpec, lookup};

/// Why a translation was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalReason {
    /// The target dialect is not shipped (a STRETCH target).
    TargetNotEnabled,
    /// No single line in the target can express the set.
    NoLine(NoLine),
    /// The target has no syntax for a construct.
    Unsupported {
        /// The construct name, such as `L`, `W`, `#`, `seconds` or `years`.
        construct: String,
    },
    /// The target cannot express the IR's day-combine rule exactly.
    Inexpressible {
        /// A short stable reason.
        reason: String,
    },
    /// A rendered candidate was parsed and proved different from the source.
    NotEqual {
        /// Whether the text is the same and only the runtime behaviour differs.
        rows_differ: bool,
    },
}

/// The result of a translation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslateOutcome {
    /// A line that `decide_eq` proved equal to the source.
    Translated {
        /// The rendered target line.
        text: String,
        /// The evidence of the equality proof.
        evidence: Evidence,
        /// Notes about runtime quirks in the rendered line.
        notes: Vec<String>,
    },
    /// No proved translation exists; the witness is the first difference.
    Refused {
        /// Why no translation was produced.
        reason: RefusalReason,
        /// The first certified difference, when one exists.
        witness: Option<Witness>,
    },
}

/// One candidate schedule to render and prove.
pub(crate) struct Candidate {
    /// The schedule to render directly, when there is one.
    pub(crate) ir: Option<Schedule>,
    /// The already rendered text, when the candidate came from synthesis.
    pub(crate) text: Option<String>,
    /// Notes about the rendered line.
    pub(crate) notes: Vec<String>,
}

/// One tried candidate and why it did not prove the translation.
#[derive(Debug)]
pub(crate) enum Tried {
    /// The candidate was rendered, parsed and proved equal.
    Proved {
        /// The rendered text.
        text: String,
        /// The evidence of the equality proof.
        evidence: Evidence,
        /// Notes about the rendered line.
        notes: Vec<String>,
    },
    /// The candidate rendered and parsed, but the decider found a difference.
    NotEqual {
        /// The first difference.
        witness: Witness,
        /// Whether the text is identical and only the runtime behaviour differs.
        rows_differ: bool,
    },
    /// The decider could not decide for this candidate.
    RuntimeDependent,
    /// The target has no syntax for a construct.
    Unsupported {
        /// The construct name.
        construct: &'static str,
    },
    /// The target cannot express the day-combine rule.
    Inexpressible {
        /// A short stable reason.
        reason: &'static str,
    },
}

fn target_shipped(to: Dialect) -> bool {
    matches!(
        to,
        Dialect::Vixie
            | Dialect::Posix
            | Dialect::Gha
            | Dialect::K8s
            | Dialect::Quartz
            | Dialect::Systemd
            | Dialect::Spring
    )
}

fn source_zone(schedule: &Schedule) -> ZoneSpec {
    schedule.zone.clone().unwrap_or(ZoneSpec::Utc)
}

fn target_zone(schedule: &Schedule, to: Dialect, to_zone: Option<&ZoneSpec>) -> ZoneSpec {
    match to_zone {
        Some(zone) => zone.clone(),
        None if to == Dialect::Gha => ZoneSpec::Utc,
        None => source_zone(schedule),
    }
}

/// The GitHub Actions note that names the workflow `timezone:` for a non-UTC zone.
fn gha_timezone_note(to: Dialect, to_zone: &ZoneSpec) -> Option<String> {
    if to != Dialect::Gha {
        return None;
    }
    match to_zone {
        ZoneSpec::Iana(name) => Some(format!("timezone: {name}")),
        _ => None,
    }
}

fn identity_evidence(schedule: &Schedule, q: &DecideCtx<'_>) -> Evidence {
    if let Trigger::Calendar(calendar) = &schedule.trigger
        && let YearSpec::Set(_) = &calendar.years
        && let Some((first_year, last_year)) = calendar.years.span()
    {
        return Evidence::ExactFiniteSpan {
            first_year,
            last_year,
            tzdata: jiff_tzdb::VERSION,
        };
    }
    Evidence::ExactPeriodProof {
        tzdata: jiff_tzdb::VERSION,
        from: q.from,
    }
}

fn parse_error(source: &Schedule, text: &str, target: Dialect, runtime: Runtime) -> Diagnostics {
    let why = format!(
        "rendered {target:?}/{runtime:?} translation {text:?} of {:?} did not parse",
        source.source
    );
    Diagnostics::one(
        Diagnostic::new(ErrorCode::InternalInvariant)
            .arg("why", why)
            .side(Side::Right),
    )
}

fn try_candidate(
    src: &Schedule,
    candidate: &Candidate,
    to: Dialect,
    to_rt: Runtime,
    to_zone: &ZoneSpec,
    q: &DecideCtx<'_>,
) -> Result<Tried, Diagnostics> {
    let text = match (&candidate.text, &candidate.ir) {
        (Some(text), _) => text.clone(),
        (None, Some(ir)) => match to_dialect_text(ir, to) {
            Ok(text) => text,
            Err(RenderError::Unsupported { construct }) => {
                return Ok(Tried::Unsupported { construct });
            }
            Err(RenderError::Inexpressible { reason }) => {
                return Ok(Tried::Inexpressible { reason });
            }
        },
        (None, None) => {
            return Ok(Tried::Inexpressible {
                reason: "empty candidate",
            });
        }
    };
    let Ok(parsed) = parse(
        &text,
        &ParseOptions {
            dialect: to,
            runtime: Some(to_rt),
            zone: Some(to_zone.clone()),
            limits: q.limits,
        },
    ) else {
        return Err(parse_error(src, &text, to, to_rt));
    };
    let verdict = decide_eq(src, &parsed, q)?;
    if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        return Ok(Tried::RuntimeDependent);
    }
    if verdict.equal {
        return Ok(Tried::Proved {
            text,
            evidence: verdict.evidence,
            notes: candidate.notes.clone(),
        });
    }
    let Some(witness) = verdict.witness else {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "a non-equal translation has no witness"),
        ));
    };
    let source_text = to_dialect_text(src, to).ok();
    let rows_differ =
        source_text.as_deref() == Some(text.as_str()) && src.runtime != parsed.runtime;
    Ok(Tried::NotEqual {
        witness,
        rows_differ,
    })
}

fn render_error_reason(error: RenderError) -> RefusalReason {
    match error {
        RenderError::Unsupported { construct } => RefusalReason::Unsupported {
            construct: construct.to_string(),
        },
        RenderError::Inexpressible { reason } => RefusalReason::Inexpressible {
            reason: reason.to_string(),
        },
    }
}

fn can_synthesize(calendar: &CalendarSpec, to: Dialect) -> bool {
    if !matches!(calendar.years, YearSpec::Any) {
        return false;
    }
    if to == Dialect::Quartz {
        return true;
    }
    if to == Dialect::Systemd {
        return false;
    }
    calendar.seconds.count() == 1 && calendar.seconds.contains(0)
}

fn fixed_offset(zone: &ZoneSpec, at: i64) -> Option<i32> {
    match zone {
        ZoneSpec::Utc => Some(0),
        ZoneSpec::Fixed { offset_seconds } => Some(*offset_seconds),
        ZoneSpec::Iana(name) => {
            let (zone, _) = lookup(name).ok()?;
            let instant = jiff::Timestamp::from_second(at).ok()?;
            Some(zone.offset_at(instant))
        }
    }
}

fn same_day_set(left: &DaySet, right: &DaySet) -> bool {
    left.first_difference(right, 0).is_none()
}

fn first_day_at_or_after(set: &DaySet, from_day: i64) -> Option<i64> {
    let base = cycle_day(from_day);
    let found = set.next_set_at_or_after(base)?;
    let delta = found
        .checked_add(CYCLE_DAYS)?
        .checked_sub(base)?
        .checked_rem(CYCLE_DAYS)?;
    from_day.checked_add(i64::from(delta))
}

fn first_instant(day_set: &DaySet, times: &[u32], from: i64) -> Option<i64> {
    let mut day = first_day_at_or_after(day_set, from.div_euclid(86_400))?;
    loop {
        for &time in times {
            if let Some(instant) = day
                .checked_mul(86_400)
                .and_then(|base| base.checked_add(i64::from(time)))
                && instant >= from
            {
                return Some(instant);
            }
        }
        day = first_day_at_or_after(day_set, day.checked_add(1)?)?;
    }
}

struct ShiftedPieces {
    day_sets: BTreeMap<i64, DaySet>,
    groups: BTreeMap<i64, Vec<u32>>,
    target_times: SodSet,
}

fn shifted_pieces(days: &DaySet, time_set: &TimeSet, delta: i32) -> ShiftedPieces {
    let mut groups: BTreeMap<i64, Vec<u32>> = BTreeMap::new();
    let mut target_times = SodSet::empty();
    for sod in time_set.tods() {
        let shifted = i64::from(sod).checked_add(i64::from(delta)).unwrap_or(0);
        let carry = shifted.div_euclid(86_400);
        let time = u32::try_from(shifted.rem_euclid(86_400)).unwrap_or(0);
        target_times.insert(time);
        groups.entry(carry).or_default().push(time);
    }
    for times in groups.values_mut() {
        times.sort_unstable();
    }
    let day_sets = groups
        .keys()
        .map(|carry| (*carry, days.shifted(*carry)))
        .collect();
    ShiftedPieces {
        day_sets,
        groups,
        target_times,
    }
}

fn times_differ(pieces: &ShiftedPieces) -> bool {
    let mut iter = pieces.day_sets.values();
    let Some(first) = iter.next() else {
        return false;
    };
    iter.any(|other| !same_day_set(first, other))
}

fn times_no_line(pieces: &ShiftedPieces, from: i64) -> Option<NoLine> {
    let carries: Vec<i64> = pieces.day_sets.keys().copied().collect();
    for (index, left) in carries.iter().enumerate() {
        for right in carries.iter().skip(index.saturating_add(1)) {
            let Some(left_set) = pieces.day_sets.get(left) else {
                continue;
            };
            let Some(right_set) = pieces.day_sets.get(right) else {
                continue;
            };
            if same_day_set(left_set, right_set) {
                continue;
            }
            let Some(left_times) = pieces.groups.get(left) else {
                continue;
            };
            let Some(right_times) = pieces.groups.get(right) else {
                continue;
            };
            let left_only = left_set.and_not(right_set);
            let right_only = right_set.and_not(left_set);
            let (a_set, a_times, b_diff, b_set, b_times) = if !left_only.is_empty() {
                (left_only, left_times, right_only, right_set, right_times)
            } else if !right_only.is_empty() {
                (right_only, right_times, left_only, left_set, left_times)
            } else {
                continue;
            };
            let Some(a) = first_instant(&a_set, a_times, from) else {
                continue;
            };
            let b_choice = if b_diff.is_empty() { b_set } else { &b_diff };
            let Some(b) = first_instant(b_choice, b_times, from) else {
                continue;
            };
            let a_day = a.div_euclid(86_400);
            let b_time = b.rem_euclid(86_400);
            let missing = a_day
                .checked_mul(86_400)
                .and_then(|base| base.checked_add(b_time))
                .unwrap_or(0);
            return Some(NoLine::Times { a, b, missing });
        }
    }
    None
}

fn shifted_line(
    days: &DaySet,
    time_set: &TimeSet,
    delta: i32,
    to: Dialect,
    from: i64,
) -> Result<crate::synth::Line, NoLine> {
    let pieces = shifted_pieces(days, time_set, delta);
    if times_differ(&pieces) {
        let no_line = times_no_line(&pieces, from).unwrap_or(NoLine::Times {
            a: from,
            b: from,
            missing: from,
        });
        return Err(no_line);
    }
    let Some(common) = pieces.day_sets.values().next() else {
        return Err(NoLine::Times {
            a: from,
            b: from,
            missing: from,
        });
    };
    find_line(common, &pieces.target_times, to, to.default_runtime(), from)
}

/// Build the fixed candidate order: direct, found, then found after a fixed-offset shift.
pub(crate) fn candidates(
    src: &Schedule,
    to: Dialect,
    to_zone: &ZoneSpec,
    from: i64,
) -> (Vec<Candidate>, Option<NoLine>) {
    let mut list = vec![Candidate {
        ir: Some(src.clone()),
        text: None,
        notes: Vec::new(),
    }];
    let mut no_line = None;
    let Trigger::Calendar(calendar) = &src.trigger else {
        return (list, no_line);
    };
    if !can_synthesize(calendar, to) {
        return (list, no_line);
    }
    let days = DaySet::build(&calendar.day, calendar.months);
    let time_set = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let sod = SodSet::from_times(&time_set);
    match find_line(&days, &sod, to, to.default_runtime(), from) {
        Ok(line) => list.push(Candidate {
            ir: None,
            text: Some(line.text),
            notes: line.notes,
        }),
        Err(empty) => no_line = Some(empty),
    }
    let source_zone = source_zone(src);
    if let (Some(source_offset), Some(target_offset)) = (
        fixed_offset(&source_zone, from),
        fixed_offset(to_zone, from),
    ) && source_offset != target_offset
        && let Some(delta) = target_offset.checked_sub(source_offset)
    {
        match shifted_line(&days, &time_set, delta, to, from) {
            Ok(line) => list.push(Candidate {
                ir: None,
                text: Some(line.text),
                notes: line.notes,
            }),
            Err(empty) => {
                if no_line.is_none() {
                    no_line = Some(empty);
                }
            }
        }
    }
    (list, no_line)
}

fn last_range(offset: u8) -> Bits31 {
    let lower = 28u8.saturating_sub(offset).max(1);
    let upper = 31u8.saturating_sub(offset);
    let mut bits = Bits31::empty();
    if upper < 1 || lower > upper {
        return bits;
    }
    for day in lower..=upper {
        let _ = bits.insert(day);
    }
    bits
}

fn converted_dom(items: &[DomItem]) -> Vec<DomItem> {
    let mut days = Bits31::empty();
    for item in items {
        match item {
            DomItem::Days(bits) => days = days.union(*bits),
            DomItem::Last { offset } => days = days.union(last_range(*offset)),
            DomItem::NearestWeekday(
                NearestWeekdayBase::Day(day) | NearestWeekdayBase::DayNoGuard(day),
            ) => if let Ok(()) = days.insert(*day) {},
            DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(offset)) => {
                days = days.union(last_range(*offset));
            }
        }
    }
    if days.is_empty() {
        Vec::new()
    } else {
        vec![DomItem::Days(days)]
    }
}

fn converted_dow(items: &[DowItem]) -> Vec<DowItem> {
    let mut bits = Bits7::empty();
    for item in items {
        match item {
            DowItem::Days(set) => bits = bits.union(*set),
            DowItem::Last(weekday) | DowItem::Nth(weekday, _) => {
                let _ = bits.insert(weekday.number());
            }
        }
    }
    if bits.is_empty() {
        Vec::new()
    } else {
        vec![DowItem::Days(bits)]
    }
}

fn lossy_calendar(calendar: &CalendarSpec, to: Dialect) -> CalendarSpec {
    let mut seconds = Bits60::empty();
    let _ = seconds.insert(0);
    let mut day = DayRule {
        combine: calendar.day.combine,
        dom: converted_dom(&calendar.day.dom),
        dow: converted_dow(&calendar.day.dow),
    };
    if to == Dialect::Quartz && matches!(day.combine, DayCombine::Or | DayCombine::And) {
        day.combine = DayCombine::DomOnly;
        day.dow = Vec::new();
    }
    CalendarSpec {
        seconds,
        minutes: calendar.minutes,
        hours: calendar.hours,
        day,
        months: calendar.months,
        years: YearSpec::Any,
        nondeterministic: false,
    }
}

fn shifted_lossy(calendar: &CalendarSpec, delta: i32) -> Option<(TimeSet, Bits12)> {
    let time_set = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let mut target = SodSet::empty();
    for sod in time_set.tods() {
        let shifted = i64::from(sod).checked_add(i64::from(delta)).unwrap_or(0);
        let time = u32::try_from(shifted.rem_euclid(86_400)).unwrap_or(0);
        target.insert(time);
    }
    target
        .as_product()
        .map(|product| (product, calendar.months))
}

fn lossy_rewrite_text(
    src: &Schedule,
    to: Dialect,
    to_rt: Runtime,
    to_zone: &ZoneSpec,
    from: i64,
) -> Option<String> {
    let Trigger::Calendar(calendar) = &src.trigger else {
        return None;
    };
    let mut rewritten = lossy_calendar(calendar, to);
    let source_zone = source_zone(src);
    if let (Some(source_offset), Some(target_offset)) = (
        fixed_offset(&source_zone, from),
        fixed_offset(to_zone, from),
    ) && source_offset != target_offset
        && let Some(delta) = target_offset.checked_sub(source_offset)
        && let Some((times, months)) = shifted_lossy(calendar, delta)
    {
        rewritten.hours = times.hours;
        rewritten.minutes = times.minutes;
        rewritten.seconds = times.seconds;
        rewritten.months = months;
    }
    let schedule = Schedule {
        dialect: to,
        runtime: to_rt,
        trigger: Trigger::Calendar(rewritten),
        flags: empty_flags(),
        zone: None,
        source: String::new(),
        warnings: Vec::new(),
    };
    if let Ok(text) = to_dialect_text(&schedule, to) {
        return Some(text);
    }
    let mut fallback = schedule;
    if let Trigger::Calendar(inner) = &mut fallback.trigger {
        if inner.day.combine != DayCombine::And {
            return None;
        }
        inner.day.combine = DayCombine::Or;
    }
    to_dialect_text(&fallback, to).ok()
}

fn empty_flags() -> crate::ir::SyntaxFlags {
    let origin = crate::ir::FieldOrigin {
        first_char_star: false,
        is_exact_star_or_q: false,
        had_step_gt1: false,
        robfig_star_bit: false,
        text: crate::Span { start: 0, end: 0 },
    };
    crate::ir::SyntaxFlags {
        sec: origin,
        min: origin,
        hour: origin,
        dom: origin,
        month: origin,
        dow: origin,
        macro_name: None,
        tz_prefix: false,
        notes: Vec::new(),
    }
}

fn lossy_witness(
    src: &Schedule,
    to: Dialect,
    to_rt: Runtime,
    to_zone: &ZoneSpec,
    q: &DecideCtx<'_>,
) -> Option<Witness> {
    let text = lossy_rewrite_text(src, to, to_rt, to_zone, q.from.as_second())?;
    let Ok(parsed) = parse(
        &text,
        &ParseOptions {
            dialect: to,
            runtime: Some(to_rt),
            zone: Some(to_zone.clone()),
            limits: q.limits,
        },
    ) else {
        return None;
    };
    let verdict = decide_eq(src, &parsed, q).ok()?;
    if verdict.equal || matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        return None;
    }
    verdict.witness
}

fn best_reason(tried: &[Tried]) -> RefusalReason {
    if let Some(construct) = tried.iter().find_map(|value| match value {
        Tried::Unsupported { construct } => Some(*construct),
        _ => None,
    }) {
        return RefusalReason::Unsupported {
            construct: construct.to_string(),
        };
    }
    if let Some(reason) = tried.iter().find_map(|value| match value {
        Tried::Inexpressible { reason } => Some(*reason),
        _ => None,
    }) {
        return RefusalReason::Inexpressible {
            reason: reason.to_string(),
        };
    }
    let rows_differ = tried.iter().any(|value| {
        matches!(
            value,
            Tried::NotEqual {
                rows_differ: true,
                ..
            }
        )
    });
    RefusalReason::NotEqual { rows_differ }
}

fn first_witness(tried: &[Tried]) -> Option<Witness> {
    tried.iter().rev().find_map(|value| match value {
        Tried::NotEqual { witness, .. } => Some(witness.clone()),
        _ => None,
    })
}

/// Decide the refusal reason and witness after every candidate failed.
pub(crate) fn best_refusal(
    src: &Schedule,
    tried: &[Tried],
    no_line: Option<NoLine>,
    to: Dialect,
    to_rt: Runtime,
    to_zone: &ZoneSpec,
    q: &DecideCtx<'_>,
) -> TranslateOutcome {
    let reason = match no_line {
        Some(no_line) => RefusalReason::NoLine(no_line),
        None => best_reason(tried),
    };
    let witness = first_witness(tried).or_else(|| lossy_witness(src, to, to_rt, to_zone, q));
    TranslateOutcome::Refused { reason, witness }
}

/// Translate `s` to `to`, trying direct rendering first and then synthesis.
pub fn translate(
    s: &Schedule,
    to: Dialect,
    to_runtime: Option<Runtime>,
    to_zone: Option<&ZoneSpec>,
    q: &DecideCtx<'_>,
) -> Result<TranslateOutcome, Diagnostics> {
    if !target_shipped(to) {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::DialectPairUnsupported,
        )));
    }
    let to_rt = to_runtime.unwrap_or_else(|| to.default_runtime());
    if !to.allowed_runtimes().contains(&to_rt) {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::RuntimeNotAllowed,
        )));
    }
    let to_zone = target_zone(s, to, to_zone);
    if s.dialect == to && s.runtime == to_rt && source_zone(s) == to_zone {
        let text = match to_dialect_text(s, to) {
            Ok(text) => text,
            Err(error) => {
                return Ok(TranslateOutcome::Refused {
                    reason: render_error_reason(error),
                    witness: None,
                });
            }
        };
        return Ok(TranslateOutcome::Translated {
            text,
            evidence: identity_evidence(s, q),
            notes: gha_timezone_note(to, &to_zone).into_iter().collect(),
        });
    }
    let (candidates, no_line) = candidates(s, to, &to_zone, q.from.as_second());
    let mut tried = Vec::new();
    for candidate in &candidates {
        match try_candidate(s, candidate, to, to_rt, &to_zone, q)? {
            Tried::Proved {
                text,
                evidence,
                notes,
            } => {
                let mut notes = notes;
                if let Some(note) = gha_timezone_note(to, &to_zone) {
                    notes.push(note);
                }
                return Ok(TranslateOutcome::Translated {
                    text,
                    evidence,
                    notes,
                });
            }
            other => tried.push(other),
        }
    }
    Ok(best_refusal(s, &tried, no_line, to, to_rt, &to_zone, q))
}

#[cfg(test)]
// Test ids covered here: T-12-001 T-12-002 T-12-003 T-12-004 T-12-005 T-12-006
// T-12-007 T-12-008 T-12-009 T-12-016 T-12-017 T-12-018 T-12-019 T-12-020 T-12-021
// T-12-022 T-12-023 T-12-024 T-12-030 T-12-031 T-12-047 T-12-048 T-12-049 T-12-050
// T-12-051 T-12-052 T-12-056 T-12-057 T-12-058 T-12-060 T-12-061.
mod tests {
    use super::*;
    use crate::ir::Bits24;
    use crate::synth::Blocked;
    use crate::tz::ZoneSpec;
    use proptest::prelude::*;

    const NOW: &str = "2026-12-18T18:00:00Z";

    fn source(expr: &str, dialect: Dialect, runtime: Runtime) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: None,
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    fn demo_ctx() -> DecideCtx<'static> {
        DecideCtx {
            from: NOW.parse::<jiff::Timestamp>().expect("demo clock"),
            certifier: None,
            limits: crate::limits::Limits::default(),
            policies: crate::decide::Pair {
                left: None,
                right: None,
            },
            anchor: None,
        }
    }

    fn run(expr: &str, from: Dialect, to: Dialect) -> TranslateOutcome {
        let schedule = source(expr, from, from.default_runtime());
        translate(
            &schedule,
            to,
            Some(to.default_runtime()),
            Some(&ZoneSpec::Utc),
            &demo_ctx(),
        )
        .expect("translation must not be an internal error")
    }

    fn translated_text(outcome: &TranslateOutcome) -> &str {
        match outcome {
            TranslateOutcome::Translated { text, .. } => text,
            TranslateOutcome::Refused { .. } => panic!("expected a translation"),
        }
    }

    fn refusal(outcome: &TranslateOutcome) -> (&RefusalReason, Option<&Witness>) {
        match outcome {
            TranslateOutcome::Refused { reason, witness } => (reason, witness.as_ref()),
            TranslateOutcome::Translated { .. } => panic!("expected a refusal"),
        }
    }

    fn witness_instant(outcome: &TranslateOutcome) -> String {
        let (_, witness) = refusal(outcome);
        witness
            .expect("a refusal should carry a witness")
            .instant
            .to_string()
    }

    fn unix_day(year: i32, month: u8, day: u8) -> i64 {
        crate::cal::days_from_civil(year, month, day)
    }

    /// EC-TR-001
    #[test]
    fn t_12_001_vixie_to_k8s_keeps_the_weekday_range() {
        assert_eq!(
            translated_text(&run("0 9 * * 1-5", Dialect::Vixie, Dialect::K8s)),
            "0 9 * * 1-5"
        );
    }

    /// EC-TR-003
    #[test]
    fn t_12_003_k8s_or_to_vixie_uses_the_non_star_form() {
        assert_eq!(
            translated_text(&run("0 0 */2 * 1", Dialect::K8s, Dialect::Vixie)),
            "0 0 1-31/2 * 1"
        );
    }

    /// EC-TR-004
    #[test]
    fn t_12_004_vixie_to_quartz_renumbers_weekdays() {
        assert_eq!(
            translated_text(&run("0 9 * * 1-5", Dialect::Vixie, Dialect::Quartz)),
            "0 0 9 ? * 2-6"
        );
    }

    /// EC-TR-009
    #[test]
    fn t_12_009_vixie_daily_macro_expands_for_gha() {
        assert_eq!(
            translated_text(&run("@daily", Dialect::Vixie, Dialect::Gha)),
            "0 0 * * *"
        );
    }

    /// EC-TR-016
    #[test]
    fn t_12_016_k8s_star_dash_quirk_becomes_plain_star() {
        assert_eq!(
            translated_text(&run("*-5 * * * *", Dialect::K8s, Dialect::Vixie)),
            "* * * * *"
        );
    }

    /// EC-TR-017
    #[test]
    fn t_12_017_vixie_sunday_seven_to_k8s_zero() {
        assert_eq!(
            translated_text(&run("* * * * 7", Dialect::Vixie, Dialect::K8s)),
            "* * * * 0"
        );
    }

    /// EC-TR-020
    #[test]
    fn t_12_020_vixie_daily_to_quartz_uses_question_mark() {
        assert_eq!(
            translated_text(&run("0 9 * * *", Dialect::Vixie, Dialect::Quartz)),
            "0 0 9 * * ?"
        );
    }

    /// EC-TR-021
    #[test]
    fn t_12_021_gha_sunday_to_k8s_keeps_the_zero() {
        assert_eq!(
            translated_text(&run("0 0 * * 0", Dialect::Gha, Dialect::K8s)),
            "0 0 * * 0"
        );
    }

    /// EC-TR-022
    #[test]
    fn t_12_022_vixie_sunday_seven_to_gha_zero() {
        assert_eq!(
            translated_text(&run("0 0 * * 7", Dialect::Vixie, Dialect::Gha)),
            "0 0 * * 0"
        );
    }

    /// EC-TR-002
    #[test]
    fn t_12_002_vixie_and_to_k8s_is_refused_with_the_odd_saturday() {
        let outcome = run("0 0 */2 * 1", Dialect::Vixie, Dialect::K8s);
        let (reason, _) = refusal(&outcome);
        assert!(matches!(reason, RefusalReason::NoLine(NoLine::Days { .. })));
        assert_eq!(witness_instant(&outcome), "2026-12-19T00:00:00Z");
    }

    /// EC-TR-005
    #[test]
    fn t_12_005_vixie_or_to_quartz_is_refused_with_friday_the_25th() {
        let outcome = run("0 0 1,15 * 5", Dialect::Vixie, Dialect::Quartz);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                assert_eq!(parts.len(), 2);
                assert_eq!(parts[0].form, "quartz-weekday");
                assert_eq!(parts[1].form, "quartz-day");
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
        assert_eq!(witness_instant(&outcome), "2026-12-25T00:00:00Z");
    }

    /// EC-TR-006
    #[test]
    fn t_12_006_quartz_third_friday_to_vixie_has_no_line() {
        let outcome = run("0 0 9 ? * 6#3", Dialect::Quartz, Dialect::Vixie);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                assert_eq!(parts.len(), 2);
                assert_eq!(parts[0].form, "union");
                assert_eq!(parts[1].form, "cronie-and");
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
    }

    /// EC-TR-007
    #[test]
    fn t_12_007_quartz_seconds_to_vixie_refuses_with_the_rewrite_side() {
        let outcome = run("30 0 9 * * ?", Dialect::Quartz, Dialect::Vixie);
        let (reason, _) = refusal(&outcome);
        assert!(matches!(
            reason,
            RefusalReason::Unsupported { construct } if construct == "seconds"
        ));
        assert_eq!(witness_instant(&outcome), "2026-12-19T09:00:00Z");
    }

    /// EC-TR-008
    #[test]
    fn t_12_008_quartz_wrapping_hours_to_gha() {
        let outcome = run("0 0 22-2 ? * MON-FRI", Dialect::Quartz, Dialect::Gha);
        assert_eq!(translated_text(&outcome), "0 0-2,22,23 * * 1-5");
    }

    /// EC-TR-018
    #[test]
    fn t_12_018_or_to_quartz_counterexample_is_the_25th() {
        let outcome = run("0 0 1,15 * 5", Dialect::Vixie, Dialect::Quartz);
        assert_eq!(witness_instant(&outcome), "2026-12-25T00:00:00Z");
    }

    /// EC-TR-019
    #[test]
    fn t_12_019_seconds_counterexample_is_on_the_rewrite_side() {
        let outcome = run("30 0 9 * * ?", Dialect::Quartz, Dialect::Vixie);
        assert_eq!(witness_instant(&outcome), "2026-12-19T09:00:00Z");
    }

    /// EC-TR-023
    #[test]
    fn t_12_023_quartz_last_day_to_vixie_refuses_with_december_28th() {
        let outcome = run("0 0 0 L * ?", Dialect::Quartz, Dialect::Vixie);
        let (reason, _) = refusal(&outcome);
        assert!(matches!(reason, RefusalReason::NoLine(NoLine::Days { .. })));
        assert_eq!(witness_instant(&outcome), "2026-12-28T00:00:00Z");
    }

    /// EC-TR-024
    #[test]
    fn t_12_024_a_bad_rendered_candidate_is_e901_never_a_translation() {
        let schedule = source("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie);
        let ctx = demo_ctx();
        let candidate = Candidate {
            ir: Some(schedule.clone()),
            text: Some("this is not cron".to_string()),
            notes: Vec::new(),
        };
        let error = try_candidate(
            &schedule,
            &candidate,
            Dialect::K8s,
            Runtime::K8s,
            &ZoneSpec::Utc,
            &ctx,
        )
        .expect_err("an unparseable candidate is an internal error");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::InternalInvariant.into())
        );
    }

    /// EC-TR-025
    #[test]
    fn t_12_047_vixie_or_with_full_side_to_quartz_is_every_day() {
        assert_eq!(
            translated_text(&run("0 0 1-31 * 1", Dialect::Vixie, Dialect::Quartz)),
            "0 0 0 * * ?"
        );
    }

    /// EC-TR-026
    #[test]
    fn t_12_048_vixie_february_thirty_or_monday_to_quartz() {
        assert_eq!(
            translated_text(&run("0 0 30 2 1", Dialect::Vixie, Dialect::Quartz)),
            "0 0 0 ? 2 2"
        );
    }

    /// EC-TR-027
    #[test]
    fn t_12_049_quartz_first_monday_to_vixie_uses_the_star_and_trick() {
        let outcome = run("0 0 9 ? * MON#1", Dialect::Quartz, Dialect::Vixie);
        match &outcome {
            TranslateOutcome::Translated { text, notes, .. } => {
                assert_eq!(text, "0 9 */31,2-7 * 1");
                assert!(notes.iter().any(|note| {
                    note.contains("Step size 31 higher than possible maximum of 30")
                }));
            }
            TranslateOutcome::Refused { .. } => panic!("expected a proved translation"),
        }
    }

    /// EC-TR-014: Spring DOM 1-7 AND MON is the first Monday, which Quartz writes as 2#1.
    #[test]
    fn t_12_014_spring_first_monday_translates_to_quartz_nth() {
        assert_eq!(
            translated_text(&run("0 0 9 1-7 * MON", Dialect::Spring, Dialect::Quartz)),
            "0 0 9 ? * 2#1"
        );
    }

    /// ST-6: the Spring target is shipped, so a Quartz nth weekday translates back to it.
    #[test]
    fn t_12_014_quartz_first_monday_translates_to_spring() {
        assert_eq!(
            translated_text(&run("0 0 9 ? * MON#1", Dialect::Quartz, Dialect::Spring)),
            "0 0 9 ? * 1#1"
        );
    }

    /// EC-TR-028
    #[test]
    fn t_12_050_quartz_first_monday_to_k8s_refuses_with_three_dates() {
        let outcome = run("0 0 9 ? * MON#1", Dialect::Quartz, Dialect::K8s);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                assert_eq!(parts.len(), 1);
                let part = &parts[0];
                assert_eq!(part.form, "union");
                assert_eq!(part.runs_on, unix_day(2027, 1, 4));
                assert_eq!(
                    part.blocked,
                    vec![
                        ("day 4".to_string(), Blocked::Adds(unix_day(2027, 2, 4))),
                        ("Monday".to_string(), Blocked::Adds(unix_day(2026, 12, 21))),
                    ]
                );
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
        assert_eq!(witness_instant(&outcome), "2026-12-21T09:00:00Z");
    }

    /// EC-TR-029
    #[test]
    fn t_12_051_quartz_last_day_in_long_months_to_k8s() {
        assert_eq!(
            translated_text(&run(
                "0 0 0 L 1,3,5,7,8,10,12 ?",
                Dialect::Quartz,
                Dialect::K8s
            )),
            "0 0 31 1,3,5,7,8,10,12 *"
        );
    }

    /// EC-TR-030
    #[test]
    fn t_12_052_quartz_second_sunday_to_vixie() {
        assert_eq!(
            translated_text(&run("0 0 9 ? * SUN#2", Dialect::Quartz, Dialect::Vixie)),
            "0 9 8-14 * */7"
        );
    }

    /// EC-TR-036
    #[test]
    fn t_12_058_quartz_first_monday_of_january_to_k8s_dates_stay_in_january() {
        let outcome = run("0 0 9 ? 1 MON#1", Dialect::Quartz, Dialect::K8s);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                let part = &parts[0];
                assert_eq!(part.runs_on, unix_day(2027, 1, 4));
                assert_eq!(
                    part.blocked,
                    vec![
                        ("day 4".to_string(), Blocked::Adds(unix_day(2028, 1, 4))),
                        ("Monday".to_string(), Blocked::Adds(unix_day(2027, 1, 11))),
                    ]
                );
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
    }

    /// EC-TR-038
    #[test]
    fn t_12_060_or_to_quartz_refutes_every_day_atom_that_reaches_the_25th() {
        let outcome = run("0 0 1,15 * 5", Dialect::Vixie, Dialect::Quartz);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                let weekday = &parts[0];
                assert_eq!(weekday.form, "quartz-weekday");
                assert_eq!(weekday.runs_on, unix_day(2027, 2, 1));
                assert_eq!(
                    weekday.blocked,
                    vec![
                        ("Monday".to_string(), Blocked::Adds(unix_day(2026, 12, 21))),
                        ("MON#1".to_string(), Blocked::Adds(unix_day(2027, 1, 4))),
                    ]
                );
                let day = &parts[1];
                assert_eq!(day.form, "quartz-day");
                assert_eq!(day.runs_on, unix_day(2026, 12, 25));
                assert_eq!(
                    day.blocked,
                    vec![
                        ("25".to_string(), Blocked::Adds(unix_day(2027, 1, 25))),
                        ("L-6".to_string(), Blocked::Adds(unix_day(2027, 1, 25))),
                        ("25W".to_string(), Blocked::Adds(unix_day(2027, 1, 25))),
                        ("L-6W".to_string(), Blocked::Adds(unix_day(2027, 1, 25))),
                        ("26W".to_string(), Blocked::Adds(unix_day(2027, 1, 26))),
                        ("L-5W".to_string(), Blocked::Adds(unix_day(2027, 1, 26))),
                    ]
                );
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
        assert_eq!(witness_instant(&outcome), "2026-12-25T00:00:00Z");
    }

    /// EC-TR-039
    #[test]
    fn t_12_061_third_friday_to_vixie_refutes_union_and_and_forms() {
        let outcome = run("0 0 9 ? * FRI#3", Dialect::Quartz, Dialect::Vixie);
        let (reason, _) = refusal(&outcome);
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                let union = &parts[0];
                assert_eq!(union.form, "union");
                assert_eq!(union.runs_on, unix_day(2027, 1, 15));
                assert_eq!(
                    union.blocked,
                    vec![
                        ("day 15".to_string(), Blocked::Adds(unix_day(2027, 2, 15))),
                        ("Friday".to_string(), Blocked::Adds(unix_day(2026, 12, 25))),
                    ]
                );
                let and = &parts[1];
                assert_eq!(and.form, "cronie-and");
                assert_eq!(
                    and.blocked,
                    vec![
                        (
                            "with day 1".to_string(),
                            Blocked::Adds(unix_day(2027, 1, 1))
                        ),
                        (
                            "with Sunday".to_string(),
                            Blocked::Adds(unix_day(2026, 12, 20))
                        ),
                    ]
                );
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
    }

    /// EC-TR-040 dates are checked by the independent oracle.
    #[test]
    fn t_12_057_no_line_dates_match_the_oracle_fire_set() {
        use chronotary_oracle::text::{ODialect, parse_text};
        use chronotary_oracle::{OZone, fires_at};

        let outcome = run("0 0 1,15 * 5", Dialect::Vixie, Dialect::Quartz);
        let (reason, _) = refusal(&outcome);
        let oracle = parse_text(ODialect::Cronie, "0 0 1,15 * 5").expect("oracle parses vixie");
        let fires = |day: i64| {
            fires_at(
                &oracle,
                &OZone::Utc,
                "utc",
                day.checked_mul(86_400).expect("day fits"),
            )
            .expect("utc fires_at")
        };
        match reason {
            RefusalReason::NoLine(NoLine::Days { parts }) => {
                assert!(!parts.is_empty());
                for part in parts {
                    assert!(fires(part.runs_on), "runs_on must fire");
                    for (_, blocked) in &part.blocked {
                        let day = match blocked {
                            Blocked::Adds(day) | Blocked::Misses(day) => *day,
                        };
                        if matches!(blocked, Blocked::Adds(_)) {
                            assert!(!fires(day), "an added day must not fire");
                        }
                    }
                }
            }
            other => panic!("expected NoLine::Days, got {other:?}"),
        }
    }

    fn sec_zero() -> Bits60 {
        let mut bits = Bits60::empty();
        let _ = bits.insert(0);
        bits
    }

    fn hour_bits(values: &[u8]) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            let _ = bits.insert(*value);
        }
        bits
    }

    fn minute_bits(values: &[u8]) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            let _ = bits.insert(*value);
        }
        bits
    }

    fn dom_bits(values: &[u8]) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            let _ = bits.insert(*value);
        }
        bits
    }

    fn dow_bits(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            let _ = bits.insert(*value);
        }
        bits
    }

    fn empty_flag() -> crate::ir::FieldOrigin {
        crate::ir::FieldOrigin {
            first_char_star: false,
            is_exact_star_or_q: false,
            had_step_gt1: false,
            robfig_star_bit: false,
            text: crate::Span { start: 0, end: 0 },
        }
    }

    fn flags() -> crate::ir::SyntaxFlags {
        crate::ir::SyntaxFlags {
            sec: empty_flag(),
            min: empty_flag(),
            hour: empty_flag(),
            dom: empty_flag(),
            month: empty_flag(),
            dow: empty_flag(),
            macro_name: None,
            tz_prefix: false,
            notes: Vec::new(),
        }
    }

    fn random_schedule(
        minutes: &[u8],
        hours: &[u8],
        dom: &[u8],
        dow: &[u8],
        and_rule: bool,
    ) -> Schedule {
        Schedule {
            dialect: Dialect::Vixie,
            runtime: Runtime::Cronie,
            trigger: Trigger::Calendar(CalendarSpec {
                seconds: sec_zero(),
                minutes: minute_bits(minutes),
                hours: hour_bits(hours),
                day: DayRule {
                    combine: if and_rule {
                        DayCombine::And
                    } else {
                        DayCombine::Or
                    },
                    dom: vec![DomItem::Days(dom_bits(dom))],
                    dow: vec![DowItem::Days(dow_bits(dow))],
                },
                months: Bits12::full(),
                years: YearSpec::Any,
                nondeterministic: false,
            }),
            flags: flags(),
            zone: None,
            source: String::new(),
            warnings: Vec::new(),
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// EC-TR-030 property: every vixie translation is either proved equal in k8s
        /// or refused with a witness.
        #[test]
        fn t_12_030_every_vixie_translation_is_proved_or_refused_with_a_witness(
            minutes in prop::collection::vec(0u8..=59, 1..4),
            hours in prop::collection::vec(0u8..=23, 1..3),
            dom in prop::collection::vec(1u8..=31, 1..4),
            dow in prop::collection::vec(1u8..=7, 1..3),
            and_rule in any::<bool>(),
        ) {
            let schedule = random_schedule(&minutes, &hours, &dom, &dow, and_rule);
            let ctx = demo_ctx();
            let outcome = translate(
                &schedule,
                Dialect::K8s,
                Some(Runtime::K8s),
                Some(&ZoneSpec::Utc),
                &ctx,
            ).expect("translation must not be an internal error");
            match outcome {
                TranslateOutcome::Translated { text, .. } => {
                    let parsed = source(&text, Dialect::K8s, Runtime::K8s);
                    let verdict = decide_eq(&schedule, &parsed, &ctx).expect("decide");
                    prop_assert!(verdict.equal);
                }
                TranslateOutcome::Refused { witness, .. } => {
                    prop_assert!(witness.is_some());
                }
            }
        }
    }

    /// The vixie→quartz→vixie round trip is equal whenever both steps succeed.
    #[test]
    fn t_12_031_vixie_quartz_vixie_round_trip_is_equal() {
        for expr in ["0 9 * * 1-5", "0 0 * * *", "30 2 * * *", "15 9 1,15 * 5"] {
            let original = source(expr, Dialect::Vixie, Runtime::Cronie);
            let ctx = demo_ctx();
            let to_quartz = translate(
                &original,
                Dialect::Quartz,
                Some(Runtime::Quartz),
                Some(&ZoneSpec::Utc),
                &ctx,
            )
            .expect("translate to quartz");
            let TranslateOutcome::Translated { text, .. } = to_quartz else {
                continue;
            };
            let quartz = source(&text, Dialect::Quartz, Runtime::Quartz);
            let back = translate(
                &quartz,
                Dialect::Vixie,
                Some(Runtime::Cronie),
                Some(&ZoneSpec::Utc),
                &ctx,
            )
            .expect("translate back");
            let TranslateOutcome::Translated {
                text: back_text, ..
            } = back
            else {
                continue;
            };
            let final_schedule = source(&back_text, Dialect::Vixie, Runtime::Cronie);
            let verdict = decide_eq(&original, &final_schedule, &ctx).expect("decide");
            assert!(verdict.equal, "round trip of {expr:?} was not equal");
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// EC-TR-034 property: a schedule built from a target's own atoms is always
        /// found and proved equal by the decider.
        #[test]
        fn t_12_056_target_atoms_are_always_found(
            days in prop::collection::vec(1u8..=31, 1..5),
            weekdays in prop::collection::vec(1u8..=7, 1..5),
            mode in 0u8..=2,
        ) {
            use crate::cal::DaySet;
            for (target, runtime) in [
                (Dialect::Vixie, Runtime::Cronie),
                (Dialect::K8s, Runtime::K8s),
                (Dialect::Quartz, Runtime::Quartz),
            ] {
                let (combine, dom, dow) = match mode {
                    0 => (
                        DayCombine::DomOnly,
                        vec![DomItem::Days(dom_bits(&days))],
                        Vec::new(),
                    ),
                    1 => (
                        DayCombine::DowOnly,
                        Vec::new(),
                        vec![DowItem::Days(dow_bits(&weekdays))],
                    ),
                    _ if target == Dialect::Quartz => {
                        let mut both = dom_bits(&days);
                        for day in &weekdays {
                            let _ = both.insert(*day);
                        }
                        (
                            DayCombine::DomOnly,
                            vec![DomItem::Days(both)],
                            Vec::new(),
                        )
                    }
                    _ => (
                        DayCombine::Or,
                        vec![DomItem::Days(dom_bits(&days))],
                        vec![DowItem::Days(dow_bits(&weekdays))],
                    ),
                };
                let rule = DayRule { combine, dom, dow };
                let set = DaySet::build(&rule, Bits12::full());
                let schedule = Schedule {
                    dialect: target,
                    runtime,
                    trigger: Trigger::Calendar(CalendarSpec {
                        seconds: sec_zero(),
                        minutes: minute_bits(&[0]),
                        hours: hour_bits(&[9]),
                        day: rule,
                        months: Bits12::full(),
                        years: YearSpec::Any,
                        nondeterministic: false,
                    }),
                    flags: flags(),
                    zone: None,
                    source: String::new(),
                    warnings: Vec::new(),
                };
                let times = SodSet::from_times(&TimeSet {
                    hours: hour_bits(&[9]),
                    minutes: minute_bits(&[0]),
                    seconds: sec_zero(),
                });
                let ctx = demo_ctx();
                let line = find_line(&set, &times, target, runtime, ctx.from.as_second());
                prop_assert!(line.is_ok(), "target {target:?} line {line:?}");
                let line = line.expect("checked");
                let parsed = source(&line.text, target, runtime);
                let verdict = decide_eq(&schedule, &parsed, &ctx).expect("decide");
                prop_assert!(verdict.equal, "target {target:?}: {}", line.text);
            }
        }
    }

    /// Fixed offsets exercise the same shift arithmetic as the zoned EC-TR rows
    /// until the zoned decider from P-019 is merged.
    #[test]
    fn fixed_offset_shift_matches_the_kolkata_examples() {
        let zone = ZoneSpec::Fixed {
            offset_seconds: 19_800,
        };
        let parse_zone = |expr: &str, dialect: Dialect, runtime: Runtime| {
            parse(
                expr,
                &ParseOptions {
                    dialect,
                    runtime: Some(runtime),
                    zone: Some(zone.clone()),
                    limits: crate::limits::Limits::default(),
                },
            )
            .expect("test expression must parse")
        };
        let ctx = demo_ctx();
        let translate_one = |expr: &str, from: Dialect, to: Dialect, to_zone: Option<&ZoneSpec>| {
            let schedule = parse_zone(expr, from, from.default_runtime());
            translate(&schedule, to, Some(to.default_runtime()), to_zone, &ctx)
                .expect("translation must not be an internal error")
        };
        let weekday = translate_one("0 3 * * 1-5", Dialect::Vixie, Dialect::Gha, None);
        assert_eq!(translated_text(&weekday), "30 21 * * 0-4");
        let quartz = translate_one(
            "0 3 1 * *",
            Dialect::Vixie,
            Dialect::Quartz,
            Some(&ZoneSpec::Utc),
        );
        assert_eq!(translated_text(&quartz), "0 30 21 L * ?");
        let last = translate_one(
            "0 0 9 L-3W * ?",
            Dialect::Quartz,
            Dialect::Quartz,
            Some(&ZoneSpec::Utc),
        );
        assert_eq!(translated_text(&last), "0 30 3 L-3W * ?");
        let k8s = translate_one(
            "0 3 1 * *",
            Dialect::Vixie,
            Dialect::K8s,
            Some(&ZoneSpec::Utc),
        );
        assert!(matches!(
            refusal(&k8s).0,
            RefusalReason::NoLine(NoLine::Days { .. })
        ));
    }
}
