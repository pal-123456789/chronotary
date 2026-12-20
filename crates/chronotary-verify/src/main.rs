//! `chronotary-verify`: re-check a `chronotary/cert/v1` certificate with only the oracle.
//!
//! WHY: the verifier recomputes everything from the original text with the oracle;
//! it trusts nothing core produced.

#![forbid(unsafe_code)]

use std::fs::File;
use std::io::{Read, Write};
use std::process::ExitCode;

use chronotary_oracle::civil::{civil, days_in_month, unix_day};
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{
    AuditRelation, OZone, OracleError, OracleSchedule, TZDATA_VERSION, cycle_days, fires_at,
    relate, time_set,
};
use serde::Deserialize;

/// Largest certificate file the checker accepts.
const MAX_BYTES: usize = 64 * 1024;

/// The certificate schema id.
const SCHEMA: &str = "chronotary/cert/v1";

/// A whole certificate; unknown keys are refused.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Certificate {
    schema: String,
    #[serde(rename = "chronotary")]
    _chronotary: String,
    tzdata: String,
    question: String,
    left: Side,
    right: Option<Side>,
    claim: String,
    witness: Option<Witness>,
    counts: Counts,
}

/// One side of the certified question.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    expr: String,
    dialect: String,
    runtime: String,
    row: String,
    offset_s: i32,
}

/// The counterexample of a negative claim.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Witness {
    utc: String,
    left_fires: bool,
    right_fires: Option<bool>,
}

/// The recomputed day and time counts stated by the certificate.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Counts {
    left_days: u64,
    right_days: u64,
    left_times: u64,
    right_times: u64,
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(first) = args.next() else {
        return usage();
    };
    if args.next().is_some() {
        return usage();
    }
    let Some(path) = first.to_str() else {
        return usage();
    };
    let bytes = match read_input(path) {
        Ok(bytes) => bytes,
        Err(code) => return code,
    };
    if bytes.len() > MAX_BYTES {
        return bad_file();
    }
    let Ok(text) = String::from_utf8(bytes) else {
        return bad_file();
    };
    let Ok(cert) = serde_json::from_str::<Certificate>(&text) else {
        return bad_file();
    };
    if cert.schema != SCHEMA || !valid_shape(&cert) {
        return bad_file();
    }
    match verify(&cert) {
        Ok(line) => {
            let _ = writeln!(std::io::stdout().lock(), "{line}");
            ExitCode::SUCCESS
        }
        Err(line) => {
            let _ = writeln!(std::io::stdout().lock(), "rejected: {line}");
            ExitCode::from(1)
        }
    }
}

fn usage() -> ExitCode {
    let _ = writeln!(std::io::stderr().lock(), "usage: chronotary-verify CERT");
    ExitCode::from(64)
}

fn bad_file() -> ExitCode {
    let _ = writeln!(
        std::io::stderr().lock(),
        "error: not a chronotary/cert/v1 file"
    );
    ExitCode::from(64)
}

fn read_input(path: &str) -> Result<Vec<u8>, ExitCode> {
    let limit = u64::try_from(MAX_BYTES.saturating_add(1)).unwrap_or(u64::MAX);
    let mut buffer = Vec::new();
    if path == "-" {
        if std::io::stdin()
            .lock()
            .take(limit)
            .read_to_end(&mut buffer)
            .is_err()
        {
            let _ = writeln!(std::io::stderr().lock(), "error: cannot read stdin");
            return Err(ExitCode::from(66));
        }
        return Ok(buffer);
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) => {
            let _ = writeln!(
                std::io::stderr().lock(),
                "error: cannot read {path}: {error}"
            );
            return Err(ExitCode::from(66));
        }
    };
    if file.take(limit).read_to_end(&mut buffer).is_err() {
        let _ = writeln!(std::io::stderr().lock(), "error: cannot read {path}");
        return Err(ExitCode::from(66));
    }
    Ok(buffer)
}

/// The question/claim pair and the side shape must match the schema table.
fn valid_shape(cert: &Certificate) -> bool {
    let claim_ok = match cert.question.as_str() {
        "eq" => matches!(cert.claim.as_str(), "equal" | "not_equal"),
        "subset" => matches!(cert.claim.as_str(), "subset" | "not_subset"),
        "never" => matches!(cert.claim.as_str(), "never" | "fires"),
        _ => false,
    };
    if !claim_ok {
        return false;
    }
    if cert.question == "never" {
        cert.right.is_none()
    } else {
        cert.right.is_some()
    }
}

fn verify(cert: &Certificate) -> Result<String, String> {
    if cert.tzdata != TZDATA_VERSION {
        return Err(format!("tzdata {} != {}", cert.tzdata, TZDATA_VERSION));
    }
    let left = parse_side("left", &cert.left)?;
    let right = match &cert.right {
        Some(side) => Some(parse_side("right", side)?),
        None => None,
    };
    check_offsets(cert)?;
    let left_counts = recompute(&left);
    let right_counts = match &right {
        Some(right) => recompute(right),
        None => (0, 0),
    };
    check_counts(cert, left_counts, right_counts)?;
    check_witness_presence(cert)?;
    check_claim(cert, &left, right.as_ref())?;
    check_witness(cert, &left, right.as_ref())?;
    Ok(format!(
        "verified: {} {} (146097-day audit; tzdata {})",
        cert.question, cert.claim, TZDATA_VERSION
    ))
}

fn oracle_dialect(dialect: &str, runtime: &str) -> Option<ODialect> {
    match (dialect, runtime) {
        ("vixie", "cronie") => Some(ODialect::Cronie),
        ("vixie", "debian" | "vixie4") => Some(ODialect::Vixie),
        ("vixie" | "posix", "posix") => Some(ODialect::Posix),
        ("gha", "gha") => Some(ODialect::Gha),
        ("k8s", "k8s" | "robfig") => Some(ODialect::K8s),
        ("quartz", "quartz") => Some(ODialect::Quartz),
        _ => None,
    }
}

fn error_reason(error: &OracleError) -> String {
    match error {
        OracleError::ParseRejected(reason)
        | OracleError::Unsupported(reason)
        | OracleError::RuntimeDependent(reason) => (*reason).to_string(),
        OracleError::UnknownZone(zone) => format!("unknown zone {zone}"),
        OracleError::UnknownRow(row) => format!("unknown row {row}"),
    }
}

fn parse_side(label: &str, side: &Side) -> Result<OracleSchedule, String> {
    let Some(dialect) = oracle_dialect(&side.dialect, &side.runtime) else {
        return Err(format!(
            "cannot read {label}: dialect not modelled by the text oracle"
        ));
    };
    parse_text(dialect, &side.expr)
        .map_err(|error| format!("cannot read {label}: {}", error_reason(&error)))
}

fn check_offsets(cert: &Certificate) -> Result<(), String> {
    if let Some(right) = &cert.right
        && cert.left.offset_s != right.offset_s
    {
        return Err("offsets differ".to_string());
    }
    Ok(())
}

fn recompute(schedule: &OracleSchedule) -> (u64, u64) {
    let days = cycle_days(schedule)
        .iter()
        .map(|word| u64::from(word.count_ones()))
        .sum();
    let times = u64::try_from(time_set(schedule).len()).unwrap_or(u64::MAX);
    (days, times)
}

fn check_counts(cert: &Certificate, left: (u64, u64), right: (u64, u64)) -> Result<(), String> {
    let fields = [
        ("left_days", cert.counts.left_days, left.0),
        ("right_days", cert.counts.right_days, right.0),
        ("left_times", cert.counts.left_times, left.1),
        ("right_times", cert.counts.right_times, right.1),
    ];
    for (name, stated, actual) in fields {
        if stated != actual {
            return Err(format!("counts.{name} is {stated}, recomputed {actual}"));
        }
    }
    Ok(())
}

fn relation(
    left: &OracleSchedule,
    right: Option<&OracleSchedule>,
) -> Result<AuditRelation, String> {
    let Some(right) = right else {
        return Err("this question needs a right side".to_string());
    };
    Ok(relate(left, right, 0))
}

fn check_claim(
    cert: &Certificate,
    left: &OracleSchedule,
    right: Option<&OracleSchedule>,
) -> Result<(), String> {
    match cert.question.as_str() {
        "eq" => {
            let relation = relation(left, right)?;
            let audit = if relation.equal { "equal" } else { "not_equal" };
            if cert.claim != audit {
                return Err(claim_error(
                    &cert.claim,
                    audit,
                    relation.first_differing_day,
                ));
            }
        }
        "subset" => {
            let relation = relation(left, right)?;
            let audit = if relation.a_subset_b {
                "subset"
            } else {
                "not_subset"
            };
            if cert.claim != audit {
                return Err(claim_error(
                    &cert.claim,
                    audit,
                    relation.first_differing_day,
                ));
            }
        }
        "never" => {
            let (days, times) = recompute(left);
            let audit = if days.saturating_mul(times) == 0 {
                "never"
            } else {
                "fires"
            };
            if cert.claim != audit {
                return Err(format!("claim {}, audit says {audit}", cert.claim));
            }
        }
        _ => return Err("unknown question".to_string()),
    }
    Ok(())
}

fn claim_error(claim: &str, audit: &str, day: Option<u32>) -> String {
    match day {
        Some(day) => {
            let (year, month, date) = civil(i64::from(day));
            format!(
                "claim {claim}, audit says {audit} (first differing cycle day {day} = {year:04}-{month:02}-{date:02})"
            )
        }
        None => format!("claim {claim}, audit says {audit}"),
    }
}

fn check_witness_presence(cert: &Certificate) -> Result<(), String> {
    let negative = matches!(cert.claim.as_str(), "not_equal" | "not_subset" | "fires");
    match (negative, &cert.witness) {
        (true, None) => Err("missing witness".to_string()),
        (false, Some(_)) => Err("witness present for a positive claim".to_string()),
        _ => Ok(()),
    }
}

fn check_witness(
    cert: &Certificate,
    left: &OracleSchedule,
    right: Option<&OracleSchedule>,
) -> Result<(), String> {
    let negative = matches!(cert.claim.as_str(), "not_equal" | "not_subset" | "fires");
    match &cert.witness {
        Some(witness) if negative => check_witness_values(cert, witness, left, right),
        _ => Ok(()),
    }
}

fn check_witness_values(
    cert: &Certificate,
    witness: &Witness,
    left: &OracleSchedule,
    right: Option<&OracleSchedule>,
) -> Result<(), String> {
    let utc =
        parse_utc(&witness.utc).ok_or_else(|| format!("witness: invalid utc {}", witness.utc))?;
    let offset = i64::from(cert.left.offset_s);
    let instant = utc
        .checked_add(offset)
        .ok_or_else(|| format!("witness: instant out of range at {}", witness.utc))?;
    let left_fires = fires_at(
        left,
        &OZone::Fixed(cert.left.offset_s),
        &cert.left.row,
        instant,
    )
    .map_err(|error| format!("witness: left: {}", error_reason(&error)))?;
    let right_fires = match (right, &cert.right) {
        (Some(right), Some(side)) => Some(
            fires_at(right, &OZone::Fixed(side.offset_s), &side.row, instant)
                .map_err(|error| format!("witness: right: {}", error_reason(&error)))?,
        ),
        _ => None,
    };
    check_fit(cert, witness, left_fires, right_fires)?;
    check_flags(witness, left_fires, right_fires)
}

fn check_fit(
    cert: &Certificate,
    witness: &Witness,
    left_fires: bool,
    right_fires: Option<bool>,
) -> Result<(), String> {
    let right = right_fires.unwrap_or(false);
    match cert.claim.as_str() {
        "not_equal" => {
            if !left_fires && !right {
                return Err(format!("witness: neither side fires at {}", witness.utc));
            }
            if left_fires && right {
                return Err(format!("witness: both sides fire at {}", witness.utc));
            }
        }
        "not_subset" => {
            if !left_fires && !right {
                return Err(format!("witness: neither side fires at {}", witness.utc));
            }
            if !left_fires {
                return Err(format!("witness: left does not fire at {}", witness.utc));
            }
            if right {
                return Err(format!("witness: right also fires at {}", witness.utc));
            }
        }
        "fires" if !left_fires => {
            return Err(format!("witness: left does not fire at {}", witness.utc));
        }
        _ => {}
    }
    Ok(())
}

fn check_flags(
    witness: &Witness,
    left_fires: bool,
    right_fires: Option<bool>,
) -> Result<(), String> {
    if witness.left_fires != left_fires {
        return Err(format!(
            "witness: left_fires is {}, recomputed {left_fires}",
            witness.left_fires
        ));
    }
    match (right_fires, witness.right_fires) {
        (Some(actual), Some(stated)) if actual == stated => Ok(()),
        (Some(actual), Some(stated)) => Err(format!(
            "witness: right_fires is {stated}, recomputed {actual}"
        )),
        (Some(_), None) => Err("witness: right_fires is null".to_string()),
        (None, None) => Ok(()),
        (None, Some(_)) => Err("witness: right_fires must be null for never".to_string()),
    }
}

fn parse_digits(text: &str) -> Option<i64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn parse_utc(text: &str) -> Option<i64> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date_parts = date.split('-');
    let year = parse_digits(date_parts.next()?)?;
    let month = u8::try_from(parse_digits(date_parts.next()?)?).ok()?;
    let day = u8::try_from(parse_digits(date_parts.next()?)?).ok()?;
    if date_parts.next().is_some() {
        return None;
    }
    let mut time_parts = time.split(':');
    let hour = parse_digits(time_parts.next()?)?;
    let minute = parse_digits(time_parts.next()?)?;
    let second = parse_digits(time_parts.next()?)?;
    if time_parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) {
        return None;
    }
    if !(0..=23).contains(&hour) || !(0..=59).contains(&minute) || !(0..=59).contains(&second) {
        return None;
    }
    let days = unix_day(year, month, day);
    days.checked_mul(86_400)?
        .checked_add(hour.checked_mul(3_600)?)?
        .checked_add(minute.checked_mul(60)?)?
        .checked_add(second)
}

// The version field is part of the schema; the checker records it but does not gate on it.
#[cfg(test)]
mod tests {
    use super::{parse_utc, valid_shape};

    /// The certificate timestamp parser must accept the documented UTC form and refuse bad dates.
    #[test]
    fn parse_utc_accepts_and_refuses_the_documented_form() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2026-12-25T00:00:00Z"), Some(1_798_156_800));
        assert_eq!(parse_utc("2026-02-30T00:00:00Z"), None);
        assert_eq!(parse_utc("2026-12-25T00:00:00+00:00"), None);
    }

    /// A shape check must refuse an unknown question or a missing right side.
    #[test]
    fn valid_shape_refuses_a_broken_question_shape() {
        let cert = super::Certificate {
            schema: "chronotary/cert/v1".to_string(),
            _chronotary: "1.0.0".to_string(),
            tzdata: "2026f".to_string(),
            question: "eq".to_string(),
            left: super::Side {
                expr: "0 0 * * *".to_string(),
                dialect: "vixie".to_string(),
                runtime: "cronie".to_string(),
                row: "cronie.sys".to_string(),
                offset_s: 0,
            },
            right: None,
            claim: "equal".to_string(),
            witness: None,
            counts: super::Counts {
                left_days: 0,
                right_days: 0,
                left_times: 0,
                right_times: 0,
            },
        };
        assert!(!valid_shape(&cert));
    }
}
