//! The smallest fixture driver: it loads `fixtures/edge/*.toml`, selects the
//! `op = "parse"` rows and runs them against the CLI binary.
//!
//! The comparison test is ignored while the `parse` command is a stub. When
//! `core::parse` is connected, remove the `#[ignore]` and every row must pass.

use std::path::{Path, PathBuf};
use std::process::Command;

use chronotary_core::{ErrorCode, escape_for_display};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    op: String,
    expr: String,
    dialect: String,
    #[serde(default)]
    runtime: Option<String>,
    #[serde(default)]
    tz: Option<String>,
    expect: Expect,
    derivation: String,
    source: String,
    evidence: String,
    #[serde(default)]
    cites: Option<Vec<String>>,
    #[serde(default)]
    revised: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    ok: bool,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    span: Option<[u32; 2]>,
    #[serde(default)]
    caret_col: Option<u32>,
    #[serde(default)]
    canonical: Option<String>,
}

#[derive(Debug)]
struct LocatedCase {
    case: Case,
    file: PathBuf,
    line: Option<usize>,
}

#[derive(Debug)]
struct Actual {
    ok: bool,
    code: Option<String>,
    span: Option<[u32; 2]>,
    caret_col: Option<u32>,
    canonical: Option<String>,
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("edge")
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

fn validate_case(case: &Case) -> Result<(), String> {
    validate_header(case)?;
    validate_evidence(case)?;
    validate_derivation(case)?;
    validate_expect(case)
}

fn validate_header(case: &Case) -> Result<(), String> {
    if case.id.is_empty() {
        return Err("id is empty".to_owned());
    }
    if case.op != "parse" {
        return Err(format!("op must be parse, found {:?}", case.op));
    }
    if case.dialect.is_empty() {
        return Err("dialect is empty".to_owned());
    }
    if let Some(runtime) = &case.runtime
        && runtime.is_empty()
    {
        return Err("runtime is empty".to_owned());
    }
    if case.source.is_empty() {
        return Err("source is empty".to_owned());
    }
    Ok(())
}

fn validate_evidence(case: &Case) -> Result<(), String> {
    let evidence = case.evidence.as_str();
    let valid_evidence = matches!(evidence, "hand" | "oracle" | "iana" | "spec" | "property")
        || evidence
            .strip_prefix("foreign:")
            .is_some_and(|oracle| !oracle.is_empty());
    if !valid_evidence {
        return Err(format!("evidence {evidence:?} is not an allowed class"));
    }
    if evidence == "spec" && case.cites.as_ref().is_none_or(Vec::is_empty) {
        return Err("evidence = \"spec\" requires a non-empty cites list".to_owned());
    }
    Ok(())
}

fn validate_derivation(case: &Case) -> Result<(), String> {
    if case.derivation.chars().count() < 20 {
        return Err("derivation is shorter than 20 characters".to_owned());
    }
    if case.revised.as_deref() == Some("") {
        return Err("revised must not be empty".to_owned());
    }
    let lowered = case.derivation.to_ascii_lowercase();
    for phrase in [
        "chronotary prints",
        "as observed",
        "output is",
        "the tool says",
        "copied from",
        "pasted",
    ] {
        if lowered.contains(phrase) {
            return Err(format!(
                "derivation contains the transcript phrase {phrase:?}"
            ));
        }
    }
    if case.evidence == "hand"
        && !has_citation(&case.derivation)
        && !has_arithmetic(&case.derivation)
    {
        return Err("a hand derivation needs a citation id or arithmetic".to_owned());
    }
    Ok(())
}

fn validate_expect(case: &Case) -> Result<(), String> {
    if case.expect.span.is_some_and(|[start, end]| start > end) {
        return Err("expect.span has start > end".to_owned());
    }
    if case.expect.caret_col == Some(0) {
        return Err("expect.caret_col is one-based".to_owned());
    }
    if !case.expect.ok && case.expect.code.is_none() {
        return Err("a failing row needs expect.code".to_owned());
    }
    Ok(())
}

fn find_id_line(text: &str, id: &str) -> Option<usize> {
    let needle = format!("id = \"{id}\"");
    text.lines()
        .position(|line| line.trim() == needle)
        .map(|index| index + 1)
}

fn parse_file(text: &str, path: &Path) -> Result<Vec<LocatedCase>, String> {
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
        let Some(op) = raw
            .as_table()
            .and_then(|table| table.get("op"))
            .and_then(toml::Value::as_str)
        else {
            // hostile.toml has its own schema and is driven by hostile.rs.
            continue;
        };
        if op != "parse" {
            continue;
        }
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
        validate_case(&case).map_err(|error| format!("{}: case {id}: {error}", path.display()))?;
        let line = find_id_line(text, &case.id);
        rows.push(LocatedCase {
            case,
            file: path.to_path_buf(),
            line,
        });
    }
    Ok(rows)
}

fn filter_rows(rows: Vec<LocatedCase>, filter: Option<&str>) -> Result<Vec<LocatedCase>, String> {
    match filter {
        Some(id) if !id.is_empty() => {
            let selected = rows
                .into_iter()
                .filter(|row| row.case.id == id)
                .collect::<Vec<_>>();
            if selected.is_empty() {
                Err(format!(
                    "CHRONOTARY_CASE={id}: no parse fixture row has that id"
                ))
            } else {
                Ok(selected)
            }
        }
        _ => Ok(rows),
    }
}

fn load_parse_rows() -> Result<Vec<LocatedCase>, String> {
    let dir = fixtures_dir();
    let entries = std::fs::read_dir(&dir)
        .map_err(|error| format!("cannot read {}: {error}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("cannot read a fixture entry: {error}"))?;
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("toml")
            && path.file_name().and_then(|name| name.to_str()) != Some("judges.toml")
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
    let filter = std::env::var("CHRONOTARY_CASE").ok();
    filter_rows(rows, filter.as_deref())
}

fn span_and_caret(span: Option<&serde_json::Value>) -> (Option<[u32; 2]>, Option<u32>) {
    let Some(span) = span else {
        return (None, None);
    };
    let start = span
        .get("start")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let end = span
        .get("end")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let caret = span
        .get("col_char")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok());
    let range = match (start, end) {
        (Some(start), Some(end)) => Some([start, end]),
        _ => None,
    };
    (range, caret)
}

fn actual_from_json(value: &serde_json::Value) -> Option<Actual> {
    if let Some(error) = value.get("error") {
        let code = error
            .get("code")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
        let (span, caret_col) = span_and_caret(error.get("span"));
        return Some(Actual {
            ok: false,
            code,
            span,
            caret_col,
            canonical: None,
        });
    }
    let ok = value.get("ok").and_then(serde_json::Value::as_bool)?;
    let first = value
        .get("diagnostics")
        .and_then(serde_json::Value::as_array)
        .and_then(|diagnostics| diagnostics.first());
    let code = first
        .and_then(|diagnostic| diagnostic.get("code"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let (span, caret_col) = first.map_or((None, None), |diagnostic| {
        span_and_caret(diagnostic.get("span"))
    });
    let canonical = value
        .get("ir")
        .and_then(|ir| ir.get("canonical"))
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Some(Actual {
        ok,
        code,
        span,
        caret_col,
        canonical,
    })
}

fn expected_exit(case: &Case) -> Option<u8> {
    if case.expect.ok {
        return Some(0);
    }
    let code = case.expect.code.as_deref()?;
    ErrorCode::ALL
        .iter()
        .find(|candidate| candidate.as_str() == code)
        .map(|candidate| candidate.exit_class() as u8)
}

fn describe_expect(expect: &Expect) -> String {
    let mut parts = vec![format!("ok={}", expect.ok)];
    if let Some(code) = &expect.code {
        parts.push(format!("code={code}"));
    }
    if let Some([start, end]) = expect.span {
        parts.push(format!("span=[{start}, {end}]"));
    }
    if let Some(caret) = expect.caret_col {
        parts.push(format!("caret_col={caret}"));
    }
    if let Some(canonical) = &expect.canonical {
        parts.push(format!("canonical={canonical}"));
    }
    parts.join(", ")
}

fn failure_block(located: &LocatedCase, expected: &str, got: &str) -> String {
    let case = &located.case;
    let runtime = case.runtime.as_deref().unwrap_or("default");
    let line = located
        .line
        .map_or_else(|| "?".to_owned(), |line| line.to_string());
    let expr = escape_for_display(&case.expr);
    format!(
        "{id}  parse  {dialect}/{runtime}  \"{expr}\"\n  expected  {expected}\n  got       {got}\n  why       {why}\n  source    {source}\n  file      {file}:{line}\n  rerun     CHRONOTARY_CASE={id} cargo test -p chronotary-cli --test it edge\n            (PowerShell: $env:CHRONOTARY_CASE='{id}'; cargo test -p chronotary-cli --test it edge)",
        id = case.id,
        dialect = case.dialect,
        why = case.derivation,
        source = case.source,
        file = located.file.display(),
    )
}

fn run_parse_command(located: &LocatedCase) -> Result<std::process::Output, String> {
    let case = &located.case;
    let mut command = Command::new(env!("CARGO_BIN_EXE_chronotary"));
    command
        .arg("parse")
        .arg(&case.expr)
        .arg("--dialect")
        .arg(&case.dialect);
    if let Some(runtime) = &case.runtime {
        command.arg("--runtime").arg(runtime);
    }
    if let Some(tz) = &case.tz {
        command.arg("--tz").arg(tz);
    }
    command.arg("--format").arg("json");
    command.output().map_err(|error| {
        failure_block(
            located,
            "chronotary runs",
            &format!("could not start the binary: {error}"),
        )
    })
}

fn decode_actual(located: &LocatedCase, output: &std::process::Output) -> Result<Actual, String> {
    if !output.stderr.is_empty() {
        return Err(failure_block(
            located,
            "empty stderr in JSON mode",
            &format!("stderr: {}", String::from_utf8_lossy(&output.stderr)),
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|error| {
        failure_block(
            located,
            "one JSON document on stdout",
            &format!(
                "stdout: {:?} ({error})",
                String::from_utf8_lossy(&output.stdout)
            ),
        )
    })?;
    actual_from_json(&value).ok_or_else(|| {
        failure_block(
            located,
            "a parse or error JSON document",
            &format!("stdout: {}", String::from_utf8_lossy(&output.stdout)),
        )
    })
}

fn collect_mismatches(case: &Case, actual: &Actual, exit_status: Option<i32>) -> Vec<String> {
    let mut mismatches = Vec::new();
    if actual.ok != case.expect.ok {
        mismatches.push(format!("ok expected {} got {}", case.expect.ok, actual.ok));
    }
    if let Some(expected) = &case.expect.code
        && actual.code.as_deref() != Some(expected.as_str())
    {
        mismatches.push(format!(
            "code expected {expected} got {}",
            actual.code.as_deref().unwrap_or("<none>")
        ));
    }
    if let Some(expected) = case.expect.span
        && actual.span != Some(expected)
    {
        mismatches.push(format!("span expected {expected:?} got {:?}", actual.span));
    }
    if let Some(expected) = case.expect.caret_col
        && actual.caret_col != Some(expected)
    {
        mismatches.push(format!(
            "caret_col expected {expected} got {:?}",
            actual.caret_col
        ));
    }
    if let Some(expected) = &case.expect.canonical
        && actual.canonical.as_deref() != Some(expected.as_str())
    {
        mismatches.push(format!(
            "canonical expected {expected:?} got {:?}",
            actual.canonical
        ));
    }
    match expected_exit(case) {
        Some(expected_exit) => {
            if exit_status != Some(i32::from(expected_exit)) {
                mismatches.push(format!("exit expected {expected_exit} got {exit_status:?}"));
            }
        }
        None => mismatches.push(format!(
            "no known E-code gives an exit status for {:?}",
            case.expect.code
        )),
    }
    mismatches
}

fn run_case(located: &LocatedCase) -> Result<(), String> {
    let case = &located.case;
    let output = run_parse_command(located)?;
    let actual = decode_actual(located, &output)?;
    let mismatches = collect_mismatches(case, &actual, output.status.code());
    if mismatches.is_empty() {
        Ok(())
    } else {
        Err(failure_block(
            located,
            &describe_expect(&case.expect),
            &mismatches.join("; "),
        ))
    }
}

fn sample_case() -> Case {
    Case {
        id: "EC-VIX-001".to_owned(),
        op: "parse".to_owned(),
        expr: "* * * * *".to_owned(),
        dialect: "vixie".to_owned(),
        runtime: None,
        tz: None,
        expect: Expect {
            ok: true,
            code: None,
            span: None,
            caret_col: None,
            canonical: None,
        },
        derivation: "five stars is accepted by the vixie grammar (R-01 §3.1)".to_owned(),
        source: "hand".to_owned(),
        evidence: "hand".to_owned(),
        cites: None,
        revised: None,
    }
}

fn located(case: Case) -> LocatedCase {
    LocatedCase {
        case,
        file: PathBuf::from("fixtures/edge/parse.toml"),
        line: Some(1),
    }
}

/// Every parse fixture row must carry evidence and a checkable derivation.
#[test]
fn parse_fixture_rows_carry_evidence_and_derivations() {
    // An empty file is valid before the parser rows land; every loaded row has
    // already passed validate_case inside parse_file.
    let rows = load_parse_rows().expect("fixtures/edge must load");
    assert!(rows.iter().all(|row| !row.case.evidence.is_empty()));
}

/// Every parse fixture row must match the connected CLI parse command.
#[test]
fn parse_fixture_rows_match_the_cli_parse_command() {
    let rows = load_parse_rows().expect("fixtures/edge must load");
    assert!(
        !rows.is_empty(),
        "the parse driver must have rows to check once it is enabled"
    );
    let mut failures = Vec::new();
    for row in &rows {
        // A NUL cannot be passed in an OS argv on Windows or Unix; the core
        // edge driver still checks these E003/E004 rows through the library.
        if row.case.expr.contains('\0') {
            continue;
        }
        if let Err(block) = run_case(row) {
            failures.push(block);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn evidence_field_must_be_an_allowed_class() {
    let mut case = sample_case();
    case.evidence = "guess".to_owned();
    assert!(validate_case(&case).is_err());
}

#[test]
fn spec_evidence_requires_a_non_empty_cites_list() {
    let mut case = sample_case();
    case.evidence = "spec".to_owned();
    case.cites = None;
    assert!(validate_case(&case).is_err());
    case.cites = Some(vec!["CIT-TEST-01".to_owned()]);
    assert!(validate_case(&case).is_ok());
}

#[test]
fn hand_derivation_must_not_be_a_transcript_phrase() {
    let mut case = sample_case();
    case.derivation = "the tool says the expression is accepted".to_owned();
    assert!(validate_case(&case).is_err());
}

#[test]
fn unknown_expect_key_is_rejected_by_serde() {
    let text = r#"
id = "EC-VIX-001"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true, expct = "wrong" }
derivation = "five stars is accepted by the vixie grammar (R-01 §3.1)"
source = "hand"
evidence = "hand"
"#;
    assert!(toml::from_str::<Case>(text).is_err());
}

#[test]
fn missing_evidence_is_rejected_by_serde() {
    let text = r#"
id = "EC-VIX-001"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "five stars is accepted by the vixie grammar (R-01 §3.1)"
source = "hand"
"#;
    assert!(toml::from_str::<Case>(text).is_err());
}

#[test]
fn case_filter_selects_one_row_and_rejects_unknown_ids() {
    let rows = vec![located(sample_case())];
    let selected = filter_rows(rows, Some("EC-VIX-001")).expect("the row exists");
    assert_eq!(selected.len(), 1);
    let missing = filter_rows(vec![located(sample_case())], Some("EC-VIX-999"));
    assert!(missing.is_err());
}

#[test]
fn non_parse_rows_are_skipped_by_the_parse_driver() {
    let text = r#"
[[case]]
id = "EC-VIX-001"
op = "next"
expr = "* * * * *"
dialect = "vixie"
expect = { instants = [] }
derivation = "a non-parse row is owned by its own driver (R-01 §3.1)"
source = "hand"
evidence = "hand"
"#;
    let rows = parse_file(text, Path::new("fixtures/edge/other.toml")).expect("the file parses");
    assert!(rows.is_empty());
}
