//! The one shared schedule IR.

pub mod bits;
pub mod canon;
pub mod day;
pub mod origin;
pub mod year;

pub use bits::{Bits7, Bits12, Bits24, Bits31, Bits60};
pub use canon::CanonicalKey;
pub use day::{DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase, Weekday};
pub use origin::{DstClass, FieldOrigin, LintId, ParseNote, SyntaxFlags};
pub use year::YearSpec;

use crate::dialect::{Dialect, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::tz::ZoneSpec;

/// The finest resolution of a schedule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resolution {
    /// Second-level schedule.
    Second,
    /// Minute-level schedule.
    Minute,
}

/// What kind of trigger a schedule has.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Trigger {
    /// A normal calendar schedule.
    Calendar(CalendarSpec),
    /// `@reboot`.
    Reboot,
    /// `@every` / `rate()`.
    Anchored {
        /// Period in seconds.
        period_seconds: u64,
    },
    /// AWS `at()`.
    Once {
        /// The local instant.
        local: jiff::civil::DateTime,
    },
}

/// The calendar part of a schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CalendarSpec {
    /// Seconds.
    pub seconds: Bits60,
    /// Minutes.
    pub minutes: Bits60,
    /// Hours.
    pub hours: Bits24,
    /// Day rule.
    pub day: DayRule,
    /// Months.
    pub months: Bits12,
    /// Years.
    pub years: YearSpec,
    /// Cronie `~` or `RANDOM_DELAY`: time questions refuse E200.
    pub nondeterministic: bool,
}

/// A complete schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Schedule {
    /// Dialect.
    pub dialect: Dialect,
    /// Runtime.
    pub runtime: Runtime,
    /// Trigger.
    pub trigger: Trigger,
    /// Syntax facts.
    pub flags: SyntaxFlags,
    /// Optional zone.
    pub zone: Option<ZoneSpec>,
    /// Original source text.
    pub source: String,
}

fn invariant(reason: &'static str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", reason))
}

impl Schedule {
    /// Check invariants I-03..I-06 (I-01 is semantic and I-02 is enforced by the bitsets).
    pub fn validate(&self) -> Result<(), Diagnostics> {
        let Trigger::Calendar(calendar) = &self.trigger else {
            return Ok(());
        };
        if let YearSpec::Set(years) = &calendar.years
            && (years
                .iter()
                .zip(years.iter().skip(1))
                .any(|(left, right)| left >= right)
                || years.iter().any(|year| !(1970..=2199).contains(year)))
        {
            return Err(invariant(
                "YearSpec::Set must be sorted, unique and inside 1970-2199",
            ));
        }
        if matches!(calendar.day.combine, DayCombine::DomOnly) && !calendar.day.dow.is_empty() {
            return Err(invariant("DomOnly requires an empty day-of-week side"));
        }
        if matches!(calendar.day.combine, DayCombine::DowOnly) && !calendar.day.dom.is_empty() {
            return Err(invariant("DowOnly requires an empty day-of-month side"));
        }
        if calendar.day.dow.len() > 1
            && calendar
                .day
                .dow
                .iter()
                .any(|item| matches!(item, DowItem::Last(_) | DowItem::Nth(_, _)))
        {
            return Err(invariant(
                "Last/Nth day-of-week items must be the only day-of-week item",
            ));
        }
        Ok(())
    }

    /// Whether this schedule can answer time questions.
    pub fn is_time_based(&self) -> bool {
        !matches!(self.trigger, Trigger::Reboot)
    }

    /// Whether time questions require `--anchor`.
    pub fn needs_anchor(&self) -> bool {
        matches!(self.trigger, Trigger::Anchored { .. })
    }

    /// Whether the schedule restricts years.
    pub fn has_year_restriction(&self) -> bool {
        match &self.trigger {
            Trigger::Calendar(calendar) => matches!(calendar.years, YearSpec::Set(_)),
            Trigger::Once { .. } => true,
            Trigger::Reboot | Trigger::Anchored { .. } => false,
        }
    }

    /// The schedule's resolution.
    pub fn resolution(&self) -> Resolution {
        match &self.trigger {
            Trigger::Calendar(calendar)
                if calendar.seconds.count() == 1 && calendar.seconds.contains(0) =>
            {
                Resolution::Minute
            }
            Trigger::Calendar(_)
            | Trigger::Reboot
            | Trigger::Anchored { .. }
            | Trigger::Once { .. } => Resolution::Second,
        }
    }
}

// Test ids covered here: T-02-007 T-02-008.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::span::Span;

    fn field(star: bool) -> FieldOrigin {
        FieldOrigin {
            first_char_star: star,
            is_exact_star_or_q: star,
            had_step_gt1: false,
            robfig_star_bit: star,
            text: Span { start: 0, end: 1 },
        }
    }

    fn flags() -> SyntaxFlags {
        SyntaxFlags {
            sec: field(false),
            min: field(false),
            hour: field(false),
            dom: field(false),
            month: field(false),
            dow: field(false),
            macro_name: None,
            tz_prefix: false,
            notes: Vec::new(),
        }
    }

    fn schedule(day: DayRule) -> Schedule {
        Schedule {
            dialect: Dialect::Vixie,
            runtime: Runtime::Cronie,
            trigger: Trigger::Calendar(CalendarSpec {
                seconds: Bits60::empty(),
                minutes: Bits60::empty(),
                hours: Bits24::empty(),
                day,
                months: Bits12::empty(),
                years: YearSpec::Any,
                nondeterministic: false,
            }),
            flags: flags(),
            zone: None,
            source: String::new(),
        }
    }

    #[test]
    fn t_02_007_dom_only_rejects_a_nonempty_dow() {
        let error = schedule(DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Days(Bits7::full())],
        })
        .validate()
        .expect_err("DomOnly with a dow side must be invalid");
        assert_eq!(error.0[0].code, ErrorCode::InternalInvariant.into());
    }

    #[test]
    fn t_02_008_nth_dow_must_be_the_only_dow_item() {
        let error = schedule(DayRule {
            combine: DayCombine::Or,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Nth(Weekday::Mon, 1), DowItem::Days(Bits7::full())],
        })
        .validate()
        .expect_err("Nth plus another dow item must be invalid");
        assert_eq!(error.0[0].code, ErrorCode::InternalInvariant.into());
    }
}
