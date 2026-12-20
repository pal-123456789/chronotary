//! DST replay: one schedule through a transition under several runtimes.
//!
//! WHY: replay adds no semantics; each cell is `tz::resolve` under that
//! runtime's cited row, and a row is the wall-time class from `tz::classify`.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;

use crate::cal::{DaySetCache, civil_from_days, days_from_civil, floor_div, floor_mod, month_len};
use crate::certify::Certifier;
use crate::decide::{Certification, DecideCtx, Witness};
use crate::dialect::Runtime;
use crate::error::{Diagnostic, Diagnostics, ErrorCode, WarningCode};
use crate::ir::{CalendarSpec, DstClass, Schedule, Trigger};
use crate::occur::{DaySource, TimeSet, civil_from_wall_seconds};
use crate::tz::{
    PolicyRow, Resolved, Transition, TransitionCache, WallClass, ZoneRef, ZoneSpec, classify,
    default_row, resolve,
};

const DAY: i64 = 86_400;

/// Which transition of the zone to replay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayAround {
    /// The first offset transition at or after the decision start.
    NextTransition,
    /// The transition touching this local date.
    Date(Date),
}

/// One runtime's answer for one affected wall time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReplayCell {
    /// The runtime fires at these instants.
    Fires(Vec<Timestamp>),
    /// The runtime does not fire.
    Skipped,
    /// A gap firing was moved to another instant.
    Moved {
        /// The instant the runtime fires at.
        to: Timestamp,
    },
    /// The runtime does not document this cell.
    RuntimeDependent {
        /// Why the cell is not documented.
        reason: String,
    },
    /// The runtime cannot evaluate this schedule text.
    Refused {
        /// Why the runtime refused.
        reason: String,
    },
}

/// One affected wall time and every runtime's answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayRow {
    /// The affected local wall time.
    pub wall: jiff::civil::DateTime,
    /// The wall-time class of `wall`.
    pub class: WallClass,
    /// One cell per requested runtime, in request order.
    pub cells: Vec<ReplayCell>,
}

/// The result of one DST replay.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayVerdict {
    /// The replayed zone.
    pub zone: ZoneSpec,
    /// The transition instant that was replayed.
    pub transition: Timestamp,
    /// The affected wall times, in ascending order.
    pub rows: Vec<ReplayRow>,
    /// The earliest instant where two decided runtimes disagree.
    pub first_divergence: Option<Witness>,
    /// The policy row id used for each requested runtime, in request order.
    pub rows_used: Vec<&'static str>,
}

/// Replay a calendar schedule through one DST transition under several runtimes.
pub fn replay(
    schedule: &Schedule,
    zone: &ZoneSpec,
    runtimes: &[Runtime],
    around: ReplayAround,
    q: &DecideCtx<'_>,
) -> Result<ReplayVerdict, Diagnostics> {
    let calendar = calendar_of(schedule)?;
    let zone_ref = ZoneRef::from_spec(zone).map_err(Diagnostics::one)?;
    let mut cache = TransitionCache::new(&zone_ref);
    let transition = find_transition(&zone_ref, &mut cache, around, q.from)?;
    let (policies, rows_used) = runtime_rows(&zone_ref, runtimes)?;
    let (low, high) = wall_interval(&transition);
    let walls = matching_walls(calendar, low, high)?;
    let class = schedule.flags.dst_class();
    let mut rows = Vec::with_capacity(walls.len());
    for wall in walls {
        let wall_class = classify(wall, &zone_ref, &mut cache).class();
        if wall_class == WallClass::Normal {
            continue;
        }
        let mut cells = Vec::with_capacity(policies.len());
        for policy in &policies {
            cells.push(cell_for(
                wall,
                &zone_ref,
                policy,
                class,
                &mut cache,
                &transition,
            )?);
        }
        rows.push(ReplayRow {
            wall: civil_from_wall_seconds(wall)?,
            class: wall_class,
            cells,
        });
    }
    let first_divergence = first_divergence(schedule, zone, &policies, &rows, q.certifier)?;
    Ok(ReplayVerdict {
        zone: zone.clone(),
        transition: timestamp(transition.at)?,
        rows,
        first_divergence,
        rows_used,
    })
}

fn calendar_of(schedule: &Schedule) -> Result<&CalendarSpec, Diagnostics> {
    match &schedule.trigger {
        Trigger::Calendar(calendar) if calendar.nondeterministic => Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::NondeterministicField),
        )),
        Trigger::Calendar(calendar) => Ok(calendar),
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => {
            let mut diagnostic = Diagnostic::new(ErrorCode::NotTimeBased);
            diagnostic.message = "replay needs a calendar schedule".to_string();
            Err(Diagnostics::one(diagnostic))
        }
    }
}

fn runtime_rows(
    zone: &ZoneRef,
    runtimes: &[Runtime],
) -> Result<(Vec<&'static PolicyRow>, Vec<&'static str>), Diagnostics> {
    let mut policies = Vec::with_capacity(runtimes.len());
    let mut ids = Vec::with_capacity(runtimes.len());
    for runtime in runtimes {
        let row = default_row(*runtime, zone).map_err(Diagnostics::one)?;
        ids.push(row.id);
        policies.push(row);
    }
    Ok((policies, ids))
}

fn find_transition(
    zone: &ZoneRef,
    cache: &mut TransitionCache,
    around: ReplayAround,
    now: Timestamp,
) -> Result<Transition, Diagnostics> {
    match around {
        ReplayAround::NextTransition => {
            let from = now.as_second();
            let to = two_years_later(from);
            cache.ensure(zone, from, to).map_err(Diagnostics::one)?;
            cache
                .in_range(from, to.saturating_add(1))
                .first()
                .copied()
                .ok_or_else(no_transition)
        }
        ReplayAround::Date(date) => {
            let start = date_start(date);
            let before = DAY.saturating_mul(2);
            let after = DAY.saturating_mul(3);
            let from = start.saturating_sub(before);
            let to = start.saturating_add(after);
            cache.ensure(zone, from, to).map_err(Diagnostics::one)?;
            let end = start.saturating_add(DAY);
            let found = cache.in_range(from, to).iter().copied().find(|candidate| {
                let (low, high) = wall_interval(candidate);
                low < end && start < high
            });
            Ok(found.unwrap_or(Transition {
                at: start,
                before: 0,
                after: 0,
            }))
        }
    }
}

fn no_transition() -> Diagnostics {
    Diagnostics::one(Diagnostic::new(WarningCode::NoTransitionInRange))
}

fn two_years_later(seconds: i64) -> i64 {
    let days = floor_div(seconds, DAY);
    let time = floor_mod(seconds, DAY);
    let (year, month, day) = civil_from_days(days);
    let later_year = year.saturating_add(2);
    let day = day.min(month_len(later_year, month));
    days_from_civil(later_year, month, day)
        .saturating_mul(DAY)
        .saturating_add(time)
}

fn date_start(date: Date) -> i64 {
    let year = i32::from(date.year());
    let month = u8::try_from(date.month()).unwrap_or(1);
    let day = u8::try_from(date.day()).unwrap_or(1);
    days_from_civil(year, month, day).saturating_mul(DAY)
}

fn wall_interval(transition: &Transition) -> (i64, i64) {
    let before = transition.wall_before();
    let after = transition.wall_after();
    if transition.delta() > 0 {
        (before, after)
    } else {
        (after, before)
    }
}

fn matching_walls(calendar: &CalendarSpec, low: i64, high: i64) -> Result<Vec<i64>, Diagnostics> {
    if low >= high {
        return Ok(Vec::new());
    }
    if calendar.nondeterministic {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::NondeterministicField,
        )));
    }
    let mut day_cache = DaySetCache::new();
    let days = DaySource::new(calendar, &mut day_cache);
    let times = TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let first_day = floor_div(low, DAY);
    let last_day = floor_div(high.saturating_sub(1), DAY);
    let mut walls = Vec::new();
    let mut day = first_day;
    while day <= last_day {
        if days.matches(day) {
            let base = day.saturating_mul(DAY);
            for time in times.tods() {
                let wall = base.saturating_add(i64::from(time));
                if wall >= low && wall < high {
                    walls.push(wall);
                }
            }
        }
        day = day.saturating_add(1);
    }
    Ok(walls)
}

fn cell_for(
    wall: i64,
    zone: &ZoneRef,
    row: &PolicyRow,
    class: DstClass,
    cache: &mut TransitionCache,
    transition: &Transition,
) -> Result<ReplayCell, Diagnostics> {
    match resolve(wall, zone, row, class, cache) {
        Resolved::None => Ok(ReplayCell::Skipped),
        Resolved::One(instant, _) => {
            let expected = wall.saturating_sub(i64::from(transition.before));
            if transition.delta() > 0 && instant != expected {
                Ok(ReplayCell::Moved {
                    to: timestamp(instant)?,
                })
            } else {
                Ok(ReplayCell::Fires(vec![timestamp(instant)?]))
            }
        }
        Resolved::Two(first, second) => Ok(ReplayCell::Fires(vec![
            timestamp(first)?,
            timestamp(second)?,
        ])),
        Resolved::RuntimeDependent(reason) => Ok(ReplayCell::RuntimeDependent { reason }),
    }
}

fn first_divergence(
    schedule: &Schedule,
    zone: &ZoneSpec,
    policies: &[&PolicyRow],
    rows: &[ReplayRow],
    certifier: Option<&dyn Certifier>,
) -> Result<Option<Witness>, Diagnostics> {
    let mut fired_sets: Vec<BTreeSet<i64>> = policies.iter().map(|_| BTreeSet::new()).collect();
    let mut decided = vec![true; policies.len()];
    for row in rows {
        for (index, cell) in row.cells.iter().enumerate() {
            let Some(instants) = fired_sets.get_mut(index) else {
                continue;
            };
            let Some(flag) = decided.get_mut(index) else {
                continue;
            };
            match cell {
                ReplayCell::Fires(items) => {
                    for item in items {
                        instants.insert(item.as_second());
                    }
                }
                ReplayCell::Moved { to } => {
                    instants.insert(to.as_second());
                }
                ReplayCell::Skipped => {}
                ReplayCell::RuntimeDependent { .. } | ReplayCell::Refused { .. } => *flag = false,
            }
        }
    }
    let mut candidates = BTreeSet::new();
    for (index, instants) in fired_sets.iter().enumerate() {
        if decided.get(index).copied().unwrap_or(false) {
            candidates.extend(instants.iter().copied());
        }
    }
    for instant in candidates {
        let mut left = None;
        let mut right = None;
        for (index, instants) in fired_sets.iter().enumerate() {
            if !decided.get(index).copied().unwrap_or(false) {
                continue;
            }
            let does_fire = instants.contains(&instant);
            if does_fire && left.is_none() {
                left = Some(index);
            }
            if !does_fire && right.is_none() {
                right = Some(index);
            }
        }
        if let (Some(left), Some(right)) = (left, right) {
            let witness =
                divergence_witness(schedule, zone, policies, left, right, instant, certifier)?;
            return Ok(Some(witness));
        }
    }
    Ok(None)
}

fn divergence_witness(
    schedule: &Schedule,
    zone: &ZoneSpec,
    policies: &[&PolicyRow],
    left: usize,
    right: usize,
    instant: i64,
    certifier: Option<&dyn Certifier>,
) -> Result<Witness, Diagnostics> {
    let left_row = policies
        .get(left)
        .ok_or_else(|| invariant("replay left runtime index is out of range"))?;
    let right_row = policies
        .get(right)
        .ok_or_else(|| invariant("replay right runtime index is out of range"))?;
    let proof = match certifier {
        None => Certification::NotCertified,
        Some(certifier) => certify_pair(
            certifier,
            schedule,
            zone,
            left_row.id,
            right_row.id,
            instant,
        )?,
    };
    Ok(Witness {
        instant: timestamp(instant)?,
        left_fires: true,
        right_fires: false,
        certified: proof,
    })
}

fn certify_pair(
    certifier: &dyn Certifier,
    schedule: &Schedule,
    zone: &ZoneSpec,
    left_row: &str,
    right_row: &str,
    instant: i64,
) -> Result<Certification, Diagnostics> {
    let left = certifier.fires_at(schedule, zone, left_row, instant);
    let right = certifier.fires_at(schedule, zone, right_row, instant);
    match (left, right) {
        (Ok(true), Ok(false)) => Ok(Certification::Certified {
            oracle: certifier.name(),
        }),
        (Err(_), _) | (_, Err(_)) => Ok(Certification::NotCertified),
        (Ok(left_fires), Ok(right_fires)) => Err(mismatch(
            certifier,
            schedule,
            zone,
            left_row,
            right_row,
            instant,
            (left_fires, right_fires),
        )),
    }
}

fn mismatch(
    certifier: &dyn Certifier,
    schedule: &Schedule,
    zone: &ZoneSpec,
    left_row: &str,
    right_row: &str,
    instant: i64,
    oracle: (bool, bool),
) -> Diagnostics {
    let at = Timestamp::from_second(instant)
        .map_or_else(|_| instant.to_string(), |value| value.to_string());
    let message = format!(
        "internal model mismatch at {at}: the certifier disagrees with replay\n\
         core left: row {left_row} fires=true\n\
         core right: row {right_row} fires=false\n\
         oracle left: fires={} {}\n\
         oracle right: fires={} {}",
        oracle.0,
        certifier.explain_at(schedule, zone, left_row, instant),
        oracle.1,
        certifier.explain_at(schedule, zone, right_row, instant),
    );
    let mut diagnostic = Diagnostic::new(ErrorCode::InternalModelMismatch);
    diagnostic.message = message;
    Diagnostics::one(diagnostic)
}

fn timestamp(seconds: i64) -> Result<Timestamp, Diagnostics> {
    Timestamp::from_second(seconds)
        .map_err(|_| Diagnostics::one(Diagnostic::new(ErrorCode::InstantOutOfRange)))
}

fn invariant(reason: &'static str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", reason))
}
