//! One module per CLI command, plus shared occurrence rendering.

pub(crate) mod count;
pub(crate) mod list;
pub(crate) mod next;
pub(crate) mod parse;
pub(crate) mod version;

use std::io::Write;

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::limits::HARD_MAX_COUNT;
use chronotary_core::tz::{ZoneRef, ZoneSpec, lookup};
use chronotary_core::{
    Diagnostic, Diagnostics, DstNote, Limits, NoNextReason, Occurrence, ParseOptions, Schedule,
    Trigger, YearSpec, parse,
};
use serde::Serialize;

use crate::args::{DialectArg, Format, RuntimeArg, ScheduleArgs};
use crate::render;

/// The limits used by the occurrence commands: CLI count and window caps.
pub(crate) fn cli_limits() -> Limits {
    Limits {
        max_count: HARD_MAX_COUNT,
        max_window_years: 100,
        ..Limits::default()
    }
}

/// The dialect and runtime selected by the command line.
pub(crate) fn resolve_dialect_runtime(
    dialect: DialectArg,
    runtime: Option<RuntimeArg>,
) -> (Dialect, Runtime) {
    let (dialect, alias_runtime) = dialect.resolve();
    let runtime = runtime
        .map(RuntimeArg::runtime)
        .or(alias_runtime)
        .unwrap_or_else(|| dialect.default_runtime());
    (dialect, runtime)
}

/// A validated zone with its specification and lookup warnings.
pub(crate) struct ResolvedZone {
    /// The resolved zone, when one was supplied.
    pub(crate) zone: Option<ZoneRef>,
    /// The schedule specification for the zone.
    pub(crate) spec: Option<ZoneSpec>,
    /// Warnings from zone lookup.
    pub(crate) warnings: Vec<Diagnostic>,
}

/// Resolve and validate the command's zone, returning warnings separately.
pub(crate) fn resolve_zone(tz: Option<&str>) -> Result<ResolvedZone, Diagnostics> {
    match tz {
        None => Ok(ResolvedZone {
            zone: None,
            spec: None,
            warnings: Vec::new(),
        }),
        Some(name) => {
            let (zone, warnings) = lookup(name).map_err(Diagnostics::one)?;
            let spec = zone.spec().clone();
            Ok(ResolvedZone {
                zone: Some(zone),
                spec: Some(spec),
                warnings,
            })
        }
    }
}

/// Parse the schedule expression with the selected dialect, runtime and zone.
pub(crate) fn parse_schedule(
    expr: &str,
    dialect: Dialect,
    runtime: Runtime,
    zone: Option<ZoneSpec>,
) -> Result<Schedule, Diagnostics> {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
}

/// A schedule and its resolved command-line context.
pub(crate) struct Prepared {
    /// The selected dialect.
    pub(crate) dialect: Dialect,
    /// The selected runtime.
    pub(crate) runtime: Runtime,
    /// The resolved zone, when one was supplied.
    pub(crate) zone: Option<ZoneRef>,
    /// Warnings from zone lookup.
    pub(crate) warnings: Vec<Diagnostic>,
    /// The parsed schedule.
    pub(crate) schedule: Schedule,
}

/// Resolve the schedule arguments into a prepared schedule.
pub(crate) fn prepare_schedule(args: &ScheduleArgs) -> Result<Prepared, Diagnostics> {
    let (dialect, runtime) = resolve_dialect_runtime(args.dialect, args.runtime);
    let resolved = resolve_zone(args.tz.as_deref())?;
    let schedule = parse_schedule(&args.expr, dialect, runtime, resolved.spec)?;
    Ok(Prepared {
        dialect,
        runtime,
        zone: resolved.zone,
        warnings: resolved.warnings,
        schedule,
    })
}

/// Render a diagnostics failure in the selected format and return its outcome.
pub(crate) fn emit_diagnostics(
    diagnostics: &Diagnostics,
    format: Format,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> crate::exit::Outcome {
    match format {
        Format::Text => {
            let _ = render::render_diagnostics(diagnostics, color, err);
        }
        Format::Json => {
            let _ = render::write_json_error(diagnostics, out);
        }
    }
    crate::exit::Outcome::from_diagnostics(diagnostics)
}

/// Write zone warnings to stderr in text mode.
pub(crate) fn report_warnings(
    warnings: &[Diagnostic],
    format: Format,
    color: bool,
    err: &mut dyn Write,
) {
    if format == Format::Text {
        let _ = render::render_diagnostics(&Diagnostics(warnings.to_vec()), color, err);
    }
}

/// The dialect label used in JSON and text output.
pub(crate) fn dialect_label(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Vixie => "vixie",
        Dialect::Posix => "posix",
        Dialect::Gha => "gha",
        Dialect::K8s => "k8s",
        Dialect::Quartz => "quartz",
        Dialect::Aws => "aws",
        Dialect::Spring => "spring",
        Dialect::Systemd => "systemd",
    }
}

/// The runtime label used in JSON and text output.
pub(crate) fn runtime_label(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Cronie => "cronie",
        Runtime::Debian => "debian",
        Runtime::Vixie4 => "vixie4",
        Runtime::Posix => "posix",
        Runtime::Gha => "gha",
        Runtime::Robfig => "robfig",
        Runtime::K8s => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeRule => "eventbridge-rule",
        Runtime::EventbridgeScheduler => "eventbridge-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    }
}

/// An RFC 3339 UTC timestamp.
pub(crate) fn format_utc(timestamp: jiff::Timestamp) -> String {
    timestamp.to_string()
}

/// A local RFC 3339 timestamp with its UTC offset.
pub(crate) fn format_local(occurrence: &Occurrence) -> String {
    format!(
        "{}{}",
        occurrence.local,
        format_offset(occurrence.offset_seconds)
    )
}

/// A UTC offset as `+HH:MM` or `-HH:MM`.
pub(crate) fn format_offset(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let absolute = seconds.unsigned_abs();
    let hours = absolute / 3_600;
    let minutes = (absolute % 3_600) / 60;
    let rest = absolute % 60;
    if rest == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{rest:02}")
    }
}

/// The text description of one DST note.
pub(crate) fn dst_note_text(note: &DstNote) -> String {
    match note {
        DstNote::ShiftedFromGap { wall, row } => {
            format!("shifted_from_gap (wall {wall}, row {row})")
        }
        DstNote::FoldFirst { row } => format!("fold_first (row {row})"),
        DstNote::FoldSecond { row } => format!("fold_second (row {row})"),
        DstNote::AtTransition { row } => format!("at_transition (row {row})"),
        DstNote::RuntimeDependent { reason } => format!("runtime-dependent here: {reason}"),
    }
}

/// The JSON representation of one DST note.
pub(crate) fn dst_note_json(note: &DstNote) -> serde_json::Value {
    match note {
        DstNote::ShiftedFromGap { wall, row } => serde_json::json!({
            "kind": "shifted_from_gap",
            "wall": wall.to_string(),
            "row": row,
        }),
        DstNote::FoldFirst { row } => serde_json::json!({
            "kind": "fold_first",
            "row": row,
        }),
        DstNote::FoldSecond { row } => serde_json::json!({
            "kind": "fold_second",
            "row": row,
        }),
        DstNote::AtTransition { row } => serde_json::json!({
            "kind": "at_transition",
            "row": row,
        }),
        DstNote::RuntimeDependent { reason } => serde_json::json!({
            "kind": "runtime_dependent",
            "reason": reason,
        }),
    }
}

/// One occurrence as a text line.
pub(crate) fn occurrence_text(occurrence: &Occurrence, show_local: bool) -> String {
    let mut line = format_utc(occurrence.instant);
    if show_local {
        line.push_str("  ");
        line.push_str(&format_local(occurrence));
    }
    if let Some(note) = &occurrence.dst_note {
        line.push_str("  ");
        line.push_str(&dst_note_text(note));
    }
    line
}

/// Whether occurrences should show the local side in text mode.
pub(crate) fn show_local(zone: Option<&ZoneRef>) -> bool {
    !zone.is_none_or(|zone| matches!(zone.spec(), ZoneSpec::Utc))
}

#[derive(Serialize)]
struct OccurrenceJson {
    utc: String,
    local: String,
    offset: i32,
    dst_note: Option<serde_json::Value>,
}

impl OccurrenceJson {
    fn from_occurrence(occurrence: &Occurrence) -> Self {
        Self {
            utc: format_utc(occurrence.instant),
            local: format_local(occurrence),
            offset: occurrence.offset_seconds,
            dst_note: occurrence.dst_note.as_ref().map(dst_note_json),
        }
    }
}

#[derive(Serialize)]
struct OccurrencesDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    dialect: &'a str,
    runtime: &'a str,
    zone: &'a str,
    policy_row: &'a str,
    occurrences: Vec<OccurrenceJson>,
    truncated: bool,
}

/// Serialize an occurrences/v1 document.
pub(crate) fn occurrences_json(
    dialect: &str,
    runtime: &str,
    zone: &str,
    policy_row: &str,
    occurrences: &[Occurrence],
    truncated: bool,
) -> Option<String> {
    let document = OccurrencesDocument {
        schema: "chronotary/occurrences/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        dialect,
        runtime,
        zone,
        policy_row,
        occurrences: occurrences
            .iter()
            .map(OccurrenceJson::from_occurrence)
            .collect(),
        truncated,
    };
    serde_json::to_string(&document).ok()
}

#[derive(Serialize)]
struct CountDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    dialect: &'a str,
    runtime: &'a str,
    zone: &'a str,
    from: String,
    to: String,
    count: u64,
}

/// Serialize a count/v1 document.
pub(crate) fn count_json(
    dialect: &str,
    runtime: &str,
    zone: &str,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
    count: u64,
) -> Option<String> {
    let document = CountDocument {
        schema: "chronotary/count/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        dialect,
        runtime,
        zone,
        from: format_utc(from),
        to: format_utc(to),
        count,
    };
    serde_json::to_string(&document).ok()
}

/// The evidence string of a period proof anchored at `from`.
pub(crate) fn evidence_period(from: jiff::Timestamp) -> String {
    let text = from.to_string();
    let from_text = match text.strip_suffix(":00Z") {
        Some(prefix) => format!("{prefix}Z"),
        None => text,
    };
    format!("exact (period proof; tzdata 2026f; from {from_text})")
}

fn finite_span_evidence(schedule: &Schedule) -> Option<String> {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return None;
    };
    let YearSpec::Set(_) = &calendar.years else {
        return None;
    };
    let (first, last) = calendar.years.span()?;
    Some(format!("exact (finite span {first}-{last}; tzdata 2026f)"))
}

/// The evidence string for a next/prev result that has no occurrence.
pub(crate) fn evidence_for_reason(
    schedule: &Schedule,
    reason: NoNextReason,
    from: jiff::Timestamp,
) -> String {
    match reason {
        NoNextReason::HorizonProof | NoNextReason::EmptySet => evidence_period(from),
        NoNextReason::SpanExhausted => {
            finite_span_evidence(schedule).unwrap_or_else(|| evidence_period(from))
        }
    }
}

/// Whether the schedule's runtime has no explicit zone and should warn W007.
pub(crate) fn needs_zone_warning(schedule: &Schedule, zone_assumed: bool) -> bool {
    zone_assumed && matches!(schedule.runtime, Runtime::K8s | Runtime::Robfig)
}

/// Write the W007 warning to stderr in text mode.
pub(crate) fn report_assumed_zone(format: Format, color: bool, err: &mut dyn Write) {
    if format == Format::Text {
        let diagnostic = Diagnostic::new(chronotary_core::WarningCode::NoZoneAssumedUtc);
        let _ = render::render_diagnostic(&diagnostic, color, err);
    }
}
