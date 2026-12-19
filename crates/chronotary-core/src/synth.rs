//! Synthesise one cron line from a day set and a time set, or prove that none exists.

/// One reason a day set cannot be written as a single target line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoLine {
    /// No day rule in the target can cover exactly this set of days.
    Days {
        /// One part per day-rule form the target allows.
        parts: Vec<NoLinePart>,
    },
    /// The time set is not a product of hours, minutes and seconds.
    Times {
        /// First firing instant in the difference.
        a: i64,
        /// Second firing instant in the difference.
        b: i64,
        /// The third corner that does not fire.
        missing: i64,
    },
}

/// One day-rule form the target allows and why it cannot express the set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoLinePart {
    /// Form name: `union`, `quartz-day`, `quartz-weekday` or `cronie-and`.
    pub form: &'static str,
    /// A unix day on which the schedule runs.
    pub runs_on: i64,
    /// Every atom of this form that reaches `runs_on` and why it fails.
    pub blocked: Vec<(String, Blocked)>,
}

/// How an atom that reaches the day at hand fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The atom would also run on this unix day, which the source does not.
    Adds(i64),
    /// The atom would miss this unix day of the source.
    Misses(i64),
}
