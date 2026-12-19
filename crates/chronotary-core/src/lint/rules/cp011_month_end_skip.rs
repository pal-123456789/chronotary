//! CP011: a day-of-month value that some month of the year cannot have.

use crate::error::Diagnostics;
use crate::ir::{Bits7, DayCombine, DomItem, DowItem, LintId, Schedule};
use crate::lint::{LintCtx, LintFinding, calendar};

/// Check CP011 for one schedule.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: every registry check shares the fallible signature so lint can propagate a spent budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let applies = match calendar.day.combine {
        DayCombine::DomOnly => true,
        DayCombine::And => dow_full(&calendar.day.dow),
        DayCombine::Or | DayCombine::DowOnly => false,
    };
    if !applies {
        return Ok(Vec::new());
    }
    let Some(day) = smallest_day(&calendar.day.dom) else {
        return Ok(Vec::new());
    };
    let skipped: Vec<String> = calendar
        .months
        .iter()
        .filter(|month| day > month_min_len(*month))
        .map(|month| month_label(month, day))
        .collect();
    if skipped.is_empty() {
        return Ok(Vec::new());
    }
    Ok(vec![LintFinding {
        rule: LintId::CP011,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::Certain,
        span: Some(schedule.flags.dom.text),
        message: format!(
            "skips {}: day {day} does not exist there.",
            skipped.join(", ")
        ),
        help: None,
        evidence: None,
    }])
}

fn smallest_day(items: &[DomItem]) -> Option<u8> {
    let mut smallest: Option<u8> = None;
    for item in items {
        let DomItem::Days(bits) = item else {
            return None;
        };
        let day = bits.iter().next()?;
        smallest = Some(smallest.map_or(day, |current| current.min(day)));
    }
    smallest
}

fn dow_full(items: &[DowItem]) -> bool {
    let mut union = Bits7::empty();
    for item in items {
        let DowItem::Days(bits) = item else {
            return false;
        };
        union = union.union(*bits);
    }
    union == Bits7::full()
}

fn month_min_len(month: u8) -> u8 {
    match month {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn month_label(month: u8, day: u8) -> String {
    if month == 2 && day == 29 {
        return "Feb in common years".to_string();
    }
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-011: day 31 skips five months; a month list that has every 31 is silent.
    #[test]
    fn t_14_011_cp011_fires_on_day_31_and_is_silent_when_every_month_has_31() {
        let firing = schedule("0 0 31 * *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP011"]);
        assert!(
            found[0]
                .message
                .contains("skips Feb, Apr, Jun, Sep, Nov: day 31")
        );
        let silent = schedule(
            "0 0 31 1,3,5,7,8,10,12 *",
            Dialect::Vixie,
            Runtime::Cronie,
            None,
        );
        assert!(lint_once(&silent).is_empty());
    }

    /// T-14-037: day 30 only skips February, and day 29 says common years.
    #[test]
    fn t_14_037_cp011_skips_february_only_for_day_30() {
        let firing = schedule("0 0 30 * *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&firing);
        assert!(found[0].message.contains("skips Feb: day 30"));
        let leap = schedule("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let found = lint_once(&leap);
        let cp011 = found
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP011)
            .expect("CP011 finding");
        assert!(cp011.message.contains("skips Feb in common years: day 29"));
    }
}
