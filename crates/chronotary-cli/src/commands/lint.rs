//! The `lint` command: run the registered rules over one expression, or fix
//! a file tree with `--path PATH --fix`.

use std::io::Write;

use chronotary_core::json::EvidenceOut;
use chronotary_core::{
    Diagnostic, Diagnostics, Dialect, ExitClass, LintCtx, LintFinding, Runtime, Schedule, Severity,
    SourceKind, SourceMeta, ZoneSpec, escape_for_display, lint, rules,
};
use serde::Serialize;

use crate::args::{CommonOpts, FailOnArg, Format, LintArgs};
use crate::commands::{
    parse_schedule, report_assumed_zone, report_diagnostics, report_warnings,
    resolve_dialect_runtime, resolve_zone,
};
use crate::exit::Outcome;
use crate::fix;
use crate::instant;

struct Setup {
    schedule: Schedule,
    warnings: Vec<chronotary_core::Diagnostic>,
    now: jiff::Timestamp,
}

fn prepare(args: &LintArgs, common: &CommonOpts) -> Result<Setup, Diagnostics> {
    let (dialect, runtime) = resolve_dialect_runtime(args.dialect, args.runtime);
    let resolved = resolve_zone(args.tz.as_deref())?;
    let expr = args.expr.as_deref().unwrap_or("");
    let schedule = parse_schedule(expr, dialect, runtime, resolved.spec.clone())?;
    let now = instant::resolve_now(common, resolved.zone.as_ref())?;
    Ok(Setup {
        schedule,
        warnings: resolved.warnings,
        now,
    })
}

struct PathSetup {
    tz_crontab: Option<ZoneSpec>,
    assume_k8s_zone: Option<ZoneSpec>,
    warnings: Vec<Diagnostic>,
    now: jiff::Timestamp,
}

fn prepare_path(args: &LintArgs, common: &CommonOpts) -> Result<PathSetup, Diagnostics> {
    let tz = resolve_zone(args.tz_crontab.as_deref())?;
    let k8s = resolve_zone(args.assume_k8s_zone.as_deref())?;
    let now = instant::resolve_now(common, None)?;
    let mut warnings = tz.warnings;
    warnings.extend(k8s.warnings);
    Ok(PathSetup {
        tz_crontab: tz.spec,
        assume_k8s_zone: k8s.spec,
        warnings,
        now,
    })
}

fn usage(err: &mut dyn Write, message: &str, hint: Option<&str>) -> Outcome {
    let _ = writeln!(err, "error: {message}");
    if let Some(hint) = hint {
        let _ = writeln!(err, "hint: {hint}");
    }
    Outcome::of(ExitClass::Usage)
}

/// Run the `lint` command and return its outcome.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one command owns usage checks, expression mode, path mode and the additive fix output"
)]
pub(crate) fn run(
    args: &LintArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    if let Err(message) = validate_filters(args) {
        let _ = writeln!(err, "error: {message}");
        return Outcome::of(ExitClass::Usage);
    }
    if args.path.is_some() && !args.fix {
        return usage(
            err,
            "--path requires --fix",
            Some("use `chronotary scan PATH` to report without fixing"),
        );
    }
    if args.dry_run && (args.path.is_none() || !args.fix) {
        return usage(err, "--dry-run requires --path and --fix", None);
    }
    if let Some(path) = args.path.as_deref() {
        return run_path(args, common, color, out, err, path);
    }
    if args.expr.is_none() {
        return usage(err, "lint needs an expression or --path PATH --fix", None);
    }
    let setup = match prepare(args, common) {
        Ok(setup) => setup,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    report_warnings(&setup.warnings, common.format, color, err);
    let meta = SourceMeta {
        kind: SourceKind::Expression,
        ..SourceMeta::default()
    };
    let mut cx = match LintCtx::for_schedule(
        &setup.schedule,
        crate::commands::policy_row(common),
        setup.now,
        &meta,
    ) {
        Ok(cx) => cx,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    let findings = match lint(&setup.schedule, &mut cx) {
        Ok(findings) => findings,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    if crate::commands::needs_zone_warning(&setup.schedule, setup.schedule.zone.is_none()) {
        report_assumed_zone(common.format, color, err);
    }
    let findings = filter_findings(findings, args);
    let mut fix_entries = Vec::new();
    if args.fix {
        let runtimes = expression_runtimes(&setup.schedule, args.portable);
        match fix::expression_entries(&setup.schedule, &findings, &runtimes, setup.now, &meta) {
            Ok(entries) => fix_entries = entries,
            Err(diagnostics) => {
                return report_diagnostics(&diagnostics, common.format, color, out, err);
            }
        }
    }
    match common.format {
        Format::Text => {
            if args.fix && !fix_entries.is_empty() {
                fix::render_text(&fix_entries, out);
                let _ = writeln!(out, "{}", fix::summary_line(&fix_entries, 0));
            } else {
                write_text(&findings, out);
            }
        }
        Format::Github => {
            let _ = out.write_all(chronotary_scan::render_lint_github(&findings).as_bytes());
        }
        Format::Json => {
            write_json(
                &findings,
                &setup.schedule,
                common.format,
                out,
                args.fix,
                fix_entries.first(),
            );
        }
        Format::Sarif => {
            write_json(&findings, &setup.schedule, common.format, out, false, None);
        }
    }
    if fails(&findings, args.fail_on) {
        Outcome::of(ExitClass::Finding)
    } else {
        Outcome::ok()
    }
}

fn expression_runtimes(schedule: &Schedule, portable: bool) -> Vec<(Dialect, Runtime)> {
    let mut runtimes = vec![(schedule.dialect, schedule.runtime)];
    if portable {
        for &runtime in schedule.dialect.allowed_runtimes() {
            if runtime != schedule.runtime {
                runtimes.push((schedule.dialect, runtime));
            }
        }
    }
    runtimes
}

fn run_path(
    args: &LintArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
    path: &str,
) -> Outcome {
    let setup = match prepare_path(args, common) {
        Ok(setup) => setup,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    report_warnings(&setup.warnings, common.format, color, err);
    let request = fix::PathRequest {
        path,
        dry_run: args.dry_run,
        portable: args.portable,
        runtime_crontab: args.runtime_crontab.runtime(),
        tz_crontab: setup.tz_crontab,
        assume_k8s_zone: setup.assume_k8s_zone,
        exclude: args.exclude.clone(),
        rules: &args.rules,
        disable: &args.disable,
        fail_on: args.fail_on.severity(),
        now: setup.now,
    };
    let run = match fix::run_path(&request) {
        Ok(run) => run,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match common.format {
        Format::Text => {
            fix::render_text(&run.entries, out);
            if run.dry_run {
                for diff in &run.diffs {
                    let _ = out.write_all(fix::render_diff(diff).as_bytes());
                }
            }
            let _ = writeln!(
                out,
                "{}",
                fix::summary_line(&run.entries, run.files_changed.len())
            );
        }
        Format::Json => {
            let _ = out.write_all(fix::render_path_json(&run).as_bytes());
        }
        Format::Sarif => {
            let text = chronotary_scan::render_sarif(&run.report, env!("CARGO_PKG_VERSION"));
            let _ = out.write_all(text.as_bytes());
        }
        Format::Github => {
            let _ = out.write_all(fix::render_path_json(&run).as_bytes());
        }
    }
    for diagnostic in &run.write_diagnostics {
        let _ = crate::render::render_diagnostic(diagnostic, color, err);
    }
    let mut outcome = Outcome::ok();
    if run.write_failed {
        outcome.push(ExitClass::OutputFailed);
    }
    if run.failing {
        outcome.push(ExitClass::Finding);
    }
    outcome
}

fn validate_filters(args: &LintArgs) -> Result<(), String> {
    let known = rules();
    for (flag, ids) in [("rules", &args.rules), ("disable", &args.disable)] {
        for id in ids {
            let candidate = id.trim();
            let found = known
                .iter()
                .any(|rule| rule.id.eq_ignore_ascii_case(candidate));
            if candidate.is_empty() || !found {
                let names = known
                    .iter()
                    .map(|rule| rule.id)
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "unknown rule id `{}` for --{flag}; known rules: {names}",
                    escape_for_display(id)
                ));
            }
        }
    }
    Ok(())
}

fn filter_findings(findings: Vec<LintFinding>, args: &LintArgs) -> Vec<LintFinding> {
    findings
        .into_iter()
        .filter(|finding| {
            let id = finding.rule.to_string();
            let selected = args.rules.is_empty()
                || args
                    .rules
                    .iter()
                    .any(|rule| rule.trim().eq_ignore_ascii_case(&id));
            let disabled = args
                .disable
                .iter()
                .any(|rule| rule.trim().eq_ignore_ascii_case(&id));
            selected && !disabled
        })
        .collect()
}

fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::Error => 2,
        Severity::Warning => 1,
        Severity::Note => 0,
    }
}

fn fails(findings: &[LintFinding], fail_on: FailOnArg) -> bool {
    let Some(threshold) = fail_on.severity() else {
        return false;
    };
    let threshold = rank(threshold);
    findings
        .iter()
        .any(|finding| rank(finding.severity) >= threshold)
}

fn severity_word(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

fn first_sentence(finding: &LintFinding) -> String {
    match finding.help.as_deref() {
        Some(help) => finding.message.strip_suffix(help).map_or_else(
            || finding.message.clone(),
            |text| text.trim_end().to_string(),
        ),
        None => finding.message.clone(),
    }
}

fn write_text(findings: &[LintFinding], out: &mut dyn Write) {
    // WHY: fixed strings are ASCII so Windows code pages never garble output.
    for finding in findings {
        let _ = writeln!(
            out,
            "{}  {}  {}",
            severity_word(finding.severity),
            finding.rule,
            first_sentence(finding)
        );
        if let Some(help) = &finding.help {
            let _ = writeln!(out, "    help: {help}");
        }
    }
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count();
    let warnings = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Warning)
        .count();
    let notes = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Note)
        .count();
    if findings.is_empty() {
        let _ = writeln!(out, "0 findings");
    } else {
        let _ = writeln!(
            out,
            "{} findings ({errors} errors, {warnings} warnings, {notes} notes)",
            findings.len()
        );
    }
}

#[derive(Serialize)]
struct LintDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    findings: Vec<FindingJson<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fix: Option<FixSlot<'a>>,
}

/// Serializes as the fix object, or as `null` when `--fix` had no candidate.
#[derive(Serialize)]
struct FixSlot<'a>(Option<fix::FixJson<'a>>);

#[derive(Serialize)]
struct FindingJson<'a> {
    rule: String,
    slug: &'a str,
    severity: &'static str,
    confidence: &'static str,
    message: &'a str,
    help: Option<&'a str>,
    span: Option<SpanJson>,
    evidence: Option<EvidenceOut>,
}

#[derive(Serialize)]
struct SpanJson {
    start: u32,
    end: u32,
    col_utf16: u32,
    col_char: u32,
}

fn rule_slug(id: &str) -> &'static str {
    rules()
        .iter()
        .find(|rule| rule.id == id)
        .map_or("", |rule| rule.name)
}

fn finding_json<'a>(finding: &'a LintFinding, source: &str) -> FindingJson<'a> {
    let id = finding.rule.to_string();
    let span = finding.span.map(|span| SpanJson {
        start: span.start,
        end: span.end,
        col_utf16: chronotary_core::utf16_col(source, span.start),
        col_char: chronotary_core::char_col(source, span.start),
    });
    FindingJson {
        slug: rule_slug(&id),
        rule: id,
        severity: severity_word(finding.severity),
        confidence: finding.confidence.as_str(),
        message: &finding.message,
        help: finding.help.as_deref(),
        span,
        evidence: finding.evidence.as_ref().map(EvidenceOut::from_evidence),
    }
}

fn write_json<'a>(
    findings: &'a [LintFinding],
    schedule: &'a Schedule,
    format: Format,
    out: &mut dyn Write,
    fix_requested: bool,
    fix_entry: Option<&'a fix::FixEntry>,
) {
    let source = &schedule.source;
    if format == Format::Sarif {
        let text = chronotary_scan::render_lint_sarif(findings, source, env!("CARGO_PKG_VERSION"));
        let _ = out.write_all(text.as_bytes());
        return;
    }
    let document = LintDocument {
        schema: "chronotary/lint/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        findings: findings
            .iter()
            .map(|finding| finding_json(finding, source))
            .collect(),
        fix: fix_requested.then(|| FixSlot(fix_entry.map(fix::fix_json))),
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}
