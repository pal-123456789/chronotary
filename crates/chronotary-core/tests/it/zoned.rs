//! Zoned occurrence tests through the public core API.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::{DstNote, FoldPolicy, GapPolicy, PolicyRow, ZoneSpec};
use chronotary_core::{
    Diagnostics, EvalCtx, Limits, NoNextReason, Occurrence, ParseOptions, Schedule, next,
    next_with_reason, parse,
};
use jiff::Timestamp;

fn instant(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
}

fn zone(name: &str) -> ZoneSpec {
    ZoneSpec::Iana(name.to_string())
}

fn parse_with(expr: &str, dialect: Dialect, runtime: Runtime, zone: Option<ZoneSpec>) -> Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("test schedule parses")
}

fn next_occurrences(
    schedule: &Schedule,
    policy: Option<&PolicyRow>,
    after: &str,
    count: usize,
) -> Vec<Occurrence> {
    let ctx = EvalCtx::for_schedule(schedule, policy, None, Limits::default())
        .expect("test context builds");
    let mut cursor = instant(after);
    let mut out = Vec::new();
    for _ in 0..count {
        let Some(occurrence) = next(schedule, cursor, &ctx).expect("next succeeds") else {
            break;
        };
        cursor = occurrence.instant;
        out.push(occurrence);
    }
    out
}

fn instants(occurrences: &[Occurrence]) -> Vec<String> {
    occurrences
        .iter()
        .map(|occurrence| occurrence.instant.to_string())
        .collect()
}

fn next_reason(
    schedule: &Schedule,
    policy: Option<&PolicyRow>,
    after: &str,
) -> Result<Result<Occurrence, NoNextReason>, Diagnostics> {
    let ctx = EvalCtx::for_schedule(schedule, policy, None, Limits::default())
        .expect("test context builds");
    next_with_reason(schedule, instant(after), &ctx)
}

fn what_if(gap: GapPolicy, fold: FoldPolicy) -> PolicyRow {
    PolicyRow {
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
    }
}

/// A cronie wildcard job fires twice in the repeated hour of the New York fold.
/// T-09-008
#[test]
fn t_09_008_cronie_wildcard_fires_both_fold_hours() {
    let schedule = parse_with(
        "30 * * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-11-01T04:00:00Z", 4);
    assert_eq!(
        instants(&found),
        vec![
            "2026-11-01T04:30:00Z",
            "2026-11-01T05:30:00Z",
            "2026-11-01T06:30:00Z",
            "2026-11-01T07:30:00Z",
        ]
    );
    assert_eq!(
        found[1].dst_note,
        Some(DstNote::FoldFirst { row: "cronie.sys" })
    );
    assert_eq!(
        found[2].dst_note,
        Some(DstNote::FoldSecond { row: "cronie.sys" })
    );
}

/// A cronie fixed job fires only the first pass of the repeated hour.
/// T-09-009
#[test]
fn t_09_009_cronie_fixed_job_fires_only_the_first_fold_hour() {
    let schedule = parse_with(
        "30 0-23 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-11-01T04:00:00Z", 4);
    assert_eq!(
        instants(&found),
        vec![
            "2026-11-01T04:30:00Z",
            "2026-11-01T05:30:00Z",
            "2026-11-01T07:30:00Z",
            "2026-11-01T08:30:00Z",
        ]
    );
}

/// A cronie fixed job in the spring gap runs at the transition instant.
/// T-09-010
#[test]
fn t_09_010_cronie_gap_job_runs_at_the_transition() {
    let schedule = parse_with(
        "30 2 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-03-08T00:00:00Z", 1);
    assert_eq!(instants(&found), vec!["2026-03-08T07:00:00Z"]);
    assert_eq!(
        found[0].dst_note,
        Some(DstNote::AtTransition { row: "cronie.sys" })
    );
}

/// Kubernetes skips a gap job instead of moving it to the transition.
/// T-09-011
#[test]
fn t_09_011_k8s_gap_job_is_skipped() {
    let schedule = parse_with(
        "30 2 * * *",
        Dialect::K8s,
        Runtime::K8s,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-03-08T00:00:00Z", 1);
    assert_eq!(instants(&found), vec!["2026-03-09T06:30:00Z"]);
}

/// Two gap minutes that share the transition instant are deduplicated.
/// T-09-012
#[test]
fn t_09_012_cronie_gap_minutes_are_deduplicated() {
    let schedule = parse_with(
        "0,30 2 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-03-08T00:00:00Z", 2);
    assert_eq!(
        instants(&found),
        vec!["2026-03-08T07:00:00Z", "2026-03-09T06:00:00Z"]
    );
}

/// Apia's skipped day must not duplicate 2011-12-30T22:00Z under a Shift what-if.
/// T-09-013
#[test]
fn t_09_013_apia_shift_does_not_duplicate_the_skipped_day() {
    let schedule = parse_with(
        "0 12 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("Pacific/Apia")),
    );
    let policy = what_if(GapPolicy::Shift, FoldPolicy::Both);
    let found = next_occurrences(&schedule, Some(&policy), "2011-12-29T20:00:00Z", 4);
    assert_eq!(
        instants(&found),
        vec![
            "2011-12-29T22:00:00Z",
            "2011-12-30T22:00:00Z",
            "2011-12-31T22:00:00Z",
            "2012-01-01T22:00:00Z",
        ]
    );
}

/// Santiago's shift-back instant lies on the previous local date and stays ordered.
/// T-09-014
#[test]
fn t_09_014_santiago_shift_back_lands_on_the_previous_local_date() {
    let schedule = parse_with(
        "30 0 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("America/Santiago")),
    );
    let policy = what_if(GapPolicy::ShiftBack, FoldPolicy::Both);
    let found = next_occurrences(&schedule, Some(&policy), "2026-09-05T00:00:00Z", 3);
    assert_eq!(
        instants(&found),
        vec![
            "2026-09-05T04:30:00Z",
            "2026-09-06T03:30:00Z",
            "2026-09-07T03:30:00Z",
        ]
    );
    assert_eq!(
        found[1].local,
        jiff::civil::date(2026, 9, 5).at(23, 30, 0, 0)
    );
    assert_eq!(found[1].offset_seconds, -14_400);
}

/// Lord Howe's 30-minute gap maps both 02:00 and 02:30 to 15:30Z once.
/// T-09-025
#[test]
fn t_09_025_lord_howe_half_hour_gap_is_one_instant() {
    let schedule = parse_with(
        "0,30 2 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        Some(zone("Australia/Lord_Howe")),
    );
    let found = next_occurrences(&schedule, None, "2026-10-03T00:00:00Z", 2);
    assert_eq!(
        instants(&found),
        vec!["2026-10-03T15:30:00Z", "2026-10-04T15:00:00Z"]
    );
    assert_eq!(
        found[0].dst_note,
        Some(DstNote::AtTransition { row: "cronie.sys" })
    );
}

/// Quartz's second Sunday of March at 02:30 never exists in New York under the quartz row.
/// T-09-006
#[test]
fn t_09_006_quartz_second_sunday_gap_is_a_horizon_proof() {
    let schedule = parse_with(
        "0 30 2 ? 3 1#2",
        Dialect::Quartz,
        Runtime::Quartz,
        Some(zone("America/New_York")),
    );
    assert_eq!(
        next_reason(&schedule, None, "2026-12-18T18:00:00Z").expect("next succeeds"),
        Err(NoNextReason::HorizonProof)
    );
}

/// The same Quartz expression still fires at 02:30 on the second Sunday in UTC.
/// T-09-007
#[test]
fn t_09_007_quartz_second_sunday_fires_in_utc() {
    let schedule = parse_with("0 30 2 ? 3 1#2", Dialect::Quartz, Runtime::Quartz, None);
    let found = next_occurrences(&schedule, None, "2026-12-18T18:00:00Z", 1);
    assert_eq!(instants(&found), vec!["2027-03-14T02:30:00Z"]);
}

/// A runtime-dependent fold has two candidate instants and nothing between them,
/// in both directions.
#[test]
fn runtime_dependent_fold_never_invents_a_firing() {
    let schedule = parse_with(
        "30 1 * * *",
        Dialect::Gha,
        Runtime::Gha,
        Some(zone("America/New_York")),
    );
    let found = next_occurrences(&schedule, None, "2026-10-31T12:00:00Z", 3);
    assert_eq!(
        instants(&found),
        [
            "2026-11-01T05:30:00Z",
            "2026-11-01T06:30:00Z",
            "2026-11-02T06:30:00Z"
        ]
    );
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .expect("test context builds");
    let back = |before: &str| {
        chronotary_core::prev(&schedule, instant(before), &ctx)
            .expect("prev succeeds")
            .map(|occurrence| occurrence.instant.to_string())
    };
    assert_eq!(
        back("2026-11-01T06:00:00Z").as_deref(),
        Some("2026-11-01T05:30:00Z")
    );
    assert_eq!(
        back("2026-11-01T05:30:00Z").as_deref(),
        Some("2026-10-31T05:30:00Z")
    );
}
