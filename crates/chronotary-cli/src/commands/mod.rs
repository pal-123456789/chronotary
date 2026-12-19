//! One module per CLI command, plus shared decision and occurrence helpers.

pub(crate) mod count;
pub(crate) mod eq;
pub(crate) mod explain;
pub(crate) mod list;
pub(crate) mod never;
pub(crate) mod next;
pub(crate) mod overlap;
pub(crate) mod parse;
pub(crate) mod rare;
pub(crate) mod subset;
pub(crate) mod translate;
pub(crate) mod version;
pub(crate) mod why;

use std::io::Write;

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::limits::HARD_MAX_COUNT;
use chronotary_core::tz::{ZoneRef, ZoneSpec, lookup};
use chronotary_core::{
    Diagnostic, Diagnostics, DstNote, EngineBug, ErrorCode, Evidence, ExitClass, Limits,
    NoNextReason, Occurrence, ParseOptions, Schedule, Trigger, WarningCode, YearSpec,
    catchup_transition_in, changeover_bug_touching, changeover_warning, parse,
    repeated_start_warning, transition_local_date, weekday_forward_bug,
};
use chronotary_engine::ask::{SideReq, WitnessOut};
use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone};
use serde::Serialize;

use crate::args::{DialectArg, Format, RuntimeArg, ScheduleArgs};
use crate::exit::Outcome;
use crate::instant;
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

/// The W011 warning for a range of printed firings or a count window.
pub(crate) fn changeover_warning_for_range(
    schedule: &Schedule,
    ctx: &chronotary_core::EvalCtx<'_>,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
) -> Option<Diagnostic> {
    let zone = ctx.zone();
    if schedule.runtime == Runtime::Quartz && weekday_forward_bug(schedule) {
        return Some(changeover_warning(
            EngineBug::QuartzWeekdayForward,
            zone.name(),
            "",
        ));
    }
    let row_id = ctx.row().id;
    if !matches!(row_id, "k8s" | "quartz") {
        return None;
    }
    let from_seconds = from.as_second();
    let to_seconds = to.as_second().saturating_add(1);
    let (bug, transition) = changeover_bug_touching(zone, row_id, from_seconds, to_seconds)?;
    Some(changeover_warning(
        bug,
        zone.name(),
        &transition_local_date(&transition),
    ))
}

/// The W012 warning for a range of printed firings or a count window.
pub(crate) fn repeated_start_warning_for_range(
    schedule: &Schedule,
    ctx: &chronotary_core::EvalCtx<'_>,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
) -> Option<Diagnostic> {
    if ctx.row().id != "cronie.sys" {
        return None;
    }
    let from_seconds = from.as_second();
    let to_seconds = to.as_second().saturating_add(1);
    let (transition, _starts) =
        catchup_transition_in(ctx.zone(), schedule, from_seconds, to_seconds)?;
    repeated_start_warning(schedule, &transition, None)
}

/// The warnings that belong with a printed range or window.
pub(crate) fn engine_bug_warnings(
    schedule: &Schedule,
    ctx: &chronotary_core::EvalCtx<'_>,
    from: jiff::Timestamp,
    to: jiff::Timestamp,
) -> Vec<Diagnostic> {
    let mut warnings = Vec::new();
    if let Some(warning) = changeover_warning_for_range(schedule, ctx, from, to) {
        warnings.push(warning);
    }
    if let Some(warning) = repeated_start_warning_for_range(schedule, ctx, from, to) {
        warnings.push(warning);
    }
    warnings
}

/// The E205 refusal when `--strict` sees a W011 changeover bug.
pub(crate) fn strict_changeover_error(warnings: &[Diagnostic]) -> Option<Diagnostics> {
    let warning = warnings
        .iter()
        .find(|warning| warning.code == WarningCode::EngineChangeoverBug.into())?;
    let mut diagnostic = Diagnostic::new(ErrorCode::QuestionRuntimeDependent);
    diagnostic.hint = Some(warning.message.clone());
    Some(Diagnostics::one(diagnostic))
}

/// Report engine-bug warnings, returning E205 under `--strict`.
pub(crate) fn report_engine_warnings(
    warnings: &[Diagnostic],
    strict: bool,
    format: Format,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Option<Outcome> {
    if strict && let Some(diagnostics) = strict_changeover_error(warnings) {
        return Some(emit_diagnostics(&diagnostics, format, color, out, err));
    }
    report_warnings(warnings, format, color, err);
    None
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

/// The zone label used in JSON output and display.
pub(crate) fn zone_label(zone: &ZoneSpec) -> String {
    match zone {
        ZoneSpec::Utc => "UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => format_offset(*offset_seconds),
        ZoneSpec::Iana(name) => name.clone(),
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
    instant::resolve_fixed_now(common.now.as_deref(), zone)
}

/// Report diagnostics in the command's chosen format and return their outcome.
pub(crate) fn report_diagnostics(
    diagnostics: &Diagnostics,
    format: Format,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    emit_diagnostics(diagnostics, format, color, out, err)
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
