//! Differential check: core `next` against the independent oracle's `fire_set`.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{EvalCtx, Limits, ParseOptions, next, parse};
use chronotary_oracle::{ODialect, OZone, OracleError, OracleSchedule, fire_set, parse_text};
use jiff::Timestamp;

struct Case {
    expr: &'static str,
    dialect: Dialect,
    runtime: Runtime,
    oracle_dialect: ODialect,
    zone: Option<&'static str>,
}

const CASES: &[Case] = &[
    Case {
        expr: "0 * * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: None,
    },
    Case {
        expr: "*/15 * * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("America/New_York"),
    },
    Case {
        expr: "30 2 * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("America/New_York"),
    },
    Case {
        expr: "0 9 * * 1-5",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("Europe/Berlin"),
    },
    Case {
        expr: "0 0 29 2 *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: None,
    },
    Case {
        expr: "30 1 * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("America/New_York"),
    },
    Case {
        expr: "0,30 2 * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("Australia/Lord_Howe"),
    },
    Case {
        expr: "30 0 * * *",
        dialect: Dialect::Vixie,
        runtime: Runtime::Cronie,
        oracle_dialect: ODialect::Cronie,
        zone: Some("America/Santiago"),
    },
    Case {
        expr: "0 0 */2 * 1",
        dialect: Dialect::K8s,
        runtime: Runtime::K8s,
        oracle_dialect: ODialect::K8s,
        zone: None,
    },
    Case {
        expr: "30 2 * * *",
        dialect: Dialect::K8s,
        runtime: Runtime::K8s,
        oracle_dialect: ODialect::K8s,
        zone: Some("America/New_York"),
    },
    Case {
        expr: "0 9 * * MON-FRI",
        dialect: Dialect::K8s,
        runtime: Runtime::K8s,
        oracle_dialect: ODialect::K8s,
        zone: Some("Europe/Berlin"),
    },
    Case {
        expr: "0 0 0 * * ?",
        dialect: Dialect::Quartz,
        runtime: Runtime::Quartz,
        oracle_dialect: ODialect::Quartz,
        zone: None,
    },
    Case {
        expr: "0 30 2 ? * *",
        dialect: Dialect::Quartz,
        runtime: Runtime::Quartz,
        oracle_dialect: ODialect::Quartz,
        zone: Some("America/New_York"),
    },
    Case {
        expr: "0 0 12 * * ?",
        dialect: Dialect::Quartz,
        runtime: Runtime::Quartz,
        oracle_dialect: ODialect::Quartz,
        zone: Some("Europe/Berlin"),
    },
];

fn parse_core(case: &Case) -> chronotary_core::Schedule {
    parse(
        case.expr,
        &ParseOptions {
            dialect: case.dialect,
            runtime: Some(case.runtime),
            zone: case.zone.map(|name| ZoneSpec::Iana(name.to_string())),
            limits: Limits::default(),
        },
    )
    .expect("core test expression parses")
}

fn oracle_schedule(case: &Case) -> OracleSchedule {
    parse_text(case.oracle_dialect, case.expr).expect("oracle test expression parses")
}

fn row_id(case: &Case) -> &'static str {
    if case.zone.is_none() {
        return "utc";
    }
    match case.dialect {
        Dialect::Vixie => "cronie.sys",
        Dialect::K8s => "k8s",
        Dialect::Quartz => "quartz",
        Dialect::Posix | Dialect::Gha | Dialect::Aws | Dialect::Spring | Dialect::Systemd => {
            "unknown"
        }
    }
}

fn check_case(case: &Case, after_sec: i64) -> bool {
    let after = Timestamp::from_second(after_sec).expect("after is in range");
    let schedule = parse_core(case);
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .expect("core context builds");
    let oracle = oracle_schedule(case);
    let zone = match case.zone {
        Some(name) => OZone::Iana(name.to_string()),
        None => OZone::Utc,
    };
    let result = fire_set(
        &oracle,
        &zone,
        row_id(case),
        after_sec + 1,
        after_sec + 3 * 86_400,
    );
    let oracle_set = match result {
        Ok(set) => set,
        Err(OracleError::RuntimeDependent(_)) => return false,
        Err(error) => panic!("oracle failed for {}: {error}", case.expr),
    };
    let actual = next(&schedule, after, &ctx)
        .expect("core next succeeds")
        .map(|occurrence| occurrence.instant.as_second());
    match actual {
        Some(instant) if instant < after_sec + 3 * 86_400 => {
            assert_eq!(
                oracle_set.iter().next().copied(),
                Some(instant),
                "{} after {after_sec}",
                case.expr
            );
        }
        Some(_) => {
            assert!(
                oracle_set.is_empty(),
                "core found a later firing while the oracle found one in the window for {}",
                case.expr
            );
        }
        None => {
            assert!(
                oracle_set.is_empty(),
                "core found none while the oracle found a firing for {}",
                case.expr
            );
        }
    }
    true
}

/// Core `next` agrees with the oracle's first firing in a three-day window for 2,000 cases.
/// T-09-030
/// T-11-032
#[test]
fn t_09_030_core_next_matches_the_oracle_fire_set() {
    let mut state = 0x00C0_FFEE_2026u64;
    let mut checked = 0usize;
    let case_count = u64::try_from(CASES.len()).unwrap_or(1);
    for _ in 0..2_000 {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let index = usize::try_from(state % case_count).unwrap_or(0);
        let case = &CASES[index];
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let after_sec = 1_767_225_600i64 + i64::try_from((state >> 8) % 63_072_000).unwrap_or(0);
        if check_case(case, after_sec) {
            checked += 1;
        }
    }
    assert!(checked > 1_900, "too few oracle comparisons: {checked}");
}
