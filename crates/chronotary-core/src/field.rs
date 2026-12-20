//! Field kinds shared by every dialect grammar.

use crate::cursor::Cursor;
use crate::error::ErrorCode;

/// How the shared cursor reads and range-checks one field.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FieldKind {
    /// Human field name used in diagnostics.
    pub name: &'static str,
    /// Inclusive lower bound.
    pub lo: u32,
    /// Inclusive upper bound.
    pub hi: u32,
    /// Accepted three-letter names, case-insensitive.
    pub names: &'static [&'static str],
    /// Numeric value of `names[0]`.
    pub name_base: u8,
    /// Error code for a value below `lo`.
    pub below_lo: ErrorCode,
}

pub(crate) const STEP: FieldKind = FieldKind {
    name: "step",
    lo: 0,
    hi: u32::MAX,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const MINUTE: FieldKind = FieldKind {
    name: "minute",
    lo: 0,
    hi: 59,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const HOUR: FieldKind = FieldKind {
    name: "hour",
    lo: 0,
    hi: 23,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const DOM: FieldKind = FieldKind {
    name: "day-of-month",
    lo: 1,
    hi: 31,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const MONTH: FieldKind = FieldKind {
    name: "month",
    lo: 1,
    hi: 12,
    names: &[
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ],
    name_base: 1,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const DOW: FieldKind = FieldKind {
    name: "day-of-week",
    lo: 0,
    hi: 7,
    names: &["sun", "mon", "tue", "wed", "thu", "fri", "sat"],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

pub(crate) const DOW_POSIX: FieldKind = FieldKind {
    name: "day-of-week",
    lo: 0,
    hi: 6,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

/// Whether a three-or-more-letter name token starts at the cursor.
///
/// WED begins with W, so the name path must run before the single-letter
/// Quartz W check; otherwise a valid uppercase weekday is refused (EC-VIX-014).
pub(crate) fn starts_name_candidate(input: &str, cursor: &Cursor<'_>, kind: &FieldKind) -> bool {
    if kind.names.is_empty() {
        return false;
    }
    let start = usize::try_from(cursor.position()).unwrap_or(usize::MAX);
    let bytes = input.as_bytes();
    (0..3).all(|offset| {
        bytes
            .get(start.saturating_add(offset))
            .is_some_and(u8::is_ascii_alphabetic)
    })
}
