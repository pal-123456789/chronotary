//! The `selftest` command: version line, the embedded judge set, a small
//! oracle differential, 200 certified equality witnesses and the audit group.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::Write;

use chronotary_core::{
    Certification, DecideCtx, Dialect, EvalCtx, Field, Limits, LintCtx, Pair, ParseOptions,
    RefusalReason, Runtime, Schedule, SourceKind, SourceMeta, TranslateOutcome, WhyStep, decide_eq,
    explain, lint, parse, translate, why,
};
use chronotary_engine::ask::{PairQuestion, Question, SideReq, decide};
use chronotary_engine::{OracleCertifier, to_oracle};
use chronotary_oracle::{OZone, OracleSchedule, fire_set};
use clap::ValueEnum;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::args::{CommonOpts, DialectArg, Format, RuntimeArg, SelftestArgs};
use crate::audit_render::run_audit_group;
use crate::exit::Outcome;

const PARSE_FIXTURES: &str = include_str!("../../../fixtures/edge/parse.toml");
const QUARTZ_FIXTURES: &str = include_str!("../../../fixtures/edge/quartz.toml");
const DECIDE_FIXTURES: &str = include_str!("../../../fixtures/edge/decide.toml");
const LINT_FIXTURES: &str = include_str!("../../../fixtures/edge/lint.toml");
const TRANSLATE_FIXTURES: &str = include_str!("../../../fixtures/edge/translate.toml");
/// The default differential seed.
const DEFAULT_SEED: u64 = 0x00C0_FFEE_2026;
/// The default number of differential checks.
const DEFAULT_CHECKS: usize = 20_000;
/// The fixed demo clock used by every embedded case.
const DEMO_NOW: &str = "2026-12-18T18:00:00Z";
/// Number of certified equality witnesses.
const WITNESS_COUNT: usize = 200;
/// The differential window in seconds: every case fires at least once a minute.
const DIFFERENTIAL_WINDOW_SECONDS: i64 = 61;

/// The 50 committed fixture rows of the judge set.
const FIXTURE_JUDGE_IDS: &[&str] = &[
    "EC-VIX-001",
    "EC-VIX-004",
    "EC-VIX-010",
    "EC-VIX-013",
    "EC-VIX-016",
    "EC-MAC-001",
    "EC-MAC-003",
    "EC-MAC-004",
    "EC-MAC-005",
    "EC-MAC-006",
    "EC-LEX-001",
    "EC-LEX-002",
    "EC-LEX-003",
    "EC-LEX-004",
    "EC-LEX-006",
    "EC-POSIX-001",
    "EC-POSIX-002",
    "EC-POSIX-003",
    "EC-POSIX-004",
    "EC-POSIX-005",
    "EC-GHA-001",
    "EC-GHA-003",
    "EC-GHA-004",
    "EC-GHA-012",
    "EC-GHA-014",
    "EC-K8S-001",
    "EC-K8S-004",
    "EC-K8S-010",
    "EC-K8S-021",
    "EC-K8S-042",
    "EC-QZ-001",
    "EC-QZ-007",
    "EC-QZ-033",
    "EC-QZ-041",
    "EC-QZ-070",
    "EC-DEC-007",
    "EC-DEC-008",
    "EC-DEC-011",
    "EC-DEC-030",
    "EC-DEC-043",
    "EC-LINT-001",
    "EC-LINT-003",
    "EC-LINT-007",
    "EC-LINT-009",
    "EC-LINT-028",
    "EC-TR-027",
    "EC-TR-028",
    "EC-VIX-042",
    "EC-LINT-036",
    "EC-QZ-071",
];

/// The 10 in-code explain/why cases of the judge set.
const CODE_JUDGE_IDS: &[&str] = &[
    "EC-EXP-001",
    "EC-EXP-002",
    "EC-EXP-006",
    "EC-EXP-007",
    "EC-EXP-008",
    "EC-WHY-001",
    "EC-WHY-002",
    "EC-WHY-004",
    "EC-WHY-007",
    "EC-WHY-008",
];

#[derive(Deserialize)]
struct ParseFile {
    #[serde(default)]
    case: Vec<ParseCase>,
}

#[derive(Deserialize)]
struct ParseCase {
    id: String,
    op: String,
    expr: String,
    dialect: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    expect: ParseExpect,
}

#[derive(Deserialize)]
struct ParseExpect {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    canonical: Option<String>,
}

#[derive(Deserialize)]
struct DecideFile {
    #[serde(default)]
    case: Vec<DecideCase>,
}

#[derive(Deserialize)]
struct DecideCase {
    id: String,
    op: String,
    #[serde(default)]
    expr: Option<String>,
    #[serde(default)]
    dialect: Option<String>,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    #[serde(default)]
    now: Option<String>,
    #[serde(default)]
    left: Option<SideCase>,
    #[serde(default)]
    right: Option<SideCase>,
    expect: DecideExpect,
}

#[derive(Deserialize)]
struct SideCase {
    expr: String,
    dialect: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
}

#[derive(Deserialize)]
struct DecideExpect {
    #[serde(default)]
    exit: Option<i64>,
    #[serde(default)]
    verdict: Option<String>,
    #[serde(default)]
    witness: Option<String>,
    #[serde(default)]
    certified: Option<bool>,
    #[serde(default)]
    never: Option<bool>,
    #[serde(default)]
    evidence_prefix: Option<String>,
}

#[derive(Deserialize)]
struct LintFile {
    #[serde(default)]
    case: Vec<LintCase>,
}

#[derive(Deserialize)]
struct LintCase {
    id: String,
    #[serde(default)]
    expr: Option<String>,
    #[serde(default)]
    dialect: Option<String>,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    #[serde(default)]
    meta: Option<LintMeta>,
    expect: LintExpect,
}

#[derive(Deserialize)]
struct LintMeta {
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    k8s_time_zone: Option<String>,
    #[serde(default)]
    k8s_deadline: Option<i64>,
    #[serde(default)]
    k8s_concurrency_policy: Option<String>,
    #[serde(default)]
    crontab_env: Vec<Vec<String>>,
}

#[derive(Deserialize)]
struct LintExpect {
    rules: Vec<String>,
}

#[derive(Deserialize)]
struct TranslateFile {
    #[serde(default)]
    case: Vec<TranslateCase>,
}

#[derive(Deserialize)]
struct TranslateCase {
    id: String,
    expr: String,
    dialect: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    to: String,
    #[serde(default)]
    to_runtime: Option<String>,
    #[serde(default)]
    to_tz: Option<String>,
    #[serde(default)]
    now: Option<String>,
    expect: TranslateExpect,
}

#[derive(Deserialize)]
struct TranslateExpect {
    ok: bool,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    refusal: Option<String>,
    #[serde(default)]
    witness: Option<String>,
}

#[derive(Serialize)]
struct SelftestAuditDocument {
    pairs: usize,
    agreed: usize,
}

#[derive(Serialize)]
struct SelftestDocument {
    schema: &'static str,
    chronotary: &'static str,
    tzdata: &'static str,
    seed: String,
    cases_run: usize,
    cases_failed: usize,
    differential_checks: usize,
    mismatches: Vec<String>,
    audit: SelftestAuditDocument,
    ok: bool,
}

struct Evaluation {
    cases_run: usize,
    cases_failed: usize,
    differential_checks: usize,
    witness_checks: usize,
    audit_checks: usize,
    audit_agreed: usize,
    total: usize,
    mismatches: Vec<String>,
    ok: bool,
}

/// Run the `selftest` command and return its outcome.
pub(crate) fn run(args: &SelftestArgs, common: &CommonOpts, out: &mut dyn Write) -> Outcome {
    let seed = args.seed.unwrap_or(DEFAULT_SEED);
    let checks = args.checks.unwrap_or(DEFAULT_CHECKS);
    let report = evaluate(seed, checks);
    match common.format {
        Format::Json | Format::Sarif | Format::Github => {
            let document = SelftestDocument {
                schema: "chronotary/selftest/v1",
                chronotary: chronotary_core::VERSION,
                tzdata: jiff_tzdb::VERSION,
                seed: format!("0x{seed:X}"),
                cases_run: report.cases_run,
                cases_failed: report.cases_failed,
                differential_checks: report.differential_checks,
                mismatches: report.mismatches.clone(),
                audit: SelftestAuditDocument {
                    pairs: report.audit_checks,
                    agreed: report.audit_agreed,
                },
                ok: report.ok,
            };
            if let Ok(text) = serde_json::to_string(&document) {
                let _ = writeln!(out, "{text}");
            }
        }
        Format::Text => write_text(out, seed, checks, &report),
    }
    let hostile_ok = if args.hostile && matches!(common.format, Format::Text) {
        run_hostile(out)
    } else {
        true
    };
    if report.ok && hostile_ok {
        Outcome::ok()
    } else {
        Outcome::of(chronotary_core::ExitClass::InternalMismatch)
    }
}

fn evaluate(seed: u64, checks: usize) -> Evaluation {
    let (cases_run, cases_mismatches) = run_cases();
    let cases_failed = usize::from(!cases_mismatches.is_empty()) * cases_run;
    let mut mismatches = Vec::new();
    let mut differential_checks = 0usize;
    let mut groups_ok = true;
    if !cases_mismatches.is_empty() {
        mismatches = cases_mismatches;
        groups_ok = false;
    }
    if groups_ok {
        let (ran, diff_mismatches) = differential(seed, checks);
        differential_checks = ran;
        if !diff_mismatches.is_empty() {
            mismatches = diff_mismatches;
            groups_ok = false;
        }
    }
    let (witness_checks, witness_mismatches) = if groups_ok {
        witnesses(seed)
    } else {
        (0, Vec::new())
    };
    if !witness_mismatches.is_empty() {
        mismatches = witness_mismatches;
        groups_ok = false;
    }
    let (audit_checks, audit_agreed, audit_mismatches) = if groups_ok {
        audit_group()
    } else {
        (0, 0, Vec::new())
    };
    if !audit_mismatches.is_empty() {
        mismatches = audit_mismatches;
        groups_ok = false;
    }
    let total = cases_run
        .saturating_add(differential_checks)
        .saturating_add(witness_checks)
        .saturating_add(audit_checks);
    Evaluation {
        cases_run,
        cases_failed,
        differential_checks,
        witness_checks,
        audit_checks,
        audit_agreed,
        total,
        mismatches,
        ok: groups_ok,
    }
}

fn audit_group() -> (usize, usize, Vec<String>) {
    match parse_now(None) {
        Ok(now) => {
            let group = run_audit_group(now);
            (group.pairs, group.agreed, group.mismatches)
        }
        Err(message) => (0, 0, vec![format!("audit setup: {message}")]),
    }
}

fn write_text(out: &mut dyn Write, seed: u64, checks: usize, report: &Evaluation) {
    let _ = writeln!(
        out,
        "chronotary {}; tzdata {} (jiff-tzdb) = {} (tzdb_data)",
        chronotary_core::VERSION,
        jiff_tzdb::VERSION,
        tzdb_data::VERSION
    );
    if report.ok {
        let _ = writeln!(
            out,
            "cases:        {}/{} ok",
            report.cases_run, report.cases_run
        );
        let _ = writeln!(
            out,
            "differential: {}/{} agree (seed 0x{seed:X})",
            report.differential_checks, report.differential_checks
        );
        let _ = writeln!(
            out,
            "witnesses:    {}/{} certified",
            report.witness_checks, report.witness_checks
        );
        let _ = writeln!(
            out,
            "audit:        {}/{} agree (146097 days each)",
            report.audit_agreed, report.audit_checks
        );
        let _ = writeln!(out, "selftest: OK ({} checks)", report.total);
    } else {
        for mismatch in &report.mismatches {
            let _ = writeln!(out, "  {mismatch}");
        }
        let _ = writeln!(
            out,
            "selftest: FAILED (cases {}/{}, differential {}/{}, audit {}/{})",
            report.cases_failed,
            report.cases_run,
            report.differential_checks,
            checks,
            report.audit_agreed,
            report.audit_checks
        );
    }
}

struct CaseTally {
    wanted: BTreeSet<&'static str>,
    seen: BTreeSet<String>,
    run: usize,
    mismatches: Vec<String>,
}

impl CaseTally {
    fn new() -> Self {
        Self {
            wanted: FIXTURE_JUDGE_IDS.iter().copied().collect(),
            seen: BTreeSet::new(),
            run: 0,
            mismatches: Vec::new(),
        }
    }

    fn record(&mut self, id: &str, result: Result<(), String>) {
        if self.wanted.contains(id) && self.seen.insert(id.to_string()) {
            self.run += 1;
            if let Err(message) = result {
                self.mismatches.push(format!("{id}: {message}"));
            }
        }
    }

    fn add_error(&mut self, message: String) {
        self.mismatches.push(message);
    }

    fn finish_fixtures(&mut self) {
        for id in FIXTURE_JUDGE_IDS {
            if !self.seen.contains(*id) {
                self.run += 1;
                self.mismatches.push(format!("{id}: fixture row not found"));
            }
        }
    }

    fn run_code_cases(&mut self) {
        for id in CODE_JUDGE_IDS {
            self.run += 1;
            if let Err(message) = check_code_case(id) {
                self.mismatches.push(format!("{id}: {message}"));
            }
        }
    }
}

fn run_cases() -> (usize, Vec<String>) {
    let mut tally = CaseTally::new();
    parse_cases(&mut tally);
    decide_cases(&mut tally);
    lint_cases(&mut tally);
    translate_cases(&mut tally);
    tally.finish_fixtures();
    tally.run_code_cases();
    (tally.run, tally.mismatches)
}

fn parse_cases(tally: &mut CaseTally) {
    let parse_files = [
        (PARSE_FIXTURES, "parse.toml"),
        (QUARTZ_FIXTURES, "quartz.toml"),
    ];
    for (text, name) in parse_files {
        match toml::from_str::<ParseFile>(text) {
            Ok(file) => {
                for case in &file.case {
                    if case.op == "parse" {
                        tally.record(&case.id, check_parse_case(case));
                    }
                }
            }
            Err(error) => tally.add_error(format!("{name}: {error}")),
        }
    }
}

fn decide_cases(tally: &mut CaseTally) {
    match toml::from_str::<DecideFile>(DECIDE_FIXTURES) {
        Ok(file) => {
            for case in &file.case {
                tally.record(&case.id, check_decide_case(case));
            }
        }
        Err(error) => tally.add_error(format!("decide.toml: {error}")),
    }
}

fn lint_cases(tally: &mut CaseTally) {
    match toml::from_str::<LintFile>(LINT_FIXTURES) {
        Ok(file) => {
            for case in &file.case {
                if case.expr.is_none() || case.dialect.is_none() {
                    // Multi-schedule peer fixtures (CP013) are scanner cases, not
                    // single-expression selftest cases.
                    continue;
                }
                tally.record(&case.id, check_lint_case(case));
            }
        }
        Err(error) => tally.add_error(format!("lint.toml: {error}")),
    }
}

fn translate_cases(tally: &mut CaseTally) {
    match toml::from_str::<TranslateFile>(TRANSLATE_FIXTURES) {
        Ok(file) => {
            for case in &file.case {
                tally.record(&case.id, check_translate_case(case));
            }
        }
        Err(error) => tally.add_error(format!("translate.toml: {error}")),
    }
}

fn resolve_parse(dialect: &str, runtime: Option<&str>) -> Result<(Dialect, Runtime), String> {
    let dialect = DialectArg::from_str(dialect, true)
        .map_err(|error| format!("bad dialect {dialect:?}: {error}"))?;
    let runtime_arg = match runtime {
        Some(text) => Some(
            RuntimeArg::from_str(text, true)
                .map_err(|error| format!("bad runtime {text:?}: {error}"))?,
        ),
        None => None,
    };
    let (core_dialect, alias) = dialect.resolve();
    let core_runtime = runtime_arg
        .map(RuntimeArg::runtime)
        .or(alias)
        .unwrap_or_else(|| core_dialect.default_runtime());
    Ok((core_dialect, core_runtime))
}

fn parse_now(text: Option<&str>) -> Result<Timestamp, String> {
    text.unwrap_or(DEMO_NOW)
        .parse::<Timestamp>()
        .map_err(|error| format!("clock {text:?}: {error}"))
}

fn parse_zone(text: Option<&str>) -> Result<Option<chronotary_core::ZoneSpec>, String> {
    match text {
        Some(name) => crate::instant::parse_zone(name)
            .map(Some)
            .map_err(|diagnostics| diagnostics.to_string()),
        None => Ok(None),
    }
}

fn check_parse_case(case: &ParseCase) -> Result<(), String> {
    let (dialect, runtime) = resolve_parse(&case.dialect, case.runtime.as_deref())?;
    // Parse rows include refusals of zone shapes such as `Local`; hand the zone
    // text to the parser untouched so it reports its own code.
    let zone = case
        .tz
        .as_ref()
        .map(|name| chronotary_core::ZoneSpec::Iana(name.clone()));
    let result = parse(
        &case.expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    );
    match (result, case.expect.ok) {
        (Ok(schedule), true) => {
            if let Some(expected) = &case.expect.canonical {
                let actual = chronotary_core::to_dialect_text(&schedule, schedule.dialect)
                    .map_err(|error| format!("render failed: {error:?}"))?;
                if &actual != expected {
                    return Err(format!("canonical expected {expected:?} got {actual:?}"));
                }
            }
            Ok(())
        }
        (Err(diagnostics), false) => {
            let actual = diagnostics
                .0
                .first()
                .map_or("<none>", |diagnostic| diagnostic.code.as_str());
            if Some(actual) != case.expect.code.as_deref() {
                return Err(format!("code expected {:?} got {actual}", case.expect.code));
            }
            Ok(())
        }
        (Ok(_), false) => Err(format!(
            "expected {} got ok",
            case.expect.code.as_deref().unwrap_or("<none>")
        )),
        (Err(diagnostics), true) => Err(format!(
            "expected ok got {:?}",
            diagnostics
                .0
                .first()
                .map(|diagnostic| diagnostic.code.as_str())
        )),
    }
}

fn side_from_case(side: &SideCase) -> Result<SideReq, String> {
    let dialect = DialectArg::from_str(&side.dialect, true)
        .map_err(|error| format!("bad dialect {:?}: {error}", side.dialect))?;
    let runtime = match side.runtime.as_deref() {
        Some(text) => Some(
            RuntimeArg::from_str(text, true)
                .map_err(|error| format!("bad runtime {text:?}: {error}"))?,
        ),
        None => None,
    };
    Ok(crate::commands::side_request(
        &side.expr,
        dialect,
        runtime,
        side.tz.as_deref(),
        None,
    ))
}

fn check_decide_case(case: &DecideCase) -> Result<(), String> {
    let now = parse_now(case.now.as_deref())?;
    match case.op.as_str() {
        "eq" => check_eq_case(case, now),
        "never" => check_never_case(case, now),
        other => Err(format!("unknown decide op {other}")),
    }
}

fn check_eq_case(case: &DecideCase, now: Timestamp) -> Result<(), String> {
    let left = case
        .left
        .as_ref()
        .ok_or_else(|| "eq row has no left side".to_string())?;
    let right = case
        .right
        .as_ref()
        .ok_or_else(|| "eq row has no right side".to_string())?;
    let question = PairQuestion {
        op: Question::Eq,
        left: side_from_case(left)?,
        right: Some(side_from_case(right)?),
        anchor: None,
        audit: false,
        strict: false,
    };
    let outcome = decide(&question, now, true).map_err(|diagnostics| diagnostics.to_string())?;
    let expected_equal = case.expect.verdict.as_deref() == Some("equal");
    if outcome.result != expected_equal {
        return Err(format!(
            "verdict expected {:?} got result {}",
            case.expect.verdict, outcome.result
        ));
    }
    if let Some(exit) = case.expect.exit {
        let actual = i64::from(!outcome.result);
        if actual != exit {
            return Err(format!("exit expected {exit} got {actual}"));
        }
    }
    if let Some(expected) = &case.expect.evidence_prefix
        && !outcome.evidence.text().starts_with(expected)
    {
        return Err(format!(
            "evidence expected prefix {expected:?} got {:?}",
            outcome.evidence.text()
        ));
    }
    check_witness(
        case.expect.witness.as_deref(),
        case.expect.certified,
        &outcome,
    )
}

fn check_witness(
    expected: Option<&str>,
    certified: Option<bool>,
    outcome: &chronotary_engine::DecideOut,
) -> Result<(), String> {
    match (expected, &outcome.witness) {
        (None, None) => Ok(()),
        (None, Some(witness)) => Err(format!("witness expected none got {}", witness.instant)),
        (Some(expected), None) => Err(format!("witness expected {expected} got none")),
        (Some(expected), Some(witness)) => {
            if witness.instant.to_string() != expected {
                return Err(format!(
                    "witness expected {expected} got {}",
                    witness.instant
                ));
            }
            if certified == Some(true) && witness.certified_by.is_none() {
                return Err("witness is not certified".to_string());
            }
            Ok(())
        }
    }
}

fn check_never_case(case: &DecideCase, now: Timestamp) -> Result<(), String> {
    let expr = case
        .expr
        .as_deref()
        .ok_or_else(|| "never row has no expr".to_string())?;
    let dialect = case
        .dialect
        .as_deref()
        .ok_or_else(|| "never row has no dialect".to_string())?;
    let dialect =
        DialectArg::from_str(dialect, true).map_err(|error| format!("bad dialect: {error}"))?;
    let runtime = match case.runtime.as_deref() {
        Some(text) => Some(
            RuntimeArg::from_str(text, true)
                .map_err(|error| format!("bad runtime {text:?}: {error}"))?,
        ),
        None => None,
    };
    let question = PairQuestion {
        op: Question::Never,
        left: crate::commands::side_request(expr, dialect, runtime, case.tz.as_deref(), None),
        right: None,
        anchor: None,
        audit: false,
        strict: false,
    };
    let outcome = decide(&question, now, true).map_err(|diagnostics| diagnostics.to_string())?;
    let expected = case.expect.never.unwrap_or(false);
    if outcome.result != expected {
        return Err(format!("never expected {expected} got {}", outcome.result));
    }
    Ok(())
}

fn build_meta(meta: Option<&LintMeta>) -> SourceMeta {
    let Some(meta) = meta else {
        return SourceMeta::default();
    };
    let kind = match meta.kind.as_deref() {
        Some("k8s-cron-job") => SourceKind::K8sCronJob,
        Some("crontab") => SourceKind::Crontab,
        Some("cron-d") => SourceKind::CronD,
        _ => SourceKind::Expression,
    };
    let crontab_env = meta
        .crontab_env
        .iter()
        .filter_map(|pair| match pair.as_slice() {
            [name, value] => Some((name.clone(), value.clone())),
            _ => None,
        })
        .collect();
    SourceMeta {
        kind,
        k8s_time_zone: meta.k8s_time_zone.clone(),
        k8s_deadline: meta.k8s_deadline,
        k8s_concurrency_policy: meta.k8s_concurrency_policy.clone(),
        crontab_env,
        ..SourceMeta::default()
    }
}

fn check_lint_case(case: &LintCase) -> Result<(), String> {
    let expr = case
        .expr
        .as_deref()
        .ok_or_else(|| format!("{} has no expr", case.id))?;
    let dialect_text = case
        .dialect
        .as_deref()
        .ok_or_else(|| format!("{} has no dialect", case.id))?;
    let (dialect, runtime) = resolve_parse(dialect_text, case.runtime.as_deref())?;
    let zone = parse_zone(case.tz.as_deref())?;
    let schedule = parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .map_err(|diagnostics| format!("parse: {diagnostics}"))?;
    let meta = build_meta(case.meta.as_ref());
    let now = parse_now(None)?;
    let mut cx = LintCtx::for_schedule(&schedule, None, now, &meta)
        .map_err(|diagnostics| format!("lint context: {diagnostics}"))?;
    let findings =
        lint(&schedule, &mut cx).map_err(|diagnostics| format!("lint: {diagnostics}"))?;
    let mut actual = findings
        .iter()
        .map(|finding| finding.rule.to_string())
        .collect::<Vec<_>>();
    actual.sort();
    let mut expected = case.expect.rules.clone();
    expected.sort();
    if actual != expected {
        return Err(format!("rules expected {expected:?} got {actual:?}"));
    }
    Ok(())
}

fn check_translate_case(case: &TranslateCase) -> Result<(), String> {
    let (dialect, runtime) = resolve_parse(&case.dialect, case.runtime.as_deref())?;
    let zone = parse_zone(case.tz.as_deref())?;
    let source = parse(
        &case.expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .map_err(|diagnostics| format!("source parse: {diagnostics}"))?;
    let (to_dialect, to_runtime) = resolve_parse(&case.to, case.to_runtime.as_deref())?;
    let to_zone = parse_zone(case.to_tz.as_deref())?;
    let now = parse_now(case.now.as_deref())?;
    let oracle = OracleCertifier;
    let ctx = DecideCtx {
        from: now,
        certifier: Some(&oracle),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let outcome = translate(
        &source,
        to_dialect,
        Some(to_runtime),
        to_zone.as_ref(),
        &ctx,
    )
    .map_err(|diagnostics| format!("translate: {diagnostics}"))?;
    check_translate_outcome(&case.expect, outcome)
}

fn check_translate_outcome(
    expect: &TranslateExpect,
    outcome: TranslateOutcome,
) -> Result<(), String> {
    match (expect.ok, outcome) {
        (true, TranslateOutcome::Translated { text, .. }) => {
            if expect.text.as_deref() != Some(text.as_str()) {
                return Err(format!("text expected {:?} got {text:?}", expect.text));
            }
            Ok(())
        }
        (false, TranslateOutcome::Refused { reason, witness }) => {
            if expect.refusal.as_deref() == Some("no_line")
                && !matches!(reason, RefusalReason::NoLine(_))
            {
                return Err(format!("refusal expected no_line got {reason:?}"));
            }
            if let Some(expected) = &expect.witness {
                let actual = witness.map(|item| item.instant.to_string());
                if actual.as_deref() != Some(expected.as_str()) {
                    return Err(format!(
                        "refusal witness expected {expected:?} got {actual:?}"
                    ));
                }
            }
            Ok(())
        }
        (wanted, outcome) => Err(format!(
            "translation ok={wanted} expected a different outcome: {outcome:?}"
        )),
    }
}

fn check_code_case(id: &str) -> Result<(), String> {
    match id {
        "EC-EXP-001" => exp_001(),
        "EC-EXP-002" => exp_002(),
        "EC-EXP-006" => exp_006(),
        "EC-EXP-007" => exp_007(),
        "EC-EXP-008" => exp_008(),
        "EC-WHY-001" => why_001(),
        "EC-WHY-002" => why_002(),
        "EC-WHY-004" => why_004(),
        "EC-WHY-007" => why_007(),
        "EC-WHY-008" => why_008(),
        other => Err(format!("unknown code judge case {other}")),
    }
}

fn explain_schedule(
    expr: &str,
    dialect: DialectArg,
    runtime: Option<RuntimeArg>,
    tz: Option<&str>,
) -> Result<chronotary_core::Explanation, String> {
    let schedule = crate::commands::parse_subject(expr, dialect, runtime, tz)
        .map_err(|diagnostics| format!("parse: {diagnostics}"))?;
    let now = parse_now(None)?;
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .map_err(|diagnostics| format!("context: {diagnostics}"))?;
    explain(&schedule, &ctx, now, 5).map_err(|diagnostics| format!("explain: {diagnostics}"))
}

fn why_schedule(
    expr: &str,
    dialect: DialectArg,
    runtime: Option<RuntimeArg>,
    tz: Option<&str>,
    at: &str,
) -> Result<chronotary_core::WhyTrace, String> {
    let schedule = crate::commands::parse_subject(expr, dialect, runtime, tz)
        .map_err(|diagnostics| format!("parse: {diagnostics}"))?;
    let at = at.parse::<Timestamp>().map_err(|error| error.to_string())?;
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        .map_err(|diagnostics| format!("context: {diagnostics}"))?;
    why(&schedule, at, &ctx).map_err(|diagnostics| format!("why: {diagnostics}"))
}

fn exp_001() -> Result<(), String> {
    let result = explain_schedule(
        "*/15 9-17 * * 1-5",
        DialectArg::Vixie,
        Some(RuntimeArg::Cronie),
        None,
    )?;
    for needle in [
        "every 15 minutes",
        "from 09:00 to 17:45",
        "Monday to Friday",
    ] {
        if !result.sentence.contains(needle) {
            return Err(format!("sentence lacks {needle:?}: {}", result.sentence));
        }
    }
    Ok(())
}

fn exp_002() -> Result<(), String> {
    let result = explain_schedule("0 0 1-31 * 1", DialectArg::Vixie, None, None)?;
    if !result
        .traps
        .iter()
        .any(|finding| finding.rule == chronotary_core::LintId::CP003)
    {
        return Err("CP003 trap missing".to_string());
    }
    let text = format!("{}\n{}", result.sentence, result.notes.join("\n"));
    for needle in ["0 0 * * 1", "Mondays"] {
        if !text.contains(needle) {
            return Err(format!("explanation lacks {needle:?}: {text}"));
        }
    }
    Ok(())
}

fn exp_006() -> Result<(), String> {
    let result = explain_schedule("0 0 31 * *", DialectArg::Vixie, None, None)?;
    let trap = result
        .traps
        .iter()
        .find(|finding| finding.rule == chronotary_core::LintId::CP011)
        .ok_or_else(|| "CP011 trap missing".to_string())?;
    if !trap
        .message
        .contains("skips months with fewer than 31 days (Feb, Apr, Jun, Sep, Nov)")
    {
        return Err(format!("CP011 message: {}", trap.message));
    }
    Ok(())
}

fn exp_007() -> Result<(), String> {
    let result = explain_schedule(
        "@hourly",
        DialectArg::Vixie,
        Some(RuntimeArg::Cronie),
        Some("America/New_York"),
    )?;
    if !result.sentence.contains("every hour at :00") {
        return Err(format!("sentence: {}", result.sentence));
    }
    if !result
        .notes
        .iter()
        .any(|note| note.contains("wildcard job for DST (both passes at fall-back)"))
    {
        return Err(format!("notes: {:?}", result.notes));
    }
    Ok(())
}

fn exp_008() -> Result<(), String> {
    let result = explain_schedule("0 9 * 1,4,7,10 *", DialectArg::Vixie, None, None)?;
    if !result
        .sentence
        .contains("in January, April, July and October")
    {
        return Err(format!("sentence: {}", result.sentence));
    }
    Ok(())
}

fn dst_text(trace: &chronotary_core::WhyTrace) -> String {
    trace
        .steps
        .iter()
        .filter_map(|step| match step {
            WhyStep::Dst { effect, .. } => Some(effect.as_str()),
            WhyStep::FieldOk { .. }
            | WhyStep::FieldRejected { .. }
            | WhyStep::DayRule { .. }
            | WhyStep::YearOutOfSpan { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn why_001() -> Result<(), String> {
    let trace = why_schedule(
        "30 2 * * *",
        DialectArg::K8s,
        Some(RuntimeArg::K8s),
        Some("America/New_York"),
        "2027-03-14T07:30:00Z",
    )?;
    if trace.fired {
        return Err("k8s gap instant must not fire".to_string());
    }
    let effect = dst_text(&trace);
    if !effect.contains("does not exist on 2027-03-14") {
        return Err(format!("DST effect: {effect}"));
    }
    Ok(())
}

fn why_002() -> Result<(), String> {
    let trace = why_schedule(
        "30 1 * * *",
        DialectArg::Vixie,
        Some(RuntimeArg::Cronie),
        Some("America/New_York"),
        "2027-11-07T06:30:00Z",
    )?;
    if trace.fired {
        return Err("cronie fixed fold job must not fire on the second pass".to_string());
    }
    let effect = dst_text(&trace);
    for needle in ["happens twice on 2027-11-07", "First only for a fixed job"] {
        if !effect.contains(needle) {
            return Err(format!("DST effect lacks {needle:?}: {effect}"));
        }
    }
    Ok(())
}

fn why_004() -> Result<(), String> {
    let trace = why_schedule(
        "30 1 * * *",
        DialectArg::Gha,
        Some(RuntimeArg::Gha),
        Some("America/New_York"),
        "2027-11-07T06:30:00Z",
    )?;
    let effect = dst_text(&trace);
    if !effect.contains("runtime-dependent: GitHub does not document fall-back") {
        return Err(format!("DST effect: {effect}"));
    }
    Ok(())
}

fn why_007() -> Result<(), String> {
    let trace = why_schedule(
        "30 * * * *",
        DialectArg::Vixie,
        Some(RuntimeArg::Cronie),
        Some("America/New_York"),
        "2027-11-07T06:30:00Z",
    )?;
    if !trace.fired {
        return Err("cronie wildcard job must fire on both fold passes".to_string());
    }
    let effect = dst_text(&trace);
    if !effect.contains("both passes") {
        return Err(format!("DST effect: {effect}"));
    }
    Ok(())
}

fn why_008() -> Result<(), String> {
    let trace = why_schedule(
        "0 0 30 2 *",
        DialectArg::Vixie,
        Some(RuntimeArg::Cronie),
        None,
        "2027-01-01T00:00:00Z",
    )?;
    if trace.fired || trace.prev.is_some() || trace.next.is_some() {
        return Err("never-firing trace has neighbours".to_string());
    }
    if !trace.steps.iter().any(|step| {
        matches!(
            step,
            WhyStep::FieldRejected {
                field: Field::DayOfMonth,
                value: 1,
                ..
            }
        )
    }) {
        return Err("day-of-month step missing".to_string());
    }
    Ok(())
}

struct DiffCase {
    expr: &'static str,
    schedule: Schedule,
    ctx: EvalCtx<'static>,
    oracle: OracleSchedule,
    zone: OZone,
    row: &'static str,
}

fn diff_cases() -> Result<Vec<DiffCase>, String> {
    let specs: &[(
        &'static str,
        Dialect,
        Runtime,
        Option<&'static str>,
        &'static str,
    )] = &[
        ("* * * * *", Dialect::Vixie, Runtime::Cronie, None, "utc"),
        ("* * * * *", Dialect::Posix, Runtime::Posix, None, "utc"),
        ("* * * * *", Dialect::K8s, Runtime::K8s, None, "utc"),
        ("* * * * *", Dialect::Gha, Runtime::Gha, None, "utc"),
        ("0 * * * * ?", Dialect::Quartz, Runtime::Quartz, None, "utc"),
        (
            "* * * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some("America/New_York"),
            "cronie.sys",
        ),
    ];
    let mut cases = Vec::new();
    for &(expr, dialect, runtime, zone_name, row) in specs {
        let zone = zone_name.map(|name| chronotary_core::ZoneSpec::Iana(name.to_string()));
        let schedule = parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone,
                limits: Limits::default(),
            },
        )
        .map_err(|diagnostics| format!("differential parse {expr:?}: {diagnostics}"))?;
        let oracle = to_oracle(&schedule)
            .map_err(|error| format!("differential bridge {expr:?}: {error:?}"))?;
        let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .map_err(|diagnostics| format!("differential context {expr:?}: {diagnostics}"))?;
        let zone = match zone_name {
            Some(name) => OZone::Iana(name.to_string()),
            None => OZone::Utc,
        };
        cases.push(DiffCase {
            expr,
            schedule,
            ctx,
            oracle,
            zone,
            row,
        });
    }
    Ok(cases)
}

fn differential(seed: u64, checks: usize) -> (usize, Vec<String>) {
    let cases = match diff_cases() {
        Ok(cases) => cases,
        Err(error) => return (checks, vec![format!("differential setup: {error}")]),
    };
    let base = demo_now_seconds();
    let mut targets = collect_targets(cases.len(), seed, checks, base);
    let mut mismatches = Vec::new();
    let mut ran = 0usize;
    for (case_index, case) in cases.iter().enumerate() {
        let Some(list) = targets.get_mut(case_index) else {
            continue;
        };
        if list.is_empty() {
            continue;
        }
        ran += compare_case(case, list, &mut mismatches);
    }
    (ran, mismatches)
}

fn collect_targets(
    case_count: usize,
    seed: u64,
    checks: usize,
    base: i64,
) -> Vec<Vec<(usize, i64)>> {
    let mut state = seed;
    let mut targets = vec![Vec::<(usize, i64)>::new(); case_count];
    for index in 0..checks {
        let case_index =
            usize::try_from(splitmix(&mut state) % u64::try_from(case_count).unwrap_or(1))
                .unwrap_or(0)
                .min(case_count.saturating_sub(1));
        let offset = i64::try_from(splitmix(&mut state) % 604_800).unwrap_or(0);
        if let Some(list) = targets.get_mut(case_index) {
            list.push((index, base.saturating_add(offset)));
        }
    }
    targets
}

fn compare_case(case: &DiffCase, list: &mut [(usize, i64)], mismatches: &mut Vec<String>) -> usize {
    list.sort_by_key(|(_, from)| *from);
    let first_from = list.first().map_or(0, |(_, from)| *from);
    let start = match Timestamp::from_second(first_from.saturating_add(1)) {
        Ok(start) => start,
        Err(error) => {
            mismatches.push(format!("differential iterator start: {error}"));
            return 0;
        }
    };
    let mut iterator = match chronotary_core::iter(&case.schedule, start, &case.ctx) {
        Ok(iterator) => iterator,
        Err(diagnostics) => {
            mismatches.push(format!("differential iterator: {diagnostics}"));
            return 0;
        }
    };
    let mut current: Option<i64> = None;
    let mut ran = 0usize;
    for &(index, from) in list.iter() {
        ran += 1;
        while current.is_none_or(|value| value <= from) {
            if let Some(occurrence) = iterator.next() {
                current = Some(occurrence.instant.as_second());
            } else {
                current = None;
                break;
            }
        }
        let core_first = current.filter(|value| *value > from);
        let oracle_first = match oracle_first(case, from) {
            Ok(value) => value,
            Err(message) => {
                mismatches.push(format!(
                    "differential {index} {:?} at {from}: {message}",
                    case.expr
                ));
                continue;
            }
        };
        if core_first != oracle_first {
            mismatches.push(format!(
                "differential {index} {:?} at {from}: core first {core_first:?}, oracle first {oracle_first:?}",
                case.expr
            ));
        }
    }
    ran
}

fn oracle_first(case: &DiffCase, from: i64) -> Result<Option<i64>, String> {
    let end = from
        .saturating_add(DIFFERENTIAL_WINDOW_SECONDS)
        .saturating_add(1);
    Ok(fire_set(
        &case.oracle,
        &case.zone,
        case.row,
        from.saturating_add(1),
        end,
    )
    .map_err(|error| format!("oracle fire_set: {error:?}"))?
    .into_iter()
    .next())
}

fn demo_now_seconds() -> i64 {
    DEMO_NOW
        .parse::<Timestamp>()
        .map_or(0, Timestamp::as_second)
}

fn witnesses(seed: u64) -> (usize, Vec<String>) {
    let base = demo_now_seconds();
    let mut state = seed ^ 0xA5A5_5A5A_1234_5678;
    let mut mismatches = Vec::new();
    for index in 0..WITNESS_COUNT {
        if let Err(message) = witness_check(&mut state, base, index) {
            mismatches.push(format!("witness {index}: {message}"));
        }
    }
    (WITNESS_COUNT, mismatches)
}

fn witness_check(state: &mut u64, base: i64, index: usize) -> Result<(), String> {
    let oracle = OracleCertifier;
    let minute_a = u8::try_from(splitmix(state) % 60).unwrap_or(0);
    let hour = u8::try_from(splitmix(state) % 24).unwrap_or(0);
    let shift = u8::try_from(splitmix(state) % 59).unwrap_or(0);
    let minute_b = minute_a.wrapping_add(1).wrapping_add(shift) % 60;
    let expr_a = format!("{minute_a} {hour} * * *");
    let expr_b = format!("{minute_b} {hour} * * *");
    let left = crate::commands::parse_subject(&expr_a, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("left parse: {diagnostics}"))?;
    let right = crate::commands::parse_subject(&expr_b, DialectArg::Vixie, None, None)
        .map_err(|diagnostics| format!("right parse: {diagnostics}"))?;
    let offset = i64::try_from(splitmix(state) % 2_592_000).unwrap_or(0);
    let from =
        Timestamp::from_second(base.saturating_add(offset)).map_err(|error| error.to_string())?;
    let ctx = DecideCtx {
        from,
        certifier: Some(&oracle),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict = decide_eq(&left, &right, &ctx)
        .map_err(|diagnostics| format!("decision {index}: {diagnostics}"))?;
    if verdict.equal {
        return Err("expected a different pair".to_string());
    }
    let witness = verdict
        .witness
        .ok_or_else(|| "no witness for a different pair".to_string())?;
    if !matches!(witness.certified, Certification::Certified { .. }) {
        return Err("witness was not certified".to_string());
    }
    Ok(())
}

fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

// --- selftest --hostile: run the committed hostile fixture rows in-process ---

#[derive(Deserialize)]
struct HostileFile {
    #[serde(default)]
    case: Vec<HostileRow>,
}

#[derive(Deserialize)]
struct HostileRow {
    id: String,
    class: String,
    args: Vec<String>,
    #[serde(default)]
    setup: Option<String>,
    #[serde(default)]
    library: bool,
    expect: HostileExpect,
}

#[derive(Deserialize)]
struct HostileExpect {
    exit: i64,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    caret_col: Option<u32>,
    #[serde(default)]
    contains: Vec<String>,
}

const HOSTILE_FIXTURES: &str = include_str!("../../../fixtures/edge/hostile.toml");

fn hostile_printable(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .all(|b| *b == b'\n' || (0x20..=0x7e).contains(b))
}

fn hostile_write_tree(dir: &std::path::Path, files: &[(&str, &[u8])]) {
    for (name, content) in files {
        let path = dir.join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, content);
    }
}

fn hostile_dir_link(target: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).is_ok()
    }
    #[cfg(windows)]
    {
        if std::os::windows::fs::symlink_dir(target, link).is_ok() {
            return true;
        }
        std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .is_ok_and(|out| out.status.success())
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        false
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the selftest setup mirrors the committed hostile fixture rows used by hostile.rs"
)]
fn hostile_setup(name: &str, dir: &std::path::Path, row_id: &str) -> Vec<(String, String)> {
    let mut replacements = Vec::new();
    match name {
        "stars_10kb" => replacements.push(("*".repeat(10_240), "<STARS_10KB>".to_owned())),
        "list_300" => replacements.push((vec!["0"; 300].join(","), "<LIST_300>".to_owned())),
        "eq_256" => replacements.push((vec!["0"; 256].join(","), "<LIST256>".to_owned())),
        "scan_billion" => {
            let mut yaml = String::from("a0: &a0 [x, x, x, x, x, x, x, x, x]\n");
            for level in 1..=9 {
                let _ = writeln!(
                    yaml,
                    "a{level}: &a{level} [*a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}, *a{}]",
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1,
                    level - 1
                );
            }
            yaml.push_str("on: *a9\n");
            hostile_write_tree(dir, &[(".github/workflows/bomb.yml", yaml.as_bytes())]);
        }
        "scan_symlink_system" => {
            let target = if cfg!(windows) {
                std::path::Path::new("C:\\Windows")
            } else {
                std::path::Path::new("/etc")
            };
            let _ = hostile_dir_link(target, &dir.join("system-link"));
        }
        "scan_symlink_loop" => {
            let _ = std::fs::create_dir_all(dir.join("a"));
            let _ = hostile_dir_link(&dir.join("a"), &dir.join("a/loop"));
        }
        "scan_100mb" => {
            if let Ok(file) = std::fs::File::create(dir.join("big.yml")) {
                let _ = file.set_len(100 * 1024 * 1024);
            }
        }
        "scan_binary_yml" => {
            hostile_write_tree(
                dir,
                &[("binary.yml", &[0u8, 1, 2, 3, 0x1b, 0xff, 0xfe, 0, 9])],
            );
        }
        "scan_unquoted" => hostile_write_tree(
            dir,
            &[(
                ".github/workflows/unquoted.yml",
                b"on:\n  schedule:\n    - cron: * * * * *\n",
            )],
        ),
        "scan_on_true" => hostile_write_tree(
            dir,
            &[(
                ".github/workflows/on.yml",
                b"true:\n  schedule:\n    - cron: '7 5 * * *'\n",
            )],
        ),
        "scan_bom_crlf" => {
            hostile_write_tree(
                dir,
                &[("user.crontab", b"\xef\xbb\xbf0 7 * * * /bin/job\r\n")],
            );
        }
        "scan_missing" => {}
        "scan_20000" => {
            let _ = std::fs::create_dir_all(dir);
            for index in 0..10_001 {
                let _ = std::fs::write(dir.join(format!("f{index:05}.txt")), b"x");
            }
        }
        "scan_sarif_ansi" | "scan_yaml_ansi" => hostile_write_tree(
            dir,
            &[(
                ".github/workflows/ansi.yml",
                b"on:\n  schedule:\n    - cron: \"\x1b[31m0 9 * * *\"\n",
            )],
        ),
        other => panic!("unknown hostile setup {other} in {row_id}"),
    }
    replacements
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: selftest --hostile checks the same row fields as the hostile integration test"
)]
fn hostile_run(row: &HostileRow) -> Result<(), String> {
    if row.library || row.args.iter().any(|arg| arg == "<LIBRARY_NUL>") {
        let result = chronotary_core::parse(
            "0\0 * * * *",
            &chronotary_core::ParseOptions {
                dialect: chronotary_core::Dialect::Vixie,
                runtime: Some(chronotary_core::Runtime::Cronie),
                zone: None,
                limits: chronotary_core::Limits::default(),
            },
        );
        let code = result
            .err()
            .and_then(|diagnostics| diagnostics.0.first().map(|d| d.code.as_str().to_owned()));
        return if code.as_deref() == row.expect.code.as_deref() {
            Ok(())
        } else {
            Err(format!("expected {:?}, got {code:?}", row.expect.code))
        };
    }
    let temp = std::env::temp_dir().join(format!(
        "chronotary-selftest-hostile-{}-{}",
        std::process::id(),
        row.id
    ));
    let _ = std::fs::remove_dir_all(&temp);
    let _ = std::fs::create_dir_all(&temp);
    let mut replacements = Vec::new();
    if let Some(setup) = &row.setup {
        replacements = hostile_setup(setup, &temp, &row.id);
    }
    let args: Vec<String> = row
        .args
        .iter()
        .map(|arg| {
            let mut value = arg.replace("<TMP>", &temp.to_string_lossy());
            for (replacement, marker) in &replacements {
                value = value.replace(marker, replacement);
            }
            value
        })
        .collect();
    if args.is_empty() {
        return Err("no args".to_owned());
    }
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let output = std::process::Command::new(exe)
        .args(&args)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("NO_COLOR")
        .output()
        .map_err(|error| error.to_string())?;
    let _ = std::fs::remove_dir_all(&temp);
    let status = output.status.code().map(i64::from);
    if status != Some(row.expect.exit) {
        return Err(format!("expected exit {}, got {status:?}", row.expect.exit));
    }
    if !hostile_printable(&output.stdout) || !hostile_printable(&output.stderr) {
        return Err("non-ASCII output byte".to_owned());
    }
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if let Some(code) = &row.expect.code
        && !combined.contains(code)
    {
        return Err(format!("expected code {code}"));
    }
    for needle in &row.expect.contains {
        if !combined.contains(needle) {
            return Err(format!("output lacks {needle:?}"));
        }
    }
    if let Some(expected) = row.expect.caret_col {
        let doc: serde_json::Value =
            serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
        let actual = doc
            .get("error")
            .and_then(|e| e.get("span"))
            .and_then(|s| s.get("col_char"))
            .and_then(serde_json::Value::as_u64);
        if actual != Some(u64::from(expected)) {
            return Err(format!("expected caret_col {expected}, got {actual:?}"));
        }
    }
    Ok(())
}

fn run_hostile(out: &mut dyn Write) -> bool {
    let rows: HostileFile = toml::from_str(HOSTILE_FIXTURES).expect("hostile fixture parses");
    let mut by_class: std::collections::BTreeMap<String, (usize, usize)> =
        std::collections::BTreeMap::new();
    let mut failures = 0usize;
    let mut ran = 0usize;
    for row in &rows.case {
        let result = hostile_run(row);
        let entry = by_class.entry(row.class.clone()).or_default();
        entry.0 += 1;
        if result.is_ok() {
            entry.1 += 1;
        } else {
            failures += 1;
        }
        ran += 1;
        let _ = writeln!(
            out,
            "hostile {} {} expected {}/{} {}",
            row.id,
            row.class,
            row.expect.code.as_deref().unwrap_or("-"),
            row.expect.exit,
            if result.is_ok() { "ok" } else { "FAIL" }
        );
        if let Err(error) = result {
            let _ = writeln!(out, "  {error}");
        }
    }
    for (class, (total, ok)) in &by_class {
        let _ = writeln!(out, "{class} {ok}/{total} ok");
    }
    let ok = failures == 0;
    let _ = writeln!(
        out,
        "hostile: {} ({} rows)",
        if ok { "OK" } else { "FAILED" },
        ran
    );
    ok
}
