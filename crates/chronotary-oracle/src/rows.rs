//! The oracle's own copy of the DST policy rows.
//!
//! Written from the cited sources, never copied from core: T-11-030 compares the
//! two tables field by field once core's table exists.

/// What a firing whose local wall time falls in a gap becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapPolicy {
    /// No firing.
    Skip,
    /// Fire at the wall time minus the pre-transition offset.
    Shift,
    /// Fire at the transition instant.
    AtTransition,
    /// Fire at the wall time minus the post-transition offset.
    ShiftBack,
}

/// What a firing whose local wall time occurs twice becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoldPolicy {
    /// Keep the earlier instant.
    First,
    /// Keep the later instant.
    Second,
    /// Keep both instants.
    Both,
    /// No documented rule; the answer is runtime-dependent.
    None,
    /// Wildcard jobs keep both, fixed jobs keep the first.
    FirstFixedBothWildcard,
}

/// One policy row, keyed by the same id core uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PolicyRow {
    /// The row id, such as `cronie.sys`.
    pub id: &'static str,
    /// The runtime variant name this row belongs to.
    pub runtime: &'static str,
    /// Gap rule for gaps up to the threshold.
    pub gap_small: Option<GapPolicy>,
    /// Gap rule for gaps above the threshold.
    pub gap_large: Option<GapPolicy>,
    /// Largest gap, in minutes, that still uses `gap_small`.
    pub threshold_minutes: Option<u32>,
    /// Gap rule overriding `gap_small` for wildcard-class jobs.
    pub gap_wildcard: Option<GapPolicy>,
    /// Fold rule for folds below the threshold.
    pub fold: Option<FoldPolicy>,
    /// Fold rule for folds at or above the threshold.
    pub fold_large: Option<FoldPolicy>,
    /// Smallest fold, in minutes, that uses `fold_large`.
    pub fold_threshold_minutes: Option<u32>,
    /// Source ids backing this row.
    pub citations: &'static [&'static str],
}

/// The shipped rows, in the same order as the policy table.
pub const ROWS: &[PolicyRow] = &[
    PolicyRow {
        id: "utc",
        runtime: "Gha",
        gap_small: None,
        gap_large: None,
        threshold_minutes: None,
        gap_wildcard: None,
        fold: None,
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-GHA-02", "CIT-AWS-02"],
    },
    PolicyRow {
        id: "cronie.sys",
        runtime: "Cronie",
        gap_small: Some(GapPolicy::AtTransition),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: Some(179),
        gap_wildcard: Some(GapPolicy::Skip),
        fold: Some(FoldPolicy::FirstFixedBothWildcard),
        fold_large: Some(FoldPolicy::Both),
        fold_threshold_minutes: Some(182),
        citations: &["CIT-CRONIE-03", "CIT-CRONIE-04"],
    },
    PolicyRow {
        id: "debian.sys",
        runtime: "Debian",
        gap_small: Some(GapPolicy::AtTransition),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: Some(179),
        gap_wildcard: Some(GapPolicy::Skip),
        fold: Some(FoldPolicy::FirstFixedBothWildcard),
        fold_large: Some(FoldPolicy::Both),
        fold_threshold_minutes: Some(181),
        citations: &["CIT-DEBIAN-01"],
    },
    PolicyRow {
        id: "vixie4.sys",
        runtime: "Vixie4",
        gap_small: Some(GapPolicy::AtTransition),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: Some(179),
        gap_wildcard: Some(GapPolicy::Skip),
        fold: Some(FoldPolicy::FirstFixedBothWildcard),
        fold_large: Some(FoldPolicy::Both),
        fold_threshold_minutes: Some(182),
        citations: &["CIT-VIXIE-01"],
    },
    PolicyRow {
        id: "cronie.tz",
        runtime: "Cronie",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(FoldPolicy::Both),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-CRONIE-05"],
    },
    PolicyRow {
        id: "k8s",
        runtime: "K8s",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(FoldPolicy::Both),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-ROBFIG-06"],
    },
    PolicyRow {
        id: "gha-tz",
        runtime: "Gha",
        gap_small: Some(GapPolicy::AtTransition),
        gap_large: Some(GapPolicy::AtTransition),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: None,
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-GHA-05"],
    },
    PolicyRow {
        id: "quartz",
        runtime: "Quartz",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(FoldPolicy::Second),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-QUARTZ-10"],
    },
    PolicyRow {
        id: "systemd",
        runtime: "Systemd",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(FoldPolicy::First),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-SYSTEMD-01"],
    },
    PolicyRow {
        id: "eb-scheduler",
        runtime: "EventbridgeScheduler",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(FoldPolicy::Second),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-AWS-02"],
    },
    PolicyRow {
        id: "spring",
        runtime: "Spring",
        gap_small: Some(GapPolicy::Skip),
        gap_large: Some(GapPolicy::Skip),
        threshold_minutes: None,
        gap_wildcard: None,
        // WHY: Spring's overlap behaviour is derived (both instants) but not measured;
        // U06 is open, so the cell stays uncited and the output says runtime-dependent.
        fold: None,
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &["CIT-SPRING-10"],
    },
];

/// Looks up one row by its id.
pub fn row(id: &str) -> Option<&'static PolicyRow> {
    ROWS.iter().find(|row| row.id == id)
}
