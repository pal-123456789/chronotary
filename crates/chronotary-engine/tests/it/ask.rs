use chronotary_core::{Code, Dialect, Runtime, WarningCode};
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
