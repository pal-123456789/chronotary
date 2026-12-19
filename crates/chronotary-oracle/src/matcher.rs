//! Naive per-date matcher: every field is evaluated directly from the date.
//!
//! Day rules scan the month's days one by one. This is slow on purpose: it checks
//! one witness, and obviousness beats speed here.

use crate::civil::{days_in_month, unix_day, weekday};
use crate::model::{OCombine, ODom, ODow, OracleSchedule};

/// Returns true when `s` matches the local date and time given by its fields.
pub fn matches(s: &OracleSchedule, y: i64, m: u8, d: u8, hh: u8, mm: u8, ss: u8) -> bool {
    s.seconds.contains(&ss)
        && s.minutes.contains(&mm)
        && s.hours.contains(&hh)
        && day_matches(s, y, m, d)
}

/// Returns true when the schedule's day and year rules match the date.
pub fn day_matches(s: &OracleSchedule, y: i64, m: u8, d: u8) -> bool {
    if !s.months.contains(&m) {
        return false;
    }
    let len = days_in_month(y, m);
    let first_weekday = weekday(unix_day(y, m, 1));
    let date_weekday = weekday(unix_day(y, m, d));
    day_matches_context(s, y, m, d, len, first_weekday, date_weekday)
}

/// Returns true when the day rule matches with the month context already known.
///
/// `len`, `first_weekday` and `date_weekday` are the values `day_matches`
/// computes; passing them lets the cycle walk step by day without walking the
/// civil date again for every day.
pub fn day_matches_context(
    s: &OracleSchedule,
    y: i64,
    m: u8,
    d: u8,
    len: u8,
    first_weekday: u8,
    date_weekday: u8,
) -> bool {
    if !s.months.contains(&m) {
        return false;
    }
    let month_day_hit = s
        .dom
        .iter()
        .any(|rule| dom_rule_matches(*rule, len, d, first_weekday));
    let weekday_hit = s
        .dow
        .iter()
        .any(|rule| dow_rule_matches(*rule, len, d, date_weekday, first_weekday));
    let day_hit = match s.combine {
        OCombine::Or => month_day_hit || weekday_hit,
        OCombine::And => month_day_hit && weekday_hit,
        OCombine::DomOnly => month_day_hit,
        OCombine::DowOnly => weekday_hit,
    };
    let year_hit = match &s.years {
        None => true,
        Some(years) => u16::try_from(y).is_ok_and(|year| years.contains(&year)),
    };
    day_hit && year_hit
}

fn dom_rule_matches(rule: ODom, len: u8, d: u8, first_weekday: u8) -> bool {
    match rule {
        ODom::Day(n) => n == d,
        ODom::Last(k) => i64::from(d) + i64::from(k) == i64::from(len),
        ODom::NearestWeekday(n) => nearest_weekday(len, i64::from(n), first_weekday) == Some(d),
        ODom::NearestWeekdayLastMinus(k) => {
            let n = i64::from(len) - i64::from(k);
            nearest_weekday(len, n, first_weekday) == Some(d)
        }
    }
}

fn dow_rule_matches(rule: ODow, len: u8, d: u8, date_weekday: u8, first_weekday: u8) -> bool {
    match rule {
        ODow::Day(k) => date_weekday == k,
        ODow::Last(k) => date_weekday == k && i64::from(d) + 7 > i64::from(len),
        ODow::Nth(k, n) => {
            if date_weekday != k {
                return false;
            }
            let mut count: u8 = 0;
            for day in 1..=d {
                if weekday_of(first_weekday, i64::from(day)) == k {
                    count += 1;
                }
            }
            count == n
        }
    }
}

fn nearest_weekday(len: u8, n: i64, first_weekday: u8) -> Option<u8> {
    let last = i64::from(len);
    if n < 1 || n > last {
        return None;
    }
    for candidate in [n, n - 1, n + 1, n - 2, n + 2] {
        if candidate < 1 || candidate > last {
            continue;
        }
        let Ok(day) = u8::try_from(candidate) else {
            continue;
        };
        if (1..=5).contains(&weekday_of(first_weekday, i64::from(day))) {
            return Some(day);
        }
    }
    None
}

fn weekday_of(first_weekday: u8, day: i64) -> u8 {
    let iso = (i64::from(first_weekday) - 1 + day - 1).rem_euclid(7) + 1;
    u8::try_from(iso).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::matches;
    use crate::model::{OCombine, ODom, ODow, OracleSchedule};

    /// A fifth-weekday rule must not fire in a month that has only four such weekdays.
    /// EC-ORA-012
    #[test]
    fn t_11_012_fifth_monday_never_matches_a_four_monday_month() {
        let mut schedule = OracleSchedule {
            seconds: vec![0],
            minutes: vec![0],
            hours: vec![0],
            months: vec![2],
            dom: vec![],
            dow: vec![ODow::Nth(1, 5)],
            combine: OCombine::DowOnly,
            years: None,
            wildcard_class: false,
        };
        for day in 1..=28 {
            assert!(
                !matches(&schedule, 2025, 2, day, 0, 0, 0),
                "2025-02-{day} has no fifth Monday"
            );
        }
        // 2025-03-01 is a Saturday, so March's Mondays are 3, 10, 17, 24 and 31.
        schedule.months = vec![3];
        for day in 1..=31 {
            assert_eq!(
                matches(&schedule, 2025, 3, day, 0, 0, 0),
                day == 31,
                "2025-03-{day}"
            );
        }
    }

    /// The nearest-weekday scan must pick Monday 3 Feb 2025 for 1W and Friday 26 Feb 2027 for LW.
    /// EC-ORA-034
    #[test]
    fn t_11_049_nearest_weekday_scan_matches_the_hand_derivations() {
        let schedule = |rule: ODom| OracleSchedule {
            seconds: vec![0],
            minutes: vec![0],
            hours: vec![0],
            months: vec![2],
            dom: vec![rule],
            dow: vec![],
            combine: OCombine::DomOnly,
            years: None,
            wildcard_class: false,
        };
        let first = schedule(ODom::NearestWeekday(1));
        for day in 1..=28 {
            assert_eq!(
                matches(&first, 2025, 2, day, 0, 0, 0),
                day == 3,
                "1W in February 2025 lands on {day}"
            );
        }
        let last = schedule(ODom::NearestWeekdayLastMinus(0));
        for day in 1..=28 {
            assert_eq!(
                matches(&last, 2027, 2, day, 0, 0, 0),
                day == 26,
                "LW in February 2027 lands on {day}"
            );
        }
    }
}
