//! The `explain` command: English sentence, traps and the next firings.

use std::io::Write;

use chronotary_core::escape_for_display;
use chronotary_core::json::ExplainOut;
use chronotary_engine::ask::explain as ask_explain;

use crate::args::{CommonOpts, ExplainArgs, Format};
use crate::commands::{Prepared, dialect_label, report_diagnostics, runtime_label, side_request};
use crate::exit::Outcome;

/// Run the `explain` command and return its outcome.
pub(crate) fn run(
    args: &ExplainArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let prepared = match crate::commands::prepare_schedule(&args.schedule) {
        Ok(prepared) => prepared,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    crate::commands::report_warnings(&prepared.warnings, common.format, color, err);
    let now = match crate::instant::resolve_now(common, prepared.zone.as_ref()) {
        Ok(now) => now,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let side = side_request(
        &args.schedule.expr,
        args.schedule.dialect,
        args.schedule.runtime,
        args.schedule.tz.as_deref(),
        common.policy.as_deref(),
    );
    let count = usize::try_from(args.next).unwrap_or(1000);
    let result = match ask_explain(&side, now, count) {
        Ok(result) => result,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Json | Format::Sarif | Format::Github => write_json(&result, out),
        Format::Text => write_text(&prepared, &result, out),
    }
    Outcome::ok()
}

fn write_json(result: &ExplainOut, out: &mut dyn Write) {
    if let Ok(text) = serde_json::to_string(result) {
        let _ = writeln!(out, "{text}");
    }
}

fn write_text(prepared: &Prepared, result: &ExplainOut, out: &mut dyn Write) {
    if prepared.dialect == chronotary_core::Dialect::Systemd
        && let Ok(normal) =
            chronotary_core::to_dialect_text(&prepared.schedule, chronotary_core::Dialect::Systemd)
    {
        let _ = writeln!(out, "normal form: {normal}");
    }
    let zone = prepared
        .schedule
        .zone
        .clone()
        .unwrap_or(chronotary_core::ZoneSpec::Utc);
    let zone_label = crate::commands::zone_label(&zone);
    let source = escape_for_display(&prepared.schedule.source);
    let _ = writeln!(
        out,
        "{source}  ({}, runtime {}, zone {zone_label})",
        dialect_label(prepared.dialect),
        runtime_label(prepared.runtime)
    );
    let _ = writeln!(out, "Fires {}.", result.text);
    for trap in &result.traps {
        let _ = writeln!(out, "  ! {} [{}]", trap.message, trap.rule);
        if let Some(help) = &trap.help {
            let _ = writeln!(out, "    {help}");
        }
    }
    for note in &result.notes {
        let _ = writeln!(out, "  note: {note}");
    }
    let _ = writeln!(out, "Next {} ({zone_label}):", result.next.len());
    let show_local = !matches!(zone, chronotary_core::ZoneSpec::Utc);
    for occurrence in &result.next {
        let weekday = local_weekday(&occurrence.local);
        if show_local {
            let _ = writeln!(out, "  {}  {}  {weekday}", occurrence.utc, occurrence.local);
        } else {
            let _ = writeln!(out, "  {}  {weekday}", occurrence.utc);
        }
    }
}

fn local_weekday(local: &str) -> &'static str {
    let Some(text) = local.get(..19) else {
        return "?";
    };
    let Ok(datetime) = text.parse::<jiff::civil::DateTime>() else {
        return "?";
    };
    match datetime.date().weekday() {
        jiff::civil::Weekday::Monday => "Mon",
        jiff::civil::Weekday::Tuesday => "Tue",
        jiff::civil::Weekday::Wednesday => "Wed",
        jiff::civil::Weekday::Thursday => "Thu",
        jiff::civil::Weekday::Friday => "Fri",
        jiff::civil::Weekday::Saturday => "Sat",
        jiff::civil::Weekday::Sunday => "Sun",
    }
}
