//! Fixed-offset decisions via UTC-day signatures and a cyclic day scan.

use crate::cal::{CYCLE_DAYS, floor_div};
use crate::error::CoreError;
use crate::ir::CalendarSpec;

use super::DecideState;
use super::source::{Difference, FixedSource, Outcome, Relation, SodSet};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;
/// Number of signature indexes: five neighbouring day bits.
const SIGNATURES: usize = 32;

/// How two UTC-day signature sets relate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetRelation {
    /// Identical sets.
    Equal,
    /// The left is a proper subset of the right.
    LeftSubset,
    /// The right is a proper subset of the left.
    RightSubset,
    /// They intersect but neither contains the other.
    Meet,
    /// They are disjoint.
    Disjoint,
}

impl SetRelation {
    fn of(left: &SodSet, right: &SodSet) -> Self {
        if left == right {
            Self::Equal
        } else if left.is_subset_of(right) {
            Self::LeftSubset
        } else if right.is_subset_of(left) {
            Self::RightSubset
        } else if left.intersects(right) {
            Self::Meet
        } else {
            Self::Disjoint
        }
    }

    fn holds(self, relation: Relation) -> bool {
        match relation {
            Relation::Eq => self == Self::Equal,
            Relation::Subset => matches!(self, Self::Equal | Self::LeftSubset),
            Relation::Overlap => self != Self::Disjoint,
        }
    }
}

fn relation_table(
    left: &FixedSource,
    right: &FixedSource,
) -> Result<[[SetRelation; SIGNATURES]; SIGNATURES], CoreError> {
    let mut table = [[SetRelation::Disjoint; SIGNATURES]; SIGNATURES];
    for (left_index, row) in table.iter_mut().enumerate() {
        let left_set = left
            .signature(left_index)
            .ok_or(CoreError::Invariant("signature index outside the table"))?;
        for (right_index, cell) in row.iter_mut().enumerate() {
            let right_set = right
                .signature(right_index)
                .ok_or(CoreError::Invariant("signature index outside the table"))?;
            *cell = SetRelation::of(left_set, right_set);
        }
    }
    Ok(table)
}

/// Decide `relation` for two calendars whose fixed offsets differ.
pub(crate) fn decide_fixed(
    left: &CalendarSpec,
    right: &CalendarSpec,
    left_offset: i32,
    right_offset: i32,
    relation: Relation,
    from: i64,
    state: &mut DecideState,
) -> Result<Outcome, CoreError> {
    let left_source = FixedSource::new(left, left_offset, &mut state.dayset_cache);
    let right_source = FixedSource::new(right, right_offset, &mut state.dayset_cache);
    let table = relation_table(&left_source, &right_source)?;
    let start_day = floor_div(from, DAY_SECONDS);
    let start_sod = u32::try_from(from.saturating_sub(start_day.saturating_mul(DAY_SECONDS)))
        .map_err(|_| CoreError::Invariant("decision start second out of range"))?;
    for day_offset in 0..=i64::from(CYCLE_DAYS) {
        state.charge(2)?;
        let unix_day = start_day.saturating_add(day_offset);
        let left_index = left_source.signature_index(unix_day);
        let right_index = right_source.signature_index(unix_day);
        let relation_class = table
            .get(left_index)
            .and_then(|row| row.get(right_index))
            .copied()
            .ok_or(CoreError::Invariant("signature index outside the table"))?;
        let holds = relation_class.holds(relation);
        let probe = if relation.seeks_meeting() {
            holds
        } else {
            !holds
        };
        if !probe {
            continue;
        }
        let low = if day_offset == 0 { start_sod } else { 0 };
        if let Some(difference) = probe_day(
            &left_source,
            &right_source,
            left_index,
            right_index,
            relation,
            unix_day,
            low,
        )? {
            return Ok(Outcome {
                holds: relation.seeks_meeting(),
                witness: Some(difference),
            });
        }
    }
    Ok(Outcome {
        holds: !relation.seeks_meeting(),
        witness: None,
    })
}

fn probe_day(
    left: &FixedSource,
    right: &FixedSource,
    left_index: usize,
    right_index: usize,
    relation: Relation,
    unix_day: i64,
    low: u32,
) -> Result<Option<Difference>, CoreError> {
    let left_set = left
        .signature(left_index)
        .ok_or(CoreError::Invariant("signature index outside the table"))?;
    let right_set = right
        .signature(right_index)
        .ok_or(CoreError::Invariant("signature index outside the table"))?;
    let found = match relation {
        Relation::Eq => left_set
            .first_difference(right_set, low)
            .map(|sod| (sod, left_set.contains(sod), right_set.contains(sod))),
        Relation::Subset => left_set
            .first_in_self_not_other(right_set, low)
            .map(|sod| (sod, true, false)),
        Relation::Overlap => left_set
            .first_in_both(right_set, low)
            .map(|sod| (sod, true, true)),
    };
    let Some((sod, left_fires, right_fires)) = found else {
        return Ok(None);
    };
    let at = unix_day
        .checked_mul(DAY_SECONDS)
        .and_then(|seconds| seconds.checked_add(i64::from(sod)))
        .ok_or(CoreError::Invariant("witness instant out of range"))?;
    Ok(Some(Difference {
        at,
        left_fires,
        right_fires,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decide::DecideState;
    use crate::decide::source::Relation;
    use crate::ir::{Bits7, Bits12, Bits24, Bits60, DayCombine, DayRule, DowItem, YearSpec};
    use jiff::Timestamp;

    fn from(text: &str) -> i64 {
        text.parse::<Timestamp>().expect("test instant").as_second()
    }

    fn every_day(minutes: &[u8], hours: &[u8]) -> CalendarSpec {
        let mut min = Bits60::empty();
        let mut hour = Bits24::empty();
        for value in minutes {
            min.insert(*value).expect("minute fits");
        }
        for value in hours {
            hour.insert(*value).expect("hour fits");
        }
        CalendarSpec {
            seconds: {
                let mut sec = Bits60::empty();
                sec.insert(0).expect("second fits");
                sec
            },
            minutes: min,
            hours: hour,
            day: DayRule {
                combine: DayCombine::DowOnly,
                dom: Vec::new(),
                dow: vec![DowItem::Days(Bits7::full())],
            },
            months: Bits12::full(),
            years: YearSpec::Any,
            nondeterministic: false,
        }
    }

    #[test]
    fn fixed_offset_0545_keeps_minute_alignment() {
        let utc = every_day(&[15], &(0..=23).collect::<Vec<u8>>());
        let kathmandu = every_day(&[0], &(0..=23).collect::<Vec<u8>>());
        let result = decide_fixed(
            &utc,
            &kathmandu,
            0,
            20_700,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(result.holds);
        assert!(result.witness.is_none());
    }

    #[test]
    fn fixed_offset_0545_never_aligns_with_utc_minute_zero() {
        let utc = every_day(&[0], &(0..=23).collect::<Vec<u8>>());
        let kathmandu = every_day(&[0], &(0..=23).collect::<Vec<u8>>());
        let result = decide_fixed(
            &utc,
            &kathmandu,
            0,
            20_700,
            Relation::Overlap,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(!result.holds);
        assert!(result.witness.is_none());
    }

    #[test]
    fn fixed_offset_witness_is_the_first_difference_at_or_after_from() {
        let utc = every_day(&[0], &[0]);
        let shifted = every_day(&[0], &[0]);
        let result = decide_fixed(
            &utc,
            &shifted,
            0,
            19_800,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(!result.holds);
        let witness = result.witness.expect("witness");
        assert_eq!(witness.at, from("2026-12-18T18:30:00Z"));
        assert!(!witness.left_fires);
        assert!(witness.right_fires);
    }

    #[test]
    fn equal_offsets_take_the_product_path() {
        let schedule = every_day(&[0], &[9]);
        let result = crate::decide::utc::decide_product(
            &schedule,
            &schedule,
            0,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(result.holds);
    }

    #[test]
    fn wide_positive_offset_moves_local_midnight_to_the_previous_utc_day() {
        let utc = every_day(&[0], &[0]);
        let shifted = every_day(&[0], &[0]);
        let result = decide_fixed(
            &utc,
            &shifted,
            0,
            90_000,
            Relation::Eq,
            from("2026-12-18T18:00:00Z"),
            &mut DecideState::new(),
        )
        .expect("decision");
        assert!(!result.holds);
        let witness = result.witness.expect("witness");
        assert!(witness.at >= from("2026-12-18T18:00:00Z"));
    }
}
