//! Integration tests for the INN-10 DST replay (T-13-040..044, EC-DST-035..039).

use chronotary_core::tz::{
    PolicyRow, Resolved, TransitionCache, ZoneRef, ZoneSpec, lookup, resolve,
};
use chronotary_core::{
    Certification, Certifier, CertifyError, DecideCtx, Dialect, ErrorCode, ExitClass, Limits, Pair,
    ParseOptions, ReplayAround, ReplayCell, Runtime, Schedule, WallClass, WarningCode, parse,
    replay,
};
use jiff::Timestamp;
use jiff::civil::date;

fn ts(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
}

fn zone_spec(name: &str) -> ZoneSpec {
    ZoneSpec::Iana(name.to_string())
}

fn schedule(expr: &str, zone: &str) -> Schedule {
    let mut parsed = parse(
        expr,
        &ParseOptions {
            dialect: Dialect::Vixie,
            runtime: Some(Runtime::Cronie),
            zone: Some(zone_spec(zone)),
            limits: Limits::default(),
        },
    )
    .expect("test expression parses");
    parsed.source = expr.to_string();
    parsed
}

fn ctx() -> DecideCtx<'static> {
    DecideCtx {
        from: ts("2026-12-18T18:00:00Z"),
        certifier: None,
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    }
}

fn runtimes() -> [Runtime; 4] {
    [Runtime::Cronie, Runtime::K8s, Runtime::Gha, Runtime::Quartz]
}

/// EC-DST-035: the New York gap replay shows cronie, Kubernetes, GitHub and Quartz side by side.
#[test]
fn t_13_040_replay_shows_four_runtimes_side_by_side() {
    let schedule = schedule("30 2 * * *", "America/New_York");
    let zone = zone_spec("America/New_York");
    let verdict = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &ctx(),
    )
    .expect("replay succeeds");
    assert_eq!(verdict.transition, ts("2027-03-14T07:00:00Z"));
    assert_eq!(
        verdict.rows_used,
        vec!["cronie.sys", "k8s", "gha-tz", "quartz"]
    );
    assert_eq!(verdict.rows.len(), 1);
    let row = verdict.rows.first().expect("one affected row");
    assert_eq!(row.wall, date(2027, 3, 14).at(2, 30, 0, 0));
    assert_eq!(row.class, WallClass::Gap);
    assert_eq!(
        row.cells,
        vec![
            ReplayCell::Moved {
                to: ts("2027-03-14T07:00:00Z")
            },
            ReplayCell::Skipped,
            ReplayCell::Moved {
                to: ts("2027-03-14T07:00:00Z")
            },
            ReplayCell::Skipped,
        ]
    );
    let witness = verdict.first_divergence.expect("first divergence");
    assert_eq!(witness.instant, ts("2027-03-14T07:00:00Z"));
    assert!(witness.left_fires);
    assert!(!witness.right_fires);
    assert_eq!(witness.certified, Certification::NotCertified);
}

/// EC-DST-036: the New York fold replay cites every policy row and its citations.
#[test]
fn t_13_041_replay_cites_policy_rows() {
    let schedule = schedule("30 1 * * *", "America/New_York");
    let zone = zone_spec("America/New_York");
    let verdict = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::Date(date(2027, 11, 7)),
        &ctx(),
    )
    .expect("replay succeeds");
    assert_eq!(verdict.transition, ts("2027-11-07T06:00:00Z"));
    assert_eq!(
        verdict.rows_used,
        vec!["cronie.sys", "k8s", "gha-tz", "quartz"]
    );
    assert_eq!(verdict.rows.len(), 1);
    let row = verdict.rows.first().expect("one affected row");
    assert_eq!(row.wall, date(2027, 11, 7).at(1, 30, 0, 0));
    assert_eq!(row.class, WallClass::Fold);
    let cells = &row.cells;
    assert_eq!(
        cells.first(),
        Some(&ReplayCell::Fires(vec![ts("2027-11-07T05:30:00Z")]))
    );
    assert_eq!(
        cells.get(1),
        Some(&ReplayCell::Fires(vec![
            ts("2027-11-07T05:30:00Z"),
            ts("2027-11-07T06:30:00Z")
        ]))
    );
    match cells.get(2) {
        Some(ReplayCell::RuntimeDependent { reason }) => {
            assert!(reason.contains("gha-tz does not document this DST cell"));
        }
        other => panic!("expected gha-tz runtime-dependent, got {other:?}"),
    }
    assert_eq!(
        cells.get(3),
        Some(&ReplayCell::Fires(vec![ts("2027-11-07T06:30:00Z")]))
    );
    for (id, citation) in [
        ("cronie.sys", "CIT-CRONIE-03"),
        ("k8s", "CIT-ROBFIG-06"),
        ("gha-tz", "CIT-GHA-05"),
        ("quartz", "CIT-QUARTZ-10"),
    ] {
        let row = chronotary_core::tz::row(id).expect("policy row exists");
        assert!(
            row.citations.contains(&citation),
            "row {id} must cite {citation}"
        );
    }
    let witness = verdict.first_divergence.expect("first divergence");
    assert_eq!(witness.instant, ts("2027-11-07T05:30:00Z"));
    assert!(witness.left_fires);
    assert!(!witness.right_fires);
}

struct RowCertifier;

impl Certifier for RowCertifier {
    fn fires_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        row_id: &str,
        _instant: i64,
    ) -> Result<bool, CertifyError> {
        Ok(row_id == "cronie.sys")
    }

    fn explain_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        row_id: &str,
        _instant: i64,
    ) -> String {
        format!("row {row_id}")
    }

    fn name(&self) -> &'static str {
        "test-oracle"
    }
}

struct LyingCertifier;

impl Certifier for LyingCertifier {
    fn fires_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        _row_id: &str,
        _instant: i64,
    ) -> Result<bool, CertifyError> {
        Ok(true)
    }

    fn explain_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        row_id: &str,
        _instant: i64,
    ) -> String {
        format!("row {row_id}")
    }

    fn name(&self) -> &'static str {
        "lying-oracle"
    }
}

struct RefusingCertifier;

impl Certifier for RefusingCertifier {
    fn fires_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        _row_id: &str,
        _instant: i64,
    ) -> Result<bool, CertifyError> {
        Err(CertifyError::Unsupported("test refusal"))
    }

    fn explain_at(
        &self,
        _schedule: &Schedule,
        _zone: &ZoneSpec,
        _row_id: &str,
        _instant: i64,
    ) -> String {
        String::new()
    }

    fn name(&self) -> &'static str {
        "refusing-oracle"
    }
}

/// The first divergence is certified by the injected certifier and an unexplained answer is E900.
#[test]
fn t_13_042_replay_certifies_first_divergence() {
    let schedule = schedule("30 2 * * *", "America/New_York");
    let zone = zone_spec("America/New_York");
    let oracle = RowCertifier;
    let proof_ctx = DecideCtx {
        certifier: Some(&oracle),
        ..ctx()
    };
    let verdict = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &proof_ctx,
    )
    .expect("replay succeeds");
    let witness = verdict.first_divergence.expect("first divergence");
    assert_eq!(
        witness.certified,
        Certification::Certified {
            oracle: "test-oracle"
        }
    );
    let refusing = RefusingCertifier;
    let refusal_ctx = DecideCtx {
        certifier: Some(&refusing),
        ..ctx()
    };
    let verdict = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &refusal_ctx,
    )
    .expect("replay succeeds");
    assert_eq!(
        verdict
            .first_divergence
            .expect("first divergence")
            .certified,
        Certification::NotCertified
    );
    let lying = LyingCertifier;
    let broken = DecideCtx {
        certifier: Some(&lying),
        ..ctx()
    };
    let error = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &broken,
    )
    .expect_err("a lying certifier must be E900");
    let first = error.0.first().expect("one diagnostic");
    assert_eq!(first.code, ErrorCode::InternalModelMismatch.into());
}

/// EC-DST-037: Asia/Tokyo has no transition, so replay returns W009 with exit class 0.
#[test]
fn t_13_043_replay_no_transition_warns_w009() {
    let schedule = schedule("0 12 * * *", "Asia/Tokyo");
    let zone = zone_spec("Asia/Tokyo");
    let error = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &ctx(),
    )
    .expect_err("Tokyo has no transition in the window");
    let first = error.0.first().expect("one diagnostic");
    assert_eq!(first.code.as_str(), "W009");
    assert_eq!(first.code, WarningCode::NoTransitionInRange.into());
    assert_eq!(first.code.exit_class(), ExitClass::Ok);
    // W009, exit 0
}

/// EC-DST-038: 09:00 is never inside a New York gap or fold, so there are no affected runs.
#[test]
fn t_13_044_replay_no_affected_runs() {
    let schedule = schedule("0 9 * * *", "America/New_York");
    let zone = zone_spec("America/New_York");
    let verdict = replay(
        &schedule,
        &zone,
        &runtimes(),
        ReplayAround::NextTransition,
        &ctx(),
    )
    .expect("replay succeeds");
    assert_eq!(verdict.transition, ts("2027-03-14T07:00:00Z"));
    assert!(verdict.rows.is_empty());
    assert!(verdict.first_divergence.is_none());
    assert_eq!(
        verdict.rows_used,
        vec!["cronie.sys", "k8s", "gha-tz", "quartz"]
    );
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year);
    let m = i64::from(month);
    let d = i64::from(day);
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn wall_seconds(wall: jiff::civil::DateTime) -> i64 {
    days_from_civil(
        i32::from(wall.year()),
        u8::try_from(wall.month()).expect("month fits"),
        u8::try_from(wall.day()).expect("day fits"),
    ) * 86_400
        + i64::from(wall.hour()) * 3_600
        + i64::from(wall.minute()) * 60
        + i64::from(wall.second())
}

fn expected_cell(resolved: Resolved, wall: i64, gap: bool, before: i32) -> ReplayCell {
    match resolved {
        Resolved::None => ReplayCell::Skipped,
        Resolved::One(instant, _) => {
            let at = Timestamp::from_second(instant).expect("instant fits");
            if gap && instant != wall - i64::from(before) {
                ReplayCell::Moved { to: at }
            } else {
                ReplayCell::Fires(vec![at])
            }
        }
        Resolved::Two(first, second) => ReplayCell::Fires(vec![
            Timestamp::from_second(first).expect("first instant fits"),
            Timestamp::from_second(second).expect("second instant fits"),
        ]),
        Resolved::RuntimeDependent(reason) => ReplayCell::RuntimeDependent { reason },
    }
}

struct TruthRow {
    zone: String,
    utc: String,
    offset_before: i32,
    offset_after: i32,
    kind: String,
}

fn truth_rows() -> Vec<TruthRow> {
    const TEXT: &str = include_str!("../../../../fixtures/dst/truth_table.jsonl");
    let mut rows = Vec::new();
    for line in TEXT.lines().filter(|line| !line.trim().is_empty()) {
        let value: serde_json::Value = serde_json::from_str(line).expect("truth row parses");
        let Some(zone) = value.get("zone").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(utc) = value.get("utc").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(before) = value
            .get("offset_before")
            .and_then(serde_json::Value::as_i64)
        else {
            continue;
        };
        let Some(after) = value
            .get("offset_after")
            .and_then(serde_json::Value::as_i64)
        else {
            continue;
        };
        let Some(kind) = value.get("kind").and_then(serde_json::Value::as_str) else {
            continue;
        };
        if kind == "no_offset_change" {
            continue;
        }
        rows.push(TruthRow {
            zone: zone.to_string(),
            utc: utc.to_string(),
            offset_before: i32::try_from(before).expect("offset fits"),
            offset_after: i32::try_from(after).expect("offset fits"),
            kind: kind.to_string(),
        });
    }
    rows
}

fn zone_ref(name: &str) -> ZoneRef {
    lookup(name).expect("zone accepted").0
}

fn check_against_resolve(
    verdict: &chronotary_core::ReplayVerdict,
    schedule: &Schedule,
    zone: &ZoneRef,
    policies: &[&PolicyRow],
    before: i32,
) {
    let class = schedule.flags.dst_class();
    let mut cache = TransitionCache::new(zone);
    for row in &verdict.rows {
        let wall = wall_seconds(row.wall);
        let gap = row.class == WallClass::Gap;
        for (index, policy) in policies.iter().enumerate() {
            let expected = expected_cell(
                resolve(wall, zone, policy, class, &mut cache),
                wall,
                gap,
                before,
            );
            assert_eq!(
                row.cells.get(index),
                Some(&expected),
                "{} wall {} row {}",
                zone.name(),
                row.wall,
                policy.id
            );
        }
    }
}

/// EC-DST-039: every replay cell agrees with the DST truth table across the 20 table zones.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one pass over the truth-table transitions, the controls and the two extra zones"
)]
fn t_13_044_replay_cells_match_the_dst_truth_table() {
    let rows = truth_rows();
    assert!(!rows.is_empty());
    let schedule = schedule("* * * * *", "UTC");
    let mut truth_zones = std::collections::BTreeSet::new();
    for row in &rows {
        truth_zones.insert(row.zone.clone());
        let zone = zone_ref(&row.zone);
        let zone_spec = zone.spec().clone();
        let at = ts(&row.utc);
        let now = Timestamp::from_second(at.as_second() - 86_400).expect("now fits");
        let ctx = DecideCtx { from: now, ..ctx() };
        let verdict = replay(
            &schedule,
            &zone_spec,
            &runtimes(),
            ReplayAround::NextTransition,
            &ctx,
        )
        .unwrap_or_else(|error| panic!("{} {} replay failed: {error:?}", row.zone, row.utc));
        assert_eq!(verdict.transition, at, "{} {}", row.zone, row.utc);
        assert!(
            !verdict.rows.is_empty(),
            "{} {} has affected walls",
            row.zone,
            row.utc
        );
        let expected_class = if row.kind == "gap" {
            WallClass::Gap
        } else {
            WallClass::Fold
        };
        assert!(
            verdict.rows.iter().all(|item| item.class == expected_class),
            "{} {} class",
            row.zone,
            row.utc
        );
        let verdict_policies: Vec<&PolicyRow> = verdict
            .rows_used
            .iter()
            .map(|id| chronotary_core::tz::row(id).expect("verdict row exists"))
            .collect();
        check_against_resolve(
            &verdict,
            &schedule,
            &zone,
            &verdict_policies,
            row.offset_before,
        );
        assert_eq!(
            row.kind == "gap",
            row.offset_after > row.offset_before,
            "{} {} kind matches its offsets",
            row.zone,
            row.utc
        );
    }
    assert!(truth_zones.len() >= 14);
    let controls = [
        "Asia/Kathmandu",
        "Asia/Tehran",
        "America/Sao_Paulo",
        "Pacific/Apia",
    ];
    for name in controls {
        let zone = zone_ref(name);
        let ctx = DecideCtx {
            from: ts("2026-12-18T18:00:00Z"),
            ..ctx()
        };
        let result = replay(
            &schedule,
            &zone.spec().clone(),
            &runtimes(),
            ReplayAround::NextTransition,
            &ctx,
        );
        assert!(
            matches!(result, Err(ref diagnostics) if diagnostics.0.iter().all(|item| item.code == WarningCode::NoTransitionInRange.into())),
            "{name} has no transition"
        );
    }
    let extra = ["Europe/Berlin", "Europe/Riga"];
    let mut tested = truth_zones.len() + controls.len();
    for name in extra {
        let zone = zone_ref(name);
        let zone_spec = zone.spec().clone();
        let verdict = replay(
            &schedule,
            &zone_spec,
            &runtimes(),
            ReplayAround::NextTransition,
            &ctx(),
        )
        .expect("extra zone replay");
        let verdict_policies: Vec<&PolicyRow> = verdict
            .rows_used
            .iter()
            .map(|id| chronotary_core::tz::row(id).expect("verdict row exists"))
            .collect();
        let before = zone.offset_at(
            Timestamp::from_second(verdict.transition.as_second() - 1).expect("before fits"),
        );
        check_against_resolve(&verdict, &schedule, &zone, &verdict_policies, before);
        tested += 1;
    }
    assert_eq!(tested, 20, "the replay truth-table check covers 20 zones");
}
