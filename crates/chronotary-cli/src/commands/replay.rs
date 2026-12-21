//! The `replay` command: one schedule through a DST transition under several runtimes.

use std::io::Write;

use chronotary_core::json::WitnessOut;
use chronotary_core::tz::ZoneRef;
use chronotary_core::{
    Certification, DecideCtx, Diagnostics, ExitClass, Limits, Pair, ReplayAround, ReplayCell,
    ReplayVerdict, Runtime, WarningCode, ZoneSpec, escape_for_display, replay,
};
use chronotary_engine::OracleCertifier;
use jiff::Timestamp;
use serde::Serialize;

use crate::args::{CommonOpts, Format, ReplayArgs};
use crate::commands::{
    parse_schedule, report_diagnostics, report_warnings, resolve_dialect_runtime, resolve_now,
    resolve_zone, runtime_label, zone_label,
};
use crate::exit::Outcome;

/// Run the `replay` command and return its outcome.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the command resolves zone, runtimes, around, schedule and certifier before the one replay call"
)]
pub(crate) fn run(
    args: &ReplayArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let Some(zone_text) = args.tz.as_deref() else {
        let _ = writeln!(err, "error: --tz <ZONE> is required");
        return Outcome::of(ExitClass::Usage);
    };
    let resolved = match resolve_zone(Some(zone_text)) {
        Ok(resolved) => resolved,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    report_warnings(&resolved.warnings, common.format, color, err);
    let Some(zone_ref) = resolved.zone else {
        let _ = writeln!(err, "error: --tz <ZONE> is required");
        return Outcome::of(ExitClass::Usage);
    };
    let zone_spec = zone_ref.spec().clone();
    let runtimes = match parse_runtimes(&args.runtimes) {
        Ok(runtimes) if !runtimes.is_empty() => runtimes,
        Ok(_) => {
            let _ = writeln!(err, "error: --runtimes needs at least one runtime");
            return Outcome::of(ExitClass::Usage);
        }
        Err(message) => {
            let _ = writeln!(err, "error: {message}");
            return Outcome::of(ExitClass::Usage);
        }
    };
    let around = match parse_around(&args.around) {
        Ok(around) => around,
        Err(message) => {
            let _ = writeln!(err, "error: {message}");
            return Outcome::of(ExitClass::Usage);
        }
    };
    let (dialect, runtime) = resolve_dialect_runtime(args.dialect, args.runtime);
    let schedule = match parse_schedule(&args.expr, dialect, runtime, Some(zone_spec.clone())) {
        Ok(schedule) => schedule,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let now = match resolve_now(common, &zone_spec) {
        Ok(now) => now,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let certifier = OracleCertifier;
    let ctx = DecideCtx {
        from: now,
        certifier: if common.no_certify {
            None
        } else {
            Some(&certifier)
        },
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict = match replay(&schedule, &zone_spec, &runtimes, around, &ctx) {
        Ok(verdict) => Ok(verdict),
        Err(diagnostics) if is_no_transition(&diagnostics) => Err(diagnostics),
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match verdict {
        Ok(verdict) => {
            match common.format {
                Format::Json | Format::Sarif | Format::Github => write_json(
                    &zone_ref,
                    &verdict.zone,
                    Some(verdict.transition),
                    &verdict,
                    &runtimes,
                    out,
                ),
                Format::Text => write_text(&verdict, &runtimes, out),
            }
            Outcome::ok()
        }
        Err(diagnostics) => {
            if common.format == Format::Text {
                crate::render::render_diagnostics(&diagnostics, color, err).ok();
            }
            let empty = ReplayVerdict {
                zone: zone_spec,
                transition: now,
                rows: Vec::new(),
                first_divergence: None,
                rows_used: Vec::new(),
            };
            match common.format {
                Format::Json | Format::Sarif | Format::Github => {
                    write_json(&zone_ref, &empty.zone, None, &empty, &runtimes, out);
                }
                Format::Text => write_no_transition_text(&zone_ref, &runtimes, out),
            }
            Outcome::ok()
        }
    }
}

fn is_no_transition(diagnostics: &Diagnostics) -> bool {
    !diagnostics.0.is_empty()
        && diagnostics
            .0
            .iter()
            .all(|diagnostic| diagnostic.code == WarningCode::NoTransitionInRange.into())
}

fn parse_runtimes(text: &str) -> Result<Vec<Runtime>, String> {
    let mut runtimes = Vec::new();
    for part in text.split(',') {
        let token = part.trim();
        if token.is_empty() {
            return Err("empty runtime in --runtimes".to_string());
        }
        if let Some(row) = chronotary_core::tz::row(token) {
            runtimes.push(row.runtime);
            continue;
        }
        let runtime = match token {
            "cronie" => Runtime::Cronie,
            "debian" => Runtime::Debian,
            "vixie4" => Runtime::Vixie4,
            "gha" => Runtime::Gha,
            "robfig" => Runtime::Robfig,
            "k8s" => Runtime::K8s,
            "eventbridge-rule" => Runtime::EventbridgeRule,
            "eventbridge-scheduler" => Runtime::EventbridgeScheduler,
            other => {
                return Err(format!(
                    "unknown runtime or policy row `{}`",
                    escape_for_display(other)
                ));
            }
        };
        runtimes.push(runtime);
    }
    Ok(runtimes)
}

fn parse_around(text: &str) -> Result<ReplayAround, String> {
    if text == "next" {
        return Ok(ReplayAround::NextTransition);
    }
    match text.parse::<jiff::civil::Date>() {
        Ok(date) => Ok(ReplayAround::Date(date)),
        Err(_) => Err(format!(
            "invalid --around `{}`: use next or YYYY-MM-DD",
            escape_for_display(text)
        )),
    }
}

fn write_text(verdict: &ReplayVerdict, runtimes: &[Runtime], out: &mut dyn Write) {
    let _ = writeln!(out, "zone: {}", zone_label(&verdict.zone));
    let _ = writeln!(out, "transition: {}", verdict.transition);
    write_runtime_lines(&verdict.rows_used, runtimes, out);
    if verdict.rows.is_empty() {
        let _ = writeln!(out, "no affected runs");
        let _ = writeln!(out, "first divergence: none");
        return;
    }
    let headers = verdict.rows_used.join("  ");
    let _ = writeln!(out, "wall                  class  {headers}");
    for row in &verdict.rows {
        let cells: Vec<String> = row
            .cells
            .iter()
            .map(|cell| cell_text(cell, verdict.transition))
            .collect();
        let _ = writeln!(
            out,
            "{:<21} {:<5}  {}",
            wall_text(row.wall),
            class_text(row.class),
            cells.join("  ")
        );
    }
    match &verdict.first_divergence {
        Some(witness) => {
            let _ = writeln!(out, "first divergence: {}", witness.instant);
            match &witness.certified {
                Certification::Certified { oracle } => {
                    let _ = writeln!(out, "  certified by {oracle}");
                }
                Certification::NotCertified => {
                    let _ = writeln!(out, "  not certified");
                }
            }
        }
        None => {
            let _ = writeln!(out, "first divergence: none");
        }
    }
}

fn write_runtime_lines(row_ids: &[&'static str], runtimes: &[Runtime], out: &mut dyn Write) {
    let _ = writeln!(out, "runtimes:");
    for (index, runtime) in runtimes.iter().enumerate() {
        let row_id = row_ids.get(index).copied().unwrap_or("");
        let citations = chronotary_core::tz::row(row_id)
            .map(|row| row.citations.join(", "))
            .unwrap_or_default();
        let _ = writeln!(
            out,
            "  {row_id} ({}) citations: {citations}",
            runtime_label(*runtime)
        );
    }
}

fn write_no_transition_text(zone: &ZoneRef, runtimes: &[Runtime], out: &mut dyn Write) {
    let _ = writeln!(out, "zone: {}", zone_label(zone.spec()));
    let row_ids: Vec<&'static str> = runtimes
        .iter()
        .filter_map(|runtime| chronotary_core::tz::default_row(*runtime, zone).ok())
        .map(|row| row.id)
        .collect();
    write_runtime_lines(&row_ids, runtimes, out);
    let _ = writeln!(out, "no affected runs");
    let _ = writeln!(out, "first divergence: none");
}

fn class_text(class: chronotary_core::WallClass) -> &'static str {
    match class {
        chronotary_core::WallClass::Normal => "Normal",
        chronotary_core::WallClass::Gap => "Gap",
        chronotary_core::WallClass::Fold => "Fold",
    }
}

fn wall_text(wall: jiff::civil::DateTime) -> String {
    if wall.second() == 0 {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            wall.year(),
            wall.month(),
            wall.day(),
            wall.hour(),
            wall.minute()
        )
    } else {
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            wall.year(),
            wall.month(),
            wall.day(),
            wall.hour(),
            wall.minute(),
            wall.second()
        )
    }
}

fn cell_text(cell: &ReplayCell, base: Timestamp) -> String {
    match cell {
        ReplayCell::Fires(items) => {
            let times: Vec<String> = items.iter().map(|item| short_utc(*item, base)).collect();
            format!("Fires [{}]", times.join(", "))
        }
        ReplayCell::Skipped => "Skipped".to_string(),
        ReplayCell::Moved { to } => format!("Moved -> {}", short_utc(*to, base)),
        ReplayCell::RuntimeDependent { reason } => format!("RuntimeDependent ({reason})"),
        ReplayCell::Refused { reason } => format!("Refused ({reason})"),
    }
}

fn short_utc(instant: Timestamp, base: Timestamp) -> String {
    let zone = jiff::tz::TimeZone::UTC;
    let zoned = instant.to_zoned_datetime(zone.clone());
    let base_zoned = base.to_zoned_datetime(zone);
    let same_day = zoned.year() == base_zoned.year()
        && zoned.month() == base_zoned.month()
        && zoned.day() == base_zoned.day();
    if !same_day {
        return instant.to_string();
    }
    if zoned.second() == 0 {
        format!("{:02}:{:02}Z", zoned.hour(), zoned.minute())
    } else {
        format!(
            "{:02}:{:02}:{:02}Z",
            zoned.hour(),
            zoned.minute(),
            zoned.second()
        )
    }
}

#[derive(Serialize)]
struct ReplayRuntimeOut {
    runtime: &'static str,
    policy_row: &'static str,
    citation: String,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ReplayCellOut {
    Fires { at: Vec<String> },
    Skipped,
    Moved { to: String },
    RuntimeDependent { reason: String },
    Refused { reason: String },
}

impl ReplayCellOut {
    fn from_cell(cell: &ReplayCell) -> Self {
        match cell {
            ReplayCell::Fires(items) => Self::Fires {
                at: items.iter().map(ToString::to_string).collect(),
            },
            ReplayCell::Skipped => Self::Skipped,
            ReplayCell::Moved { to } => Self::Moved { to: to.to_string() },
            ReplayCell::RuntimeDependent { reason } => Self::RuntimeDependent {
                reason: reason.clone(),
            },
            ReplayCell::Refused { reason } => Self::Refused {
                reason: reason.clone(),
            },
        }
    }
}

#[derive(Serialize)]
struct ReplayRowOut {
    wall: String,
    class: &'static str,
    cells: Vec<ReplayCellOut>,
}

impl ReplayRowOut {
    fn from_row(row: &chronotary_core::ReplayRow) -> Self {
        Self {
            wall: row.wall.to_string(),
            class: row.class.name(),
            cells: row.cells.iter().map(ReplayCellOut::from_cell).collect(),
        }
    }
}

#[derive(Serialize)]
struct ReplayDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    zone: String,
    transition: Option<String>,
    runtimes: Vec<ReplayRuntimeOut>,
    rows: Vec<ReplayRowOut>,
    first_divergence: Option<WitnessOut>,
}

fn runtime_entries(zone: &ZoneRef, runtimes: &[Runtime]) -> Vec<ReplayRuntimeOut> {
    runtimes
        .iter()
        .map(
            |runtime| match chronotary_core::tz::default_row(*runtime, zone) {
                Ok(row) => ReplayRuntimeOut {
                    runtime: runtime_label(*runtime),
                    policy_row: row.id,
                    citation: row.citations.join(", "),
                },
                Err(_) => ReplayRuntimeOut {
                    runtime: runtime_label(*runtime),
                    policy_row: "",
                    citation: String::new(),
                },
            },
        )
        .collect()
}

fn write_json(
    zone_ref: &ZoneRef,
    zone: &ZoneSpec,
    transition: Option<Timestamp>,
    verdict: &ReplayVerdict,
    runtimes: &[Runtime],
    out: &mut dyn Write,
) {
    let document = ReplayDocument {
        schema: "chronotary/replay/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        zone: zone_label(zone),
        transition: transition.map(|instant| instant.to_string()),
        runtimes: runtime_entries(zone_ref, runtimes),
        rows: verdict.rows.iter().map(ReplayRowOut::from_row).collect(),
        first_divergence: verdict
            .first_divergence
            .as_ref()
            .map(WitnessOut::from_witness),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}
