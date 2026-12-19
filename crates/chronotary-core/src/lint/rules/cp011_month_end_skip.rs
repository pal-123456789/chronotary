//! CP011: a day of month that some selected months never have.

use crate::error::{Diagnostics, Severity};
use crate::ir::{Bits31, DayCombine, DomItem, LintId, Schedule};

use super::super::{Confidence, LintCtx, LintFinding, calendar};

/// Report the CP011 month-end skip for day-of-month-only rules.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: the RuleSpec check signature returns Result for rules that can spend a search budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let dow_full = calendar.day.dow.iter().all(|item| match item {
        crate::ir::DowItem::Days(bits) => *bits == crate::ir::Bits7::full(),
        crate::ir::DowItem::Last(_) | crate::ir::DowItem::Nth(_, _) => false,
    });
    let applies = match calendar.day.combine {
        DayCombine::DomOnly => true,
        DayCombine::And => dow_full,
        DayCombine::Or | DayCombine::DowOnly => false,
    };
    if !applies {
        return Ok(Vec::new());
    }
    let mut values = Bits31::empty();
    for item in &calendar.day.dom {
        match item {
            DomItem::Days(bits) => values = values.union(*bits),
            DomItem::Last { .. } | DomItem::NearestWeekday(_) => return Ok(Vec::new()),
        }
    }
    let Some(day) = values.iter().next() else {
        return Ok(Vec::new());
    };
    let mut skipped = Vec::new();
    for month in calendar.months.iter() {
        if day > month_min_len(month) {
            skipped.push(month);
        }
    }
    if skipped.is_empty() {
        return Ok(Vec::new());
    }
    let message = format!(
        "skips {}: day {day} does not exist there.",
        skipped_text(&skipped, day)
    );
    Ok(vec![LintFinding {
        rule: LintId::CP011,
        severity: Severity::Note,
        confidence: Confidence::Certain,
        span: Some(schedule.flags.dom.text),
        message,
        help: None,
        evidence: None,
    }])
}

fn month_min_len(month: u8) -> u8 {
    match month {
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn skipped_text(months: &[u8], day: u8) -> String {
    if months.len() == 1 {
        if months.first() == Some(&2) && day == 29 {
            return "Feb in common years".to_string();
        }
        return month_name(months.first().copied().unwrap_or(0)).to_string();
    }
    if day >= 30 {
        let names: Vec<&str> = months.iter().map(|month| month_name(*month)).collect();
        return format!("months with fewer than {day} days ({})", names.join(", "));
    }
    let names: Vec<&str> = months.iter().map(|month| month_name(*month)).collect();
    names.join(", ")
}

fn month_name(month: u8) -> &'static str {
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
        12 => "Dec",
        _ => "?",
    }
}

// Test ids covered here: T-13-006 T-14-011 T-14-037.
#[cfg(test)]
mod tests {
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{lint_once, schedule};

    /// EC-EXP-006: day 31 skips the five months that have fewer than 31 days.
    #[test]
    fn t_13_006_day_31_names_the_five_short_months() {
        let s = schedule("0 0 31 * *", Dialect::Vixie, Runtime::Cronie, None);
        let findings = lint_once(&s);
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP011)
            .expect("CP011 finding");
        assert!(
            finding
                .message
                .contains("skips months with fewer than 31 days (Feb, Apr, Jun, Sep, Nov)"),
            "{}",
            finding.message
        );
        assert_eq!(finding.severity, crate::error::Severity::Note);
        let span = finding.span.expect("span");
        assert_eq!(&s.source[span.start as usize..span.end as usize], "31");
    }

    /// EC-LINT-011 silence: every selected month has 31 days.
    #[test]
    fn t_14_011_31_only_in_long_months_is_silent() {
        let s = schedule(
            "0 0 31 1,3,5,7,8,10,12 *",
            Dialect::Vixie,
            Runtime::Cronie,
            None,
        );
        assert!(
            !lint_once(&s)
                .iter()
                .any(|finding| finding.rule == crate::ir::LintId::CP011)
        );
    }

    /// EC-LINT-031: day 30 skips February only.
    #[test]
    fn t_14_037_day_30_skips_february_only() {
        let s = schedule("0 0 30 * *", Dialect::Vixie, Runtime::Cronie, None);
        let findings = lint_once(&s);
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP011)
            .expect("CP011 finding");
        assert!(
            finding.message.contains("skips Feb:"),
            "{}",
            finding.message
        );
    }

    /// A list containing day 1 runs every month, so CP011 is silent.
    #[test]
    fn day_one_in_the_list_keeps_cp011_silent() {
        let s = schedule("0 0 1,31 * *", Dialect::Vixie, Runtime::Cronie, None);
        assert!(
            !lint_once(&s)
                .iter()
                .any(|finding| finding.rule == crate::ir::LintId::CP011)
        );
    }
}
