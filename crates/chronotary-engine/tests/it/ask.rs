use chronotary_core::{
    Certifier, Code, Dialect, ErrorCode, Evidence, ExitClass, Limits, ParseOptions, Runtime,
    Schedule, WarningCode, ZoneSpec,
};
use chronotary_engine::OracleCertifier;
use chronotary_engine::ask::{CertifiedFrom, PairQuestion, Question, SideReq, decide};
use jiff::Timestamp;

fn now() -> Timestamp {
    "2026-12-18T18:00:00Z"
        .parse()
        .expect("the demo clock is a valid instant")
}

fn side(expr: &str, dialect: Dialect, runtime: Runtime) -> SideReq {
    SideReq {
        expr: expr.to_string(),
        dialect,
        runtime: Some(runtime),
        tz: None,
        policy: None,
    }
}

/// The Quartz weekday text must agree with core and the witness source must be text.
/// T-11-036
#[test]
fn t_11_036_ask_quartz_text_agrees_and_certifies_from_text() {
    let question = PairQuestion {
        op: Question::Eq,
        left: side("0 0 9 ? * 2-6", Dialect::Quartz, Runtime::Quartz),
        right: Some(side("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie)),
        anchor: None,
        audit: false,
        strict: false,
    };
    let outcome = decide(&question, now(), true).expect("the pair agrees");
    assert!(outcome.result);
    assert!(outcome.warnings.is_empty());
    assert!(
        outcome
            .trace
            .iter()
            .all(|line| line.contains("bridge IR agrees"))
    );

    let not_equal = PairQuestion {
        op: Question::Eq,
        left: side("0 9 * * 1-5", Dialect::Vixie, Runtime::Cronie),
        right: Some(side("0 9 * * 1-6", Dialect::Vixie, Runtime::Cronie)),
        anchor: None,
        audit: false,
        strict: false,
    };
    let outcome = decide(&not_equal, now(), true).expect("the pair differs");
    let witness = outcome.witness.expect("a not-equal pair has a witness");
    assert_eq!(witness.certified_from, Some(CertifiedFrom::Text));
}

/// An unmodelled prefix must emit W010 and certify the witness from the bridge IR.
/// T-11-037
#[test]
fn t_11_037_ask_unmodelled_text_warns_and_certifies_from_ir() {
    let question = PairQuestion {
        op: Question::Eq,
        left: side("CRON_TZ=UTC 0 9 * * *", Dialect::K8s, Runtime::Robfig),
        right: Some(side("0 10 * * *", Dialect::Vixie, Runtime::Cronie)),
        anchor: None,
        audit: false,
        strict: false,
    };
    let outcome = decide(&question, now(), true).expect("the pair differs");
    assert!(!outcome.result);
    assert!(
        outcome
            .warnings
            .iter()
            .any(|warning| warning.code == Code::W(WarningCode::OracleTextUnparsed))
    );
    let witness = outcome.witness.expect("a not-equal pair has a witness");
    assert_eq!(witness.certified_from, Some(CertifiedFrom::Ir));
}

fn side_tz(expr: &str, dialect: Dialect, runtime: Runtime, tz: &str) -> SideReq {
    SideReq {
        expr: expr.to_string(),
        dialect,
        runtime: Some(runtime),
        tz: Some(tz.to_string()),
        policy: None,
    }
}

fn parse_side(req: &SideReq) -> Schedule {
    let runtime = req.runtime.unwrap_or_else(|| req.dialect.default_runtime());
    let zone = req.tz.as_deref().map(|name| {
        chronotary_core::tz::lookup(name)
            .expect("zone")
            .0
            .spec()
            .clone()
    });
    chronotary_core::parse(
        &req.expr,
        &ParseOptions {
            dialect: req.dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("test expression parses")
}

fn oracle_at(certifier: OracleCertifier, schedule: &Schedule, row: &str, instant: i64) -> bool {
    let zone = schedule.zone.clone().unwrap_or(ZoneSpec::Utc);
    certifier
        .fires_at(schedule, &zone, row, instant)
        .expect("the oracle checks the minute")
}

fn slow() -> bool {
    std::env::var_os("CHRONOTARY_SLOW_TESTS").is_some_and(|value| value == "1")
}

fn pair_question(
    op: Question,
    left: SideReq,
    right: Option<SideReq>,
    strict: bool,
) -> PairQuestion {
    PairQuestion {
        op,
        left,
        right,
        anchor: None,
        audit: false,
        strict,
    }
}

/// Strict mode turns a runtime-dependent answer into E205 with the refused exit class.
/// T-10-023
#[test]
fn t_10_023_strict_turns_runtime_dependent_into_e205() {
    let left = side_tz("30 1 * * *", Dialect::Gha, Runtime::Gha, "America/New_York");
    let right = side_tz("30 1 * * *", Dialect::K8s, Runtime::K8s, "America/New_York");
    let strict = pair_question(Question::Eq, left.clone(), Some(right.clone()), true);
    let error = decide(&strict, now(), false).expect_err("strict must refuse");
    let diagnostic = error.0.first().expect("one diagnostic");
    assert_eq!(diagnostic.code, ErrorCode::QuestionRuntimeDependent.into());
    assert_eq!(diagnostic.code.exit_class(), ExitClass::Refused);
    let lenient = pair_question(Question::Eq, left, Some(right), false);
    let outcome = decide(&lenient, now(), false).expect("lenient answers");
    assert!(matches!(
        outcome.evidence,
        Evidence::RuntimeDependent { .. }
    ));
}

/// Zoned pairs must certify their witnesses and agree with the oracle on sampled equal windows.
/// T-10-032
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the differential test lists its pairs and windows inline"
)]
#[test]
fn t_10_032_zoned_differential_certifies_witnesses_and_equal_windows() {
    let certifier = OracleCertifier;
    let left_req = side_tz("30 2 * * *", Dialect::Gha, Runtime::Gha, "America/New_York");
    let right_req = side_tz("30 2 * * *", Dialect::K8s, Runtime::K8s, "America/New_York");
    let from = "2027-03-14T05:00:00Z"
        .parse::<Timestamp>()
        .expect("from instant");
    let question = pair_question(
        Question::Eq,
        left_req.clone(),
        Some(right_req.clone()),
        false,
    );
    let outcome = decide(&question, from, true).expect("decision");
    let witness = outcome.witness.expect("a not-equal pair has a witness");
    assert!(witness.instant >= from);
    assert!(witness.certified_by.is_some());
    let left = parse_side(&left_req);
    let right = parse_side(&right_req);
    let mut minute = from.as_second();
    let at_witness = witness.instant.as_second();
    while minute < at_witness {
        assert_eq!(
            oracle_at(certifier, &left, "gha-tz", minute),
            oracle_at(certifier, &right, "k8s", minute),
            "no earlier difference at {minute}"
        );
        minute = minute.saturating_add(60);
    }
    assert_ne!(
        oracle_at(certifier, &left, "gha-tz", at_witness),
        oracle_at(certifier, &right, "k8s", at_witness)
    );

    let left_req = side_tz(
        "0 9 * * *",
        Dialect::Vixie,
        Runtime::Cronie,
        "America/New_York",
    );
    let right_req = side_tz(
        "0 9 * * 1-7",
        Dialect::Vixie,
        Runtime::Cronie,
        "America/New_York",
    );
    let question = pair_question(
        Question::Eq,
        left_req.clone(),
        Some(right_req.clone()),
        false,
    );
    let outcome = decide(&question, now(), true).expect("decision");
    assert!(outcome.result);
    assert!(outcome.witness.is_none());
    let left = parse_side(&left_req);
    let right = parse_side(&right_req);
    let step = if slow() { 1 } else { 30 };
    for window in 0..5i64 {
        let start = now()
            .as_second()
            .saturating_add(window.saturating_mul(37).saturating_mul(86_400))
            .saturating_add(12_345);
        for tick in (0..(2 * 1_440i64)).step_by(step) {
            let minute = start.saturating_add(tick.saturating_mul(60));
            assert_eq!(
                oracle_at(certifier, &left, "cronie.sys", minute),
                oracle_at(certifier, &right, "cronie.sys", minute),
                "equal window {window} minute {tick}"
            );
        }
    }
}

/// Every zoned witness must be at or after the start and the first difference in an oracle minute scan.
/// T-10-046
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the differential test lists its pairs inline"
)]
#[test]
fn t_10_046_zoned_witness_is_the_first_difference_by_oracle_minute_scan() {
    let certifier = OracleCertifier;
    let from = "2027-03-14T05:00:00Z"
        .parse::<Timestamp>()
        .expect("from instant");
    let pairs = [
        (
            side_tz("30 2 * * *", Dialect::Gha, Runtime::Gha, "America/New_York"),
            side_tz("30 2 * * *", Dialect::K8s, Runtime::K8s, "America/New_York"),
            "gha-tz",
            "k8s",
        ),
        (
            side_tz(
                "30 2 * * *",
                Dialect::Vixie,
                Runtime::Cronie,
                "America/New_York",
            ),
            side_tz("30 2 * * *", Dialect::K8s, Runtime::K8s, "America/New_York"),
            "cronie.sys",
            "k8s",
        ),
        (
            side_tz(
                "0 0 9 * * ?",
                Dialect::Quartz,
                Runtime::Quartz,
                "America/New_York",
            ),
            side_tz(
                "0 9 * * *",
                Dialect::Vixie,
                Runtime::Cronie,
                "America/New_York",
            ),
            "quartz",
            "cronie.sys",
        ),
    ];
    for (left_req, right_req, left_row, right_row) in pairs {
        let question = pair_question(
            Question::Eq,
            left_req.clone(),
            Some(right_req.clone()),
            false,
        );
        let outcome = decide(&question, from, true).expect("decision");
        let witness = outcome
            .witness
            .as_ref()
            .map(|witness| witness.instant.as_second());
        assert!(witness.is_none_or(|instant| instant >= from.as_second()));
        let left = parse_side(&left_req);
        let right = parse_side(&right_req);
        let window = if slow() { 2 * 86_400 } else { 2 * 3_600 };
        let window_end = from.as_second().saturating_add(window);
        let end = witness.map_or(window_end, |instant| instant.min(window_end));
        let mut minute = from.as_second();
        while minute < end {
            assert_eq!(
                oracle_at(certifier, &left, left_row, minute),
                oracle_at(certifier, &right, right_row, minute),
                "difference before the witness at {minute}"
            );
            minute = minute.saturating_add(60);
        }
        if let Some(instant) = witness {
            assert!(instant <= window_end, "witness beyond the scanned window");
            assert_ne!(
                oracle_at(certifier, &left, left_row, instant),
                oracle_at(certifier, &right, right_row, instant)
            );
        }
    }
}
