//! One module per CLI command, plus the shared decision helpers.

pub(crate) mod eq;
pub(crate) mod never;
pub(crate) mod parse;
pub(crate) mod version;

use chronotary_core::{Diagnostic, Diagnostics, Evidence, ExitClass, Schedule, ZoneSpec};
use chronotary_engine::ask::{SideReq, WitnessOut};
use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use serde::Serialize;
use std::io::Write;

use crate::args::{DialectArg, Format, RuntimeArg};
use crate::exit::Outcome;
use crate::instant;
use crate::render;

/// The dialect label used in JSON output and errors.
pub(crate) fn dialect_label(dialect: chronotary_core::Dialect) -> &'static str {
    match dialect {
        chronotary_core::Dialect::Vixie => "vixie",
        chronotary_core::Dialect::Posix => "posix",
        chronotary_core::Dialect::Gha => "gha",
        chronotary_core::Dialect::K8s => "k8s",
        chronotary_core::Dialect::Quartz => "quartz",
        chronotary_core::Dialect::Aws => "aws",
        chronotary_core::Dialect::Spring => "spring",
        chronotary_core::Dialect::Systemd => "systemd",
    }
}

/// The runtime label used in JSON output and errors.
pub(crate) fn runtime_label(runtime: chronotary_core::Runtime) -> &'static str {
    match runtime {
        chronotary_core::Runtime::Cronie => "cronie",
        chronotary_core::Runtime::Debian => "debian",
        chronotary_core::Runtime::Vixie4 => "vixie4",
        chronotary_core::Runtime::Posix => "posix",
        chronotary_core::Runtime::Gha => "gha",
        chronotary_core::Runtime::Robfig => "robfig",
        chronotary_core::Runtime::K8s => "k8s",
        chronotary_core::Runtime::Quartz => "quartz",
        chronotary_core::Runtime::EventbridgeRule => "eventbridge-rule",
        chronotary_core::Runtime::EventbridgeScheduler => "eventbridge-scheduler",
        chronotary_core::Runtime::Spring => "spring",
        chronotary_core::Runtime::Systemd => "systemd",
    }
}

/// The zone label used in JSON output and display.
pub(crate) fn zone_label(zone: &ZoneSpec) -> String {
    match zone {
        ZoneSpec::Utc => "UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => format_offset(*offset_seconds),
        ZoneSpec::Iana(name) => name.clone(),
    }
}

fn format_offset(offset_seconds: i32) -> String {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let total = offset_seconds.unsigned_abs();
    let hours = total / 3_600;
    let minutes = (total % 3_600) / 60;
    let seconds = total % 60;
    if seconds == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{seconds:02}")
    }
}

/// Build the engine request for one schedule from the CLI flags.
pub(crate) fn side_request(
    expr: &str,
    dialect: DialectArg,
    runtime: Option<RuntimeArg>,
    zone: Option<&str>,
) -> SideReq {
    let (core_dialect, alias_runtime) = dialect.resolve();
    let core_runtime = runtime
        .map(RuntimeArg::runtime)
        .or(alias_runtime)
        .unwrap_or_else(|| core_dialect.default_runtime());
    SideReq {
        expr: expr.to_owned(),
        dialect: core_dialect,
        runtime: Some(core_runtime),
        tz: zone.map(str::to_owned),
        policy: None,
    }
}

/// Ask the engine; the debug-only trigger shifts the bridge for the E902 test.
pub(crate) fn ask_decide(
    question: &chronotary_engine::ask::PairQuestion,
    now: Timestamp,
    certify: bool,
) -> Result<chronotary_engine::ask::DecideOut, Diagnostics> {
    #[cfg(debug_assertions)]
    if std::env::var_os("CHRONOTARY_TEST_BRIDGE_SHIFT").is_some() {
        return chronotary_engine::ask::decide_with_shifted_bridge(question, now, certify);
    }
    chronotary_engine::ask::decide(question, now, certify)
}

/// Parse one expression of a single-schedule question.
pub(crate) fn parse_subject(
    expr: &str,
    dialect: DialectArg,
    runtime: Option<RuntimeArg>,
    zone: Option<&str>,
) -> Result<Schedule, Diagnostics> {
    let (core_dialect, alias_runtime) = dialect.resolve();
    let core_runtime = runtime
        .map(RuntimeArg::runtime)
        .or(alias_runtime)
        .unwrap_or_else(|| core_dialect.default_runtime());
    let core_zone = match zone {
        Some(text) => Some(instant::parse_zone(text)?),
        None => None,
    };
    chronotary_core::parse(
        expr,
        &chronotary_core::ParseOptions {
            dialect: core_dialect,
            runtime: Some(core_runtime),
            zone: core_zone,
            limits: chronotary_core::Limits::default(),
        },
    )
}

/// The zone used to read a local `--now` or `--since`.
pub(crate) fn common_zone(zone: Option<&str>) -> Result<ZoneSpec, Diagnostics> {
    match zone {
        Some(text) => instant::parse_zone(text),
        None => Ok(ZoneSpec::Utc),
    }
}

/// The `--now` value, or the environment/system clock.
pub(crate) fn resolve_now(
    common: &crate::args::CommonOpts,
    zone: &ZoneSpec,
) -> Result<Timestamp, Diagnostics> {
    instant::resolve_now(common.now.as_deref(), zone)
}

/// Report diagnostics in the command's chosen format and return their outcome.
pub(crate) fn report_diagnostics(
    diagnostics: &Diagnostics,
    format: Format,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    match format {
        Format::Text => {
            let _ = render::render_diagnostics(diagnostics, color, err);
        }
        Format::Json => {
            let _ = render::write_json_error(diagnostics, out);
        }
    }
    Outcome::from_diagnostics(diagnostics)
}

/// The outcome of a decided verdict, honouring RUNTIME-DEPENDENT as exit 9.
pub(crate) fn decided_outcome(evidence: &Evidence, positive: bool) -> Outcome {
    if matches!(evidence, Evidence::RuntimeDependent { .. }) {
        Outcome::of(ExitClass::Undecided)
    } else if positive {
        Outcome::of(ExitClass::Ok)
    } else {
        Outcome::of(ExitClass::Finding)
    }
}

/// The JSON evidence object (MOD-00 §8.1).
#[derive(Serialize)]
pub(crate) struct EvidenceJson {
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    tzdata: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    first_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_year: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_start: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window_end: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    policy_row: Option<&'static str>,
    text: String,
}

impl EvidenceJson {
    /// Convert one evidence value into its JSON object.
    pub(crate) fn from_evidence(evidence: &Evidence) -> Self {
        let text = evidence.text();
        match evidence {
            Evidence::ExactPeriodProof { tzdata, from } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: Some(from.to_string()),
                first_year: None,
                last_year: None,
                window_start: None,
                window_end: None,
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::ExactFiniteSpan {
                first_year,
                last_year,
                tzdata,
            } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: None,
                first_year: Some(*first_year),
                last_year: Some(*last_year),
                window_start: None,
                window_end: None,
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::Checked {
                window_start,
                window_end,
                tzdata,
            } => Self {
                kind: evidence.kind(),
                tzdata: Some(*tzdata),
                from: None,
                first_year: None,
                last_year: None,
                window_start: Some(window_start.to_string()),
                window_end: Some(window_end.to_string()),
                reason: None,
                policy_row: None,
                text,
            },
            Evidence::RuntimeDependent { reason, policy_row } => Self {
                kind: evidence.kind(),
                tzdata: None,
                from: None,
                first_year: None,
                last_year: None,
                window_start: None,
                window_end: None,
                reason: Some(reason.clone()),
                policy_row: *policy_row,
                text,
            },
        }
    }
}

/// The JSON side object of a decision question.
#[derive(Serialize)]
pub(crate) struct SideJson<'a> {
    pub(crate) expr: &'a str,
    pub(crate) dialect: &'a str,
    pub(crate) runtime: &'a str,
    pub(crate) zone: &'a str,
}

/// The JSON witness object (MOD-00 §8.2).
#[derive(Serialize)]
pub(crate) struct WitnessJson {
    utc: String,
    left_fires: bool,
    right_fires: bool,
    certified_by: Option<&'static str>,
    certified_from: Option<&'static str>,
}

impl WitnessJson {
    /// Convert one engine witness into its JSON object.
    pub(crate) fn from_out(witness: &WitnessOut) -> Self {
        Self {
            utc: witness.instant.to_string(),
            left_fires: witness.left_fires,
            right_fires: witness.right_fires,
            certified_by: witness.certified_by,
            certified_from: witness
                .certified_from
                .map(chronotary_engine::CertifiedFrom::as_str),
        }
    }
}

/// Render an instant as local wall time and UTC, with its zone label.
pub(crate) fn format_instant(instant: Timestamp, zone: &ZoneSpec) -> String {
    let offset = match zone {
        ZoneSpec::Utc | ZoneSpec::Iana(_) => 0,
        ZoneSpec::Fixed { offset_seconds } => *offset_seconds,
    };
    let time_zone = Offset::from_seconds(offset).map_or(TimeZone::UTC, TimeZone::fixed);
    let local = instant.to_zoned_datetime(time_zone);
    let clock = if local.second() == 0 {
        format!("{:02}:{:02}", local.hour(), local.minute())
    } else {
        format!(
            "{:02}:{:02}:{:02}",
            local.hour(),
            local.minute(),
            local.second()
        )
    };
    let label = if offset == 0 {
        "UTC".to_string()
    } else {
        format!("UTC{}", format_offset(offset))
    };
    format!(
        "{:04}-{:02}-{:02} {clock} {label} ({instant})",
        local.year(),
        local.month(),
        local.day()
    )
}

/// The sentence that says which side fires at a witness instant.
pub(crate) fn fires_phrase(witness: &WitnessOut) -> &'static str {
    match (witness.left_fires, witness.right_fires) {
        (true, true) => "both fire",
        (true, false) => "left fires, right does not",
        (false, true) => "right fires, left does not",
        (false, false) => "neither fires",
    }
}

/// The certifier name for a successful witness, if any.
pub(crate) fn certified_name(witness: &WitnessOut) -> Option<&'static str> {
    witness.certified_by
}

/// Render the warnings that accompany a decision.
pub(crate) fn write_warnings(warnings: &[Diagnostic], color: bool, err: &mut dyn Write) {
    for warning in warnings {
        let _ = render::render_diagnostic(warning, color, err);
    }
}

/// Render the `--certify-trace` lines of a decision.
pub(crate) fn write_trace(trace: &[String], out: &mut dyn Write) {
    for line in trace {
        let _ = writeln!(out, "certify-trace: {line}");
    }
}
