//! The 400-year cycle: constants, indexing and the month table.

use std::sync::LazyLock;

use super::civil::{floor_div, floor_mod, month_len};

/// Days in one 400-year Gregorian cycle.
pub(crate) const CYCLE_DAYS: u32 = 146_097;
/// Weeks in one 400-year Gregorian cycle; `146_097 / 7` exactly.
pub(crate) const CYCLE_WEEKS: u32 = 20_871;
/// Months in one 400-year Gregorian cycle.
pub(crate) const CYCLE_MONTHS: usize = 4_800;
/// Unix day of cycle day 0: 2000-03-01, a Wednesday.
///
/// WHY: cycle origin is 2000-03-01 so leap day is the last day of each cycle year; Hinnant's era math lines up exactly.
pub(crate) const CYCLE_ORIGIN_UNIX_DAY: i64 = 11_017;

/// One month of the 400-year month table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MonthInfo {
    /// Cycle day of the first of the month.
    pub start: u32,
    /// Years since 2000, in `0..=400`.
    pub year_off: u16,
    /// Month number, 1 through 12.
    pub month: u8,
    /// Number of days in the month.
    pub len: u8,
    /// ISO weekday of the first of the month, 1 (Monday) through 7 (Sunday).
    pub w1: u8,
}

/// The cycle day of a unix day, in `0..146_097`.
pub(crate) fn cycle_day(unix_day: i64) -> u32 {
    let offset = unix_day.saturating_sub(CYCLE_ORIGIN_UNIX_DAY);
    u32::try_from(floor_mod(offset, i64::from(CYCLE_DAYS))).unwrap_or(0)
}

/// The cycle index of a unix day: 0 for 2000-03-01 through 2400-02-29.
pub(crate) fn cycle_index(unix_day: i64) -> i64 {
    floor_div(
        unix_day.saturating_sub(CYCLE_ORIGIN_UNIX_DAY),
        i64::from(CYCLE_DAYS),
    )
}

/// The unix day of a cycle index and cycle day.
pub(crate) fn unix_day_of(cycle_index: i64, cycle_day: u32) -> i64 {
    CYCLE_ORIGIN_UNIX_DAY
        .saturating_add(cycle_index.saturating_mul(i64::from(CYCLE_DAYS)))
        .saturating_add(i64::from(cycle_day))
}

fn build_months() -> [MonthInfo; CYCLE_MONTHS] {
    let empty = MonthInfo {
        start: 0,
        year_off: 0,
        month: 1,
        len: 0,
        w1: 1,
    };
    let mut table = [empty; CYCLE_MONTHS];
    let mut start: u32 = 0;
    let mut year: i32 = 2000;
    let mut month: u8 = 3;
    let mut w1: u8 = 3;
    for slot in &mut table {
        let len = month_len(year, month);
        let year_off = u16::try_from(year.saturating_sub(2000)).unwrap_or(0);
        *slot = MonthInfo {
            start,
            year_off,
            month,
            len,
            w1,
        };
        start = start.saturating_add(u32::from(len));
        let next = u32::from(w1)
            .saturating_sub(1)
            .saturating_add(u32::from(len))
            .checked_rem(7)
            .unwrap_or(0)
            .saturating_add(1);
        w1 = u8::try_from(next).unwrap_or(1);
        month = month.saturating_add(1);
        if month == 13 {
            month = 1;
            year = year.saturating_add(1);
        }
    }
    debug_assert!(start == CYCLE_DAYS && w1 == 3);
    table
}

static MONTH_TABLE: LazyLock<[MonthInfo; CYCLE_MONTHS]> = LazyLock::new(build_months);

/// The 4,800-month table, starting with March 2000.
pub(crate) fn months() -> &'static [MonthInfo; CYCLE_MONTHS] {
    &MONTH_TABLE
}

// Test ids covered here: T-07-001 T-07-002 T-07-008 T-07-025.
#[cfg(test)]
mod tests {
    use crate::cal::{
        CYCLE_DAYS, CYCLE_MONTHS, CYCLE_ORIGIN_UNIX_DAY, CYCLE_WEEKS, MonthInfo, civil_from_days,
        cycle_day, cycle_index, days_from_civil, months, unix_day_of, weekday_iso,
    };

    /// The released cycle constants must stay equal to their arithmetic identities.
    /// EC-CAL-001
    #[test]
    fn t_07_001_cycle_constants_are_consistent() {
        assert_eq!(CYCLE_DAYS, 146_097);
        assert_eq!(146_097 % 7, 0);
        assert_eq!(146_097 / 7, 20_871);
        assert_eq!(CYCLE_WEEKS, 20_871);
        assert_eq!(CYCLE_DAYS, CYCLE_WEEKS * 7);
        assert_eq!(CYCLE_MONTHS, 4_800);
        assert_eq!(CYCLE_ORIGIN_UNIX_DAY, 11_017);
        assert_eq!(days_from_civil(2000, 3, 1), CYCLE_ORIGIN_UNIX_DAY);
    }

    /// A non-leap century in the middle of the window must not shift 1 January's weekday.
    /// EC-CAL-002
    #[test]
    fn t_07_002_january_first_weekdays_across_2100_are_friday_to_monday() {
        let weekdays: Vec<u8> = (2100..=2103)
            .map(|year| weekday_iso(days_from_civil(year, 1, 1)))
            .collect();
        assert_eq!(weekdays, vec![5, 6, 7, 1]);
    }

    /// Saturday starts must total 684 per cycle, matching the month-table count used by EC-CAL-008.
    /// EC-CAL-008
    #[test]
    fn t_07_008_saturday_firsts_total_684_per_cycle() {
        let count = months().iter().filter(|info| info.w1 == 6).count();
        assert_eq!(count, 684);
    }

    /// The table must close on the cycle origin, or no day-rule repeat is provable.
    /// EC-CAL-025
    #[test]
    fn t_07_025_month_table_closes_the_cycle() {
        let table = months();
        assert_eq!(table.len(), CYCLE_MONTHS);
        assert_eq!(
            table.first().copied(),
            Some(MonthInfo {
                start: 0,
                year_off: 0,
                month: 3,
                len: 31,
                w1: 3,
            })
        );
        let last = table.last().copied().expect("the table has a last month");
        assert_eq!(last.month, 2);
        assert_eq!(last.year_off, 400);
        assert_eq!(last.len, 29);
        assert_eq!(last.w1, 2);
        assert_eq!(last.start, 146_068);
        assert_eq!(
            last.start + u32::from(last.len),
            CYCLE_DAYS,
            "the last month must end at the cycle length"
        );
        let after_last = ((last.w1 - 1 + last.len) % 7) + 1;
        assert_eq!(after_last, 3, "the next month must start on a Wednesday");
        let month_sum: u32 = table.iter().map(|info| u32::from(info.len)).sum();
        assert_eq!(month_sum, CYCLE_DAYS);
    }

    /// The worked February 2027 entry and the unix-day inverse pin the cycle indexing.
    #[test]
    fn cycle_indexing_round_trips_unix_days() {
        assert_eq!(cycle_day(20_805), 9_788);
        assert_eq!(cycle_index(20_805), 0);
        assert_eq!(cycle_day(11_017), 0);
        assert_eq!(cycle_day(11_016), 146_096);
        assert_eq!(cycle_index(11_016), -1);
        assert_eq!(unix_day_of(0, 0), 11_017);
        assert_eq!(unix_day_of(-1, 146_096), 11_016);
        for unix_day in [
            -3_000_000i64,
            -1,
            0,
            11_016,
            11_017,
            20_805,
            157_113,
            3_000_000,
        ] {
            assert_eq!(
                unix_day_of(cycle_index(unix_day), cycle_day(unix_day)),
                unix_day
            );
        }
        let february_2027 = months()
            .iter()
            .find(|info| info.year_off == 27 && info.month == 2)
            .copied()
            .expect("February 2027 is in the cycle");
        assert_eq!(
            february_2027,
            MonthInfo {
                start: 9_833,
                year_off: 27,
                month: 2,
                len: 28,
                w1: 1,
            }
        );
        assert_eq!(days_from_civil(2027, 2, 1), 20_850);
        assert_eq!(civil_from_days(20_850), (2027, 2, 1));
    }

    /// OD-04.E7: the day before the cycle origin is the last cycle day, not 0 or -1.
    #[test]
    fn t_04_107_kani_edge_day_before_cycle_origin_is_last_cycle_day() {
        assert_eq!(cycle_day(11_016), 146_096);
    }
}
