//! Civil-date arithmetic after Hinnant's `days_from_civil` and `civil_from_days`.

const fn or_zero(value: Option<i64>) -> i64 {
    match value {
        Some(inner) => inner,
        None => 0,
    }
}

/// Floor division `a / b` for `b > 0`: the result rounds toward negative infinity.
pub(crate) const fn floor_div(a: i64, b: i64) -> i64 {
    let quotient = or_zero(a.checked_div(b));
    let remainder = or_zero(a.checked_rem(b));
    if remainder < 0 {
        quotient.saturating_sub(1)
    } else {
        quotient
    }
}

/// Floor modulus `a mod b` for `b > 0`: the result is always in `0..b`.
pub(crate) const fn floor_mod(a: i64, b: i64) -> i64 {
    match a.checked_rem(b) {
        Some(remainder) if remainder < 0 => remainder.saturating_add(b),
        Some(remainder) => remainder,
        None => 0,
    }
}

/// The unix day of a proleptic Gregorian date; 1970-01-01 is day 0.
///
/// The caller keeps `-9999 <= y <= 9999`, `1 <= m <= 12` and `1 <= d <= 31`.
pub(crate) const fn days_from_civil(y: i32, m: u8, d: u8) -> i64 {
    // INVARIANT: |y| <= 9999, so every intermediate below fits in i64 with room to spare.
    let year = if m <= 2 {
        (y as i64).saturating_sub(1)
    } else {
        y as i64
    };
    let era = floor_div(year, 400);
    let yoe = year.saturating_sub(era.saturating_mul(400));
    let mp = if m > 2 {
        (m as i64).saturating_sub(3)
    } else {
        (m as i64).saturating_add(9)
    };
    let doy = or_zero(mp.saturating_mul(153).saturating_add(2).checked_div(5))
        .saturating_add(d as i64)
        .saturating_sub(1);
    let doe = yoe
        .saturating_mul(365)
        .saturating_add(or_zero(yoe.checked_div(4)))
        .saturating_sub(or_zero(yoe.checked_div(100)))
        .saturating_add(doy);
    era.saturating_mul(146_097)
        .saturating_add(doe)
        .saturating_sub(719_468)
}

/// The proleptic Gregorian date of a unix day; the inverse of `days_from_civil`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "INVARIANT: the Hinnant era math keeps year in -9999..=9999, month in 1..=12 and day in 1..=31"
)]
pub(crate) const fn civil_from_days(z: i64) -> (i32, u8, u8) {
    let shifted = z.saturating_add(719_468);
    let era = floor_div(shifted, 146_097);
    let doe = shifted.saturating_sub(era.saturating_mul(146_097));
    let yoe = or_zero(
        doe.saturating_sub(or_zero(doe.checked_div(1460)))
            .saturating_add(or_zero(doe.checked_div(36_524)))
            .saturating_sub(or_zero(doe.checked_div(146_096)))
            .checked_div(365),
    );
    let y = yoe.saturating_add(era.saturating_mul(400));
    let doy = doe
        .saturating_sub(yoe.saturating_mul(365))
        .saturating_sub(or_zero(yoe.checked_div(4)))
        .saturating_add(or_zero(yoe.checked_div(100)));
    let mp = or_zero(doy.saturating_mul(5).saturating_add(2).checked_div(153));
    let day = doy
        .saturating_sub(or_zero(
            mp.saturating_mul(153).saturating_add(2).checked_div(5),
        ))
        .saturating_add(1);
    let month = if mp < 10 {
        mp.saturating_add(3)
    } else {
        mp.saturating_sub(9)
    };
    let year = if month <= 2 { y.saturating_add(1) } else { y };
    (year as i32, month as u8, day as u8)
}

/// The ISO weekday of a unix day: 1 is Monday through 7 is Sunday.
///
/// 1970-01-01 was a Thursday (4); negative unix days use floor arithmetic.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "INVARIANT: floor_mod returns 0..7, so adding one fits in u8"
)]
pub(crate) const fn weekday_iso(unix_day: i64) -> u8 {
    (floor_mod(unix_day.saturating_add(3), 7).saturating_add(1)) as u8
}

/// Whether `y` is a leap year in the proleptic Gregorian calendar.
pub(crate) const fn is_leap(y: i32) -> bool {
    let by_four = match y.checked_rem(4) {
        Some(remainder) => remainder == 0,
        None => false,
    };
    let by_hundred = match y.checked_rem(100) {
        Some(remainder) => remainder == 0,
        None => false,
    };
    let by_four_hundred = match y.checked_rem(400) {
        Some(remainder) => remainder == 0,
        None => false,
    };
    (by_four && !by_hundred) || by_four_hundred
}

/// The number of days in month `m` of year `y`; `m` is in `1..=12`.
pub(crate) const fn month_len(y: i32, m: u8) -> u8 {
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

// Test ids covered here: T-07-003 T-07-011 T-07-022 T-07-026 T-07-032.
#[cfg(test)]
mod tests {
    use crate::cal::{
        civil_from_days, days_from_civil, floor_div, floor_mod, is_leap, month_len, weekday_iso,
    };
    use proptest::prelude::*;

    /// Floor division and modulus must agree on negative dividends, or pre-1970 weekdays drift.
    #[test]
    fn floor_division_rounds_toward_negative_infinity() {
        assert_eq!(floor_div(7, 7), 1);
        assert_eq!(floor_div(8, 7), 1);
        assert_eq!(floor_div(-1, 7), -1);
        assert_eq!(floor_div(-7, 7), -1);
        assert_eq!(floor_div(-8, 7), -2);
        assert_eq!(floor_mod(-1, 7), 6);
        assert_eq!(floor_mod(-7, 7), 0);
        assert_eq!(floor_mod(-8, 7), 6);
        assert_eq!(floor_mod(8, 7), 1);
        for dividend in -30i64..=30 {
            let quotient = floor_div(dividend, 7);
            let remainder = floor_mod(dividend, 7);
            assert!((0..7).contains(&remainder));
            assert_eq!(quotient * 7 + remainder, dividend);
        }
    }

    /// The cycle has exactly 97 leap years, or the 146,097-day identity would fail.
    /// EC-CAL-003
    #[test]
    fn t_07_003_each_four_hundred_year_cycle_has_ninety_seven_leap_years() {
        let leap_years = (2000..2400).filter(|year| is_leap(*year)).count();
        assert_eq!(leap_years, 97);
        assert!(is_leap(2000));
        assert!(is_leap(2400));
        assert!(!is_leap(1900));
        assert!(!is_leap(2100));
        assert!(is_leap(2024));
        assert!(!is_leap(2023));
    }

    /// The three anchor conversions are the constants every later day calculation stands on.
    /// EC-CAL-011
    #[test]
    fn t_07_011_anchor_dates_convert_to_their_unix_days() {
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(weekday_iso(days_from_civil(2000, 1, 1)), 6);
        assert_eq!(weekday_iso(0), 4);
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        assert_eq!(month_len(2024, 2), 29);
        assert_eq!(month_len(2023, 2), 28);
        assert_eq!(month_len(2023, 4), 30);
        assert_eq!(month_len(2023, 1), 31);
    }

    /// Negative unix days need floor modulus; `-1` is a Wednesday and `-4` a Sunday.
    /// EC-CAL-026
    #[test]
    fn t_07_026_negative_unix_days_keep_their_weekdays() {
        assert_eq!(weekday_iso(-1), 3);
        assert_eq!(weekday_iso(-4), 7);
        assert_eq!(weekday_iso(-7), 4);
    }

    /// A date that converts to a day and back must be unchanged across the whole domain.
    /// EC-CAL-022
    #[test]
    fn t_07_022_civil_conversion_round_trips() {
        let mut checked = 0u32;
        for year in (-9999..=9999).step_by(37) {
            for month in 1u8..=12 {
                for day in 1u8..=month_len(year, month) {
                    let unix_day = days_from_civil(year, month, day);
                    assert_eq!(civil_from_days(unix_day), (year, month, day));
                    checked += 1;
                }
            }
        }
        assert!(checked > 100_000);
    }

    proptest! {
        /// Any valid date in the supported domain must survive conversion to a day and back.
        #[test]
        fn t_07_022_civil_round_trip_holds_for_random_dates(
            year in -9999i32..=9999,
            month in 1u8..=12,
            day in 1u8..=31,
        ) {
            prop_assume!(day <= month_len(year, month));
            let unix_day = days_from_civil(year, month, day);
            prop_assert_eq!(civil_from_days(unix_day), (year, month, day));
        }
    }

    /// The Hinnant conversions must agree with jiff on 100,000 days; a shared off-by-one would poison the cycle.
    #[test]
    fn t_07_032_civil_arithmetic_agrees_with_jiff_on_one_hundred_thousand_days() {
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let min_day = days_from_civil(-9999, 1, 1);
        let max_day = days_from_civil(9999, 12, 31);
        let span = u64::try_from(max_day - min_day + 1).expect("the domain span fits");
        let base = jiff::civil::Date::constant(1970, 1, 1);
        for _ in 0..100_000u32 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let offset = i64::try_from(state % span).expect("the offset fits");
            let unix_day = min_day + offset;
            let (year, month, day) = civil_from_days(unix_day);
            assert_eq!(days_from_civil(year, month, day), unix_day);
            let duration = std::time::Duration::from_secs(unix_day.unsigned_abs() * 86_400);
            let date = if unix_day >= 0 {
                base.checked_add(duration)
                    .expect("the date is in jiff's range")
            } else {
                base.checked_sub(duration)
                    .expect("the date is in jiff's range")
            };
            assert_eq!(
                (
                    i32::from(date.year()),
                    u8::try_from(date.month()).expect("month fits"),
                    u8::try_from(date.day()).expect("day fits"),
                ),
                (year, month, day),
                "civil_from_days({unix_day})"
            );
            assert_eq!(
                weekday_iso(unix_day),
                u8::try_from(date.weekday().to_monday_one_offset()).expect("weekday fits"),
                "weekday_iso({unix_day})"
            );
            assert_eq!(
                month_len(year, month),
                u8::try_from(date.days_in_month()).expect("month length fits")
            );
            assert_eq!(is_leap(year), date.in_leap_year());
        }
    }

    /// T-18-114: Hinnant civil round-trip for sampled days in [-1e6, 1e6].
    #[test]
    fn t_18_114_hinnant_civil_round_trip_for_sampled_days() {
        let mut day = -1_000_000i64;
        while day <= 1_000_000 {
            let (year, month, date) = civil_from_days(day);
            assert_eq!(
                days_from_civil(year, month, date),
                day,
                "civil_from_days({day}) = ({year}, {month}, {date})"
            );
            day += 997;
        }
        let (year, month, date) = civil_from_days(1_000_000);
        assert_eq!(days_from_civil(year, month, date), 1_000_000);
        let (year, month, date) = civil_from_days(-1_000_000);
        assert_eq!(days_from_civil(year, month, date), -1_000_000);
    }

    /// OD-04.E1: the lower year bound must be exactly -4,371,587 or the proof range is wrong.
    #[test]
    fn t_04_101_kani_edge_lower_date_bound_is_minus_4371587() {
        assert_eq!(days_from_civil(-9999, 1, 1), -4_371_587);
    }

    /// OD-04.E2: the upper year bound must be exactly 2,932,896 or the proof range is wrong.
    #[test]
    fn t_04_102_kani_edge_upper_date_bound_is_2932896() {
        assert_eq!(days_from_civil(9999, 12, 31), 2_932_896);
    }

    /// OD-04.E3: the day before the epoch is 31 December 1969, not 1 January 1970.
    #[test]
    fn t_04_103_kani_edge_day_before_epoch_is_1969_december_31() {
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
    }

    /// OD-04.E4: the leap day and the day after it pin the 2000 leap year.
    #[test]
    fn t_04_104_kani_edge_leap_day_and_its_successor() {
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(civil_from_days(11_017), (2000, 3, 1));
    }

    /// OD-04.E5: the proleptic Gregorian leap rule must reject 1900 and accept 2000 and -4.
    #[test]
    fn t_04_105_kani_edge_leap_rule_century_and_negative_year() {
        assert!(!is_leap(1900));
        assert!(is_leap(2000));
        assert!(is_leap(-4));
    }

    /// OD-04.E6: the two published weekday anchors must be Thursday and Friday.
    #[test]
    fn t_04_106_kani_edge_weekday_anchors_are_thursday_and_friday() {
        assert_eq!(weekday_iso(0), 4);
        assert_eq!(days_from_civil(2026, 12, 18), 20_805);
        assert_eq!(weekday_iso(20_805), 5);
    }

    /// OD-04.E12: floor division and modulus must agree on the cycle length.
    #[test]
    fn t_04_112_kani_edge_floor_div_and_mod_agree_on_negative_one() {
        assert_eq!(floor_div(-1, 146_097), -1);
        assert_eq!(floor_mod(-1, 146_097), 146_096);
    }
}
