//! Witnesses, certification and the E900 model-mismatch path.

use jiff::Timestamp;

use crate::certify::Certifier;
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::Schedule;
use crate::occur::EvalCtx;
use crate::tz::ZoneSpec;

use super::source::Difference;

/// How a witness was checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Certification {
    /// The independent oracle agreed at the witness instant.
    Certified {
        /// The oracle implementation name shown to the user.
        oracle: &'static str,
    },
    /// No independent check was made.
    NotCertified,
}

/// The instant that decides a question, with the oracle's verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Witness {
    /// The witness instant.
    pub instant: Timestamp,
    /// Whether the left schedule fires at `instant`.
    pub left_fires: bool,
    /// Whether the right schedule fires at `instant`.
    pub right_fires: bool,
    /// Certification state.
    pub certified: Certification,
}

/// Build the witness from a difference and ask the certifier about that one instant.
pub(crate) fn make_witness(
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    difference: Difference,
    certifier: Option<&dyn Certifier>,
) -> Result<Witness, Diagnostics> {
    let instant = Timestamp::from_second(difference.at).map_err(|_| range_diagnostic())?;
    let proof = match certifier {
        None => Certification::NotCertified,
        Some(certifier) => certify(certifier, left, right, left_ctx, right_ctx, difference)?,
    };
    Ok(Witness {
        instant,
        left_fires: difference.left_fires,
        right_fires: difference.right_fires,
        certified: proof,
    })
}

fn certify(
    certifier: &dyn Certifier,
    left: &Schedule,
    right: &Schedule,
    left_ctx: &EvalCtx<'_>,
    right_ctx: &EvalCtx<'_>,
    difference: Difference,
) -> Result<Certification, Diagnostics> {
    let left_zone = left_ctx.zone().spec();
    let right_zone = right_ctx.zone().spec();
    let left_row = left_ctx.row().id;
    let right_row = right_ctx.row().id;
    let left_answer = certifier.fires_at(left, left_zone, left_row, difference.at);
    let right_answer = certifier.fires_at(right, right_zone, right_row, difference.at);
    match (left_answer, right_answer) {
        (Ok(left_fires), Ok(right_fires)) => {
            if left_fires == difference.left_fires && right_fires == difference.right_fires {
                Ok(Certification::Certified {
                    oracle: certifier.name(),
                })
            } else {
                Err(mismatch(
                    certifier,
                    left,
                    right,
                    (left_zone, right_zone),
                    (left_row, right_row),
                    difference,
                    (left_fires, right_fires),
                ))
            }
        }
        (Err(_), _) | (_, Err(_)) => Ok(Certification::NotCertified),
    }
}

fn mismatch(
    certifier: &dyn Certifier,
    left: &Schedule,
    right: &Schedule,
    zones: (&ZoneSpec, &ZoneSpec),
    rows: (&str, &str),
    difference: Difference,
    oracle_answers: (bool, bool),
) -> Diagnostics {
    let (left_zone, right_zone) = zones;
    let (left_row, right_row) = rows;
    let at = Timestamp::from_second(difference.at)
        .map_or_else(|_| difference.at.to_string(), |value| value.to_string());
    let oracle_left = certifier.explain_at(left, left_zone, left_row, difference.at);
    let oracle_right = certifier.explain_at(right, right_zone, right_row, difference.at);
    let message = format!(
        "internal model mismatch at {at}: the certifier disagrees with the core at the witness instant\n\
         core left: fires={} {}\n\
         core right: fires={} {}\n\
         oracle left: fires={} {oracle_left}\n\
         oracle right: fires={} {oracle_right}",
        difference.left_fires,
        core_trace(left, left_zone, left_row, difference.at),
        difference.right_fires,
        core_trace(right, right_zone, right_row, difference.at),
        oracle_answers.0,
        oracle_answers.1,
    );
    let mut diagnostic = Diagnostic::new(ErrorCode::InternalModelMismatch);
    diagnostic.message = message;
    Diagnostics::one(diagnostic)
}

fn core_trace(schedule: &Schedule, zone: &ZoneSpec, row: &str, instant: i64) -> String {
    let source = crate::escape::escape_for_display(&schedule.source);
    let base = format!(
        "schedule \"{source}\" zone={} row={row} instant={instant}",
        zone_label(zone)
    );
    let Ok(at) = Timestamp::from_second(instant) else {
        return base;
    };
    let mut traced = schedule.clone();
    traced.zone = Some(zone.clone());
    let policy = crate::tz::row(row);
    let Ok(ctx) = EvalCtx::for_schedule(&traced, policy, None, crate::limits::Limits::default())
    else {
        return base;
    };
    match crate::why::why(&traced, at, &ctx) {
        Ok(trace) => format!(
            "{base}; fired={}; why: {}; english: {}",
            trace.fired,
            crate::why::steps_text(&trace),
            crate::english::sentence(&traced)
        ),
        Err(_) => base,
    }
}

fn zone_label(zone: &ZoneSpec) -> String {
    match zone {
        ZoneSpec::Utc => "UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => format!("fixed({offset_seconds})"),
        ZoneSpec::Iana(name) => name.clone(),
    }
}

fn range_diagnostic() -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InstantOutOfRange))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct AlwaysFalse;

    impl Certifier for AlwaysFalse {
        fn fires_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> Result<bool, crate::CertifyError> {
            Ok(false)
        }

        fn explain_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            instant: i64,
        ) -> String {
            format!("oracle: always false at {instant}")
        }

        fn name(&self) -> &'static str {
            "test-oracle"
        }
    }

    struct Unsupported;

    impl Certifier for Unsupported {
        fn fires_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> Result<bool, crate::CertifyError> {
            Err(crate::CertifyError::Unsupported("not modelled"))
        }

        fn explain_at(
            &self,
            _s: &Schedule,
            _zone: &ZoneSpec,
            _row_id: &str,
            _instant: i64,
        ) -> String {
            "oracle: unavailable".to_string()
        }

        fn name(&self) -> &'static str {
            "test-oracle"
        }
    }

    fn schedule(expr: &str) -> Schedule {
        crate::parse(
            expr,
            &crate::ParseOptions {
                dialect: crate::Dialect::Vixie,
                runtime: Some(crate::Runtime::Cronie),
                zone: None,
                limits: crate::Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    fn ctx(schedule: &Schedule) -> EvalCtx<'static> {
        EvalCtx::for_schedule(schedule, None, None, crate::Limits::default())
            .expect("test context builds")
    }

    fn difference(left_fires: bool, right_fires: bool) -> Difference {
        Difference {
            at: "2026-12-19T09:00:00Z"
                .parse::<Timestamp>()
                .expect("instant")
                .as_second(),
            left_fires,
            right_fires,
        }
    }

    #[test]
    fn certifier_agreement_marks_the_witness_certified() {
        struct AlwaysTrue;
        impl Certifier for AlwaysTrue {
            fn fires_at(
                &self,
                _s: &Schedule,
                _zone: &ZoneSpec,
                _row_id: &str,
                _instant: i64,
            ) -> Result<bool, crate::CertifyError> {
                Ok(true)
            }

            fn explain_at(
                &self,
                _s: &Schedule,
                _zone: &ZoneSpec,
                _row_id: &str,
                _instant: i64,
            ) -> String {
                String::new()
            }

            fn name(&self) -> &'static str {
                "test-oracle"
            }
        }
        let left = schedule("0 9 * * *");
        let right = schedule("0 9 * * *");
        let witness = make_witness(
            &left,
            &right,
            &ctx(&left),
            &ctx(&right),
            difference(true, true),
            Some(&AlwaysTrue),
        )
        .expect("agreement");
        assert_eq!(
            witness.certified,
            Certification::Certified {
                oracle: "test-oracle"
            }
        );
    }

    #[test]
    fn certifier_disagreement_is_an_e900_with_both_traces() {
        let left = schedule("0 9 * * *");
        let right = schedule("0 9 * * *");
        let error = make_witness(
            &left,
            &right,
            &ctx(&left),
            &ctx(&right),
            difference(true, true),
            Some(&AlwaysFalse),
        )
        .expect_err("a disagreement must be E900");
        let diagnostic = error.0.first().expect("one diagnostic");
        assert_eq!(diagnostic.code, ErrorCode::InternalModelMismatch.into());
        assert!(diagnostic.message.contains("core left:"));
        assert!(diagnostic.message.contains("core right:"));
        assert!(diagnostic.message.contains("oracle left:"));
        assert!(diagnostic.message.contains("oracle right:"));
        assert!(diagnostic.message.contains("always false"));
    }

    #[test]
    fn certifier_refusal_is_not_certified_not_a_mismatch() {
        let left = schedule("0 9 * * *");
        let right = schedule("0 9 * * *");
        let witness = make_witness(
            &left,
            &right,
            &ctx(&left),
            &ctx(&right),
            difference(true, false),
            Some(&Unsupported),
        )
        .expect("not a mismatch");
        assert_eq!(witness.certified, Certification::NotCertified);
    }

    #[test]
    fn absent_certifier_leaves_the_witness_uncertified() {
        let left = schedule("0 9 * * *");
        let right = schedule("0 9 * * *");
        let witness = make_witness(
            &left,
            &right,
            &ctx(&left),
            &ctx(&right),
            difference(true, false),
            None,
        )
        .expect("no certifier is allowed");
        assert_eq!(witness.certified, Certification::NotCertified);
    }
}
