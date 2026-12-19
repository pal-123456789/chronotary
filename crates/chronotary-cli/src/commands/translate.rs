//! The `translate` command: render a candidate, re-parse it and prove it equal.

use std::io::Write;

use chronotary_core::dialect::{Dialect, ParseOptions, Runtime};
use chronotary_core::{
    Blocked, Certification, DecideCtx, Diagnostic, Diagnostics, ErrorCode, Limits, NoLine,
    NoLinePart, RefusalReason, Schedule, Side, TranslateOutcome, WarningCode, escape_for_display,
    parse, translate,
};
use chronotary_engine::OracleCertifier;
use chronotary_engine::ask::oracle_dialect;
use chronotary_engine::textcheck::{CrossParse, cross_parse};
use jiff::Timestamp;
use jiff::civil::Weekday;
use jiff::tz::TimeZone;
use serde::Serialize;

use crate::args::{CommonOpts, Format, RuntimeArg, TranslateArgs};
use crate::commands::{
    EvidenceJson, WitnessJson, common_zone, dialect_label, report_diagnostics, resolve_now,
    resolve_zone,
};
use crate::exit::Outcome;

struct Setup {
    from: Dialect,
    from_runtime: Runtime,
    to: Dialect,
    to_runtime: Runtime,
    source: Schedule,
    to_zone: Option<chronotary_core::ZoneSpec>,
    now: Timestamp,
    warnings: Vec<Diagnostic>,
}

fn resolve_runtime(dialect: Dialect, alias: Option<Runtime>, chosen: Option<Runtime>) -> Runtime {
    chosen
        .or(alias)
        .unwrap_or_else(|| dialect.default_runtime())
}

fn prepare(args: &TranslateArgs, common: &CommonOpts) -> Result<Setup, Diagnostics> {
    let (from, from_alias) = args.from.resolve();
    let from_runtime =
        resolve_runtime(from, from_alias, args.from_runtime.map(RuntimeArg::runtime));
    let (to, to_alias) = args.to.resolve();
    let to_runtime = resolve_runtime(to, to_alias, args.to_runtime.map(RuntimeArg::runtime));
    let resolved_from = resolve_zone(args.tz.as_deref())?;
    let resolved_to = resolve_zone(args.to_tz.as_deref())?;
    let source = parse(
        &args.expr,
        &ParseOptions {
            dialect: from,
            runtime: Some(from_runtime),
            zone: resolved_from.spec,
            limits: Limits::default(),
        },
    )?;
    let now_zone = common_zone(args.tz.as_deref())?;
    let now = resolve_now(common, &now_zone)?;
    let mut warnings = resolved_from.warnings;
    warnings.extend(resolved_to.warnings);
    Ok(Setup {
        from,
        from_runtime,
        to,
        to_runtime,
        source,
        to_zone: resolved_to.spec,
        now,
        warnings,
    })
}

fn w010(side: Side, text: &str, reason: &str) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(WarningCode::OracleTextUnparsed)
        .side(side)
        .echo(text);
    diagnostic.hint = Some(format!(
        "oracle rejected the text: {}",
        escape_for_display(reason)
    ));
    diagnostic
}

fn e902(side: Side, text: &str, detail: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ParseModelMismatch);
    diagnostic.message = format!(
        "parse model mismatch: {} expression \"{}\": {}",
        side_name(side),
        escape_for_display(text),
        detail
    );
    diagnostic.side = Some(side);
    diagnostic.echo = Some(escape_for_display(text).into_owned());
    diagnostic.hint = Some("please report: both field sets are printed above".to_string());
    Diagnostics::one(diagnostic)
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "left",
        Side::Right => "right",
    }
}

fn cross_check(
    text: &str,
    dialect: Dialect,
    runtime: Runtime,
    schedule: &Schedule,
    side: Side,
) -> Result<Option<Diagnostic>, Diagnostics> {
    let Some(oracle_dialect) = oracle_dialect(dialect, runtime) else {
        return Ok(Some(w010(
            side,
            text,
            "dialect not modelled by the text oracle",
        )));
    };
    match cross_parse(text, oracle_dialect, schedule) {
        CrossParse::Agree => Ok(None),
        CrossParse::OracleRejected(reason) => Ok(Some(w010(side, text, reason))),
        CrossParse::Mismatch {
            bridge,
            text: parsed,
        } => Err(e902(
            side,
            text,
            &format!("bridge IR {bridge:?} != text IR {parsed:?}"),
        )),
    }
}

fn target_zone(setup: &Setup) -> chronotary_core::ZoneSpec {
    if let Some(zone) = &setup.to_zone {
        zone.clone()
    } else if setup.to == Dialect::Gha {
        chronotary_core::ZoneSpec::Utc
    } else {
        setup
            .source
            .zone
            .clone()
            .unwrap_or(chronotary_core::ZoneSpec::Utc)
    }
}

fn cross_check_target(
    outcome: &TranslateOutcome,
    setup: &Setup,
) -> Result<Option<Diagnostic>, Diagnostics> {
    let TranslateOutcome::Translated { text, .. } = outcome else {
        return Ok(None);
    };
    let parsed = parse(
        text,
        &ParseOptions {
            dialect: setup.to,
            runtime: Some(setup.to_runtime),
            zone: Some(target_zone(setup)),
            limits: Limits::default(),
        },
    )
    .map_err(|_| {
        Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg(
            "why",
            format!("rendered translation {text:?} did not parse"),
        ))
    })?;
    cross_check(text, setup.to, setup.to_runtime, &parsed, Side::Right)
}

fn reason_label(reason: &RefusalReason) -> &'static str {
    match reason {
        RefusalReason::TargetNotEnabled => "target_not_enabled",
        RefusalReason::NoLine(_) => "no_line",
        RefusalReason::Unsupported { .. } => "unsupported",
        RefusalReason::Inexpressible { .. } => "inexpressible",
        RefusalReason::NotEqual { .. } => "not_equal",
    }
}

fn target_label(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Vixie => "vixie",
        Dialect::Posix => "POSIX",
        Dialect::Gha => "GitHub Actions",
        Dialect::K8s => "Kubernetes",
        Dialect::Quartz => "Quartz",
        Dialect::Aws => "AWS",
        Dialect::Spring => "Spring",
        Dialect::Systemd => "systemd",
    }
}

fn no_line_phrase(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Gha => "no line using GitHub's documented syntax can say this",
        Dialect::K8s => "no single Kubernetes cron line can say this",
        Dialect::Quartz => "no single Quartz cron line can say this",
        Dialect::Vixie => "no single vixie cron line can say this",
        Dialect::Posix => "no single POSIX cron line can say this",
        Dialect::Aws | Dialect::Spring | Dialect::Systemd => "the target dialect is not shipped",
    }
}

fn unsupported_sentence(dialect: Dialect, construct: &str) -> String {
    let target = target_label(dialect);
    match construct {
        "seconds" => "the target has no seconds field".to_string(),
        "years" => "the target has no year field".to_string(),
        "L" => format!("{target} cron has no L day construct"),
        "W" => format!("{target} cron has no W day construct"),
        "#" => format!("{target} cron has no \"nth weekday of the month\" (#)"),
        "reboot" => "the target cannot express @reboot".to_string(),
        "@every" => "the target cannot express @every".to_string(),
        "at" => "the target cannot express at()".to_string(),
        "dialect" => "the target dialect is not supported".to_string(),
        "nondeterministic" => "the target cannot express nondeterministic fields".to_string(),
        other => format!("the target has no syntax for {other}"),
    }
}

fn reason_sentence(reason: &RefusalReason, dialect: Dialect) -> String {
    match reason {
        RefusalReason::TargetNotEnabled => "this target dialect is not shipped".to_string(),
        RefusalReason::NoLine(NoLine::Days { .. }) => no_line_phrase(dialect).to_string(),
        RefusalReason::NoLine(NoLine::Times { .. }) => {
            format!(
                "no single {} cron line can say this set of times",
                target_label(dialect)
            )
        }
        RefusalReason::Unsupported { construct } => unsupported_sentence(dialect, construct),
        RefusalReason::Inexpressible { reason } => reason.clone(),
        RefusalReason::NotEqual { rows_differ } => {
            if *rows_differ {
                "same text, different runtime behaviour".to_string()
            } else {
                "no candidate is equal to the source".to_string()
            }
        }
    }
}

fn weekday_long(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

fn weekday_short(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}

fn suffix(day: i8) -> &'static str {
    match day {
        11..=13 => "th",
        value if value % 10 == 1 => "st",
        value if value % 10 == 2 => "nd",
        value if value % 10 == 3 => "rd",
        _ => "th",
    }
}

fn instant_parts(instant: Timestamp) -> (String, String, String) {
    let zoned = instant.to_zoned_datetime(TimeZone::UTC);
    let date = zoned.date();
    let weekday = date.weekday();
    let text = format!("{:04}-{:02}-{:02}", date.year(), date.month(), date.day());
    let long = format!(
        "{} {}{}",
        weekday_long(weekday),
        date.day(),
        suffix(date.day())
    );
    let short = format!("{} {}", weekday_short(weekday), text);
    (text, long, short)
}

fn day_parts(unix_day: i64) -> Option<(String, String, String)> {
    let instant = Timestamp::from_second(unix_day.checked_mul(86_400)?).ok()?;
    Some(instant_parts(instant))
}

fn write_counterexample(witness: &chronotary_core::Witness, out: &mut dyn Write) {
    let Some((utc, long, _)) = day_parts(witness.instant.as_second().div_euclid(86_400)) else {
        return;
    };
    let _ = utc;
    let phrase = match (witness.left_fires, witness.right_fires) {
        (true, false) => "the source fires, the rewrite does not",
        (false, true) => "the rewrite fires, the source does not",
        (true, true) => "both fire",
        (false, false) => "neither fires",
    };
    let certification = match &witness.certified {
        Certification::Certified { oracle } => format!(" (certified by {oracle})"),
        Certification::NotCertified => " (not certified)".to_string(),
    };
    let _ = writeln!(
        out,
        "counterexample: {} ({long}): {phrase}{certification}",
        witness.instant
    );
}

fn quote_atoms(part: &NoLinePart) -> String {
    part.blocked
        .iter()
        .map(|(atom, _)| format!("{atom:?}"))
        .collect::<Vec<_>>()
        .join(" or ")
}

fn write_blocked(part: &NoLinePart, out: &mut dyn Write) {
    for (atom, blocked) in &part.blocked {
        let day = match blocked {
            Blocked::Adds(day) | Blocked::Misses(day) => *day,
        };
        let Some((_, _, short)) = day_parts(day) else {
            continue;
        };
        let verb = match blocked {
            Blocked::Adds(_) => "would also run on",
            Blocked::Misses(_) => "would miss",
        };
        let _ = writeln!(out, "  {atom:?} {verb} {short}");
    }
}

fn write_days_block(parts: &[NoLinePart], dialect: Dialect, certified: bool, out: &mut dyn Write) {
    let _ = writeln!(out, "{}", no_line_phrase(dialect));
    for part in parts {
        let Some((_, _, short)) = day_parts(part.runs_on) else {
            continue;
        };
        if part.form == "union" {
            let _ = writeln!(
                out,
                "  it runs on {short}, so a line must contain {}",
                quote_atoms(part)
            );
        } else {
            let _ = writeln!(out, "  {} form: it runs on {short}:", part.form);
        }
        write_blocked(part, out);
    }
    if certified {
        let _ = writeln!(out, "every date above was re-checked by chronotary-oracle");
    }
}

fn write_times_block(a: i64, b: i64, missing: i64, dialect: Dialect, out: &mut dyn Write) {
    let label = target_label(dialect);
    let show = |seconds: i64| {
        Timestamp::from_second(seconds)
            .map_or_else(|_| seconds.to_string(), |instant| instant.to_string())
    };
    let _ = writeln!(out, "no single {label} cron line has this set of times");
    let _ = writeln!(
        out,
        "  it runs at {} and {}, but not at {}",
        show(a),
        show(b),
        show(missing)
    );
}

fn write_text(
    outcome: &TranslateOutcome,
    setup: &Setup,
    no_certify: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) {
    match outcome {
        TranslateOutcome::Translated {
            text,
            evidence,
            notes,
        } => {
            let label = dialect_label(setup.to);
            let _ = writeln!(out, "{label}:  {text}");
            let _ = writeln!(out, "proof: equal - {}", evidence.text());
            for note in notes {
                let _ = writeln!(out, "note:  {note}");
            }
        }
        TranslateOutcome::Refused { reason, witness } => {
            let _ = writeln!(
                out,
                "cannot translate: {}",
                reason_sentence(reason, setup.to)
            );
            if let Some(witness) = witness {
                write_counterexample(witness, out);
                if matches!(witness.certified, Certification::NotCertified) {
                    if no_certify {
                        let _ = writeln!(err, "warning: certification skipped (--no-certify)");
                    } else {
                        let _ = writeln!(
                            err,
                            "warning: witness not certified (the oracle could not check this schedule)"
                        );
                    }
                }
            }
            if setup.to == Dialect::Gha {
                let _ = writeln!(
                    out,
                    "hint: GitHub Actions runs cron in UTC; set `timezone:` in the workflow or pass `--to-tz`."
                );
            }
            if let RefusalReason::NoLine(no_line) = reason {
                match no_line {
                    NoLine::Days { parts } => {
                        write_days_block(parts, setup.to, !no_certify, out);
                    }
                    NoLine::Times { a, b, missing } => {
                        write_times_block(*a, *b, *missing, setup.to, out);
                    }
                }
            }
        }
    }
}

#[derive(Serialize)]
struct NoLineBlockedJson {
    atom: String,
    effect: &'static str,
    date: String,
}

#[derive(Serialize)]
struct NoLinePartJson {
    form: &'static str,
    runs_on: String,
    blocked: Vec<NoLineBlockedJson>,
}

#[derive(Serialize)]
struct NoLineJson {
    kind: &'static str,
    parts: Vec<NoLinePartJson>,
}

#[derive(Serialize)]
struct RefusalJson {
    reason: &'static str,
    witness: Option<WitnessJson>,
    no_line: Option<NoLineJson>,
}

#[derive(Serialize)]
struct TranslateDocument<'a> {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    from: &'a str,
    to: &'a str,
    input: &'a str,
    outcome: &'static str,
    output: Option<&'a str>,
    notes: Vec<String>,
    evidence: Option<EvidenceJson>,
    refusal: Option<RefusalJson>,
}

fn date_text(unix_day: i64) -> String {
    day_parts(unix_day).map_or_else(|| unix_day.to_string(), |(utc, _, _)| utc)
}

fn no_line_json(no_line: &NoLine) -> NoLineJson {
    match no_line {
        NoLine::Days { parts } => NoLineJson {
            kind: "days",
            parts: parts
                .iter()
                .map(|part| NoLinePartJson {
                    form: part.form,
                    runs_on: date_text(part.runs_on),
                    blocked: part
                        .blocked
                        .iter()
                        .map(|(atom, blocked)| {
                            let (effect, date) = match blocked {
                                Blocked::Adds(day) => ("adds", *day),
                                Blocked::Misses(day) => ("misses", *day),
                            };
                            NoLineBlockedJson {
                                atom: atom.clone(),
                                effect,
                                date: date_text(date),
                            }
                        })
                        .collect(),
                })
                .collect(),
        },
        NoLine::Times { .. } => NoLineJson {
            kind: "times",
            parts: Vec::new(),
        },
    }
}

fn witness_json(witness: &chronotary_core::Witness) -> WitnessJson {
    let (certified_by, certified_from) = match &witness.certified {
        Certification::Certified { oracle } => (Some(*oracle), Some("ir")),
        Certification::NotCertified => (None, None),
    };
    WitnessJson {
        utc: witness.instant.to_string(),
        left_fires: witness.left_fires,
        right_fires: witness.right_fires,
        certified_by,
        certified_from,
    }
}

fn write_json(outcome: &TranslateOutcome, setup: &Setup, out: &mut dyn Write) {
    let (outcome_label, output, notes, evidence, refusal) = match outcome {
        TranslateOutcome::Translated {
            text,
            evidence,
            notes,
        } => (
            "translated",
            Some(text.as_str()),
            notes.clone(),
            Some(EvidenceJson::from_evidence(evidence)),
            None,
        ),
        TranslateOutcome::Refused { reason, witness } => (
            "refused",
            None,
            Vec::new(),
            None,
            Some(RefusalJson {
                reason: reason_label(reason),
                witness: witness.as_ref().map(witness_json),
                no_line: match reason {
                    RefusalReason::NoLine(no_line) => Some(no_line_json(no_line)),
                    _ => None,
                },
            }),
        ),
    };
    let document = TranslateDocument {
        schema: "chronotary/translate/v1",
        chronotary: env!("CARGO_PKG_VERSION"),
        tzdata: jiff_tzdb::VERSION,
        from: dialect_label(setup.from),
        to: dialect_label(setup.to),
        input: &setup.source.source,
        outcome: outcome_label,
        output,
        notes,
        evidence,
        refusal,
    };
    if let Ok(text) = serde_json::to_string(&document) {
        let _ = writeln!(out, "{text}");
    }
}

fn run_inner(
    setup: &Setup,
    common: &CommonOpts,
    color: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Outcome {
    if common.format == Format::Text {
        crate::commands::write_warnings(&setup.warnings, color, err);
    }
    let certifier = OracleCertifier;
    let ctx = DecideCtx {
        from: setup.now,
        certifier: if common.no_certify {
            None
        } else {
            Some(&certifier)
        },
        limits: Limits::default(),
        policies: chronotary_core::decide::Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let mut warnings: Vec<Diagnostic> = Vec::new();
    match cross_check(
        &setup.source.source,
        setup.from,
        setup.from_runtime,
        &setup.source,
        Side::Left,
    ) {
        Ok(warning) => warnings.extend(warning),
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    }
    let outcome = match translate(
        &setup.source,
        setup.to,
        Some(setup.to_runtime),
        setup.to_zone.as_ref(),
        &ctx,
    ) {
        Ok(outcome) => outcome,
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    };
    match cross_check_target(&outcome, setup) {
        Ok(warning) => warnings.extend(warning),
        Err(diagnostics) => {
            return report_diagnostics(&diagnostics, common.format, color, out, err);
        }
    }
    if common.format == Format::Text {
        crate::commands::write_warnings(&warnings, color, err);
        write_text(&outcome, setup, common.no_certify, out, err);
    } else {
        write_json(&outcome, setup, out);
    }
    match outcome {
        TranslateOutcome::Translated { .. } => Outcome::of(chronotary_core::ExitClass::Ok),
        TranslateOutcome::Refused { .. } => Outcome::of(chronotary_core::ExitClass::Finding),
    }
}

/// Run the `translate` command and return its outcome.
pub(crate) fn run(
    args: &TranslateArgs,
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
    run_inner(&setup, common, color, out, err)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_schedule(expr: &str, dialect: Dialect, runtime: Runtime) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    /// INN-02: a rendered candidate whose clean-room parse disagrees with core is E902.
    #[test]
    fn translate_cross_parse_mismatch_is_e902() {
        let shifted = parse_schedule("0 0 * * 2", Dialect::Vixie, Runtime::Cronie);
        let error = cross_check(
            "0 0 * * 1",
            Dialect::Vixie,
            Runtime::Cronie,
            &shifted,
            Side::Left,
        )
        .expect_err("a bridge mismatch must be an error");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::ParseModelMismatch.into())
        );
    }
}
