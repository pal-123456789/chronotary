//! The `scan` command: walk a repository, lint every extracted schedule and report.

use std::io::Write;
use std::path::{Component, Path, PathBuf};

use chronotary_core::{
    Certifier, Diagnostic, Diagnostics, ErrorCode, ExitClass, Schedule, Severity,
    escape_for_display,
};
use chronotary_engine::{CrossParse, OracleCertifier, cross_parse, oracle_dialect};
use chronotary_scan::{
    Format as ScanFormat, Recheck, ScanError, ScanLimits, ScanOptions, ScanRoot, render_github,
    render_json, render_sarif, render_text, scan_paths,
};
use jiff::Timestamp;

use crate::args::{CommonOpts, Format, ScanArgs};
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
#[expect(clippy::too_many_lines)]
pub(crate) fn run(
    args: &ScanArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let runtime = args.runtime_crontab.runtime();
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
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (mut roots, outside) = plan_roots(&args.paths, &cwd);
    if !outside.is_empty() {
        return report_diagnostics(&Diagnostics(outside), common.format, color, out, err);
    }
    let multi = roots.len() >= 2;
    let mut missing = Vec::new();
    if multi {
        roots.retain(|root| {
            if std::fs::metadata(&root.path).is_ok() {
                true
            } else {
                let mut diagnostic = Diagnostic::new(ErrorCode::NoInput);
                diagnostic.message = format!(
                    "input path not found: {}",
                    escape_for_display(&root.path.to_string_lossy())
                );
                missing.push(diagnostic);
                false
            }
        });
        if !missing.is_empty() {
            let _ = crate::render::render_diagnostics(
                &Diagnostics::one(missing[0].clone()),
                color,
                err,
            );
            for diagnostic in missing.iter().skip(1) {
                let _ = crate::render::render_diagnostics(
                    &Diagnostics::one(diagnostic.clone()),
                    color,
                    err,
                );
            }
        }
        if roots.is_empty() {
            return Outcome::of(ExitClass::NoInput);
        }
    }
    let report = match scan_paths(&roots, &options, Some(&recheck)) {
        Ok(report) => report,
        Err(error) => return scan_failure(&error, common.format, color, out, err),
    };
    let document = render_report(&report, common.format);
    if let Some(path) = &args.output {
        if let Err(error) = render::write_atomic(Path::new(path), document.as_bytes(), None) {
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
    let mut outcome = if failing {
        Outcome::of(ExitClass::Finding)
    } else {
        Outcome::ok()
    };
    if multi && !missing.is_empty() {
        outcome.push(ExitClass::NoInput);
    }
    outcome
}

fn normalize(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(component);
                }
            }
            other => out.push(other),
        }
    }
    out
}

fn relative_display(root: &Path, cwd: &Path) -> String {
    let relative = root.strip_prefix(cwd).unwrap_or(root);
    let parts: Vec<String> = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

fn plan_roots(args: &[PathBuf], cwd: &Path) -> (Vec<ScanRoot>, Vec<Diagnostic>) {
    if args.is_empty() {
        return (
            vec![ScanRoot {
                path: PathBuf::from("."),
                display: String::new(),
            }],
            Vec::new(),
        );
    }
    let mut unique: Vec<(PathBuf, PathBuf)> = Vec::new();
    for arg in args {
        let normalized = normalize(&cwd.join(arg));
        if unique.iter().any(|(seen, _)| *seen == normalized) {
            continue;
        }
        unique.push((normalized, arg.clone()));
    }
    if unique.len() == 1 {
        return (
            vec![ScanRoot {
                path: unique[0].1.clone(),
                display: String::new(),
            }],
            Vec::new(),
        );
    }
    let abs_cwd = normalize(cwd);
    let mut roots = Vec::new();
    let mut outside = Vec::new();
    for (normalized, _) in unique {
        if !normalized.starts_with(&abs_cwd) {
            let mut diagnostic = Diagnostic::new(ErrorCode::ScanPathOutside);
            let normalized_text = normalized.to_string_lossy().into_owned();
            let shown = escape_for_display(&normalized_text);
            diagnostic.message = format!("scan path is outside the current folder: {shown}");
            diagnostic.hint = Some(format!(
                "with several paths, each must be inside the current folder; scan {shown} on its own"
            ));
            outside.push(diagnostic);
            continue;
        }
        roots.push(ScanRoot {
            path: normalized.clone(),
            display: relative_display(&normalized, &abs_cwd),
        });
    }
    (roots, outside)
}

fn scan_format(format: Format) -> ScanFormat {
    match format {
        Format::Text => ScanFormat::Text,
        Format::Json => ScanFormat::Json,
        Format::Sarif => ScanFormat::Sarif,
        Format::Github => ScanFormat::Github,
    }
}

fn render_report(report: &chronotary_scan::ScanReport, format: Format) -> String {
    match format {
        Format::Text => render_text(report),
        Format::Json => render_json(report),
        Format::Sarif => render_sarif(report, env!("CARGO_PKG_VERSION")),
        Format::Github => render_github(report),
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
