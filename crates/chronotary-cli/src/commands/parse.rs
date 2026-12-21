//! The `parse` command.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{Diagnostics, ExitClass, Limits, ParseOptions, Schedule, to_dialect_text};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, ParseArgs, RuntimeArg};
use crate::exit::Outcome;
use crate::render;

fn parse_schedule(
    expr: &str,
    dialect: Dialect,
    runtime: Runtime,
    zone: Option<&ZoneSpec>,
) -> Result<Schedule, Diagnostics> {
    chronotary_core::parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone: zone.cloned(),
            limits: Limits::default(),
        },
    )
}

fn dialect_label(dialect: Dialect) -> &'static str {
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

fn runtime_label(runtime: Runtime) -> &'static str {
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

fn resolve(args: &ParseArgs) -> (Dialect, Runtime, Option<ZoneSpec>) {
    let (dialect, alias_runtime) = args.dialect.resolve();
    let runtime = args
        .runtime
        .map(RuntimeArg::runtime)
        .or(alias_runtime)
        .unwrap_or_else(|| dialect.default_runtime());
    let zone = args
        .tz
        .as_deref()
        .map(|name| ZoneSpec::Iana(name.to_owned()));
    (dialect, runtime, zone)
}

#[derive(Serialize)]
struct ParseDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    dialect: &'a str,
    runtime: &'a str,
    ok: bool,
    ir: &'a Schedule,
    diagnostics: Vec<serde_json::Value>,
}

fn hex_key(schedule: &Schedule) -> String {
    let key = schedule.canonical();
    let mut text = String::new();
    for byte in key.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn render_success(schedule: &Schedule, format: Format, out: &mut dyn Write) {
    match format {
        Format::Text => {
            let canonical = to_dialect_text(schedule, schedule.dialect)
                .unwrap_or_else(|_| "(none)".to_string());
            let ir = serde_json::to_value(schedule).unwrap_or(serde_json::Value::Null);
            let flags = ir.get("flags");
            let flag = |name: &str| {
                flags
                    .and_then(|value| value.get(name))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("?")
            };
            let _ = writeln!(out, "dialect: {}", dialect_label(schedule.dialect));
            let _ = writeln!(out, "runtime: {}", runtime_label(schedule.runtime));
            let _ = writeln!(out, "canonical: {canonical}");
            let _ = writeln!(out, "canonical-key: {}", hex_key(schedule));
            let _ = writeln!(
                out,
                "flags: min={} hour={} dom={} dow={}",
                flag("min"),
                flag("hour"),
                flag("dom"),
                flag("dow")
            );
            let _ = writeln!(out, "notes: {}", schedule.flags.notes.len());
            let _ = writeln!(out, "ir: {ir}");
        }
        Format::Json | Format::Sarif | Format::Github => {
            let document = ParseDocument {
                schema: "chronotary/parse/v1",
                chronotary: env!("CARGO_PKG_VERSION"),
                tzdata: jiff_tzdb::VERSION,
                dialect: dialect_label(schedule.dialect),
                runtime: runtime_label(schedule.runtime),
                ok: true,
                ir: schedule,
                diagnostics: Vec::new(),
            };
            if let Ok(text) = serde_json::to_string(&document) {
                let _ = writeln!(out, "{text}");
            }
        }
    }
}

/// Run the `parse` command and return its outcome.
pub(crate) fn run(
    args: &ParseArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let (dialect, runtime, zone) = resolve(args);
    match parse_schedule(&args.expr, dialect, runtime, zone.as_ref()) {
        Ok(schedule) => {
            render_success(&schedule, common.format, out);
            if common.format == Format::Text {
                for diagnostic in schedule.warning_diagnostics() {
                    let _ = render::render_diagnostic(&diagnostic, color, err);
                }
            }
            Outcome::of(ExitClass::Ok)
        }
        Err(diagnostics) => {
            match common.format {
                Format::Text => {
                    let _ = render::render_diagnostics(&diagnostics, color, err);
                }
                Format::Json | Format::Sarif | Format::Github => {
                    let _ = render::write_json_error(&diagnostics, out);
                }
            }
            Outcome::from_diagnostics(&diagnostics)
        }
    }
}
