//! Day rules: DOM/DOW items and their combine mode.

use super::bits::{Bits7, Bits31};

/// Canonical ISO weekday numbering.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Weekday {
    /// Monday.
    Mon = 1,
    /// Tuesday.
    Tue,
    /// Wednesday.
    Wed,
    /// Thursday.
    Thu,
    /// Friday.
    Fri,
    /// Saturday.
    Sat,
    /// Sunday.
    Sun,
}

impl Weekday {
    /// The ISO number, 1 (Monday) through 7 (Sunday).
    pub const fn number(self) -> u8 {
        self as u8
    }

    /// Build a weekday from its ISO number.
    pub const fn from_iso(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Mon),
            2 => Some(Self::Tue),
            3 => Some(Self::Wed),
            4 => Some(Self::Thu),
            5 => Some(Self::Fri),
            6 => Some(Self::Sat),
            7 => Some(Self::Sun),
            _ => None,
        }
    }
}

/// The base of a nearest-weekday rule.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum NearestWeekdayBase {
    /// The nearest weekday to day `n` (`1..=31`); a Sunday at the month end
    /// backs up to Friday, as Quartz documents.
    Day(u8),
    /// The nearest weekday to `L-k`, where `k` is `0..=30`.
    LastMinus(u8),
    /// The nearest weekday to day `n` (`1..=31`) without Quartz's month-end
    /// guard: a Sunday at the month end moves to Monday in the next month and
    /// the month does not fire (Spring's `nW`, R-03 5.1 SP-Q01).
    DayNoGuard(u8),
}

/// One day-of-month rule.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DomItem {
    /// A set of days of the month.
    Days(Bits31),
    /// `L` (offset 0) or `L-n`.
    Last {
        /// Days before the last day.
        offset: u8,
    },
    /// `nW`, `LW` or `L-nW`.
    NearestWeekday(NearestWeekdayBase),
}

/// One day-of-week rule.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DowItem {
    /// A set of ISO weekdays.
    Days(Bits7),
    /// The last occurrence of a weekday.
    Last(Weekday),
    /// The `n`th occurrence of a weekday.
    Nth(Weekday, u8),
}

/// How the day-of-month and day-of-week sides combine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DayCombine {
    /// Either side may match.
    Or,
    /// Both sides must match.
    And,
    /// Only the day-of-month side applies.
    DomOnly,
    /// Only the day-of-week side applies.
    DowOnly,
}

/// The complete day rule.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DayRule {
    /// Combine mode.
    pub combine: DayCombine,
    /// Day-of-month items.
    pub dom: Vec<DomItem>,
    /// Day-of-week items.
    pub dow: Vec<DowItem>,
}
