//! The `scan` command: walk a repository, lint every extracted schedule and report.

use std::io::Write;
use std::path::Path;

use chronotary_core::{
    Certifier, Diagnostic, Diagnostics, ErrorCode, ExitClass, Runtime, Schedule, Severity,
    escape_for_display,
};
use chronotary_engine::{CrossParse, OracleCertifier, cross_parse, oracle_dialect};
use chronotary_scan::{
    Format as ScanFormat, Recheck, ScanError, ScanLimits, ScanOptions, render_json, render_sarif,
    render_text, scan,
};
use jiff::Timestamp;

use crate::args::{CommonOpts, CrontabRuntimeArg, Format, ScanArgs};
use crate::commands::{report_diagnostics, report_warnings, resolve_zone};
use crate::exit::Outcome;
use crate::instant;
use crate::render;

struct Setup {
    tz_crontab: Option<chronotary_core::ZoneSpec>,
    assume_k8s_zone: Option<chronotary_core::ZoneSpec>,
    warnings: Vec<Diagnostic>,
    now: Timestamp,
}

fn prepare(args: &ScanArgs, common: &CommonOpts) -> Result<Setup, Diagnostics> {
    let tz = resolve_zone(args.tz_crontab.as_deref())?;
    let k8s = resolve_zone(args.assume_k8s_zone.as_deref())?;
    let now = instant::resolve_now(common, None)?;
    let mut warnings = tz.warnings;
    warnings.extend(k8s.warnings);
    Ok(Setup {
        tz_crontab: tz.spec,
        assume_k8s_zone: k8s.spec,
        warnings,
        now,
    })
}

/// Run the `scan` command and return its outcome.
pub(crate) fn run(
    args: &ScanArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let runtime = args.runtime_crontab.runtime();
    if runtime != Runtime::Cronie {
        let diagnostics = unsupported_runtime(args.runtime_crontab);
        return report_diagnostics(&diagnostics, common.format, color, out, err);
    }
    let setup = match prepare(args, common) {
        Ok(setup) => setup,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    report_warnings(&setup.warnings, common.format, color, err);
    let options = ScanOptions {
        format: scan_format(common.format),
        fail_on: args.fail_on.severity().unwrap_or(Severity::Error),
        runtime_crontab: runtime,
        tz_crontab: setup.tz_crontab,
        assume_k8s_zone: setup.assume_k8s_zone,
        collision_limit: args.collision_limit,
        exclude: args.exclude.clone(),
        limits: ScanLimits::default(),
        now: setup.now.as_second(),
    };
    let recheck = EngineRecheck::new();
    let report = match scan(Path::new(&args.path), &options, Some(&recheck)) {
        Ok(report) => report,
        Err(error) => return scan_failure(&error, common.format, color, out, err),
    };
    let document = render_report(&report, common.format);
    if let Some(path) = &args.output {
        if let Err(error) = render::write_atomic(Path::new(path), document.as_bytes()) {
            render::write_output_failure(&error, color, err);
            return Outcome::of(ExitClass::OutputFailed);
        }
    } else {
        let _ = out.write_all(document.as_bytes());
    }
    let failing = args
        .fail_on
        .severity()
        .is_some_and(|severity| report.fails(severity));
    if failing {
        Outcome::of(ExitClass::Finding)
    } else {
        Outcome::ok()
    }
}

fn unsupported_runtime(runtime: CrontabRuntimeArg) -> Diagnostics {
    let name = match runtime {
        CrontabRuntimeArg::Cronie => "cronie",
        CrontabRuntimeArg::Debian => "debian",
        CrontabRuntimeArg::Vixie4 => "vixie4",
    };
    let mut diagnostic = Diagnostic::new(ErrorCode::RuntimeNotAllowed);
    diagnostic.message = format!("runtime `{name}` is not allowed for crontab scanning");
    diagnostic.hint = Some(
        "the shipped crontab runtime is cronie; debian and vixie4 are not shipped".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn scan_format(format: Format) -> ScanFormat {
    match format {
        Format::Text => ScanFormat::Text,
        Format::Json => ScanFormat::Json,
        Format::Sarif => ScanFormat::Sarif,
    }
}

fn render_report(report: &chronotary_scan::ScanReport, format: Format) -> String {
    match format {
        Format::Text => render_text(report),
        Format::Json => render_json(report),
        Format::Sarif => render_sarif(report, env!("CARGO_PKG_VERSION")),
    }
}

fn scan_failure(
    error: &ScanError,
    format: Format,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    match error {
        ScanError::NoInput => {
            let diagnostics = Diagnostics::one(Diagnostic::new(ErrorCode::NoInput));
            report_diagnostics(&diagnostics, format, color, out, err)
        }
        ScanError::Mismatch(detail) => {
            let mut diagnostic = Diagnostic::new(ErrorCode::ParseModelMismatch);
            diagnostic.message = format!("parse model mismatch: {detail}");
            diagnostic.hint = Some("please report: both field sets are printed above".to_string());
            report_diagnostics(&Diagnostics::one(diagnostic), format, color, out, err)
        }
        ScanError::Diagnostics(diagnostics) => {
            report_diagnostics(diagnostics, format, color, out, err)
        }
    }
}

struct EngineRecheck {
    certifier: OracleCertifier,
}

impl EngineRecheck {
    fn new() -> Self {
        Self {
            certifier: OracleCertifier,
        }
    }
}

impl Recheck for EngineRecheck {
    fn certifier(&self) -> &dyn Certifier {
        &self.certifier
    }

    fn cross_parse(&self, text: &str, schedule: &Schedule) -> Result<(), String> {
        let Some(dialect) = oracle_dialect(schedule.dialect, schedule.runtime) else {
            return Ok(());
        };
        match cross_parse(text, dialect, schedule) {
            CrossParse::Agree | CrossParse::OracleRejected(_) => Ok(()),
            CrossParse::Mismatch {
                bridge,
                text: parsed,
            } => Err(format!(
                "text parser disagrees on `{}` (bridge IR {bridge:?} != text IR {parsed:?})",
                escape_for_display(text)
            )),
        }
    }
}
