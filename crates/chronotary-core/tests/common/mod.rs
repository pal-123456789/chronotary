//! Shared testkit for the edge-case data drivers and the meta-tests.
//!
//! The driver calls the library API only, loads `fixtures/edge/*.toml` with
//! `deny_unknown_fields`, and prints one failure block per failing row.

pub mod sampling;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use chronotary_core::{
    Certification, Certifier, CertifyError, DecideCtx, Dialect, DiffPiece, EvalCtx, Limits,
    LintCtx, Pair, ParseOptions, RefusalReason, Runtime, Schedule, SourceKind, SourceMeta,
    Synthesis, TranslateOutcome, ZoneSpec, count, decide_eq, decide_never, decide_overlap,
    decide_rare, decide_subset, diff, escape_for_display, iter, lint, next, parse, prev, translate,
    why,
};
use chronotary_oracle::fires_at;
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OZone, OracleError};
use jiff::Timestamp;
use proptest::prelude::*;
use serde::Deserialize;

/// One edge fixture row. `deny_unknown_fields` makes the loader strict.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub op: String,
    #[serde(default)]
    pub expr: Option<String>,
    #[serde(default)]
    pub dialect: Option<String>,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub tz: Option<String>,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub n: Option<u32>,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub to_tz: Option<String>,
    #[serde(default)]
    pub left: Option<Side>,
    #[serde(default)]
    pub right: Option<Side>,
    #[serde(default)]
    pub at: Option<String>,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub tree: Option<String>,
    #[serde(default)]
    pub meta: Option<toml::Value>,
    #[serde(default)]
    pub jobs: Option<Vec<Job>>,
    #[serde(default)]
    pub disable: Option<Vec<String>>,
    pub expect: Expect,
    #[serde(default)]
    pub derivation: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
    #[serde(default)]
    pub cites: Option<Vec<String>>,
    #[serde(default)]
    pub revised: Option<String>,
}

/// One side of a two-schedule row.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Side {
    pub expr: String,
    pub dialect: String,
    #[serde(default)]
    pub runtime: Option<String>,
    #[serde(default)]
    pub tz: Option<String>,
}

/// One job of a multi-schedule `lint` row.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    pub expr: String,
    pub dialect: String,
    pub runtime: String,
    #[serde(default)]
    pub tz: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub line: Option<u32>,
}

/// One expected difference piece of a `diff` row.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PieceExpect {
    pub firings_per_400y: u64,
    pub synth: String,
    #[serde(default)]
    pub line: Option<String>,
    #[serde(default)]
    pub dialect: Option<String>,
    #[serde(default)]
    pub scope_contains: Option<String>,
    #[serde(default)]
    pub rect: Option<Vec<String>>,
}

/// The `expect` table of a row, with the keys of every driver op.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    #[serde(default)]
    pub ok: Option<bool>,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub span: Option<[u32; 2]>,
    #[serde(default)]
    pub caret_col: Option<u32>,
    #[serde(default)]
    pub canonical: Option<String>,
    #[serde(default)]
    pub instants: Option<Vec<String>>,
    #[serde(default)]
    pub never: Option<bool>,
    #[serde(default)]
    pub count: Option<u64>,
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(default)]
    pub witness: Option<String>,
    #[serde(default)]
    pub certified: Option<bool>,
    #[serde(default)]
    pub evidence_prefix: Option<String>,
    #[serde(default)]
    pub exit: Option<i64>,
    #[serde(default)]
    pub rules: Option<Vec<String>>,
    #[serde(default)]
    pub companions: Option<Vec<String>>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub refusal: Option<String>,
    #[serde(default)]
    pub per_cycle: Option<u64>,
    #[serde(default)]
    pub longest_gap_days: Option<u32>,
    #[serde(default)]
    pub next: Option<String>,
    #[serde(default)]
    pub fired: Option<bool>,
    #[serde(default)]
    pub prev: Option<String>,
    #[serde(default)]
    pub contains: Option<Vec<String>>,
    #[serde(default)]
    pub left_only: Option<Vec<PieceExpect>>,
    #[serde(default)]
    pub right_only: Option<Vec<PieceExpect>>,
    #[serde(default)]
    pub first: Option<String>,
    #[serde(default)]
    pub warnings: Option<Vec<String>>,
}

/// One row plus the place it came from, for the failure block.
#[derive(Debug, Clone)]
pub struct LocatedCase {
    pub case: Case,
    pub file: PathBuf,
    pub line: Option<usize>,
}

/// The result of one failing row, before the file location is printed.
#[derive(Debug, Clone)]
pub struct CaseFailure {
    pub id: String,
    pub derivation: String,
    pub expected: String,
    pub actual: String,
}

impl CaseFailure {
    fn new(case: &Case, expected: &str, actual: &str) -> Self {
        Self {
            id: case.id.clone(),
            derivation: case.derivation.clone().unwrap_or_default(),
            expected: expected.to_owned(),
            actual: actual.to_owned(),
        }
    }
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

pub fn fixtures_dir() -> PathBuf {
    repo_root().join("fixtures/edge")
}

pub fn zone(name: &str) -> ZoneSpec {
    match name {
        "UTC" | "utc" | "Etc/UTC" => ZoneSpec::Utc,
        other => match chronotary_core::tz::lookup(other) {
            Ok((zone, _warnings)) => zone.spec().clone(),
            Err(_) => ZoneSpec::Iana(other.to_owned()),
        },
    }
}

pub fn t(text: &str) -> Timestamp {
    text.parse::<Timestamp>().expect("test instant parses")
}

pub fn dialect_of(text: &str) -> Dialect {
    match text {
        "vixie" => Dialect::Vixie,
        "posix" => Dialect::Posix,
        "gha" => Dialect::Gha,
        "k8s" | "robfig" => Dialect::K8s,
        "quartz" => Dialect::Quartz,
        "aws" => Dialect::Aws,
        "spring" => Dialect::Spring,
        "systemd" => Dialect::Systemd,
        other => panic!("unknown dialect {other}"),
    }
}

pub fn runtime_of(text: &str) -> Runtime {
    match text {
        "cronie" => Runtime::Cronie,
        "debian" => Runtime::Debian,
        "vixie4" => Runtime::Vixie4,
        "posix" => Runtime::Posix,
        "gha" => Runtime::Gha,
        "robfig" => Runtime::Robfig,
        "k8s" => Runtime::K8s,
        "quartz" => Runtime::Quartz,
        "eventbridge-rule" => Runtime::EventbridgeRule,
        "eventbridge-scheduler" => Runtime::EventbridgeScheduler,
        "spring" => Runtime::Spring,
        "systemd" => Runtime::Systemd,
        other => panic!("unknown runtime {other}"),
    }
}

pub fn parse_schedule(
    expr: &str,
    dialect: &str,
    runtime: Option<&str>,
    tz: Option<&str>,
) -> Result<Schedule, chronotary_core::Diagnostics> {
    let runtime = runtime.or_else(|| (dialect == "robfig").then_some("robfig"));
    parse(
        expr,
        &ParseOptions {
            dialect: dialect_of(dialect),
            runtime: runtime.map(runtime_of),
            zone: tz.map(zone),
            limits: Limits::default(),
        },
    )
}

/// A test certifier that re-parses the original text with the clean-room oracle.
pub struct TextCertifier;

pub static CERTIFIER: TextCertifier = TextCertifier;

impl Certifier for TextCertifier {
    fn fires_at(
        &self,
        schedule: &Schedule,
        zone: &ZoneSpec,
        row_id: &str,
        instant: i64,
    ) -> Result<bool, CertifyError> {
        let dialect = match schedule.dialect {
            Dialect::Vixie => {
                if schedule.runtime == Runtime::Cronie {
                    ODialect::Cronie
                } else {
                    ODialect::Vixie
                }
            }
            Dialect::Posix => ODialect::Posix,
            Dialect::Gha => ODialect::Gha,
            Dialect::K8s => ODialect::K8s,
            Dialect::Quartz => ODialect::Quartz,
            Dialect::Aws | Dialect::Spring | Dialect::Systemd => {
                return Err(CertifyError::Unsupported("dialect"));
            }
        };
        let oracle = parse_text(dialect, &schedule.source)
            .map_err(|_| CertifyError::Unsupported("text oracle rejected the schedule"))?;
        let oracle_zone = match zone {
            ZoneSpec::Utc => OZone::Utc,
            ZoneSpec::Fixed { offset_seconds } => OZone::Fixed(*offset_seconds),
            ZoneSpec::Iana(name) => OZone::Iana(name.clone()),
        };
        fires_at(&oracle, &oracle_zone, row_id, instant).map_err(|error| match error {
            OracleError::UnknownZone(name) => CertifyError::Zone(name),
            OracleError::UnknownRow(_) => CertifyError::Unsupported("unknown policy row"),
            OracleError::Unsupported(reason) => CertifyError::Unsupported(reason),
            OracleError::ParseRejected(_) => {
                CertifyError::Unsupported("text oracle rejected the schedule")
            }
            OracleError::RuntimeDependent(row) => CertifyError::RuntimeDependent { row },
        })
    }

    fn explain_at(
        &self,
        schedule: &Schedule,
        zone: &ZoneSpec,
        row_id: &str,
        instant: i64,
    ) -> String {
        match self.fires_at(schedule, zone, row_id, instant) {
            Ok(fired) => format!("oracle fires={fired} at {instant}"),
            Err(error) => format!("oracle could not answer at {instant}: {error}"),
        }
    }

    fn name(&self) -> &'static str {
        "chronotary-oracle"
    }
}

fn has_citation(text: &str) -> bool {
    [
        "CIT-", "DIV-", "R-01", "R-02", "R-03", "R-04", "R-05", "R-06", "R-07", "R-08",
    ]
    .iter()
    .any(|prefix| text.contains(prefix))
}

fn has_arithmetic(text: &str) -> bool {
    let chars = text.chars().collect::<Vec<_>>();
    chars.windows(3).any(|window| {
        window[0].is_ascii_digit() && "+-*/=".contains(window[1]) && window[2].is_ascii_digit()
    })
}

fn validate_evidence(case: &Case, exempt: bool) -> Result<(), String> {
    let Some(evidence) = case.evidence.as_deref() else {
        if exempt {
            return Ok(());
        }
        return Err(format!("case {}: evidence is missing", case.id));
    };
    let valid = matches!(evidence, "hand" | "oracle" | "iana" | "spec" | "property")
        || evidence
            .strip_prefix("foreign:")
            .is_some_and(|oracle| !oracle.is_empty());
    if !valid {
        return Err(format!(
            "case {}: evidence {evidence:?} is not an allowed class",
            case.id
        ));
    }
    if evidence == "spec" && case.cites.as_ref().is_none_or(Vec::is_empty) {
        return Err(format!(
            "case {}: evidence = \"spec\" requires a non-empty cites list",
            case.id
        ));
    }
    Ok(())
}

fn validate_derivation(case: &Case, exempt: bool) -> Result<(), String> {
    let Some(derivation) = case.derivation.as_deref() else {
        if exempt {
            return Ok(());
        }
        return Err(format!("case {}: derivation is missing", case.id));
    };
    if derivation.chars().count() < 20 {
        return Err(format!(
            "case {}: derivation is shorter than 20 characters",
            case.id
        ));
    }
    let lowered = derivation.to_ascii_lowercase();
    for phrase in [
        "chronotary prints",
        "the program prints",
        "as observed",
        "output is",
        "the tool says",
        "copied from",
        "pasted",
        "chronotary output",
    ] {
        if lowered.contains(phrase) {
            return Err(format!(
                "case {}: derivation contains the transcript phrase {phrase:?}",
                case.id
            ));
        }
    }
    if case.evidence.as_deref() == Some("hand")
        && !has_citation(derivation)
        && !has_arithmetic(derivation)
    {
        return Err(format!(
            "case {}: a hand derivation needs a citation id or arithmetic",
            case.id
        ));
    }
    Ok(())
}

fn validate_header(case: &Case, exempt: bool) -> Result<(), String> {
    if case.id.is_empty() {
        return Err("id is empty".to_owned());
    }
    if case.op.is_empty() {
        return Err(format!("case {}: op is empty", case.id));
    }
    if !exempt && case.source.as_deref().is_none_or(str::is_empty) {
        return Err(format!("case {}: source is empty", case.id));
    }
    if let Some(revised) = case.revised.as_deref()
        && revised.is_empty()
    {
        return Err(format!("case {}: revised must not be empty", case.id));
    }
    Ok(())
}

/// Validate one row; `judges.toml` rows only check the metadata they carry.
pub fn validate_case(case: &Case, exempt: bool) -> Result<(), String> {
    validate_header(case, exempt)?;
    validate_evidence(case, exempt)?;
    validate_derivation(case, exempt)
}

fn find_id_line(text: &str, id: &str) -> Option<usize> {
    let needle = format!("id = \"{id}\"");
    text.lines()
        .position(|line| line.trim() == needle)
        .map(|index| index + 1)
}

/// Parse the `[[case]]` rows of one file, without validating metadata.
pub fn parse_file(text: &str, path: &Path) -> Result<Vec<LocatedCase>, String> {
    let exempt = path.file_name().and_then(|name| name.to_str()) == Some("judges.toml");
    let table: toml::Table = toml::from_str(text)
        .map_err(|error| format!("{}: invalid TOML: {error}", path.display()))?;
    let Some(value) = table.get("case") else {
        return Ok(Vec::new());
    };
    let array = value
        .as_array()
        .ok_or_else(|| format!("{}: `case` must be an array of tables", path.display()))?;
    let mut rows = Vec::new();
    for raw in array {
        let id = raw
            .as_table()
            .and_then(|table| table.get("id"))
            .and_then(toml::Value::as_str)
            .unwrap_or("<no id>")
            .to_owned();
        let case: Case = raw
            .clone()
            .try_into()
            .map_err(|error| format!("{}: case {id}: {error}", path.display()))?;
        validate_case(&case, exempt).map_err(|error| format!("{}: {error}", path.display()))?;
        let line = find_id_line(text, &case.id);
        rows.push(LocatedCase {
            case,
            file: path.to_path_buf(),
            line,
        });
    }
    Ok(rows)
}

/// Load one fixture file by name from `fixtures/edge`.
pub fn load_cases(file: &str) -> Vec<Case> {
    let path = fixtures_dir().join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    parse_file(&text, &path)
        .unwrap_or_else(|error| panic!("{error}"))
        .into_iter()
        .map(|located| located.case)
        .collect()
}

/// The `CHRONOTARY_CASE` filter (DM-12): when set, run exactly that row and
/// fail if no such row exists.
pub fn case_filter() -> Option<String> {
    std::env::var("CHRONOTARY_CASE")
        .ok()
        .filter(|value| !value.is_empty())
}

/// Load every driver row, applying the `CHRONOTARY_CASE` filter.
pub fn load_all_rows() -> Result<Vec<LocatedCase>, String> {
    let directory = fixtures_dir();
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("cannot read {}: {error}", directory.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read a fixture entry: {error}"))?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("toml")
            && path.file_name().and_then(|name| name.to_str()) != Some("hostile.toml")
        {
            files.push(path);
        }
    }
    files.sort();
    let mut rows = Vec::new();
    for path in files {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        rows.extend(parse_file(&text, &path)?);
    }
    let filter = case_filter();
    filter_rows(rows, filter.as_deref())
}

/// Apply the `CHRONOTARY_CASE` filter to already loaded rows.
pub fn filter_rows(
    rows: Vec<LocatedCase>,
    filter: Option<&str>,
) -> Result<Vec<LocatedCase>, String> {
    match filter {
        Some(id) if !id.is_empty() => {
            let selected: Vec<LocatedCase> =
                rows.into_iter().filter(|row| row.case.id == id).collect();
            if selected.is_empty() {
                Err(format!("CHRONOTARY_CASE={id}: no fixture row has that id"))
            } else {
                Ok(selected)
            }
        }
        _ => Ok(rows),
    }
}

fn expect_instants(case: &Case, actual: &[String]) -> Result<(), CaseFailure> {
    let expected = case.expect.instants.clone().unwrap_or_default();
    if expected.as_slice() == actual {
        Ok(())
    } else {
        Err(CaseFailure::new(
            case,
            &format!("instants {expected:?}"),
            &format!("instants {actual:?}"),
        ))
    }
}

fn check_parse_ok(case: &Case, schedule: &Schedule) -> Result<(), CaseFailure> {
    if case.expect.ok == Some(false) {
        return Err(CaseFailure::new(case, "ok = false", "ok = true"));
    }
    if let Some(expected) = &case.expect.canonical {
        let actual = String::from_utf8_lossy(schedule.canonical().as_bytes()).into_owned();
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("canonical {expected:?}"),
                &format!("canonical {actual:?}"),
            ));
        }
    }
    Ok(())
}

fn check_parse_error(
    case: &Case,
    expr: &str,
    diagnostics: &chronotary_core::Diagnostics,
) -> Result<(), CaseFailure> {
    let diagnostic = diagnostics.0.first().expect("a diagnostic");
    let code = diagnostic.code.as_str();
    if case.expect.ok == Some(true) {
        return Err(CaseFailure::new(case, "ok = true", &format!("code {code}")));
    }
    if let Some(expected) = &case.expect.code
        && expected != code
    {
        return Err(CaseFailure::new(
            case,
            &format!("code {expected}"),
            &format!("code {code}"),
        ));
    }
    if let Some(expected) = case.expect.span {
        let span = diagnostic
            .span
            .as_ref()
            .map_or([u32::MAX, u32::MAX], |span| [span.start, span.end]);
        if span != expected {
            return Err(CaseFailure::new(
                case,
                &format!("span {expected:?}"),
                &format!("span {span:?}"),
            ));
        }
    }
    if let Some(expected) = case.expect.caret_col {
        let actual = diagnostic
            .span
            .as_ref()
            .map_or(0, |span| chronotary_core::char_col(expr, span.start));
        if actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("caret_col {expected}"),
                &format!("caret_col {actual}"),
            ));
        }
    }
    Ok(())
}

fn run_parse(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    match parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref()) {
        Ok(schedule) => check_parse_ok(case, &schedule),
        Err(diagnostics) => check_parse_error(case, &expr, &diagnostics),
    }
}

fn run_tz(case: &Case) -> Result<(), CaseFailure> {
    let name = case.tz.clone().unwrap_or_default();
    match chronotary_core::tz::lookup(&name) {
        Ok((_zone, warnings)) => {
            if case.expect.ok == Some(false) {
                return Err(CaseFailure::new(case, "ok = false", "ok = true"));
            }
            let actual: Vec<String> = warnings
                .iter()
                .map(|diagnostic| diagnostic.code.as_str().to_owned())
                .collect();
            if let Some(expected) = &case.expect.warnings {
                if expected != &actual {
                    return Err(CaseFailure::new(
                        case,
                        &format!("warnings {expected:?}"),
                        &format!("warnings {actual:?}"),
                    ));
                }
            } else if !actual.is_empty() {
                return Err(CaseFailure::new(
                    case,
                    "no warnings",
                    &format!("warnings {actual:?}"),
                ));
            }
            Ok(())
        }
        Err(diagnostic) => {
            if case.expect.ok == Some(true) {
                return Err(CaseFailure::new(
                    case,
                    "ok = true",
                    &format!("code {}", diagnostic.code.as_str()),
                ));
            }
            if let Some(expected) = &case.expect.code
                && expected != diagnostic.code.as_str()
            {
                return Err(CaseFailure::new(
                    case,
                    &format!("code {expected}"),
                    &format!("code {}", diagnostic.code.as_str()),
                ));
            }
            Ok(())
        }
    }
}

fn eval_ctx<'a>(case: &Case, schedule: &Schedule) -> Result<EvalCtx<'a>, CaseFailure2> {
    let anchor = case.anchor.as_deref().map(t);
    EvalCtx::for_schedule(schedule, None, anchor, Limits::default()).map_err(|diagnostics| {
        CaseFailure2(
            diagnostics
                .0
                .first()
                .map_or("E901", |diagnostic| diagnostic.code.as_str())
                .to_owned(),
        )
    })
}

struct CaseFailure2(String);

fn run_next_prev(case: &Case, forward: bool) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let ctx = eval_ctx(case, &schedule).map_err(|error| CaseFailure::new(case, "ctx", &error.0))?;
    let mut cursor = t(case.now.as_deref().unwrap_or("2026-12-18T18:00:00Z"));
    let count = case.n.unwrap_or(1);
    let mut actual = Vec::new();
    for _ in 0..count {
        let found = if forward {
            next(&schedule, cursor, &ctx)
        } else {
            prev(&schedule, cursor, &ctx)
        }
        .map_err(|diagnostics| CaseFailure::new(case, "occurrence", &format!("{diagnostics}")))?;
        let Some(occurrence) = found else {
            if case.expect.never == Some(true) {
                return Ok(());
            }
            return Err(CaseFailure::new(case, "an occurrence", "no occurrence"));
        };
        actual.push(occurrence.instant.to_string());
        cursor = occurrence.instant;
    }
    if case.expect.never == Some(true) {
        return Err(CaseFailure::new(case, "never", &format!("{actual:?}")));
    }
    expect_instants(case, &actual)
}

fn run_list(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let ctx = eval_ctx(case, &schedule).map_err(|error| CaseFailure::new(case, "ctx", &error.0))?;
    let from = t(case.from.as_deref().unwrap_or("2026-12-18T18:00:00Z"));
    let to = t(case.to.as_deref().unwrap_or("2026-12-19T18:00:00Z"));
    let mut actual = Vec::new();
    let mut iterator = iter(&schedule, from, &ctx)
        .map_err(|diagnostics| CaseFailure::new(case, "iter", &format!("{diagnostics}")))?;
    for occurrence in iterator.by_ref() {
        if occurrence.instant > to {
            break;
        }
        actual.push(occurrence.instant.to_string());
    }
    expect_instants(case, &actual)
}

fn run_count(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let ctx = eval_ctx(case, &schedule).map_err(|error| CaseFailure::new(case, "ctx", &error.0))?;
    let from = t(case.from.as_deref().unwrap_or("2026-12-18T18:00:00Z"));
    let to = t(case.to.as_deref().unwrap_or("2026-12-19T18:00:00Z"));
    let actual = count(&schedule, from, to, &ctx)
        .map_err(|diagnostics| CaseFailure::new(case, "count", &format!("{diagnostics}")))?;
    if case.expect.count == Some(actual) {
        Ok(())
    } else {
        Err(CaseFailure::new(
            case,
            &format!("count {:?}", case.expect.count),
            &format!("count {actual}"),
        ))
    }
}

fn parse_side(side: &Side) -> Result<Schedule, String> {
    parse_schedule(
        &side.expr,
        &side.dialect,
        side.runtime.as_deref(),
        side.tz.as_deref(),
    )
    .map_err(|diagnostics| format!("{diagnostics}"))
}

fn decide_ctx(case: &Case) -> DecideCtx<'static> {
    DecideCtx {
        from: t(case.now.as_deref().unwrap_or("2026-12-18T18:00:00Z")),
        certifier: Some(&CERTIFIER),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    }
}

fn certification_matches(
    witness: Option<&chronotary_core::Witness>,
    expected: Option<bool>,
) -> bool {
    match (witness, expected) {
        (None, Some(true)) | (Some(_), None) => false,
        (None, _) => true,
        (Some(witness), Some(true)) => {
            matches!(witness.certified, Certification::Certified { .. })
        }
        (Some(witness), Some(false)) => matches!(witness.certified, Certification::NotCertified),
    }
}

fn check_eq_verdict(case: &Case, verdict: &chronotary_core::EqVerdict) -> Result<(), CaseFailure> {
    let verdict_text = if verdict.equal { "equal" } else { "not_equal" };
    if let Some(expected) = &case.expect.verdict
        && expected != verdict_text
    {
        return Err(CaseFailure::new(
            case,
            &format!("verdict {expected}"),
            &format!("verdict {verdict_text}"),
        ));
    }
    if let Some(expected) = &case.expect.witness {
        let actual = verdict
            .witness
            .as_ref()
            .map_or_else(|| "<none>".to_owned(), |w| w.instant.to_string());
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("witness {expected}"),
                &format!("witness {actual}"),
            ));
        }
    }
    if !certification_matches(verdict.witness.as_ref(), case.expect.certified) {
        return Err(CaseFailure::new(case, "certification", "differs"));
    }
    if let Some(prefix) = &case.expect.evidence_prefix {
        let text = verdict.evidence.text();
        if !text.starts_with(prefix) {
            return Err(CaseFailure::new(
                case,
                &format!("evidence {prefix:?}"),
                &format!("evidence {text:?}"),
            ));
        }
    }
    if let Some(exit) = case.expect.exit {
        let actual = if verdict.equal {
            0
        } else if matches!(
            verdict.evidence,
            chronotary_core::Evidence::RuntimeDependent { .. }
        ) {
            9
        } else {
            1
        };
        if actual != exit {
            return Err(CaseFailure::new(
                case,
                &format!("exit {exit}"),
                &format!("exit {actual}"),
            ));
        }
    }
    Ok(())
}

fn run_eq(case: &Case) -> Result<(), CaseFailure> {
    let left = case
        .left
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "left side", "missing"))?;
    let right = case
        .right
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "right side", "missing"))?;
    let left = parse_side(left).map_err(|error| CaseFailure::new(case, "left parses", &error))?;
    let right =
        parse_side(right).map_err(|error| CaseFailure::new(case, "right parses", &error))?;
    let verdict = decide_eq(&left, &right, &decide_ctx(case))
        .map_err(|diagnostics| CaseFailure::new(case, "eq", &format!("{diagnostics}")))?;
    check_eq_verdict(case, &verdict)
}

fn run_never(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let verdict = decide_never(&schedule, &decide_ctx(case))
        .map_err(|diagnostics| CaseFailure::new(case, "never", &format!("{diagnostics}")))?;
    if case.expect.never != Some(verdict.never) {
        return Err(CaseFailure::new(
            case,
            &format!("never {:?}", case.expect.never),
            &format!("never {}", verdict.never),
        ));
    }
    Ok(())
}

fn run_rare(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let verdict = decide_rare(&schedule, &decide_ctx(case))
        .map_err(|diagnostics| CaseFailure::new(case, "rare", &format!("{diagnostics}")))?;
    if let Some(expected) = case.expect.per_cycle
        && expected != verdict.firings_per_400y
    {
        return Err(CaseFailure::new(
            case,
            &format!("per_cycle {expected}"),
            &format!("per_cycle {}", verdict.firings_per_400y),
        ));
    }
    if let Some(expected) = case.expect.longest_gap_days
        && expected != verdict.longest_gap_days
    {
        return Err(CaseFailure::new(
            case,
            &format!("longest_gap_days {expected}"),
            &format!("longest_gap_days {}", verdict.longest_gap_days),
        ));
    }
    if let Some(expected) = &case.expect.next {
        let actual = verdict
            .next
            .map_or_else(|| "<none>".to_owned(), |instant| instant.to_string());
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("next {expected}"),
                &format!("next {actual}"),
            ));
        }
    }
    Ok(())
}

fn refusal_label(reason: &RefusalReason) -> &'static str {
    match reason {
        RefusalReason::TargetNotEnabled => "target_not_enabled",
        RefusalReason::NoLine(_) => "no_line",
        RefusalReason::Unsupported { .. } => "unsupported",
        RefusalReason::Inexpressible { .. } => "inexpressible",
        RefusalReason::NotEqual { .. } => "not_equal",
    }
}

fn translate_error_matches(case: &Case, diagnostics: &chronotary_core::Diagnostics) -> bool {
    let code = diagnostics
        .0
        .first()
        .map_or("E901", |diagnostic| diagnostic.code.as_str());
    let exit = diagnostics
        .0
        .first()
        .map(|diagnostic| diagnostic.code.exit_class() as i64);
    case.expect.ok == Some(false)
        && case
            .expect
            .code
            .as_deref()
            .is_none_or(|expected| expected == code)
        && case
            .expect
            .exit
            .is_none_or(|expected| Some(expected) == exit)
}

fn check_translate_outcome(case: &Case, outcome: TranslateOutcome) -> Result<(), CaseFailure> {
    match outcome {
        TranslateOutcome::Translated { text, .. } => {
            if case.expect.ok == Some(false) {
                return Err(CaseFailure::new(
                    case,
                    "refused",
                    &format!("translated {text}"),
                ));
            }
            if let Some(expected) = &case.expect.text
                && expected != &text
            {
                return Err(CaseFailure::new(
                    case,
                    &format!("text {expected:?}"),
                    &format!("text {text:?}"),
                ));
            }
            Ok(())
        }
        TranslateOutcome::Refused { reason, witness } => {
            if case.expect.ok == Some(true) {
                return Err(CaseFailure::new(
                    case,
                    "translated",
                    &format!("refused {}", refusal_label(&reason)),
                ));
            }
            if let Some(expected) = &case.expect.refusal
                && expected != refusal_label(&reason)
            {
                return Err(CaseFailure::new(
                    case,
                    &format!("refusal {expected}"),
                    &format!("refusal {}", refusal_label(&reason)),
                ));
            }
            if let Some(expected) = &case.expect.witness {
                let actual = witness
                    .as_ref()
                    .map_or_else(|| "<none>".to_owned(), |w| w.instant.to_string());
                if &actual != expected {
                    return Err(CaseFailure::new(
                        case,
                        &format!("witness {expected}"),
                        &format!("witness {actual}"),
                    ));
                }
            }
            Ok(())
        }
    }
}

fn run_translate(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let to = case.to.clone().unwrap_or_default();
    let target_zone = case.to_tz.as_deref().map(zone);
    let outcome = translate(
        &schedule,
        dialect_of(&to),
        None,
        target_zone.as_ref(),
        &decide_ctx(case),
    );
    match outcome {
        Ok(outcome) => check_translate_outcome(case, outcome),
        Err(diagnostics) => {
            if translate_error_matches(case, &diagnostics) {
                Ok(())
            } else {
                Err(CaseFailure::new(
                    case,
                    &format!("code {:?}", case.expect.code),
                    &format!(
                        "code {:?}",
                        diagnostics
                            .0
                            .first()
                            .map(|diagnostic| diagnostic.code.as_str())
                    ),
                ))
            }
        }
    }
}

fn synth_label(synth: &Synthesis) -> &'static str {
    match synth {
        Synthesis::Expressed { .. } => "expressed",
        Synthesis::NotSingleLine { .. } => "not_single_line",
        Synthesis::TimeNotProduct { .. } => "time_not_product",
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one helper compares every field of a diff piece for one row"
)]
fn check_diff_piece(
    case: &Case,
    side: &str,
    expected: &PieceExpect,
    actual: &DiffPiece,
) -> Result<(), CaseFailure> {
    if expected.firings_per_400y != actual.firings_per_400y {
        return Err(CaseFailure::new(
            case,
            &format!("{side} firings_per_400y {}", expected.firings_per_400y),
            &format!("{side} firings_per_400y {}", actual.firings_per_400y),
        ));
    }
    if expected.synth != synth_label(&actual.synth) {
        return Err(CaseFailure::new(
            case,
            &format!("{side} synth {}", expected.synth),
            &format!("{side} synth {}", synth_label(&actual.synth)),
        ));
    }
    match (&actual.synth, expected.synth.as_str()) {
        (Synthesis::Expressed { line, dialect }, "expressed") => {
            if let Some(wanted) = &expected.line
                && wanted != line
            {
                return Err(CaseFailure::new(
                    case,
                    &format!("{side} line {wanted:?}"),
                    &format!("{side} line {line:?}"),
                ));
            }
            if let Some(wanted) = &expected.dialect {
                let actual_dialect = format!("{dialect:?}").to_ascii_lowercase();
                if wanted != &actual_dialect {
                    return Err(CaseFailure::new(
                        case,
                        &format!("{side} dialect {wanted}"),
                        &format!("{side} dialect {actual_dialect}"),
                    ));
                }
            }
        }
        (Synthesis::NotSingleLine { scope }, "not_single_line") => {
            if let Some(wanted) = &expected.scope_contains
                && !scope.contains(wanted)
            {
                return Err(CaseFailure::new(
                    case,
                    &format!("{side} scope containing {wanted:?}"),
                    &format!("{side} scope {scope:?}"),
                ));
            }
        }
        (Synthesis::TimeNotProduct { rect }, "time_not_product") => {
            if let Some(wanted) = &expected.rect {
                let actual_rect: Vec<String> = rect
                    .iter()
                    .map(|witness| witness.instant.to_string())
                    .collect();
                if &actual_rect != wanted {
                    return Err(CaseFailure::new(
                        case,
                        &format!("{side} rect {wanted:?}"),
                        &format!("{side} rect {actual_rect:?}"),
                    ));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one driver compares the whole diff verdict for one fixture row"
)]
fn run_diff(case: &Case) -> Result<(), CaseFailure> {
    let left_side = case
        .left
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "left side", "missing"))?;
    let right_side = case
        .right
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "right side", "missing"))?;
    let left =
        parse_side(left_side).map_err(|error| CaseFailure::new(case, "left parses", &error))?;
    let right =
        parse_side(right_side).map_err(|error| CaseFailure::new(case, "right parses", &error))?;
    let target = case.to.as_deref().map(dialect_of);
    let verdict = match diff(&left, &right, target, &decide_ctx(case)) {
        Ok(verdict) => verdict,
        Err(diagnostics) => {
            if translate_error_matches(case, &diagnostics) {
                return Ok(());
            }
            return Err(CaseFailure::new(
                case,
                &format!("code {:?}", case.expect.code),
                &format!(
                    "code {:?}",
                    diagnostics
                        .0
                        .first()
                        .map(|diagnostic| diagnostic.code.as_str())
                ),
            ));
        }
    };
    if case.expect.ok == Some(false) {
        return Err(CaseFailure::new(
            case,
            "refused",
            &format!(
                "diff answered with {} left and {} right pieces",
                verdict.left_only.len(),
                verdict.right_only.len()
            ),
        ));
    }
    if let Some(expected) = &case.expect.left_only {
        if expected.len() != verdict.left_only.len() {
            return Err(CaseFailure::new(
                case,
                &format!("left_only {} pieces", expected.len()),
                &format!("left_only {} pieces", verdict.left_only.len()),
            ));
        }
        for (wanted, actual) in expected.iter().zip(verdict.left_only.iter()) {
            check_diff_piece(case, "left_only", wanted, actual)?;
        }
    }
    if let Some(expected) = &case.expect.right_only {
        if expected.len() != verdict.right_only.len() {
            return Err(CaseFailure::new(
                case,
                &format!("right_only {} pieces", expected.len()),
                &format!("right_only {} pieces", verdict.right_only.len()),
            ));
        }
        for (wanted, actual) in expected.iter().zip(verdict.right_only.iter()) {
            check_diff_piece(case, "right_only", wanted, actual)?;
        }
    }
    if let Some(expected) = &case.expect.first {
        let actual = verdict.first.as_ref().map_or_else(
            || "<none>".to_owned(),
            |witness| witness.instant.to_string(),
        );
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("first {expected}"),
                &format!("first {actual}"),
            ));
        }
    }
    if let Some(prefix) = &case.expect.evidence_prefix {
        let text = verdict.evidence.text();
        if !text.starts_with(prefix) {
            return Err(CaseFailure::new(
                case,
                &format!("evidence {prefix:?}"),
                &format!("evidence {text:?}"),
            ));
        }
    }
    if let Some(exit) = case.expect.exit {
        let actual = i64::from(!(verdict.left_only.is_empty() && verdict.right_only.is_empty()));
        if actual != exit {
            return Err(CaseFailure::new(
                case,
                &format!("exit {exit}"),
                &format!("exit {actual}"),
            ));
        }
    }
    Ok(())
}

fn run_why(case: &Case) -> Result<(), CaseFailure> {
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let ctx = eval_ctx(case, &schedule).map_err(|error| CaseFailure::new(case, "ctx", &error.0))?;
    let at = t(case.at.as_deref().unwrap_or("2026-12-18T18:00:00Z"));
    let trace = why(&schedule, at, &ctx)
        .map_err(|diagnostics| CaseFailure::new(case, "why", &format!("{diagnostics}")))?;
    if let Some(expected) = case.expect.fired
        && expected != trace.fired
    {
        return Err(CaseFailure::new(
            case,
            &format!("fired {expected}"),
            &format!("fired {}", trace.fired),
        ));
    }
    if let Some(expected) = &case.expect.prev {
        let actual = trace
            .prev
            .as_ref()
            .map_or_else(|| "<none>".to_owned(), |o| o.instant.to_string());
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("prev {expected}"),
                &format!("prev {actual}"),
            ));
        }
    }
    if let Some(expected) = &case.expect.next {
        let actual = trace
            .next
            .as_ref()
            .map_or_else(|| "<none>".to_owned(), |o| o.instant.to_string());
        if &actual != expected {
            return Err(CaseFailure::new(
                case,
                &format!("next {expected}"),
                &format!("next {actual}"),
            ));
        }
    }
    if let Some(contains) = &case.expect.contains {
        let rendered = format!("{trace:?}").to_ascii_lowercase();
        for phrase in contains {
            if !rendered.contains(&phrase.to_ascii_lowercase()) {
                return Err(CaseFailure::new(
                    case,
                    &format!("why output contains {phrase:?}"),
                    &format!("why steps were {rendered:?}"),
                ));
            }
        }
    }
    Ok(())
}

fn kind_of(text: &str) -> SourceKind {
    match text {
        "expression" => SourceKind::Expression,
        "crontab" => SourceKind::Crontab,
        "cron-d" => SourceKind::CronD,
        "gha-workflow" => SourceKind::GhaWorkflow,
        "k8s-cron-job" => SourceKind::K8sCronJob,
        "terraform" => SourceKind::Terraform,
        "sam" => SourceKind::Sam,
        "serverless" => SourceKind::Serverless,
        "timer" => SourceKind::Timer,
        other => panic!("unknown source kind {other}"),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one complete metadata reader for every edge-driver row shape"
)]
fn meta_of(case: &Case) -> SourceMeta {
    let mut meta = SourceMeta::default();
    let Some(value) = case.meta.as_ref() else {
        return meta;
    };
    if let Some(kind) = value.get("kind").and_then(toml::Value::as_str) {
        meta.kind = kind_of(kind);
    }
    if let Some(zone) = value.get("k8s_time_zone").and_then(toml::Value::as_str) {
        meta.k8s_time_zone = Some(zone.to_owned());
    }
    if let Some(deadline) = value.get("k8s_deadline").and_then(toml::Value::as_integer) {
        meta.k8s_deadline = Some(deadline);
    }
    if let Some(policy) = value
        .get("k8s_concurrency_policy")
        .and_then(toml::Value::as_str)
    {
        meta.k8s_concurrency_policy = Some(policy.to_owned());
    }
    if let Some(ending) = value.get("line_ending").and_then(toml::Value::as_str) {
        meta.line_ending = match ending {
            "lf" => chronotary_core::LineEnding::Lf,
            "crlf" => chronotary_core::LineEnding::Crlf,
            "mixed" => chronotary_core::LineEnding::Mixed,
            "none" => chronotary_core::LineEnding::None,
            other => panic!("unknown line ending {other}"),
        };
    }
    if let Some(final_newline) = value.get("final_newline").and_then(toml::Value::as_bool) {
        meta.final_newline = final_newline;
    }
    if let Some(name) = value.get("file_name").and_then(toml::Value::as_str) {
        meta.file_name = Some(name.to_owned());
    }
    if let Some(command) = value.get("command").and_then(toml::Value::as_str) {
        meta.command = Some(command.to_owned());
    }
    if let Some(options) = value.get("timer_options").and_then(toml::Value::as_array) {
        for item in options {
            if let Some(text) = item.as_str()
                && let Some((key, option_value)) = text.split_once('=')
            {
                meta.timer_options
                    .push((key.trim().to_owned(), option_value.trim().to_owned()));
            }
        }
    }
    if let Some(env) = value.get("crontab_env").and_then(toml::Value::as_array) {
        for item in env {
            if let Some(pair) = item.as_array()
                && let [name, value] = pair.as_slice()
                && let (Some(name), Some(value)) = (name.as_str(), value.as_str())
            {
                meta.crontab_env.push((name.to_owned(), value.to_owned()));
            }
            if let Some(table) = item.as_table()
                && let (Some(name), Some(value)) = (
                    table.get("name").and_then(toml::Value::as_str),
                    table.get("value").and_then(toml::Value::as_str),
                )
            {
                meta.crontab_env.push((name.to_owned(), value.to_owned()));
            }
        }
    }
    meta
}

fn parse_job(case: &Case, job: &Job) -> Result<Schedule, CaseFailure> {
    parse_schedule(
        &job.expr,
        &job.dialect,
        Some(&job.runtime),
        job.tz.as_deref(),
    )
    .map_err(|diagnostics| CaseFailure::new(case, "job parses", &format!("{diagnostics}")))
}

fn lint_findings(
    case: &Case,
    meta: &SourceMeta,
    now: Timestamp,
) -> Result<Vec<chronotary_core::LintFinding>, CaseFailure> {
    if let Some(jobs) = &case.jobs {
        let specs: Vec<Schedule> = jobs
            .iter()
            .map(|job| parse_job(case, job))
            .collect::<Result<_, _>>()?;
        let mut findings = Vec::new();
        for (index, schedule) in specs.iter().enumerate() {
            let peers: Vec<chronotary_core::ScheduleRef<'_>> = specs
                .iter()
                .take(index)
                .enumerate()
                .map(|(earlier, peer)| chronotary_core::ScheduleRef {
                    schedule: peer,
                    name: jobs[earlier].name.as_deref(),
                    line: jobs[earlier].line,
                    policy: None,
                })
                .collect();
            let mut ctx = LintCtx::for_schedule(schedule, None, now, meta)
                .map_err(|diagnostics| {
                    CaseFailure::new(case, "lint ctx", &format!("{diagnostics}"))
                })?
                .with_peers(&peers);
            findings.extend(lint(schedule, &mut ctx).map_err(|diagnostics| {
                CaseFailure::new(case, "lint", &format!("{diagnostics}"))
            })?);
        }
        return Ok(findings);
    }
    let expr = case.expr.clone().unwrap_or_default();
    let dialect = case.dialect.clone().unwrap_or_else(|| "vixie".to_owned());
    let schedule = parse_schedule(&expr, &dialect, case.runtime.as_deref(), case.tz.as_deref())
        .map_err(|diagnostics| CaseFailure::new(case, "parse ok", &format!("{diagnostics}")))?;
    let mut ctx = LintCtx::for_schedule(&schedule, None, now, meta)
        .map_err(|diagnostics| CaseFailure::new(case, "lint ctx", &format!("{diagnostics}")))?;
    lint(&schedule, &mut ctx)
        .map_err(|diagnostics| CaseFailure::new(case, "lint", &format!("{diagnostics}")))
}

fn run_lint(case: &Case) -> Result<(), CaseFailure> {
    let meta = meta_of(case);
    let now = t(case.now.as_deref().unwrap_or("2026-12-18T18:00:00Z"));
    let findings = lint_findings(case, &meta, now)?;
    let disabled: BTreeSet<&str> = case.disable.iter().flatten().map(String::as_str).collect();
    let actual: BTreeSet<String> = findings
        .iter()
        .map(|finding| finding.rule.to_string())
        .filter(|rule| !disabled.contains(rule.as_str()))
        .collect();
    let expected: BTreeSet<String> = case
        .expect
        .rules
        .clone()
        .unwrap_or_default()
        .into_iter()
        .collect();
    for companion in case.expect.companions.iter().flatten() {
        if !expected.contains(companion) {
            return Err(CaseFailure::new(
                case,
                &format!("companion {companion} is listed in rules"),
                "companion is not in the expected rule set",
            ));
        }
        if !actual.contains(companion) {
            return Err(CaseFailure::new(
                case,
                &format!("companion {companion} fires"),
                "companion is absent from the finding set",
            ));
        }
    }
    if actual == expected {
        Ok(())
    } else {
        Err(CaseFailure::new(
            case,
            &format!("rules {expected:?}"),
            &format!("rules {actual:?}"),
        ))
    }
}

/// Run one case through the library API and return the first mismatch.
pub fn run_case(case: &Case) -> Result<(), CaseFailure> {
    match case.op.as_str() {
        "parse" => run_parse(case),
        "tz" => run_tz(case),
        "next" => run_next_prev(case, true),
        "prev" => run_next_prev(case, false),
        "list" => run_list(case),
        "count" => run_count(case),
        "eq" => run_eq(case),
        "never" => run_never(case),
        "rare" => run_rare(case),
        "translate" => run_translate(case),
        "diff" => run_diff(case),
        "why" => run_why(case),
        "lint" => run_lint(case),
        "overlap" | "subset" => run_pair(case),
        "scan" => Err(CaseFailure::new(
            case,
            "the scan driver lives in the CLI test crate",
            &format!("tree {:?}", case.tree),
        )),
        other => Err(CaseFailure::new(
            case,
            "a driver op",
            &format!("unsupported op {other}"),
        )),
    }
}

fn run_pair(case: &Case) -> Result<(), CaseFailure> {
    let left = case
        .left
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "left side", "missing"))?;
    let right = case
        .right
        .as_ref()
        .ok_or_else(|| CaseFailure::new(case, "right side", "missing"))?;
    let left = parse_side(left).map_err(|error| CaseFailure::new(case, "left parses", &error))?;
    let right =
        parse_side(right).map_err(|error| CaseFailure::new(case, "right parses", &error))?;
    let ctx = decide_ctx(case);
    let (actual, witness) = if case.op == "overlap" {
        let verdict = decide_overlap(&left, &right, &ctx)
            .map_err(|diagnostics| CaseFailure::new(case, "overlap", &format!("{diagnostics}")))?;
        (verdict.overlap, verdict.first_common)
    } else {
        let verdict = decide_subset(&left, &right, &ctx)
            .map_err(|diagnostics| CaseFailure::new(case, "subset", &format!("{diagnostics}")))?;
        (verdict.subset, verdict.witness)
    };
    let verdict_text = if case.op == "overlap" {
        if actual { "overlap" } else { "no_overlap" }
    } else if actual {
        "subset"
    } else {
        "not_subset"
    };
    if let Some(expected) = &case.expect.verdict
        && expected != verdict_text
    {
        return Err(CaseFailure::new(
            case,
            &format!("verdict {expected}"),
            &format!("verdict {verdict_text}"),
        ));
    }
    if let Some(expected) = &case.expect.witness {
        let found = witness
            .as_ref()
            .map_or_else(|| "<none>".to_owned(), |w| w.instant.to_string());
        if &found != expected {
            return Err(CaseFailure::new(
                case,
                &format!("witness {expected}"),
                &format!("witness {found}"),
            ));
        }
    }
    Ok(())
}

/// The exact failure block (A-41) for one failing row.
pub fn failure_block(located: &LocatedCase, failure: &CaseFailure) -> String {
    let case = &located.case;
    let dialect = case.dialect.as_deref().unwrap_or("vixie");
    let runtime = case.runtime.as_deref().unwrap_or("default");
    let expr = escape_for_display(case.expr.as_deref().unwrap_or(""));
    let line = located
        .line
        .map_or_else(|| "?".to_owned(), |line| line.to_string());
    let file = located
        .file
        .strip_prefix(repo_root())
        .unwrap_or(&located.file)
        .to_string_lossy()
        .replace('\\', "/");
    format!(
        "{id}  {op}  {dialect}/{runtime}  \"{expr}\"\n  expected  {expected}\n  got       {actual}\n  why       {why}\n  source    {source}\n  file      {file}:{line}\n  rerun     CHRONOTARY_CASE={id} cargo test -p chronotary-core --test it edge\n            (PowerShell: $env:CHRONOTARY_CASE='{id}'; cargo test -p chronotary-core --test it edge)",
        id = failure.id,
        op = case.op,
        expected = failure.expected,
        actual = failure.actual,
        why = failure.derivation,
        source = case.source.as_deref().unwrap_or(""),
    )
}

/// One Gregorian 400-year cycle in whole seconds (146,097 days).
pub const CYCLE_SECONDS: i64 = 146_097 * 86_400;

fn arb_field(lo: u8, hi: u8, allow_steps: bool) -> BoxedStrategy<String> {
    let scalar = (lo..=hi).prop_map(|value| value.to_string());
    let range = (lo..=hi, lo..=hi).prop_map(|(left, right)| {
        let (low, high) = if left <= right {
            (left, right)
        } else {
            (right, left)
        };
        format!("{low}-{high}")
    });
    let list = prop::collection::vec(scalar.clone(), 2..=4).prop_map(|items| items.join(","));
    if allow_steps {
        let star_step = (1u8..=hi - lo).prop_map(|step| format!("*/{step}"));
        let range_step = (lo..=hi, lo..=hi, 1u8..=hi - lo).prop_map(|(left, right, step)| {
            let (low, high) = if left <= right {
                (left, right)
            } else {
                (right, left)
            };
            format!("{low}-{high}/{step}")
        });
        prop_oneof![
            30 => Just("*".to_string()),
            30 => scalar,
            20 => range,
            10 => list,
            5 => star_step,
            5 => range_step,
        ]
        .boxed()
    } else {
        prop_oneof![
            30 => Just("*".to_string()),
            30 => scalar,
            20 => range,
            20 => list,
        ]
        .boxed()
    }
}

fn arb_cron5(dow_hi: u8, allow_steps: bool) -> BoxedStrategy<String> {
    (
        arb_field(0, 59, allow_steps),
        arb_field(0, 23, allow_steps),
        arb_field(1, 31, false),
        arb_field(1, 12, false),
        arb_field(0, dow_hi, false),
    )
        .prop_map(|(minute, hour, dom, month, dow)| format!("{minute} {hour} {dom} {month} {dow}"))
        .boxed()
}

fn arb_quartz6() -> BoxedStrategy<String> {
    (
        arb_field(0, 59, true),
        arb_field(0, 23, true),
        arb_field(1, 31, false),
        arb_field(1, 12, false),
        arb_field(1, 7, false),
        any::<bool>(),
    )
        .prop_map(|(minute, hour, dom, month, dow, dom_question)| {
            let (dom, dow) = if dom_question {
                ("?".to_string(), dow)
            } else {
                (dom, "?".to_string())
            };
            format!("0 {minute} {hour} {dom} {month} {dow}")
        })
        .boxed()
}

fn arb_spring6() -> BoxedStrategy<String> {
    (
        arb_field(0, 59, true),
        arb_field(0, 23, true),
        arb_field(1, 31, false),
        arb_field(1, 12, false),
        arb_field(0, 6, false),
    )
        .prop_map(|(minute, hour, dom, month, dow)| {
            format!("0 {minute} {hour} {dom} {month} {dow}")
        })
        .boxed()
}

/// A valid plain schedule text for `dialect`, for the metamorphic laws.
///
/// The generator uses numeric fields, no macros and no Quartz specials. The
/// seconds-first dialects keep second 0; DOM and DOW carry no steps, so the
/// name/number and embedding rewrites stay inside each dialect's grammar.
pub fn arb_expr(dialect: Dialect) -> BoxedStrategy<String> {
    match dialect {
        Dialect::Vixie | Dialect::Gha | Dialect::K8s => arb_cron5(6, true),
        Dialect::Posix => arb_cron5(6, false),
        Dialect::Quartz => arb_quartz6(),
        Dialect::Spring => arb_spring6(),
        Dialect::Aws => Just("cron(0 0 1 1 ? 2027)".to_string()).boxed(),
        Dialect::Systemd => Just("*-*-* 00:00:00".to_string()).boxed(),
    }
}

/// A short half-open UTC window `[from, to)` at or after 2200-01-01.
///
/// MR-07 needs 2200 and later because that is where the tzdb tail rules make
/// zoned fire sets repeat with the Gregorian calendar.
pub fn arb_window() -> BoxedStrategy<(Timestamp, Timestamp)> {
    let start = 7_258_118_400i64; // 2200-01-01T00:00:00Z
    let end = 10_413_792_000i64; // 2300-01-01T00:00:00Z
    (start..end, 1i64..=31)
        .prop_map(|(from, days)| {
            let from = Timestamp::from_second(from).expect("window start is in range");
            let to = Timestamp::from_second(from.as_second() + days * 86_400)
                .expect("window end is in range");
            (from, to)
        })
        .boxed()
}
