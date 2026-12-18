//! Independent civil-date arithmetic: 400-year blocks, then years, then months.
//!
//! This walk is deliberately different from the core's Hinnant formula, so a shared
//! formula bug cannot hide.

/// Days in one 400-year Gregorian block.
const DAYS_PER_400_YEARS: i64 = 146_097;

/// Returns true when `y` is a leap year in the proleptic Gregorian calendar.
pub fn is_leap(y: i64) -> bool {
    y.rem_euclid(4) == 0 && (y.rem_euclid(100) != 0 || y.rem_euclid(400) == 0)
}

/// Returns the number of days in `y`: 365 or 366.
pub fn days_in_year(y: i64) -> i64 {
    if is_leap(y) { 366 } else { 365 }
}

/// Returns the number of days in month `m` of year `y`; 0 for a month outside 1..=12.
pub fn days_in_month(y: i64, m: u8) -> u8 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Converts days since 1970-01-01 to a proleptic Gregorian date.
pub fn civil(unix_day: i64) -> (i64, u8, u8) {
    let blocks = unix_day.div_euclid(DAYS_PER_400_YEARS);
    let mut rest = unix_day.rem_euclid(DAYS_PER_400_YEARS);
    let mut year = 1970_i64.saturating_add(blocks.saturating_mul(400));
    while rest >= days_in_year(year) {
        rest -= days_in_year(year);
        year = year.saturating_add(1);
    }
    let mut month: u8 = 1;
    while month < 12 && rest >= i64::from(days_in_month(year, month)) {
        rest -= i64::from(days_in_month(year, month));
        month += 1;
    }
    let day = u8::try_from(rest + 1).unwrap_or(1);
    (year, month, day)
}

/// Converts a proleptic Gregorian date to days since 1970-01-01.
///
/// Years far outside the supported range saturate instead of overflowing.
pub fn unix_day(y: i64, m: u8, d: u8) -> i64 {
    let shifted = y.saturating_sub(1970);
    let blocks = shifted.div_euclid(400);
    let mut days = blocks.saturating_mul(DAYS_PER_400_YEARS);
    let mut year = 1970_i64.saturating_add(blocks.saturating_mul(400));
    while year < y {
        days = days.saturating_add(days_in_year(year));
        year = year.saturating_add(1);
    }
    for month in 1..m {
        days = days.saturating_add(i64::from(days_in_month(y, month)));
    }
    days.saturating_add(i64::from(d) - 1)
}

/// Returns the ISO weekday of a unix day (`1` = Monday .. `7` = Sunday).
pub fn weekday(unix_day: i64) -> u8 {
    let iso = (unix_day.rem_euclid(7) + 3).rem_euclid(7) + 1;
    u8::try_from(iso).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::{civil, unix_day, weekday};

    const CIVIL40: &str = include_str!("../../../fixtures/oracle/civil40.csv");

    /// The civil walk must reproduce 40 hand-derived dates, or every later witness is suspect.
    /// EC-ORA-011
    #[test]
    fn t_11_011_civil_table_matches_forty_hand_picked_dates() {
        let mut rows = 0;
        for line in CIVIL40.lines().skip(1) {
            let mut columns = line.split(',');
            let date = columns.next().expect("date");
            let day = columns
                .next()
                .expect("unix day")
                .parse::<i64>()
                .expect("unix day");
            let iso = columns
                .next()
                .expect("weekday")
                .parse::<u8>()
                .expect("weekday");
            assert!(columns.next().is_none(), "extra column in {line}");
            let mut parts = date.split('-');
            let year = parts.next().expect("year").parse::<i64>().expect("year");
            let month = parts.next().expect("month").parse::<u8>().expect("month");
            let dom = parts.next().expect("day").parse::<u8>().expect("day");
            assert_eq!(unix_day(year, month, dom), day, "unix_day {date}");
            assert_eq!(civil(day), (year, month, dom), "civil {date}");
            assert_eq!(weekday(day), iso, "weekday {date}");
            rows += 1;
        }
        assert_eq!(rows, 40, "fixture must hold 40 dates");
    }

    /// The 400-year block walk must land exactly on the 2369/2370 block boundary.
    /// EC-ORA-027
    #[test]
    fn t_11_042_civil_handles_the_146097_day_block_boundary() {
        assert_eq!(civil(146_096), (2369, 12, 31));
        assert_eq!(civil(146_097), (2370, 1, 1));
        assert_eq!(unix_day(2369, 12, 31), 146_096);
        assert_eq!(unix_day(2370, 1, 1), 146_097);
    }
}
