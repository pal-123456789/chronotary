//! The `lint` command: run the registered rules over one expression.

use std::io::Write;

use chronotary_core::json::EvidenceOut;
use chronotary_core::{
    Diagnostics, ExitClass, LintCtx, LintFinding, Schedule, Severity, SourceKind, SourceMeta,
    escape_for_display, lint, rules,
};
use serde::Serialize;

use crate::args::{CommonOpts, FailOnArg, Format, LintArgs};
use crate::commands::{
    parse_schedule, report_assumed_zone, report_diagnostics, report_warnings,
    resolve_dialect_runtime, resolve_zone,
};
use crate::exit::Outcome;
use crate::instant;

struct Setup {
    schedule: Schedule,
    warnings: Vec<chronotary_core::Diagnostic>,
    now: jiff::Timestamp,
}

fn prepare(args: &LintArgs, common: &CommonOpts) -> Result<Setup, Diagnostics> {
    let (dialect, runtime) = resolve_dialect_runtime(args.schedule.dialect, args.schedule.runtime);
    let resolved = resolve_zone(args.schedule.tz.as_deref())?;
    let schedule = parse_schedule(&args.schedule.expr, dialect, runtime, resolved.spec.clone())?;
    let now = instant::resolve_now(common, resolved.zone.as_ref())?;
    Ok(Setup {
        schedule,
        warnings: resolved.warnings,
        now,
    })
}

/// Run the `lint` command and return its outcome.
pub(crate) fn run(
    args: &LintArgs,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    let setup = match prepare(args, common) {
        Ok(setup) => setup,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    report_warnings(&setup.warnings, common.format, color, err);
    if let Err(message) = validate_filters(args) {
        let _ = writeln!(err, "error: {message}");
        return Outcome::of(ExitClass::Usage);
    }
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
    match common.format {
        Format::Text => write_text(&findings, out),
        Format::Github => {
            let _ = out.write_all(chronotary_scan::render_lint_github(&findings).as_bytes());
        }
        Format::Json | Format::Sarif => write_json(&findings, &setup.schedule, common.format, out),
    }
    if fails(&findings, args.fail_on) {
        Outcome::of(ExitClass::Finding)
    } else {
        Outcome::ok()
    }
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
}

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

fn write_json(findings: &[LintFinding], schedule: &Schedule, format: Format, out: &mut dyn Write) {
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
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}
