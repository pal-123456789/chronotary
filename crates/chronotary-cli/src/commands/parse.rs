//! The `parse` command.
//!
//! STUB: the parser seam at the bottom of this file returns E901 until
//! `chronotary_core::parse` is connected. Everything above the seam is the
//! command shell: argument resolution, stream selection and exit mapping.

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_core::tz::ZoneSpec;
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, ExitClass, Schedule};
use serde::Serialize;
use std::io::Write;

use crate::args::{CommonOpts, Format, ParseArgs, RuntimeArg};
use crate::exit::Outcome;
use crate::render;

/// Printed while the parser is not connected; the edge driver and the CLI
/// tests recognise the stub by this text.
pub(crate) const PARSER_NOT_CONNECTED: &str = "the parser is not connected in this build";

/// The parser seam: the only place the CLI asks for a `Schedule`.
///
/// Replace the body with `chronotary_core::parse` and pass the resolved
/// dialect, runtime, zone and `Limits::default()`.
fn parse_schedule(
    _expr: &str,
    _dialect: Dialect,
    _runtime: Runtime,
    _zone: Option<&ZoneSpec>,
) -> Result<Schedule, Diagnostics> {
    Err(Diagnostics::one(
        Diagnostic::new(ErrorCode::InternalInvariant).arg("why", PARSER_NOT_CONNECTED),
    ))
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
    ir: serde_json::Value,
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
            // The canonical expression and IR summary are filled once the
            // parser seam is connected; the key is the IR identity we have.
            let _ = writeln!(out, "dialect: {}", dialect_label(schedule.dialect));
            let _ = writeln!(out, "runtime: {}", runtime_label(schedule.runtime));
            let _ = writeln!(out, "canonical-key: {}", hex_key(schedule));
        }
        Format::Json => {
            let Ok(ir) = serde_json::to_value(schedule) else {
                return;
            };
            let document = ParseDocument {
                schema: "chronotary/parse/v1",
                chronotary: env!("CARGO_PKG_VERSION"),
                tzdata: jiff_tzdb::VERSION,
                dialect: dialect_label(schedule.dialect),
                runtime: runtime_label(schedule.runtime),
                ok: true,
                ir,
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
            Outcome::of(ExitClass::Ok)
        }
        Err(diagnostics) => {
            match common.format {
                Format::Text => {
                    let _ = render::render_diagnostics(&diagnostics, color, err);
                }
                Format::Json => {
                    let _ = render::write_json_error(&diagnostics, out);
                }
            }
            Outcome::from_diagnostics(&diagnostics)
        }
    }
}
