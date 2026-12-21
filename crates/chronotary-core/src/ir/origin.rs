//! Syntax facts that bitsets cannot rebuild.

use crate::span::Span;

/// A lint rule id, `CP001..=CP030`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LintId(u8);

impl LintId {
    /// `CP001`.
    pub const CP001: Self = Self(1);
    /// `CP002`.
    pub const CP002: Self = Self(2);
    /// `CP003`.
    pub const CP003: Self = Self(3);
    /// `CP004`.
    pub const CP004: Self = Self(4);
    /// `CP005`.
    pub const CP005: Self = Self(5);
    /// `CP006`.
    pub const CP006: Self = Self(6);
    /// `CP007`.
    pub const CP007: Self = Self(7);
    /// `CP008`.
    pub const CP008: Self = Self(8);
    /// `CP009`.
    pub const CP009: Self = Self(9);
    /// `CP010`.
    pub const CP010: Self = Self(10);
    /// `CP011`.
    pub const CP011: Self = Self(11);
    /// `CP012`.
    pub const CP012: Self = Self(12);
    /// `CP013`.
    pub const CP013: Self = Self(13);
    /// `CP014`.
    pub const CP014: Self = Self(14);
    /// `CP015`.
    pub const CP015: Self = Self(15);
    /// `CP016`.
    pub const CP016: Self = Self(16);
    /// `CP017`.
    pub const CP017: Self = Self(17);
    /// `CP018`.
    pub const CP018: Self = Self(18);
    /// `CP019`.
    pub const CP019: Self = Self(19);
    /// `CP020`.
    pub const CP020: Self = Self(20);
    /// `CP021`.
    pub const CP021: Self = Self(21);
    /// `CP022`.
    pub const CP022: Self = Self(22);
    /// `CP023`.
    pub const CP023: Self = Self(23);
    /// `CP024`.
    pub const CP024: Self = Self(24);
    /// `CP025`.
    pub const CP025: Self = Self(25);
    /// `CP026`.
    pub const CP026: Self = Self(26);
    /// `CP027`.
    pub const CP027: Self = Self(27);
    /// `CP028`.
    pub const CP028: Self = Self(28);
    /// `CP029`.
    pub const CP029: Self = Self(29);
    /// `CP030`.
    pub const CP030: Self = Self(30);

    /// The numeric part of the id.
    pub const fn number(self) -> u8 {
        self.0
    }

    #[allow(dead_code, reason = "used by the lint registry in P-030")]
    pub(crate) const fn from_number(number: u8) -> Option<Self> {
        if number >= 1 && number <= 30 {
            Some(Self(number))
        } else {
            None
        }
    }
}

impl std::fmt::Display for LintId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CP{:03}", self.0)
    }
}

/// One field's syntax facts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldOrigin {
    /// The first character was `*`.
    pub first_char_star: bool,
    /// The field was exactly `*` or `?`.
    pub is_exact_star_or_q: bool,
    /// A step greater than 1 was present.
    pub had_step_gt1: bool,
    /// Robfig's star bit: an item headed by `*` or `?` with step at most 1.
    pub robfig_star_bit: bool,
    /// The field's byte span.
    pub text: Span,
}

/// A parser observation that becomes a lint, not an error.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ParseNote {
    /// The lint rule this note feeds.
    pub lint: LintId,
    /// The byte span.
    pub span: Span,
    /// A short parser fact.
    pub fact: String,
}

/// Cronie's job class: wildcard iff the minute or hour starts with `*`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DstClass {
    /// Wildcard job.
    Wildcard,
    /// Fixed job.
    Fixed,
}

/// Every syntax fact that the bitsets cannot rebuild.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SyntaxFlags {
    /// Seconds field origin.
    pub sec: FieldOrigin,
    /// Minutes field origin.
    pub min: FieldOrigin,
    /// Hours field origin.
    pub hour: FieldOrigin,
    /// Day-of-month field origin.
    pub dom: FieldOrigin,
    /// Month field origin.
    pub month: FieldOrigin,
    /// Day-of-week field origin.
    pub dow: FieldOrigin,
    /// Macro name, if this came from an `@macro`.
    pub macro_name: Option<&'static str>,
    /// A `TZ=`/`CRON_TZ=` prefix was present.
    pub tz_prefix: bool,
    /// Accepted-but-surprising observations.
    pub notes: Vec<ParseNote>,
}

impl SyntaxFlags {
    /// The cronie DST class of this job.
    pub fn dst_class(&self) -> DstClass {
        if self.min.first_char_star || self.hour.first_char_star {
            DstClass::Wildcard
        } else {
            DstClass::Fixed
        }
    }
}

// Test ids covered here: T-02-017 T-02-018.
#[cfg(test)]
mod tests {
    use super::*;

    fn field(star: bool) -> FieldOrigin {
        FieldOrigin {
            first_char_star: star,
            is_exact_star_or_q: star,
            had_step_gt1: false,
            robfig_star_bit: star,
            text: Span { start: 0, end: 1 },
        }
    }

    fn flags(min_star: bool, hour_star: bool) -> SyntaxFlags {
        SyntaxFlags {
            sec: field(false),
            min: field(min_star),
            hour: field(hour_star),
            dom: field(false),
            month: field(false),
            dow: field(false),
            macro_name: None,
            tz_prefix: false,
            notes: Vec::new(),
        }
    }

    #[test]
    fn t_02_017_hourly_is_wildcard() {
        assert_eq!(flags(false, true).dst_class(), DstClass::Wildcard);
    }

    #[test]
    fn t_02_018_daily_is_fixed() {
        assert_eq!(flags(false, false).dst_class(), DstClass::Fixed);
    }

    /// OD-06 coverage sweep: every lint id maps both ways inside 1..=30.
    #[test]
    fn t_06_013_lint_ids_round_trip_and_refuse_other_numbers() {
        for number in 1..=30 {
            assert_eq!(
                LintId::from_number(number).map(LintId::number),
                Some(number)
            );
        }
        assert_eq!(LintId::from_number(0), None);
        assert_eq!(LintId::from_number(31), None);
        assert_eq!(LintId::CP001.to_string(), "CP001");
    }
}
