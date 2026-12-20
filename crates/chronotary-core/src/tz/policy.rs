//! The cited DST policy table of each shipped runtime.

use crate::dialect::Runtime;
use crate::error::{Diagnostic, ErrorCode};
use crate::tz::zone::ZoneRef;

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

impl PolicyRow {
    /// Whether this row leaves a DST cell uncited (a fold or gap policy missing).
    pub(crate) fn has_uncited_cells(&self) -> bool {
        self.gap_small.is_none()
            || self.gap_large.is_none()
            || self.fold.is_none()
            || (self.fold_threshold_minutes.is_some() && self.fold_large.is_none())
    }
}

/// The shipped policy rows; STRETCH rows stay absent until their item ships.
pub const ROWS: &[PolicyRow] = &[
    PolicyRow {
        id: "utc",
        runtime: Runtime::Gha,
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
        runtime: Runtime::Cronie,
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
        runtime: Runtime::Debian,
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
        runtime: Runtime::Vixie4,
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
        runtime: Runtime::Cronie,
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
        runtime: Runtime::K8s,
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
        runtime: Runtime::Gha,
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
        runtime: Runtime::Quartz,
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
        runtime: Runtime::Systemd,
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
        runtime: Runtime::EventbridgeScheduler,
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
        runtime: Runtime::Spring,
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

/// Look up a shipped policy row by id.
pub fn row(id: &str) -> Option<&'static PolicyRow> {
    ROWS.iter().find(|row| row.id == id)
}

/// A parsed `--policy` selection: a shipped row or a what-if row owned by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PolicySelection {
    /// A row from the shipped table.
    Row(&'static PolicyRow),
    /// The synthetic `what-if` row.
    WhatIf(PolicyRow),
}

impl PolicySelection {
    /// The row to borrow into an evaluation or decision context.
    pub fn row(&self) -> &PolicyRow {
        match self {
            Self::Row(row) => row,
            Self::WhatIf(row) => row,
        }
    }

    /// Whether this selection is a synthetic what-if row.
    pub fn is_what_if(&self) -> bool {
        matches!(self, Self::WhatIf(_))
    }

    /// The note printed for a what-if selection, or `None` for a shipped row.
    pub fn note(&self) -> Option<String> {
        let Self::WhatIf(row) = self else {
            return None;
        };
        Some(format!(
            "policy what-if (gap={}, fold={}): not a documented runtime",
            gap_name(row.gap_small),
            fold_name(row.fold)
        ))
    }
}

/// Parse a policy row id or a `gap=...,fold=...` what-if selection.
pub fn parse_policy(text: &str) -> Result<PolicySelection, Diagnostic> {
    let text = text.trim();
    if let Some(row) = row(text) {
        return Ok(PolicySelection::Row(row));
    }
    let mut gap = None;
    let mut fold = FoldPolicy::Both;
    let mut fold_seen = false;
    for part in text.split(',') {
        let Some((key, value)) = part.split_once('=') else {
            return Err(invalid_policy(text));
        };
        match key {
            "gap" if gap.is_none() => {
                gap = Some(parse_gap(value).ok_or_else(|| invalid_policy(text))?);
            }
            "fold" if !fold_seen => {
                fold = parse_fold(value).ok_or_else(|| invalid_policy(text))?;
                fold_seen = true;
            }
            _ => return Err(invalid_policy(text)),
        }
    }
    let gap = gap.ok_or_else(|| invalid_policy(text))?;
    Ok(PolicySelection::WhatIf(PolicyRow {
        id: "what-if",
        runtime: Runtime::Cronie,
        gap_small: Some(gap),
        gap_large: Some(gap),
        threshold_minutes: None,
        gap_wildcard: None,
        fold: Some(fold),
        fold_large: None,
        fold_threshold_minutes: None,
        citations: &[],
    }))
}

fn parse_gap(text: &str) -> Option<GapPolicy> {
    match text {
        "skip" => Some(GapPolicy::Skip),
        "shift" => Some(GapPolicy::Shift),
        "at-transition" => Some(GapPolicy::AtTransition),
        "shift-back" => Some(GapPolicy::ShiftBack),
        _ => None,
    }
}

fn parse_fold(text: &str) -> Option<FoldPolicy> {
    match text {
        "first" => Some(FoldPolicy::First),
        "second" => Some(FoldPolicy::Second),
        "both" => Some(FoldPolicy::Both),
        _ => None,
    }
}

fn gap_name(policy: Option<GapPolicy>) -> &'static str {
    match policy {
        Some(GapPolicy::Skip) => "skip",
        Some(GapPolicy::Shift) => "shift",
        Some(GapPolicy::AtTransition) => "at-transition",
        Some(GapPolicy::ShiftBack) => "shift-back",
        None => "-",
    }
}

fn fold_name(policy: Option<FoldPolicy>) -> &'static str {
    match policy {
        Some(FoldPolicy::First) => "first",
        Some(FoldPolicy::Second) => "second",
        Some(FoldPolicy::Both) => "both",
        Some(FoldPolicy::FirstFixedBothWildcard) => "first-fixed-both-wildcard",
        Some(FoldPolicy::None) | None => "-",
    }
}

fn invalid_policy(text: &str) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::ConfigInvalid);
    diagnostic.message = format!(
        "unknown policy `{}`; use a row id from `chronotary policies` or gap=skip|shift|at-transition|shift-back[,fold=first|second|both]",
        crate::escape::escape_for_display(text)
    );
    diagnostic
}

/// The shipped policy rows, which `docs/DST_POLICY.md` is generated from.
pub fn policy_table() -> &'static [PolicyRow] {
    ROWS
}

/// The default row for a runtime and zone.
///
/// A UTC or fixed zone always gets `utc`. A shipped runtime without a row is
/// an internal invariant (E901); STRETCH runtimes are refused earlier by E204.
pub fn default_row(runtime: Runtime, zone: &ZoneRef) -> Result<&'static PolicyRow, Diagnostic> {
    if zone.is_fixed() {
        return row("utc").ok_or_else(|| missing_row("utc"));
    }
    let id = match runtime {
        Runtime::Cronie => "cronie.sys",
        Runtime::Debian => "debian.sys",
        Runtime::Vixie4 => "vixie4.sys",
        Runtime::Posix => return Err(missing_row("posix")),
        Runtime::Gha => "gha-tz",
        Runtime::K8s | Runtime::Robfig => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeRule => "utc",
        Runtime::EventbridgeScheduler => "eb-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    };
    row(id).ok_or_else(|| missing_row(id))
}

fn missing_row(id: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::InternalInvariant).arg("why", format!("no policy row for {id}"))
}

// Test ids covered here: T-08-026 T-08-030 T-08-031 T-08-032 T-08-033 T-08-060.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, ParseOptions};
    use crate::ir::origin::DstClass;
    use crate::tz::resolve::{DstNote, Resolved, resolve};
    use crate::tz::transitions::TransitionCache;
    use crate::tz::zone::lookup;

    fn wall(year: i32, month: u8, day: u8, hour: i64, minute: i64) -> i64 {
        crate::cal::days_from_civil(year, month, day)
            .saturating_mul(86_400)
            .saturating_add(hour.saturating_mul(3_600))
            .saturating_add(minute.saturating_mul(60))
    }

    fn zone(name: &str) -> ZoneRef {
        lookup(name).expect("test zone is accepted").0
    }

    fn instant(text: &str) -> i64 {
        text.parse::<jiff::Timestamp>()
            .expect("test instant parses")
            .as_second()
    }

    fn one(result: Resolved) -> (i64, Option<DstNote>) {
        match result {
            Resolved::One(instant, note) => (instant, note),
            other => panic!("expected One, got {other:?}"),
        }
    }

    fn what_if(fold: FoldPolicy) -> PolicyRow {
        PolicyRow {
            id: "what-if",
            runtime: Runtime::Cronie,
            gap_small: Some(GapPolicy::Skip),
            gap_large: Some(GapPolicy::Skip),
            threshold_minutes: None,
            gap_wildcard: None,
            fold: Some(fold),
            fold_large: None,
            fold_threshold_minutes: None,
            citations: &[],
        }
    }

    #[test]
    /// Vancouver's abbreviation-only change is not a fold, so every shipped row gives 08:30Z.
    fn t_08_026_vancouver_abbreviation_change_gives_one_instant_for_every_row() {
        let zone = zone("America/Vancouver");
        let wall_secs = wall(2026, 11, 1, 1, 30);
        let expected = instant("2026-11-01T08:30:00Z");
        for policy in policy_table() {
            for class in [DstClass::Fixed, DstClass::Wildcard] {
                let mut cache = TransitionCache::new(&zone);
                let result = resolve(wall_secs, &zone, policy, class, &mut cache);
                assert_eq!(one(result), (expected, None), "row {}", policy.id);
            }
        }
    }

    #[test]
    /// gha-tz has no documented fold cell, so a repeated wall time is runtime-dependent.
    fn t_08_030_gha_timezone_fold_is_runtime_dependent() {
        let row = row("gha-tz").expect("gha-tz row exists");
        assert!(row.fold.is_none());
        assert!(row.citations.contains(&"CIT-GHA-05"));
        let zone = zone("America/New_York");
        let mut cache = TransitionCache::new(&zone);
        let result = resolve(
            wall(2027, 11, 7, 1, 30),
            &zone,
            row,
            DstClass::Fixed,
            &mut cache,
        );
        assert!(matches!(result, Resolved::RuntimeDependent(_)));
    }

    #[test]
    /// Quartz fires only the second occurrence of a fold.
    fn t_08_031_quartz_fold_uses_the_second_occurrence() {
        let row = row("quartz").expect("quartz row exists");
        assert_eq!(row.fold, Some(FoldPolicy::Second));
        let zone = zone("America/New_York");
        let mut cache = TransitionCache::new(&zone);
        let result = resolve(
            wall(2026, 11, 1, 1, 30),
            &zone,
            row,
            DstClass::Fixed,
            &mut cache,
        );
        assert_eq!(
            one(result),
            (
                "2026-11-01T06:30:00Z"
                    .parse::<jiff::Timestamp>()
                    .expect("instant parses")
                    .as_second(),
                Some(DstNote::FoldSecond { row: "quartz" })
            )
        );
    }

    #[test]
    /// The shipped systemd row skips gaps and fires the first fold occurrence.
    fn t_08_032_systemd_row_fires_the_first_fold_occurrence() {
        let systemd = row("systemd").expect("systemd row is shipped");
        assert_eq!(systemd.fold, Some(FoldPolicy::First));
        let zone = zone("America/New_York");
        let mut cache = TransitionCache::new(&zone);
        let result = resolve(
            wall(2027, 11, 7, 1, 30),
            &zone,
            systemd,
            DstClass::Fixed,
            &mut cache,
        );
        assert_eq!(
            one(result),
            (
                "2027-11-07T05:30:00Z"
                    .parse::<jiff::Timestamp>()
                    .expect("instant parses")
                    .as_second(),
                Some(DstNote::FoldFirst { row: "systemd" })
            )
        );
    }

    #[test]
    /// The eb-scheduler row ships with ST-3 and fires the second occurrence of a fold.
    fn t_08_033_eb_scheduler_row_fires_the_second_fold_occurrence() {
        let row = row("eb-scheduler").expect("eb-scheduler row exists");
        assert_eq!(row.fold, Some(FoldPolicy::Second));
        let zone = zone("America/Los_Angeles");
        let mut cache = TransitionCache::new(&zone);
        let result = resolve(
            wall(2027, 11, 7, 1, 30),
            &zone,
            row,
            DstClass::Fixed,
            &mut cache,
        );
        assert_eq!(
            one(result),
            (
                "2027-11-07T09:30:00Z"
                    .parse::<jiff::Timestamp>()
                    .expect("instant parses")
                    .as_second(),
                Some(DstNote::FoldSecond {
                    row: "eb-scheduler"
                })
            )
        );
        // A Second fold row also confirms the what-if fallback still works.
        let what_if_result = resolve(
            wall(2027, 11, 7, 1, 30),
            &zone,
            &what_if(FoldPolicy::Second),
            DstClass::Fixed,
            &mut cache,
        );
        assert_eq!(
            one(what_if_result),
            (
                "2027-11-07T09:30:00Z"
                    .parse::<jiff::Timestamp>()
                    .expect("instant parses")
                    .as_second(),
                Some(DstNote::FoldSecond { row: "what-if" })
            )
        );
    }

    #[test]
    /// The shipped policy table lists the debian, vixie4, AWS, systemd and base rows. Only Spring remains absent.
    fn policy_table_contains_only_shipped_rows() {
        let ids: Vec<&str> = policy_table().iter().map(|row| row.id).collect();
        assert_eq!(
            ids,
            vec![
                "utc",
                "cronie.sys",
                "debian.sys",
                "vixie4.sys",
                "cronie.tz",
                "k8s",
                "gha-tz",
                "quartz",
                "systemd",
                "eb-scheduler",
                "spring"
            ]
        );
        let spring = row("spring").expect("spring shipped with ST-6");
        assert_eq!(spring.runtime, Runtime::Spring);
        assert_eq!(spring.gap_small, Some(GapPolicy::Skip));
        assert_eq!(spring.gap_large, Some(GapPolicy::Skip));
        assert_eq!(spring.fold, None);
        let debian = row("debian.sys").expect("debian.sys row");
        assert_eq!(debian.fold_threshold_minutes, Some(181));
        assert_eq!(debian.gap_wildcard, Some(GapPolicy::Skip));
        let vixie4 = row("vixie4.sys").expect("vixie4.sys row");
        assert_eq!(vixie4.fold_threshold_minutes, Some(182));
        assert_eq!(vixie4.fold, Some(FoldPolicy::FirstFixedBothWildcard));
    }

    #[test]
    /// A fixed zone always uses the utc row; a shipped zoned runtime gets its own row.
    fn default_row_picks_the_documented_row() {
        let utc = zone("UTC");
        let new_york = zone("America/New_York");
        assert_eq!(
            default_row(Runtime::Cronie, &utc).expect("utc row").id,
            "utc"
        );
        assert_eq!(
            default_row(Runtime::Gha, &new_york).expect("gha row").id,
            "gha-tz"
        );
        assert_eq!(
            default_row(Runtime::K8s, &new_york).expect("k8s row").id,
            "k8s"
        );
        assert_eq!(
            default_row(Runtime::Robfig, &new_york)
                .expect("robfig row")
                .id,
            "k8s"
        );
        assert_eq!(
            default_row(Runtime::Quartz, &new_york)
                .expect("quartz row")
                .id,
            "quartz"
        );
        assert_eq!(
            default_row(Runtime::Spring, &new_york)
                .expect("spring row")
                .id,
            "spring"
        );
        assert_eq!(
            default_row(Runtime::Cronie, &new_york)
                .expect("cronie row")
                .id,
            "cronie.sys"
        );
    }

    #[test]
    /// Debian and vixie4 parse and select their own system-zone DST rows.
    fn t_08_060_debian_runtime_selects_its_row() {
        let new_york = zone("America/New_York");
        for (runtime, id) in [
            (Runtime::Debian, "debian.sys"),
            (Runtime::Vixie4, "vixie4.sys"),
        ] {
            let options = ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(runtime),
                ..ParseOptions::default()
            };
            let schedule = crate::parse("0 0 * * *", &options).expect("runtime is accepted");
            assert_eq!(schedule.runtime, runtime);
            assert_eq!(
                default_row(runtime, &new_york).expect("row").id,
                id,
                "{runtime:?}"
            );
        }
        let options = ParseOptions {
            dialect: Dialect::Vixie,
            runtime: Some(Runtime::K8s),
            ..ParseOptions::default()
        };
        let error = crate::parse("0 0 * * *", &options).expect_err("wrong runtime is refused");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::RuntimeNotAllowed.into())
        );
    }

    #[test]
    /// A row id selects the shipped row, and a what-if fills every DST cell.
    fn parse_policy_accepts_a_row_id_or_a_what_if() {
        let row = parse_policy("cronie.sys").expect("shipped row id");
        assert!(!row.is_what_if());
        assert_eq!(row.row().id, "cronie.sys");
        assert_eq!(row.note(), None);

        let what_if = parse_policy("gap=shift,fold=second").expect("what-if");
        assert!(what_if.is_what_if());
        assert_eq!(what_if.row().id, "what-if");
        assert_eq!(what_if.row().gap_small, Some(GapPolicy::Shift));
        assert_eq!(what_if.row().fold, Some(FoldPolicy::Second));
        assert!(what_if.row().citations.is_empty());
        assert_eq!(
            what_if.note().as_deref(),
            Some("policy what-if (gap=shift, fold=second): not a documented runtime")
        );

        let default_fold = parse_policy("gap=skip").expect("default fold");
        assert_eq!(default_fold.row().fold, Some(FoldPolicy::Both));
    }

    #[test]
    /// Unknown or malformed policy text is a usage error (E301, exit 64).
    fn parse_policy_refuses_unknown_text_with_e301() {
        for text in [
            "nope",
            "gap=sideways",
            "gap=skip,fold=maybe",
            "fold=first",
            "gap=skip,gap=shift",
            "gap=skip,extra=1",
        ] {
            let error = parse_policy(text).expect_err("unknown policy");
            assert_eq!(error.code, ErrorCode::ConfigInvalid.into(), "{text}");
            assert_eq!(error.code.exit_class(), crate::ExitClass::Usage, "{text}");
        }
    }
}
