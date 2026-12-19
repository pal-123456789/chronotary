//! Lemma P decisions on the product of a day set and a time-of-day set.

use std::sync::Arc;

use crate::cal::{CYCLE_DAYS, DaySet, DaySetCache, cycle_day, floor_div};
use crate::error::CoreError;
use crate::ir::CalendarSpec;

use super::source::{Difference, Outcome, Relation, SodSet};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;

struct Product {
    days: Arc<DaySet>,
    times: SodSet,
}

impl Product {
    fn new(calendar: &CalendarSpec, cache: &mut DaySetCache) -> Self {
        Self {
            days: cache.get_or_build(&calendar.day, calendar.months),
            times: SodSet::from_times(calendar.seconds, calendar.minutes, calendar.hours),
        }
    }

    fn is_empty(&self) -> bool {
        self.days.is_empty() || self.times.is_empty()
    }
}

/// The first firing of a UTC/fixed calendar at or after `from`, in unix seconds.
pub(crate) fn first_firing(
    calendar: &CalendarSpec,
    offset: i32,
    from: i64,
    cache: &mut DaySetCache,
) -> Result<Option<i64>, CoreError> {
    let product = Product::new(calendar, cache);
    if product.is_empty() {
        return Ok(None);
    }
    let local_from = from
        .checked_add(i64::from(offset))
        .ok_or(CoreError::Invariant("decision start out of range"))?;
    Ok(first_in_product(
        &product.days,
        &product.times,
        local_from,
        offset,
    ))
}

/// Decide `relation` for two calendars that share one fixed offset.
pub(crate) fn decide_product(
    left: &CalendarSpec,
    right: &CalendarSpec,
    offset: i32,
    relation: Relation,
    from: i64,
    state: &mut crate::decide::DecideState,
) -> Result<Outcome, CoreError> {
    let left_product = Product::new(left, &mut state.dayset_cache);
    let right_product = Product::new(right, &mut state.dayset_cache);
    let local_from = from
        .checked_add(i64::from(offset))
        .ok_or(CoreError::Invariant("decision start out of range"))?;
    let empty_left = left_product.is_empty();
    let empty_right = right_product.is_empty();
    match relation {
        Relation::Eq => decide_eq(
            &left_product,
            &right_product,
            empty_left,
            empty_right,
            local_from,
            offset,
        ),
        Relation::Subset => Ok(decide_subset(
            &left_product,
            &right_product,
            empty_left,
            empty_right,
            local_from,
            offset,
        )),
        Relation::Overlap => Ok(decide_overlap(
            &left_product,
            &right_product,
            local_from,
            offset,
        )),
    }
}

fn decide_eq(
    left: &Product,
    right: &Product,
    empty_left: bool,
    empty_right: bool,
    local_from: i64,
    offset: i32,
) -> Result<Outcome, CoreError> {
    if empty_left && empty_right {
        return Ok(Outcome {
            holds: true,
            witness: None,
        });
    }
    if empty_left != empty_right {
        // WHY: a product is empty iff a factor is empty, so the non-empty side's first firing settles it (Lemma P).
        let (product, left_fires) = if empty_left {
            (right, false)
        } else {
            (left, true)
        };
        let at = first_in_product(&product.days, &product.times, local_from, offset)
            .ok_or(CoreError::Invariant("non-empty product has no firing"))?;
        return Ok(Outcome {
            holds: false,
            witness: Some(Difference {
                at,
                left_fires,
                right_fires: !left_fires,
            }),
        });
    }
    if left.days == right.days && left.times == right.times {
        return Ok(Outcome {
            holds: true,
            witness: None,
        });
    }
    Ok(Outcome {
        holds: false,
        witness: first_difference(left, right, local_from, offset),
    })
}

fn decide_subset(
    left: &Product,
    right: &Product,
    empty_left: bool,
    empty_right: bool,
    local_from: i64,
    offset: i32,
) -> Outcome {
    if empty_left {
        return Outcome {
            holds: true,
            witness: None,
        };
    }
    if empty_right {
        let at = first_in_product(&left.days, &left.times, local_from, offset);
        return Outcome {
            holds: false,
            witness: at.map(|at| Difference {
                at,
                left_fires: true,
                right_fires: false,
            }),
        };
    }
    let days_subset = left.days.and_not(&right.days).is_empty();
    let times_subset = left.times.is_subset_of(&right.times);
    if days_subset && times_subset {
        return Outcome {
            holds: true,
            witness: None,
        };
    }
    Outcome {
        holds: false,
        witness: first_left_only(left, right, local_from, offset),
    }
}

fn decide_overlap(left: &Product, right: &Product, local_from: i64, offset: i32) -> Outcome {
    let common_days = left.days.and(&right.days);
    let common_times = left.times.and(&right.times);
    if common_days.is_empty() || common_times.is_empty() {
        return Outcome {
            holds: false,
            witness: None,
        };
    }
    let witness =
        first_in_product(&common_days, &common_times, local_from, offset).map(|at| Difference {
            at,
            left_fires: true,
            right_fires: true,
        });
    Outcome {
        holds: true,
        witness,
    }
}

fn first_difference(
    left: &Product,
    right: &Product,
    local_from: i64,
    offset: i32,
) -> Option<Difference> {
    let left_only = first_left_only(left, right, local_from, offset);
    let right_only = first_right_only(left, right, local_from, offset);
    match (left_only, right_only) {
        (Some(a), Some(b)) => Some(if a.at <= b.at { a } else { b }),
        (Some(a), None) => Some(a),
        (None, b) => b,
    }
}

fn first_left_only(
    left: &Product,
    right: &Product,
    local_from: i64,
    offset: i32,
) -> Option<Difference> {
    let candidates = [
        (left.days.and_not(&right.days), left.times.clone()),
        (left.days.and(&right.days), left.times.and_not(&right.times)),
    ];
    candidates
        .iter()
        .filter_map(|(days, times)| first_in_product(days, times, local_from, offset))
        .map(|at| Difference {
            at,
            left_fires: true,
            right_fires: false,
        })
        .min_by_key(|difference| difference.at)
}

fn first_right_only(
    left: &Product,
    right: &Product,
    local_from: i64,
    offset: i32,
) -> Option<Difference> {
    let candidates = [
        (right.days.and_not(&left.days), right.times.clone()),
        (left.days.and(&right.days), right.times.and_not(&left.times)),
    ];
    candidates
        .iter()
        .filter_map(|(days, times)| first_in_product(days, times, local_from, offset))
        .map(|at| Difference {
            at,
            left_fires: false,
            right_fires: true,
        })
        .min_by_key(|difference| difference.at)
}

fn first_in_product(days: &DaySet, times: &SodSet, local_from: i64, offset: i32) -> Option<i64> {
    if days.is_empty() || times.is_empty() {
        return None;
    }
    let start_day = floor_div(local_from, DAY_SECONDS);
    let start_sod =
        u32::try_from(local_from.saturating_sub(start_day.saturating_mul(DAY_SECONDS))).ok()?;
    let start_cycle = cycle_day(start_day);
    let first_cycle = days.next_set_at_or_after(start_cycle)?;
    let mut delta = cyclic_delta(start_cycle, first_cycle);
    let sod = if delta == 0 {
        if let Some(sod) = times.first_at_or_after(start_sod) {
            sod
        } else {
            delta = next_day_delta(days, start_cycle)?;
            times.first()?
        }
    } else {
        times.first()?
    };
    let wall = start_day
        .checked_add(delta)?
        .checked_mul(DAY_SECONDS)?
        .checked_add(i64::from(sod))?;
    wall.checked_sub(i64::from(offset))
}

fn cyclic_delta(from: u32, to: u32) -> i64 {
    if to >= from {
        i64::from(to.saturating_sub(from))
    } else {
        i64::from(CYCLE_DAYS.saturating_sub(from)).saturating_add(i64::from(to))
    }
}

fn next_day_delta(days: &DaySet, start_cycle: u32) -> Option<i64> {
    let next_start = start_cycle.checked_add(1)?;
    let next = if next_start >= CYCLE_DAYS {
        days.next_set_at_or_after(0)?
    } else {
        days.next_set_at_or_after(next_start)?
    };
    Some(cyclic_delta(start_cycle, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decide::{DecideState, Relation};
    use crate::ir::{Bits7, Bits12, Bits24, Bits60, DayCombine, DayRule, DowItem, YearSpec};
    use jiff::Timestamp;

    fn from(text: &str) -> i64 {
        text.parse::<Timestamp>().expect("test instant").as_second()
    }

    fn calendar(minutes: &[u8], hours: &[u8], weekdays: &[u8]) -> CalendarSpec {
        let mut seconds = Bits60::empty();
        seconds.insert(0).expect("second fits");
        let mut min = Bits60::empty();
        for value in minutes {
            min.insert(*value).expect("minute fits");
        }
        let mut hour = Bits24::empty();
        for value in hours {
            hour.insert(*value).expect("hour fits");
        }
        let mut dow = Bits7::empty();
        for value in weekdays {
            dow.insert(*value).expect("weekday fits");
        }
        CalendarSpec {
            seconds,
            minutes: min,
            hours: hour,
            day: DayRule {
                combine: DayCombine::DowOnly,
                dom: Vec::new(),
                dow: vec![DowItem::Days(dow)],
            },
            months: Bits12::full(),
            years: YearSpec::Any,
            nondeterministic: false,
        }
    }

    #[test]
    fn lemma_p_empty_products_are_equal() {
        let empty = calendar(&[], &[], &[]);
        let result = decide_product(
            &empty,
            &empty,
            0,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(result.holds);
        assert!(result.witness.is_none());
    }

    #[test]
    fn lemma_p_empty_against_nonempty_uses_the_nonempty_first_firing() {
        let empty = calendar(&[], &[], &[]);
        let daily = calendar(&[0], &[0], &[1, 2, 3, 4, 5, 6, 7]);
        let result = decide_product(
            &empty,
            &daily,
            0,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(!result.holds);
        let witness = result.witness.expect("witness");
        assert_eq!(witness.at, from("2026-12-19T00:00:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
    }

    #[test]
    fn lemma_p_products_are_compared_by_both_factors() {
        let a = calendar(&[0], &[0], &[1, 2, 3, 4, 5]);
        let b = calendar(&[0], &[0], &[1, 2, 3, 4, 5]);
        assert!(
            decide_product(
                &a,
                &b,
                0,
                Relation::Eq,
                from("2026-12-18T18:00:00Z"),
                &mut DecideState::new()
            )
            .expect("decision")
            .holds
        );
        let c = calendar(&[0], &[0], &[1, 2, 3, 4]);
        assert!(
            decide_product(
                &c,
                &a,
                0,
                Relation::Subset,
                from("2026-12-18T18:00:00Z"),
                &mut DecideState::new()
            )
            .expect("decision")
            .holds
        );
        assert!(
            !decide_product(
                &a,
                &c,
                0,
                Relation::Subset,
                from("2026-12-18T18:00:00Z"),
                &mut DecideState::new()
            )
            .expect("decision")
            .holds
        );
    }

    #[test]
    fn lemma_p_witness_is_the_earliest_difference_not_the_first_differing_day() {
        let left = calendar(&[0], &[9], &[1, 2, 3, 4, 5]);
        let right = calendar(&[0], &[10], &[1, 2, 3, 4]);
        let result = decide_product(
            &left,
            &right,
            0,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(!result.holds);
        let witness = result.witness.expect("witness");
        assert_eq!(witness.at, from("2026-12-21T09:00:00Z"));
        assert!(witness.left_fires);
        assert!(!witness.right_fires);
    }

    #[test]
    fn first_firing_search_moves_to_the_next_day_when_the_time_has_passed() {
        let schedule = calendar(&[0], &[9], &[6, 7]);
        let first = first_firing(
            &schedule,
            0,
            from("2026-12-19T10:00:00Z"),
            &mut DaySetCache::new(),
        )
        .expect("no error")
        .expect("a firing");
        assert_eq!(first, from("2026-12-20T09:00:00Z"));
    }

    #[test]
    fn first_firing_uses_the_offset_for_both_the_start_and_the_result() {
        let schedule = calendar(&[0], &[0], &[1, 2, 3, 4, 5, 6, 7]);
        let first = first_firing(
            &schedule,
            20_700,
            from("2026-12-18T18:00:00Z"),
            &mut DaySetCache::new(),
        )
        .expect("no error")
        .expect("a firing");
        assert_eq!(first, from("2026-12-18T18:15:00Z"));
    }
}
