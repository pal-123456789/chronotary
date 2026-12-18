//! The one shared schedule IR.

pub mod bits;
pub mod canon;
pub mod day;
pub mod origin;
pub mod to_text;
pub mod year;

pub use bits::{Bits7, Bits12, Bits24, Bits31, Bits60};
pub use canon::CanonicalKey;
pub use day::{DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase, Weekday};
pub use origin::{DstClass, FieldOrigin, LintId, ParseNote, SyntaxFlags};
pub use to_text::{RenderError, to_dialect_text};
pub use year::YearSpec;

use crate::dialect::{Dialect, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::tz::ZoneSpec;

/// The weekday numbering family of a dialect.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WeekdayNumbering {
    /// 0-7 with 7 = Sunday, as vixie, posix and spring.
    Vixie,
    /// 0-6 with 0 = Sunday, as robfig, k8s and gha.
    Robfig,
    /// 1-7 with 1 = Sunday, as quartz and aws.
    Quartz,
}

fn weekday_numbering(dialect: Dialect) -> Option<WeekdayNumbering> {
    match dialect {
        Dialect::Vixie | Dialect::Posix | Dialect::Spring => Some(WeekdayNumbering::Vixie),
        Dialect::Gha | Dialect::K8s => Some(WeekdayNumbering::Robfig),
        Dialect::Quartz | Dialect::Aws => Some(WeekdayNumbering::Quartz),
        Dialect::Systemd => None,
    }
}

/// Convert a weekday number in `dialect` to the canonical ISO weekday.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the field parsers in P-005 and by the T-02-033 table test"
    )
)]
pub(crate) fn weekday_from_dialect(dialect: Dialect, value: u8) -> Option<Weekday> {
    match weekday_numbering(dialect)? {
        WeekdayNumbering::Vixie => match value {
            0 | 7 => Some(Weekday::Sun),
            1..=6 => Weekday::from_iso(value),
            _ => None,
        },
        WeekdayNumbering::Robfig => match value {
            0 => Some(Weekday::Sun),
            1..=6 => Weekday::from_iso(value),
            _ => None,
        },
        WeekdayNumbering::Quartz => match value {
            1 => Some(Weekday::Sun),
            2 => Some(Weekday::Mon),
            3 => Some(Weekday::Tue),
            4 => Some(Weekday::Wed),
            5 => Some(Weekday::Thu),
            6 => Some(Weekday::Fri),
            7 => Some(Weekday::Sat),
            _ => None,
        },
    }
}

/// Convert a canonical ISO weekday to a number in `dialect`.
pub(crate) fn weekday_to_dialect(dialect: Dialect, weekday: Weekday) -> Option<u8> {
    match weekday_numbering(dialect)? {
        WeekdayNumbering::Vixie | WeekdayNumbering::Robfig => match weekday {
            Weekday::Sun => Some(0),
            Weekday::Mon => Some(1),
            Weekday::Tue => Some(2),
            Weekday::Wed => Some(3),
            Weekday::Thu => Some(4),
            Weekday::Fri => Some(5),
            Weekday::Sat => Some(6),
        },
        WeekdayNumbering::Quartz => match weekday {
            Weekday::Sun => Some(1),
            Weekday::Mon => Some(2),
            Weekday::Tue => Some(3),
            Weekday::Wed => Some(4),
            Weekday::Thu => Some(5),
            Weekday::Fri => Some(6),
            Weekday::Sat => Some(7),
        },
    }
}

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

// Test ids covered here: T-02-007 T-02-008 T-02-033 T-02-035.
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

    /// The hand table in the IR supplement fixes every weekday number for all four numberings.
    #[test]
    fn t_02_033_weekday_numbering_tables_match_iso() {
        let vixie = [7u8, 1, 2, 3, 4, 5, 6, 7];
        for (input, iso) in (0u8..=7).zip(vixie) {
            assert_eq!(
                weekday_from_dialect(Dialect::Vixie, input).map(Weekday::number),
                Some(iso)
            );
        }
        let robfig = [7u8, 1, 2, 3, 4, 5, 6];
        for (input, iso) in (0u8..=6).zip(robfig) {
            assert_eq!(
                weekday_from_dialect(Dialect::K8s, input).map(Weekday::number),
                Some(iso)
            );
            assert_eq!(
                weekday_from_dialect(Dialect::Gha, input).map(Weekday::number),
                Some(iso)
            );
        }
        assert_eq!(weekday_from_dialect(Dialect::K8s, 7), None);
        assert_eq!(weekday_from_dialect(Dialect::Gha, 7), None);
        assert_eq!(weekday_from_dialect(Dialect::Quartz, 0), None);
        let quartz = [7u8, 1, 2, 3, 4, 5, 6];
        for (input, iso) in (1u8..=7).zip(quartz) {
            assert_eq!(
                weekday_from_dialect(Dialect::Quartz, input).map(Weekday::number),
                Some(iso)
            );
        }
        for iso in 1u8..=7 {
            let day = Weekday::from_iso(iso).expect("valid ISO weekday");
            assert_eq!(weekday_to_dialect(Dialect::Vixie, day), Some(iso % 7));
            assert_eq!(weekday_to_dialect(Dialect::K8s, day), Some(iso % 7));
            assert_eq!(weekday_to_dialect(Dialect::Gha, day), Some(iso % 7));
            assert_eq!(
                weekday_to_dialect(Dialect::Quartz, day),
                Some((iso % 7) + 1)
            );
        }
    }

    /// Quartz numbers Sunday as 1, which the IR stores as ISO day 7.
    #[test]
    fn t_02_035_quartz_weekday_one_is_iso_sunday() {
        assert_eq!(
            weekday_from_dialect(Dialect::Quartz, 1).map(Weekday::number),
            Some(7)
        );
    }
}
