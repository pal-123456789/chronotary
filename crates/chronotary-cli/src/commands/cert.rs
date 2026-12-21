//! Certificate emission for `--emit-cert` (`chronotary/cert/v1`).
//!
//! A certificate restates one UTC or fixed-offset answer of `eq`, `subset` or
//! `never`; `chronotary-verify` re-derives it with the oracle alone.

use std::io::Write;
use std::path::Path;

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, ZoneSpec};
use chronotary_engine::ask::{DecideOut, Question, SideOut};
use chronotary_oracle::text::parse_text;
use chronotary_oracle::{OracleSchedule, cycle_days, time_set};
use serde::Serialize;

use crate::commands::{dialect_label, runtime_label};

/// The certificate document, in the fixed key order of the schema.
#[derive(Serialize)]
struct CertDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    question: &'static str,
    left: CertSide<'a>,
    right: Option<CertSide<'a>>,
    claim: &'static str,
    witness: Option<CertWitness>,
    counts: CertCounts,
}

/// One side of the certificate.
#[derive(Serialize)]
struct CertSide<'a> {
    expr: &'a str,
    dialect: &'static str,
    runtime: &'static str,
    row: &'static str,
    offset_s: i32,
}

/// The counterexample of a negative claim.
#[derive(Serialize)]
struct CertWitness {
    utc: String,
    left_fires: bool,
    right_fires: Option<bool>,
}

/// The day-set and time-set counts of both sides.
#[derive(Serialize)]
struct CertCounts {
    left_days: u64,
    right_days: u64,
    left_times: u64,
    right_times: u64,
}

/// Build the certificate for one decision and write it to `path`.
pub(crate) fn emit(outcome: &DecideOut, path: &str) -> Result<(), Diagnostics> {
    let document = build(outcome)?;
    let text = serde_json::to_string(&document)
        .map_err(|_error| internal("the certificate could not be serialized"))?;
    crate::render::write_atomic(Path::new(path), text.as_bytes(), None).map_err(|error| {
        let mut diagnostic = Diagnostic::new(ErrorCode::OutputFailed);
        diagnostic.message = format!("could not write certificate: {error}");
        Diagnostics::one(diagnostic)
    })
}

/// Report a certificate emission on stderr and merge its exit class into `result`.
pub(crate) fn emit_and_report(
    outcome: &DecideOut,
    path: &str,
    color: bool,
    err: &mut dyn Write,
    result: &mut crate::exit::Outcome,
) {
    match emit(outcome, path) {
        Ok(()) => {
            let _ = writeln!(err, "certificate written: {path}");
        }
        Err(diagnostics) => {
            let _ = crate::render::render_diagnostics(&diagnostics, color, err);
            for diagnostic in &diagnostics.0 {
                result.push(diagnostic.code.exit_class());
            }
        }
    }
}

fn build(outcome: &DecideOut) -> Result<CertDocument<'_>, Diagnostics> {
    let question = question_label(outcome)?;
    let left_offset = side_offset(&outcome.left.zone)?;
    let right_offset = match &outcome.right {
        Some(right) => Some(side_offset(&right.zone)?),
        None => None,
    };
    if let Some(right_offset) = right_offset
        && right_offset != left_offset
    {
        return Err(mixed_offset());
    }
    let left_schedule = oracle_schedule(
        outcome.left.expr.as_str(),
        outcome.left.dialect,
        outcome.left.runtime,
    )?;
    let right_schedule = match &outcome.right {
        Some(right) => Some(oracle_schedule(
            right.expr.as_str(),
            right.dialect,
            right.runtime,
        )?),
        None => None,
    };
    let left_counts = counts(&left_schedule);
    let right_counts = right_schedule.as_ref().map_or((0, 0), counts);
    let claim = claim_label(outcome)?;
    let witness = build_witness(outcome, claim)?;
    let right = outcome
        .right
        .as_ref()
        .map(|right| side_document(right, right_offset.unwrap_or(0)));
    Ok(CertDocument {
        schema: "chronotary/cert/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: tzdb_data::VERSION,
        question,
        left: side_document(&outcome.left, left_offset),
        right,
        claim,
        witness,
        counts: CertCounts {
            left_days: left_counts.0,
            right_days: right_counts.0,
            left_times: left_counts.1,
            right_times: right_counts.1,
        },
    })
}

fn side_document(side: &SideOut, offset_s: i32) -> CertSide<'_> {
    CertSide {
        expr: &side.expr,
        dialect: dialect_label(side.dialect),
        runtime: runtime_label(side.runtime),
        row: side_row(side.runtime),
        offset_s,
    }
}

/// The system policy row of a runtime; certificates cover UTC and fixed offsets only.
fn side_row(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Cronie => "cronie.sys",
        Runtime::Debian => "debian.sys",
        Runtime::Vixie4 => "vixie4.sys",
        Runtime::Posix | Runtime::Gha | Runtime::EventbridgeRule => "utc",
        Runtime::K8s | Runtime::Robfig => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeScheduler => "eb-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    }
}

fn question_label(outcome: &DecideOut) -> Result<&'static str, Diagnostics> {
    match outcome.question {
        Question::Eq => Ok("eq"),
        Question::Subset => Ok("subset"),
        Question::Never => Ok("never"),
        Question::Overlap | Question::Rare => {
            Err(internal("this question has no certificate form"))
        }
    }
}

fn claim_label(outcome: &DecideOut) -> Result<&'static str, Diagnostics> {
    match outcome.question {
        Question::Eq => Ok(if outcome.result { "equal" } else { "not_equal" }),
        Question::Subset => Ok(if outcome.result {
            "subset"
        } else {
            "not_subset"
        }),
        Question::Never => Ok(if outcome.result { "never" } else { "fires" }),
        Question::Overlap | Question::Rare => {
            Err(internal("this question has no certificate claim"))
        }
    }
}

fn side_offset(zone: &ZoneSpec) -> Result<i32, Diagnostics> {
    match zone {
        ZoneSpec::Utc => Ok(0),
        ZoneSpec::Fixed { offset_seconds } => Ok(*offset_seconds),
        ZoneSpec::Iana(_) => Err(zoned()),
    }
}

fn oracle_schedule(
    expr: &str,
    dialect: Dialect,
    runtime: Runtime,
) -> Result<OracleSchedule, Diagnostics> {
    let Some(oracle_dialect) = chronotary_engine::ask::oracle_dialect(dialect, runtime) else {
        return Err(oracle_unreadable());
    };
    parse_text(oracle_dialect, expr).map_err(|_error| oracle_unreadable())
}

fn counts(schedule: &OracleSchedule) -> (u64, u64) {
    let days = cycle_days(schedule)
        .iter()
        .map(|word| u64::from(word.count_ones()))
        .sum();
    let times = u64::try_from(time_set(schedule).len()).unwrap_or(u64::MAX);
    (days, times)
}

fn build_witness(outcome: &DecideOut, claim: &str) -> Result<Option<CertWitness>, Diagnostics> {
    match claim {
        "not_equal" | "not_subset" => {
            let witness = outcome
                .witness
                .as_ref()
                .ok_or_else(|| internal("a negative claim needs a witness"))?;
            Ok(Some(CertWitness {
                utc: witness.instant.to_string(),
                left_fires: witness.left_fires,
                right_fires: Some(witness.right_fires),
            }))
        }
        "fires" => {
            let first = outcome
                .first
                .ok_or_else(|| internal("a firing witness needs a first instant"))?;
            Ok(Some(CertWitness {
                utc: first.to_string(),
                left_fires: true,
                right_fires: None,
            }))
        }
        _ => Ok(None),
    }
}

fn internal(why: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::InternalInvariant);
    diagnostic.message = format!("certificate: {why}");
    Diagnostics::one(diagnostic)
}

fn zoned() -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::CertUnsupportedZoned)
            .hint("certificates cover UTC and fixed offsets; zoned answers are witness-certified"),
    )
}

fn mixed_offset() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::CertUnsupportedZoned);
    diagnostic.message = "certificates need the same fixed offset on both sides".to_string();
    diagnostic.hint = Some(
        "certificates cover UTC and fixed offsets; zoned answers are witness-certified".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn oracle_unreadable() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::CertUnsupportedZoned);
    diagnostic.message = "the oracle cannot read this text".to_string();
    Diagnostics::one(diagnostic)
}
