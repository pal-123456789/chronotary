//! Plain-data mirror of a parsed schedule, independent of the core IR.

/// A parsed schedule as plain sorted sets and day rules, with no link to core types.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleSchedule {
    /// Allowed seconds, sorted.
    pub seconds: Vec<u8>,
    /// Allowed minutes, sorted.
    pub minutes: Vec<u8>,
    /// Allowed hours, sorted.
    pub hours: Vec<u8>,
    /// Allowed months (`1..=12`), sorted.
    pub months: Vec<u8>,
    /// Day-of-month rules.
    pub dom: Vec<ODom>,
    /// Day-of-week rules with ISO weekdays (`1` = Monday).
    pub dow: Vec<ODow>,
    /// How the day-of-month and day-of-week sides combine.
    pub combine: OCombine,
    /// Allowed years, when the dialect has a year field.
    pub years: Option<Vec<u16>>,
    /// True when the minute or hour field starts with `*` (cronie star class).
    pub wildcard_class: bool,
}

/// One day-of-month rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ODom {
    /// A single day of the month.
    Day(u8),
    /// The day `offset` days before the last day (`L` is offset 0).
    Last(u8),
    /// The weekday nearest to day `n` within the same month.
    NearestWeekday(u8),
    /// The weekday nearest to the day `n` days before the month's last day.
    NearestWeekdayLastMinus(u8),
}

/// One day-of-week rule, with ISO weekdays (`1` = Monday .. `7` = Sunday).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ODow {
    /// Every occurrence of the weekday.
    Day(u8),
    /// The last occurrence of the weekday in the month.
    Last(u8),
    /// The `n`th occurrence of the weekday in the month.
    Nth(u8, u8),
}

/// How the day-of-month and day-of-week sides combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OCombine {
    /// Either side may match.
    Or,
    /// Both sides must match.
    And,
    /// Only the day-of-month side applies.
    DomOnly,
    /// Only the day-of-week side applies.
    DowOnly,
}

/// A zone the oracle can evaluate in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OZone {
    /// UTC.
    Utc,
    /// A fixed offset from UTC, in seconds.
    Fixed(i32),
    /// An IANA zone name, looked up in the bundled tz database.
    Iana(String),
}

/// Why the oracle could not answer a question.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OracleError {
    /// The named zone is not in the bundled database.
    #[error("unknown zone {0}")]
    UnknownZone(String),
    /// The named policy row is not one of the oracle's rows.
    #[error("unknown row {0}")]
    UnknownRow(String),
    /// The schedule uses a construct the oracle does not model.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The oracle's text parser refused the input.
    #[error("parse rejected: {0}")]
    ParseRejected(&'static str),
    /// The answer depends on a policy cell that has no citation.
    #[error("runtime-dependent: {0}")]
    RuntimeDependent(&'static str),
}
