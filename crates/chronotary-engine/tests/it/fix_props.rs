//! OD-01.T12: property test over quirky k8s expressions.
//!
//! The generator always draws at least one quirk, so the property is not
//! vacuous. Every Portable candidate that passes the proof gate must parse in
//! its dialect and be EQUAL by the independent oracle audit of the two text
//! parses (not the bridge IR).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chronotary_core::{
    Dialect, FixKind, Limits, LintCtx, ParseOptions, Runtime, SourceMeta, fix_candidates, lint,
    parse,
};
use chronotary_engine::{ProofOutcome, ProveReq, prove_fix};
use chronotary_oracle::audit::relate;
use chronotary_oracle::text::{ODialect, parse_text};
use jiff::Timestamp;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

fn quirk_expr() -> impl Strategy<Value = String> {
    prop_oneof![
        (2u8..60).prop_map(|n| format!("*-{n} * * * *")),
        (0u8..60).prop_map(|n| format!("+{n} * * * *")),
        (0u8..30, 1u8..59).prop_map(|(a, b)| format!("{a},,{b} * * * *")),
        Just("? * * * *".to_string()),
        (2u8..31, 1u8..7).prop_map(|(n, dow)| format!("0 0 */{n} * {dow}")),
    ]
}

fn options() -> ParseOptions {
    ParseOptions {
        dialect: Dialect::K8s,
        runtime: Some(Runtime::K8s),
        zone: None,
        limits: Limits::default(),
    }
}

fn schedule(expr: &str) -> chronotary_core::Schedule {
    parse(expr, &options()).expect("generated k8s expression parses")
}

/// OD-01.T12: 256 generated k8s expressions with at least one quirk; at least
/// 64 yield a Portable candidate; every candidate that passes the gate parses
/// and the oracle's text-parse audit says EQUAL.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one property keeps the generator, the gate and the independent text audit in one test"
)]
fn t_01_012_quirky_k8s_candidates_pass_the_gate_and_the_text_audit() {
    let now: Timestamp = "2026-12-18T18:00:00Z".parse().expect("demo clock");
    let meta = SourceMeta::default();
    let portable_cases = Arc::new(AtomicUsize::new(0));
    let mut runner = TestRunner::new(proptest::test_runner::Config::with_cases(256));
    let counter = Arc::clone(&portable_cases);
    runner
        .run(&quirk_expr(), move |expr| {
            let original = schedule(&expr);
            let findings = {
                let mut cx = LintCtx::for_schedule(&original, None, now, &meta).expect("ctx");
                lint(&original, &mut cx).expect("lint")
            };
            let all = fix_candidates(&original, &findings);
            if all
                .iter()
                .any(|candidate| candidate.kind == FixKind::Portable)
            {
                counter.fetch_add(1, Ordering::SeqCst);
            }
            let runtimes = [(Dialect::K8s, Runtime::K8s)];
            for candidate in all {
                let req = ProveReq {
                    original_text: &expr,
                    original: &original,
                    candidate: &candidate,
                    runtimes: &runtimes,
                    now,
                    meta: &meta,
                };
                let outcome = prove_fix(&req).expect("proof gate returns a verdict");
                if !matches!(outcome, ProofOutcome::Proved { .. }) {
                    continue;
                }
                parse(&candidate.text, &options()).map_err(|error| {
                    TestCaseError::fail(format!(
                        "candidate {:?} for {expr} does not parse: {error:?}",
                        candidate.text
                    ))
                })?;
                let left = parse_text(ODialect::K8s, &expr).map_err(|error| {
                    TestCaseError::fail(format!("oracle text parse of {expr:?}: {error:?}"))
                })?;
                let right = parse_text(ODialect::K8s, &candidate.text).map_err(|error| {
                    TestCaseError::fail(format!(
                        "oracle text parse of candidate {:?}: {error:?}",
                        candidate.text
                    ))
                })?;
                let relation = relate(&left, &right, now.as_second());
                if !relation.equal {
                    return Err(TestCaseError::fail(format!(
                        "oracle audit says NOT EQUAL for {expr:?} -> {:?}",
                        candidate.text
                    )));
                }
            }
            Ok(())
        })
        .expect("the property holds");
    assert!(
        portable_cases.load(Ordering::SeqCst) >= 64,
        "only {} of 256 generated expressions yielded a Portable candidate",
        portable_cases.load(Ordering::SeqCst)
    );
}
