//! Per-month day-rule masks for every `DomItem`, `DowItem` and `DayCombine`.

use super::cycle::MonthInfo;
use crate::ir::{DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase};

/// A bit mask over the days of one month: bit `d` is set when day `d` matches the rule.
///
/// WHY: an empty DOM or DOW side is not a wildcard; the parser expands `*` into the full set before this call.
pub(crate) fn month_mask(rule: &DayRule, info: &MonthInfo) -> u32 {
    let full = full_mask(info.len);
    let mut dom = 0u32;
    for item in &rule.dom {
        dom |= dom_mask(*item, info, full);
    }
    let mut dow = 0u32;
    for item in &rule.dow {
        dow |= dow_mask(*item, info, full);
    }
    match rule.combine {
        DayCombine::Or => dom | dow,
        DayCombine::And => dom & dow,
        DayCombine::DomOnly => dom,
        DayCombine::DowOnly => dow,
    }
}

fn bit(day: u8) -> u32 {
    1u32.checked_shl(u32::from(day)).unwrap_or(0)
}

fn full_mask(len: u8) -> u32 {
    let bits = u32::from(len).saturating_add(1);
    let mask = 1u64.checked_shl(bits).unwrap_or(0);
    u32::try_from(mask.saturating_sub(2)).unwrap_or(0)
}

fn weekday_of_day(w1: u8, day: u8) -> u8 {
    let zero = u32::from(w1)
        .saturating_sub(1)
        .saturating_add(u32::from(day).saturating_sub(1))
        .checked_rem(7)
        .unwrap_or(0);
    u8::try_from(zero.saturating_add(1)).unwrap_or(1)
}

fn dom_mask(item: DomItem, info: &MonthInfo, full: u32) -> u32 {
    match item {
        DomItem::Days(bits) => bits.bits() & full,
        DomItem::Last { offset } => match info.len.checked_sub(offset) {
            Some(day) if day >= 1 => bit(day),
            _ => 0,
        },
        DomItem::NearestWeekday(base) => nearest(base, info),
    }
}

/// WHY: Quartz's nW never crosses a month boundary (DIV-QZ-18); n > len is empty, not clamped.
/// Spring's `nW` (`DayNoGuard`) has no month-end guard: a Sunday on the last day moves to
/// Monday in the next month, so that month has no firing (SP-Q01, EC-SP-001).
fn nearest(base: NearestWeekdayBase, info: &MonthInfo) -> u32 {
    let (day, no_guard) = match base {
        NearestWeekdayBase::Day(day) => (day, false),
        NearestWeekdayBase::DayNoGuard(day) => (day, true),
        NearestWeekdayBase::LastMinus(offset) => match info.len.checked_sub(offset) {
            Some(day) if day >= 1 => (day, false),
            _ => return 0,
        },
    };
    if day == 0 || day > info.len {
        return 0;
    }
    let weekday = weekday_of_day(info.w1, day);
    let target = match weekday {
        1..=5 => day,
        6 => {
            if day == 1 {
                3
            } else {
                day.saturating_sub(1)
            }
        }
        7 => {
            if day == info.len {
                if no_guard {
                    return 0;
                }
                day.saturating_sub(2)
            } else {
                day.saturating_add(1)
            }
        }
        _ => return 0,
    };
    if target == 0 || target > info.len {
        return 0;
    }
    bit(target)
}

fn dow_mask(item: DowItem, info: &MonthInfo, full: u32) -> u32 {
    match item {
        DowItem::Days(bits) => {
            let mut mask = 0u32;
            for day in 1..=info.len {
                if bits.contains(weekday_of_day(info.w1, day)) {
                    mask |= bit(day);
                }
            }
            mask & full
        }
        DowItem::Last(weekday) => {
            let last = u32::from(weekday_of_day(info.w1, info.len));
            let wanted = u32::from(weekday.number());
            let back = last
                .saturating_add(7)
                .saturating_sub(wanted)
                .checked_rem(7)
                .unwrap_or(0);
            let day = u32::from(info.len).saturating_sub(back);
            match u8::try_from(day) {
                Ok(day) if day >= 1 => bit(day),
                _ => 0,
            }
        }
        DowItem::Nth(weekday, nth) => {
            let wanted = u32::from(weekday.number());
            let first = u32::from(info.w1);
            let offset = wanted
                .saturating_add(7)
                .saturating_sub(first)
                .checked_rem(7)
                .unwrap_or(0);
            let index = u32::from(nth).saturating_sub(1);
            let day = offset
                .saturating_add(1)
                .saturating_add(index.saturating_mul(7));
            match (u8::try_from(day), u32::from(info.len)) {
                (Ok(day), len) if day >= 1 && u32::from(day) <= len => bit(day),
                _ => 0,
            }
        }
    }
}

// Test ids covered here: T-07-017 T-07-018 T-07-019 T-07-020 T-07-021 T-07-033 T-07-034 T-07-035.
#[cfg(test)]
mod tests {
    use crate::cal::{MonthInfo, month_mask, months};
    use crate::ir::{
        Bits7, Bits31, DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase, Weekday,
    };

    fn bits31(values: &[u8]) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            bits.insert(*value).expect("day fits");
        }
        bits
    }

    fn bits7(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            bits.insert(*value).expect("weekday fits");
        }
        bits
    }

    fn rule(combine: DayCombine, dom: Vec<DomItem>, dow: Vec<DowItem>) -> DayRule {
        DayRule { combine, dom, dow }
    }

    fn month_of(year: i32, month: u8) -> MonthInfo {
        let year_off = u16::try_from(year - 2000).expect("year in the cycle");
        months()
            .iter()
            .find(|info| info.year_off == year_off && info.month == month)
            .copied()
            .expect("month in the cycle")
    }

    fn months_with_fifth_monday() -> u32 {
        let mut count = 0u32;
        for info in months() {
            let mut weekday = info.w1;
            let mut mondays = 0u32;
            for _ in 0..info.len {
                if weekday == 1 {
                    mondays += 1;
                }
                weekday = if weekday == 7 { 1 } else { weekday + 1 };
            }
            if mondays >= 5 {
                count += 1;
            }
        }
        count
    }

    /// On a month whose first day is a Saturday, `1W` moves forward, never into the previous month.
    /// EC-CAL-017
    #[test]
    fn t_07_017_first_weekday_moves_forward_from_saturday() {
        let info = month_of(2025, 2);
        assert_eq!((info.len, info.w1), (28, 6));
        let february = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(1))],
            Vec::new(),
        );
        assert_eq!(month_mask(&february, &info), 1 << 3);
    }

    /// `LW` on a month ending in a Sunday backs up to the Friday two days earlier.
    /// EC-CAL-018
    #[test]
    fn t_07_018_last_weekday_backs_up_from_sunday() {
        let info = month_of(2027, 2);
        assert_eq!((info.len, info.w1), (28, 1));
        let last_weekday = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0))],
            Vec::new(),
        );
        assert_eq!(month_mask(&last_weekday, &info), 1 << 26);
    }

    /// An offset past the month length has no day; `L-n` and `L` must agree at valid offsets.
    /// EC-CAL-019
    #[test]
    fn t_07_019_last_with_an_oversized_offset_is_empty() {
        let info = month_of(2027, 2);
        let oversized = rule(
            DayCombine::DomOnly,
            vec![DomItem::Last { offset: 30 }],
            Vec::new(),
        );
        assert_eq!(month_mask(&oversized, &info), 0);
        let three_before = rule(
            DayCombine::DomOnly,
            vec![DomItem::Last { offset: 3 }],
            Vec::new(),
        );
        assert_eq!(month_mask(&three_before, &info), 1 << 25);
        let last = rule(
            DayCombine::DomOnly,
            vec![DomItem::Last { offset: 0 }],
            Vec::new(),
        );
        assert_eq!(month_mask(&last, &info), 1 << 28);
    }

    /// `31W` in a 30-day month is empty: W never clamps a day that does not exist.
    /// EC-CAL-020
    #[test]
    fn t_07_020_nearest_weekday_past_a_thirty_day_month_is_empty() {
        let info = month_of(2027, 4);
        assert_eq!(info.len, 30);
        let thirty_first = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(31))],
            Vec::new(),
        );
        assert_eq!(month_mask(&thirty_first, &info), 0);
    }

    /// The mask's nth-weekday shortcut must equal a direct scan of every one of the 4,800 months.
    /// EC-CAL-021
    #[test]
    fn t_07_021_fifth_monday_masks_match_the_month_scan() {
        let fifth = rule(
            DayCombine::DowOnly,
            Vec::new(),
            vec![DowItem::Nth(Weekday::Mon, 5)],
        );
        let total: u32 = months()
            .iter()
            .map(|info| month_mask(&fifth, info).count_ones())
            .sum();
        assert_eq!(total, months_with_fifth_monday());
        assert!(total > 0);
    }

    /// `5L` in February 2027 is the last Friday of that month.
    /// EC-CAL-030
    #[test]
    fn t_07_033_last_friday_of_february_2027_is_day_26() {
        let info = month_of(2027, 2);
        let last_friday = rule(
            DayCombine::DowOnly,
            Vec::new(),
            vec![DowItem::Last(Weekday::Fri)],
        );
        assert_eq!(month_mask(&last_friday, &info), 1 << 26);
    }

    /// `5#5` in January 2027 is the fifth Friday; the nth formula must land on day 29.
    /// EC-CAL-031
    #[test]
    fn t_07_034_fifth_friday_of_january_2027_is_day_29() {
        let info = month_of(2027, 1);
        assert_eq!((info.len, info.w1), (31, 5));
        let fifth_friday = rule(
            DayCombine::DowOnly,
            Vec::new(),
            vec![DowItem::Nth(Weekday::Fri, 5)],
        );
        assert_eq!(month_mask(&fifth_friday, &info), 1 << 29);
    }

    /// Mid-month Saturdays move back a day, and mid-month Sundays move forward a day.
    /// EC-CAL-032
    #[test]
    fn t_07_035_mid_month_nearest_weekdays_move_to_a_weekday() {
        let info = month_of(2027, 5);
        assert_eq!((info.len, info.w1), (31, 6));
        let fifteenth = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(15))],
            Vec::new(),
        );
        assert_eq!(month_mask(&fifteenth, &info), 1 << 14);
        let second = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(2))],
            Vec::new(),
        );
        assert_eq!(month_mask(&second, &info), 1 << 3);
        let monday = rule(
            DayCombine::DomOnly,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(17))],
            Vec::new(),
        );
        assert_eq!(month_mask(&monday, &info), 1 << 17);
    }

    /// Each combine mode must keep its own meaning; an empty side is never treated as a wildcard.
    #[test]
    fn combine_modes_and_empty_sides_stay_distinct() {
        let info = month_of(2027, 2);
        let first_only = DomItem::Days(bits31(&[1]));
        let mondays = DowItem::Days(bits7(&[1]));
        let mondays_mask = (1 << 1) | (1 << 8) | (1 << 15) | (1 << 22);
        let cases = [
            (
                rule(DayCombine::Or, vec![first_only], vec![mondays]),
                mondays_mask,
            ),
            (
                rule(DayCombine::And, vec![first_only], vec![mondays]),
                1 << 1,
            ),
            (
                rule(DayCombine::DomOnly, vec![first_only], Vec::new()),
                1 << 1,
            ),
            (
                rule(DayCombine::DowOnly, Vec::new(), vec![mondays]),
                mondays_mask,
            ),
        ];
        for (day_rule, expected) in cases {
            assert_eq!(month_mask(&day_rule, &info), expected);
        }
        let empty_dom = rule(DayCombine::DomOnly, Vec::new(), Vec::new());
        assert_eq!(month_mask(&empty_dom, &info), 0);
        let days_past_april = rule(
            DayCombine::DomOnly,
            vec![DomItem::Days(bits31(&[31]))],
            Vec::new(),
        );
        assert_eq!(month_mask(&days_past_april, &month_of(2027, 4)), 0);
    }
}
