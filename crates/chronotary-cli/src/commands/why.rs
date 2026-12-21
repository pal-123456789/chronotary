//! The `why` command: explain whether a schedule fired at one instant.

use std::io::Write;

use chronotary_core::json::OccurrenceOut;
use chronotary_core::{
    Diagnostic, Diagnostics, ErrorCode, EvalCtx, Field, Limits, WhyStep, WhyTrace, ZoneSpec, why,
};
use serde::Serialize;

use crate::args::{CommonOpts, Format, WhyArgs};
use crate::commands::{self, Prepared, report_diagnostics, runtime_label};
use crate::exit::Outcome;

/// Run the `why` command and return its outcome.
pub(crate) fn run(
    args: &WhyArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let prepared = match commands::prepare_schedule(&args.schedule) {
        Ok(prepared) => prepared,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    commands::report_warnings(&prepared.warnings, common.format, color, err);
    let at = match crate::instant::parse_offset_instant(&args.at) {
        Ok(at) => at,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let ctx = match commands::eval_ctx(&prepared.schedule, common, None, Limits::default()) {
        Ok(ctx) => ctx,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    if commands::needs_zone_warning(&prepared.schedule, ctx.zone_assumed()) {
        commands::report_assumed_zone(common.format, color, err);
    }
    let trace = match why(&prepared.schedule, at, &ctx) {
        Ok(trace) => trace,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    if common.strict && has_runtime_dependent(&trace) {
        let diagnostics = Diagnostics::one(Diagnostic::new(ErrorCode::QuestionRuntimeDependent));
        return report_diagnostics(&diagnostics, common.format, color, out, err);
    }
    match common.format {
        Format::Json | Format::Sarif | Format::Github => write_json(&trace, out),
        Format::Text => write_text(&prepared, &trace, &ctx, out),
    }
    Outcome::ok()
}

fn has_runtime_dependent(trace: &WhyTrace) -> bool {
    trace.steps.iter().any(|step| match step {
        WhyStep::Dst { effect, .. } => effect.starts_with("runtime-dependent"),
        WhyStep::FieldOk { .. }
        | WhyStep::FieldRejected { .. }
        | WhyStep::DayRule { .. }
        | WhyStep::YearOutOfSpan { .. } => false,
    })
}

fn write_text(prepared: &Prepared, trace: &WhyTrace, ctx: &EvalCtx<'_>, out: &mut dyn Write) {
    let zone = prepared.schedule.zone.clone().unwrap_or(ZoneSpec::Utc);
    let time_zone = zone_time_zone(&zone);
    let zoned = trace.instant.to_zoned_datetime(time_zone.clone());
    let abbreviation = time_zone
        .to_offset_info(trace.instant)
        .abbreviation()
        .to_string();
    let offset = commands::format_offset(ctx.zone().offset_at(trace.instant));
    let clock = if zoned.second() == 0 {
        format!("{:02}:{:02}", zoned.hour(), zoned.minute())
    } else {
        format!(
            "{:02}:{:02}:{:02}",
            zoned.hour(),
            zoned.minute(),
            zoned.second()
        )
    };
    let _ = writeln!(
        out,
        "{} is {clock} {abbreviation} ({offset}) in {}.",
        trace.instant,
        ctx.zone().name()
    );
    for step in &trace.steps {
        write_step(prepared, step, out);
    }
    let fired = if trace.fired {
        "Fired."
    } else {
        "Did not fire."
    };
    let previous = trace
        .prev
        .as_ref()
        .map_or_else(|| "none".to_string(), |item| item.instant.to_string());
    let next = trace
        .next
        .as_ref()
        .map_or_else(|| "none".to_string(), |item| item.instant.to_string());
    let _ = writeln!(out, "{fired} Previous: {previous}. Next: {next}.");
    if !trace.fired && trace.prev.is_none() && trace.next.is_none() {
        let _ = writeln!(out, "  note: never fires (exact)");
    }
}

fn write_step(prepared: &Prepared, step: &WhyStep, out: &mut dyn Write) {
    match step {
        WhyStep::FieldOk { field, value } => {
            let _ = writeln!(out, "  {} {value} ok", field_label(*field));
        }
        WhyStep::FieldRejected {
            field,
            value,
            allowed,
        } => {
            let _ = writeln!(
                out,
                "  {} {value} no (allowed: {allowed})",
                field_label(*field)
            );
        }
        WhyStep::DayRule {
            combine,
            dom_ok,
            dow_ok,
        } => {
            let _ = writeln!(
                out,
                "  day rule: {}, day-of-month {}, day-of-week {}",
                combine_label(*combine),
                ok_text(*dom_ok),
                ok_text(*dow_ok)
            );
        }
        WhyStep::Dst { policy, effect, .. } => {
            if is_policy_line(effect) {
                let _ = writeln!(
                    out,
                    "  runtime {} (row {policy}): {effect}",
                    runtime_label(prepared.runtime)
                );
                if let Some(row) = chronotary_core::tz::row(policy)
                    && !row.citations.is_empty()
                {
                    let _ = writeln!(out, "    source: {}", row.citations.join(", "));
                }
            } else {
                let _ = writeln!(out, "  {effect}");
            }
        }
        WhyStep::YearOutOfSpan { year } => {
            let _ = writeln!(out, "  year {year} out of span");
        }
    }
}

fn is_policy_line(effect: &str) -> bool {
    effect.starts_with("gap policy")
        || effect.starts_with("fold policy")
        || effect.starts_with("runtime-dependent")
}

fn field_label(field: Field) -> &'static str {
    match field {
        Field::Second => "second",
        Field::Minute => "minute",
        Field::Hour => "hour",
        Field::DayOfMonth => "day-of-month",
        Field::Month => "month",
        Field::DayOfWeek => "day-of-week",
        Field::Year => "year",
    }
}

fn combine_label(combine: chronotary_core::DayCombine) -> &'static str {
    match combine {
        chronotary_core::DayCombine::Or => "OR",
        chronotary_core::DayCombine::And => "AND",
        chronotary_core::DayCombine::DomOnly => "DOM only",
        chronotary_core::DayCombine::DowOnly => "DOW only",
    }
}

fn ok_text(ok: bool) -> &'static str {
    if ok { "ok" } else { "no" }
}

fn zone_time_zone(zone: &ZoneSpec) -> jiff::tz::TimeZone {
    match zone {
        ZoneSpec::Utc => jiff::tz::TimeZone::UTC,
        ZoneSpec::Fixed { offset_seconds } => jiff::tz::Offset::from_seconds(*offset_seconds)
            .map_or(jiff::tz::TimeZone::UTC, jiff::tz::TimeZone::fixed),
        ZoneSpec::Iana(name) => jiff::tz::TimeZoneDatabase::bundled()
            .get(name)
            .unwrap_or(jiff::tz::TimeZone::UTC),
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum WhyStepJson {
    FieldOk {
        field: &'static str,
        value: u32,
    },
    FieldRejected {
        field: &'static str,
        value: u32,
        allowed: String,
    },
    DayRule {
        combine: &'static str,
        dom_ok: bool,
        dow_ok: bool,
    },
    Dst {
        class: &'static str,
        policy: &'static str,
        effect: String,
    },
    YearOutOfSpan {
        year: i16,
    },
}

impl WhyStepJson {
    fn from_step(step: &WhyStep) -> Self {
        match step {
            WhyStep::FieldOk { field, value } => Self::FieldOk {
                field: field.name(),
                value: *value,
            },
            WhyStep::FieldRejected {
                field,
                value,
                allowed,
            } => Self::FieldRejected {
                field: field.name(),
                value: *value,
                allowed: allowed.clone(),
            },
            WhyStep::DayRule {
                combine,
                dom_ok,
                dow_ok,
            } => Self::DayRule {
                combine: combine.name(),
                dom_ok: *dom_ok,
                dow_ok: *dow_ok,
            },
            WhyStep::Dst {
                class,
                policy,
                effect,
            } => Self::Dst {
                class: class.name(),
                policy,
                effect: effect.clone(),
            },
            WhyStep::YearOutOfSpan { year } => Self::YearOutOfSpan { year: *year },
        }
    }
}

#[derive(Serialize)]
struct WhyDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    instant: String,
    fired: bool,
    steps: Vec<WhyStepJson>,
    prev: Option<OccurrenceOut>,
    next: Option<OccurrenceOut>,
}

fn write_json(trace: &WhyTrace, out: &mut dyn Write) {
    let document = WhyDocument {
        schema: "chronotary/why/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        instant: trace.instant.to_string(),
        fired: trace.fired,
        steps: trace.steps.iter().map(WhyStepJson::from_step).collect(),
        prev: trace.prev.as_ref().map(OccurrenceOut::from_occurrence),
        next: trace.next.as_ref().map(OccurrenceOut::from_occurrence),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}
