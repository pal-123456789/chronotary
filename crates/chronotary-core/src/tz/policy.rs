//! The cited DST policy table of each shipped runtime.

use crate::dialect::Runtime;

/// What to do with a wall time that falls in a gap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GapPolicy {
    /// Drop the firing.
    Skip,
    /// Move the wall time by the new offset.
    Shift,
    /// Fire at the transition instant.
    AtTransition,
    /// Move the wall time by the old offset.
    ShiftBack,
}

/// What to do with a wall time that occurs twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FoldPolicy {
    /// Fire on the first occurrence.
    First,
    /// Fire on the second occurrence.
    Second,
    /// Fire on both occurrences.
    Both,
    /// The runtime does not document its behaviour.
    None,
    /// Both for a wildcard job, first for a fixed job.
    FirstFixedBothWildcard,
}

/// One runtime's DST behaviour and the citations behind it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyRow {
    /// The stable row id, such as `cronie.sys`.
    pub id: &'static str,
    /// The runtime this row describes.
    pub runtime: Runtime,
    /// The gap policy for a small gap.
    pub gap_small: Option<GapPolicy>,
    /// The gap policy for a large gap.
    pub gap_large: Option<GapPolicy>,
    /// The largest gap, in minutes, still called small.
    pub threshold_minutes: Option<u32>,
    /// A gap-policy override for wildcard-class jobs.
    pub gap_wildcard: Option<GapPolicy>,
    /// The fold policy for a small fold.
    pub fold: Option<FoldPolicy>,
    /// The fold policy for a large fold.
    pub fold_large: Option<FoldPolicy>,
    /// The smallest fold, in minutes, called large.
    pub fold_threshold_minutes: Option<u32>,
    /// Citation ids registered in `docs/DIVERGENCES.md`.
    pub citations: &'static [&'static str],
}
