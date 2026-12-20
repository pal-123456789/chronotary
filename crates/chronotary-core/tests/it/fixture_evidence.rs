//! INN-05: the edge-fixture evidence lint, oracle triangulation, area floor and
//! computed evidence profile. This module is test-only and writes no docs marker.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OZone, fire_set, fires_at};
use jiff::Timestamp;

use crate::oracle_fixtures::{load_manifest, repo_root};

/// Phrases that turn a derivation into a transcript of a run.
pub(crate) const TRANSCRIPT_PHRASES: [&str; 8] = [
    "chronotary prints",
    "the program prints",
    "as observed",
    "output is",
    "the tool says",
    "copied from",
    "pasted",
    "chronotary output",
];

/// Ops whose `hand` rows the oracle can recompute.
pub(crate) const TRIANGULATION_OPS: [&str; 8] = [
    "next", "list", "count", "eq", "never", "overlap", "subset", "rare",
];

/// The bounded window used for oracle triangulation of a decision row.
pub(crate) const TRIANGULATION_WINDOW_DAYS: i64 = 400;

/// One `[[case]]` row of `fixtures/edge/*.toml`, with its raw value.
#[derive(Debug, Clone)]
pub(crate) struct FixtureRow {
    /// EC id, or `<no id>` when the row omits it.
    pub(crate) id: String,
    /// Driver operation.
    pub(crate) op: String,
    /// Raw TOML value for the op-specific fields.
    pub(crate) value: toml::Value,
    /// `judges.toml` rows are exempt from the required evidence metadata.
    pub(crate) exempt: bool,
}

impl FixtureRow {
    /// The evidence class written on the row.
    pub(crate) fn evidence(&self) -> Option<&str> {
        self.value.get("evidence").and_then(toml::Value::as_str)
    }

    /// The derivation text written on the row.
    pub(crate) fn derivation(&self) -> Option<&str> {
        self.value.get("derivation").and_then(toml::Value::as_str)
    }

    /// The source field written on the row.
    pub(crate) fn source(&self) -> Option<&str> {
        self.value.get("source").and_then(toml::Value::as_str)
    }

    /// Whether the row expects the input to be accepted by its driver.
    pub(crate) fn accepted(&self) -> Option<bool> {
        let expect = self.value.get("expect")?;
        if let Some(ok) = expect.get("ok").and_then(toml::Value::as_bool) {
            return Some(ok);
        }
        if let Some(exit) = expect.get("exit").and_then(toml::Value::as_integer) {
            return Some(matches!(exit, 0 | 1 | 3));
        }
        if expect.get("never").is_some() {
            return Some(true);
        }
        None
    }
}

/// The computed evidence profile; the P-034 docs-check owns the docs marker.
#[derive(Debug, Default)]
pub(crate) struct EvidenceProfile {
    /// Number of non-judge rows counted.
    pub(crate) total: usize,
    /// Counts keyed by the exact evidence class.
    pub(crate) counts: BTreeMap<String, usize>,
    /// Hand rows whose expected value was recomputed by the oracle.
    pub(crate) cross_graded: usize,
}

impl EvidenceProfile {
    /// A deterministic one-line profile for tests and diagnostics.
    pub(crate) fn line(&self) -> String {
        let parts: Vec<String> = self
            .counts
            .iter()
            .map(|(class, count)| format!("{class}={count}"))
            .collect();
        format!(
            "rows={} ({}); hand cross-graded={}",
            self.total,
            parts.join(", "),
            self.cross_graded
        )
    }
}

/// Load every `fixtures/edge/*.toml` row from the repository.
pub(crate) fn load_fixture_rows() -> Result<Vec<FixtureRow>, String> {
    load_fixture_rows_from_dir(&repo_root().join("fixtures/edge"))
}

fn load_fixture_rows_from_dir(dir: &Path) -> Result<Vec<FixtureRow>, String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("toml") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut rows = Vec::new();
    for path in paths {
        let text =
            fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("<fixture>")
            .to_owned();
        rows.extend(parse_rows(&file, &text)?);
    }
    Ok(rows)
}

/// Parse the `[[case]]` rows of one fixture file, without validating evidence.
pub(crate) fn parse_rows(file: &str, text: &str) -> Result<Vec<FixtureRow>, String> {
    let table: toml::Table =
        toml::from_str(text).map_err(|error| format!("{file}: invalid TOML: {error}"))?;
    let Some(case) = table.get("case") else {
        return Ok(Vec::new());
    };
    let array = case
        .as_array()
        .ok_or_else(|| format!("{file}: `case` must be an array of tables"))?;
    let exempt = file == "judges.toml";
    let mut rows = Vec::new();
    for raw in array {
        let raw_table = raw
            .as_table()
            .ok_or_else(|| format!("{file}: a case is not a table"))?;
        let id = raw_table
            .get("id")
            .and_then(toml::Value::as_str)
            .unwrap_or("<no id>")
            .to_owned();
        let op = raw_table
            .get("op")
            .and_then(toml::Value::as_str)
            .unwrap_or("")
            .to_owned();
        rows.push(FixtureRow {
            id,
            op,
            value: raw.clone(),
            exempt,
        });
    }
    Ok(rows)
}

/// Oracle ids present in the manifest and backed by a non-empty answer file.
pub(crate) fn known_foreign_oracles(root: &Path) -> Result<BTreeSet<String>, String> {
    let manifest = load_manifest(root)?;
    let mut known = BTreeSet::new();
    for entry in &manifest.oracles {
        if entry.answer_lines > 0 && root.join(&entry.answer_file).is_file() {
            known.insert(entry.oracle.clone());
        }
    }
    Ok(known)
}

/// Lint every row's evidence class, citations and derivation text.
pub(crate) fn lint_rows(
    rows: &[FixtureRow],
    known_foreign: &BTreeSet<String>,
) -> Result<(), String> {
    let mut errors = Vec::new();
    for row in rows {
        if let Err(error) = lint_row(row, known_foreign) {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn lint_row(row: &FixtureRow, known_foreign: &BTreeSet<String>) -> Result<(), String> {
    let id = &row.id;
    let evidence = row.evidence();
    if row.exempt && evidence.is_none() && row.derivation().is_none() && row.source().is_none() {
        return Ok(());
    }
    let evidence = evidence.ok_or_else(|| format!("case {id}: evidence is missing"))?;
    validate_evidence_class(id, evidence, known_foreign)?;
    let cites = string_list(row.value.get("cites"), &format!("case {id}: cites"))?;
    if evidence == "spec" && cites.as_ref().is_none_or(Vec::is_empty) {
        return Err(format!(
            "case {id}: evidence = \"spec\" requires a non-empty cites list"
        ));
    }
    let source = row
        .source()
        .ok_or_else(|| format!("case {id}: source is missing"))?;
    if source.trim().is_empty() {
        return Err(format!("case {id}: source is empty"));
    }
    let derivation = row
        .derivation()
        .ok_or_else(|| format!("case {id}: derivation is missing"))?;
    validate_derivation(id, evidence, derivation)
}

fn validate_evidence_class(
    id: &str,
    evidence: &str,
    known_foreign: &BTreeSet<String>,
) -> Result<(), String> {
    if matches!(evidence, "hand" | "oracle" | "iana" | "spec" | "property") {
        return Ok(());
    }
    if let Some(oracle) = evidence.strip_prefix("foreign:") {
        if oracle.is_empty() {
            return Err(format!("case {id}: foreign evidence has no oracle id"));
        }
        if known_foreign.contains(oracle) {
            return Ok(());
        }
        return Err(format!(
            "case {id}: foreign oracle {oracle} is not in the manifest with committed answers"
        ));
    }
    Err(format!(
        "case {id}: evidence {evidence:?} is not an allowed class"
    ))
}

fn string_list(value: Option<&toml::Value>, label: &str) -> Result<Option<Vec<String>>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let array = value
        .as_array()
        .ok_or_else(|| format!("{label} must be an array of strings"))?;
    let mut out = Vec::new();
    for item in array {
        let text = item
            .as_str()
            .ok_or_else(|| format!("{label} must contain only strings"))?;
        if text.trim().is_empty() {
            return Err(format!("{label} contains an empty citation"));
        }
        out.push(text.to_owned());
    }
    Ok(Some(out))
}

fn validate_derivation(id: &str, evidence: &str, derivation: &str) -> Result<(), String> {
    if derivation.chars().count() < 20 {
        return Err(format!(
            "case {id}: derivation is shorter than 20 characters"
        ));
    }
    let lowered = derivation.to_ascii_lowercase();
    for phrase in TRANSCRIPT_PHRASES {
        if lowered.contains(phrase) {
            return Err(format!(
                "case {id}: derivation contains the transcript phrase {phrase:?}"
            ));
        }
    }
    if evidence == "hand"
        && !has_citation(derivation)
        && !has_arithmetic(derivation)
        && !derivation.contains("oracle:")
    {
        return Err(format!(
            "case {id}: a hand derivation needs a citation id, arithmetic or an oracle stamp"
        ));
    }
    Ok(())
}

fn has_citation(text: &str) -> bool {
    text.contains("CIT-")
        || text.contains("DIV-")
        || (1..=8).any(|n| text.contains(&format!("R-0{n}")))
}

fn has_arithmetic(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(3).any(|window| {
        window[0].is_ascii_digit() && "+-*/=".contains(window[1]) && window[2].is_ascii_digit()
    })
}

/// Every EC area with five or more non-judge rows must contain a non-hand row.
pub(crate) fn area_floor(rows: &[FixtureRow]) -> Result<(), String> {
    let mut totals: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for row in rows {
        if row.exempt {
            continue;
        }
        let Some(area) = area_of(&row.id) else {
            continue;
        };
        let entry = totals.entry(area).or_default();
        entry.0 += 1;
        if row.evidence() != Some("hand") {
            entry.1 += 1;
        }
    }
    let mut errors = Vec::new();
    for (area, (total, non_hand)) in totals {
        if total >= 5 && non_hand == 0 {
            errors.push(format!("area {area} has {total} rows and all are hand"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

fn area_of(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("EC-")?;
    let (area, tail) = rest.split_once('-')?;
    let valid_area = !area.is_empty()
        && area.len() <= 6
        && area
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit());
    let valid_tail = tail.len() == 3 && tail.chars().all(|ch| ch.is_ascii_digit());
    (valid_area && valid_tail).then_some(area)
}

/// Build the evidence profile from the non-judge rows and the cross-graded count.
pub(crate) fn evidence_profile(rows: &[FixtureRow], cross_graded: usize) -> EvidenceProfile {
    let mut profile = EvidenceProfile {
        cross_graded,
        ..EvidenceProfile::default()
    };
    for row in rows {
        if row.exempt {
            continue;
        }
        let class = row.evidence().unwrap_or("missing").to_owned();
        profile.total += 1;
        *profile.counts.entry(class).or_default() += 1;
    }
    profile
}

/// Recompute every triangulable `hand` row and return how many were cross-graded.
pub(crate) fn triangulate_hand_rows(rows: &[FixtureRow]) -> Result<usize, String> {
    let mut cross_graded = 0;
    for row in rows {
        if row.exempt || row.evidence() != Some("hand") {
            continue;
        }
        if !TRIANGULATION_OPS.contains(&row.op.as_str()) {
            continue;
        }
        if triangulate_row(row)? {
            cross_graded += 1;
        }
    }
    Ok(cross_graded)
}

fn triangulate_row(row: &FixtureRow) -> Result<bool, String> {
    match row.op.as_str() {
        "eq" => triangulate_eq(row),
        "never" => triangulate_never(row),
        other => Err(format!(
            "case {}: triangulation for op {other} is not implemented in this lane",
            row.id
        )),
    }
}

struct Side {
    schedule: chronotary_oracle::OracleSchedule,
    zone: OZone,
    row: &'static str,
}

fn oracle_dialect(dialect: &str, runtime: Option<&str>) -> Option<ODialect> {
    match dialect {
        "vixie" => Some(if runtime == Some("cronie") {
            ODialect::Cronie
        } else {
            ODialect::Vixie
        }),
        "posix" => Some(ODialect::Posix),
        "gha" => Some(ODialect::Gha),
        "k8s" | "robfig" => Some(ODialect::K8s),
        "quartz" => Some(ODialect::Quartz),
        _ => None,
    }
}

fn oracle_zone(tz: Option<&str>) -> Option<OZone> {
    match tz {
        None | Some("UTC" | "Etc/UTC" | "Z" | "GMT") => Some(OZone::Utc),
        Some(text) if text.starts_with('+') || text.starts_with('-') => {
            parse_fixed_offset(text).map(OZone::Fixed)
        }
        Some(text) if !text.is_empty() => Some(OZone::Iana(text.to_owned())),
        _ => None,
    }
}

fn parse_fixed_offset(text: &str) -> Option<i32> {
    let (sign, rest) = if let Some(rest) = text.strip_prefix('+') {
        (1, rest)
    } else {
        let rest = text.strip_prefix('-')?;
        (-1, rest)
    };
    let (hours, minutes) = rest.split_once(':')?;
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 23 || minutes > 59 {
        return None;
    }
    Some(sign * (hours * 3_600 + minutes * 60))
}

fn policy_row_for(dialect: &str, runtime: Option<&str>, zone: &OZone) -> &'static str {
    if matches!(zone, OZone::Utc | OZone::Fixed(_)) {
        return "utc";
    }
    match (dialect, runtime) {
        ("vixie", Some("cronie")) => "cronie.sys",
        ("vixie", Some("debian")) => "debian.sys",
        ("vixie", Some("vixie4")) => "vixie4.sys",
        ("k8s" | "robfig", _) => "k8s",
        ("quartz", _) => "quartz",
        ("gha", _) => "gha-tz",
        _ => "utc",
    }
}

fn parse_side(table: &toml::Table, top_tz: Option<&str>) -> Result<Option<Side>, String> {
    let expr = table
        .get("expr")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| "side has no expr".to_owned())?;
    let dialect_name = table
        .get("dialect")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| "side has no dialect".to_owned())?;
    let runtime = table.get("runtime").and_then(toml::Value::as_str);
    let dialect = oracle_dialect(dialect_name, runtime)
        .ok_or_else(|| format!("oracle does not model dialect {dialect_name:?}"))?;
    let tz = table.get("tz").and_then(toml::Value::as_str).or(top_tz);
    let Some(zone) = oracle_zone(tz) else {
        return Ok(None);
    };
    let row = policy_row_for(dialect_name, runtime, &zone);
    let schedule =
        parse_text(dialect, expr).map_err(|error| format!("oracle rejected {expr:?}: {error}"))?;
    Ok(Some(Side {
        schedule,
        zone,
        row,
    }))
}

fn parse_instant(row: &FixtureRow, text: Option<&str>, field: &str) -> Result<Timestamp, String> {
    let text = text.ok_or_else(|| format!("case {}: missing {field}", row.id))?;
    text.parse::<Timestamp>().map_err(|error| {
        format!(
            "case {}: {field} {text:?} is not an instant: {error}",
            row.id
        )
    })
}

fn triangulate_eq(row: &FixtureRow) -> Result<bool, String> {
    let value = &row.value;
    let now = parse_instant(row, value.get("now").and_then(toml::Value::as_str), "now")?;
    let left_table = value
        .get("left")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("case {}: eq row has no left table", row.id))?;
    let right_table = value
        .get("right")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("case {}: eq row has no right table", row.id))?;
    let top_tz = value.get("tz").and_then(toml::Value::as_str);
    let Some(left) =
        parse_side(left_table, top_tz).map_err(|error| format!("case {}: {error}", row.id))?
    else {
        return Ok(false);
    };
    let Some(right) =
        parse_side(right_table, top_tz).map_err(|error| format!("case {}: {error}", row.id))?
    else {
        return Ok(false);
    };
    let expect = value
        .get("expect")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| format!("case {}: eq row has no expect table", row.id))?;
    let verdict = expect
        .get("verdict")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("case {}: eq row has no verdict", row.id))?;
    match verdict {
        "not_equal" => triangulate_not_equal(row, expect, &left, &right),
        "equal" => triangulate_equal(row, expect, &left, &right, now),
        other => Err(format!("case {}: unknown eq verdict {other:?}", row.id)),
    }
}

fn triangulate_not_equal(
    row: &FixtureRow,
    expect: &toml::Table,
    left: &Side,
    right: &Side,
) -> Result<bool, String> {
    let witness_text = expect
        .get("witness")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("case {}: not_equal row has no witness", row.id))?;
    let witness = witness_text
        .parse::<Timestamp>()
        .map_err(|error| format!("case {}: witness {witness_text:?}: {error}", row.id))?;
    let at = witness.as_second();
    let left_fires = fires_at(&left.schedule, &left.zone, left.row, at)
        .map_err(|error| format!("case {}: oracle left: {error}", row.id))?;
    let right_fires = fires_at(&right.schedule, &right.zone, right.row, at)
        .map_err(|error| format!("case {}: oracle right: {error}", row.id))?;
    if left_fires == right_fires {
        return Err(format!(
            "case {}: expected not_equal at witness {witness_text} but oracle fires_at left={left_fires} right={right_fires}; derivation: {}",
            row.id,
            row.derivation().unwrap_or("")
        ));
    }
    Ok(true)
}

fn triangulate_equal(
    row: &FixtureRow,
    _expect: &toml::Table,
    left: &Side,
    right: &Side,
    now: Timestamp,
) -> Result<bool, String> {
    let start = now.as_second();
    let end = start
        .checked_add(TRIANGULATION_WINDOW_DAYS * 86_400)
        .ok_or_else(|| format!("case {}: triangulation window overflows", row.id))?;
    let left_set = fire_set(&left.schedule, &left.zone, left.row, start, end)
        .map_err(|error| format!("case {}: oracle left: {error}", row.id))?;
    let right_set = fire_set(&right.schedule, &right.zone, right.row, start, end)
        .map_err(|error| format!("case {}: oracle right: {error}", row.id))?;
    if left_set != right_set {
        let detail = first_difference(&left_set, &right_set);
        return Err(format!(
            "case {}: expected equal but oracle fire sets differ over {} days: {detail}; derivation: {}",
            row.id,
            TRIANGULATION_WINDOW_DAYS,
            row.derivation().unwrap_or("")
        ));
    }
    Ok(true)
}

fn first_difference(left: &BTreeSet<i64>, right: &BTreeSet<i64>) -> String {
    match left.symmetric_difference(right).next().copied() {
        Some(instant) => format!(
            "first difference at {instant} (left_fires={}, right_fires={})",
            left.contains(&instant),
            right.contains(&instant)
        ),
        None => "sets are equal".to_owned(),
    }
}

fn triangulate_never(row: &FixtureRow) -> Result<bool, String> {
    let value = &row.value;
    let now = parse_instant(row, value.get("now").and_then(toml::Value::as_str), "now")?;
    let expr = value
        .get("expr")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("case {}: never row has no expr", row.id))?;
    let dialect_name = value
        .get("dialect")
        .and_then(toml::Value::as_str)
        .ok_or_else(|| format!("case {}: never row has no dialect", row.id))?;
    let runtime = value.get("runtime").and_then(toml::Value::as_str);
    let dialect = oracle_dialect(dialect_name, runtime).ok_or_else(|| {
        format!(
            "case {}: oracle does not model dialect {dialect_name:?}",
            row.id
        )
    })?;
    let Some(zone) = oracle_zone(value.get("tz").and_then(toml::Value::as_str)) else {
        return Ok(false);
    };
    let policy = policy_row_for(dialect_name, runtime, &zone);
    let schedule = parse_text(dialect, expr)
        .map_err(|error| format!("case {}: oracle rejected {expr:?}: {error}", row.id))?;
    let expected = value
        .get("expect")
        .and_then(|expect| expect.get("never"))
        .and_then(toml::Value::as_bool)
        .ok_or_else(|| format!("case {}: never row has no expect.never", row.id))?;
    let start = now.as_second();
    let end = start
        .checked_add(TRIANGULATION_WINDOW_DAYS * 86_400)
        .ok_or_else(|| format!("case {}: triangulation window overflows", row.id))?;
    let set = fire_set(&schedule, &zone, policy, start, end)
        .map_err(|error| format!("case {}: oracle: {error}", row.id))?;
    match (expected, set.is_empty()) {
        (true, false) => Err(format!(
            "case {}: expected never but oracle fires at {}; derivation: {}",
            row.id,
            set.iter().next().copied().unwrap_or(0),
            row.derivation().unwrap_or("")
        )),
        (false, true) => Err(format!(
            "case {}: expected a firing but oracle found none in {} days; derivation: {}",
            row.id,
            TRIANGULATION_WINDOW_DAYS,
            row.derivation().unwrap_or("")
        )),
        _ => Ok(true),
    }
}

static NEXT_TEMP: AtomicUsize = AtomicUsize::new(0);

struct TempFixture {
    path: PathBuf,
}

impl TempFixture {
    fn new(name: &str, text: &str) -> Self {
        let id = NEXT_TEMP.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!(
            "chronotary-evidence-{name}-{}-{id}.toml",
            std::process::id()
        ));
        fs::write(&path, text).expect("write temp fixture");
        Self { path }
    }

    fn rows(&self) -> Result<Vec<FixtureRow>, String> {
        let text = fs::read_to_string(&self.path).expect("read temp fixture");
        parse_rows("temp.toml", &text)
    }
}

impl Drop for TempFixture {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn sample_row(id: &str, evidence: &str) -> String {
    format!(
        r#"[[case]]
id = "{id}"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = {{ ok = true }}
derivation = "R-01 2.4: all five stars set both day star flags."
source = "MOD-03 EC-VIX-001"
evidence = "{evidence}"
"#
    )
}

/// T-18-140 / EC-TST-019: a row without evidence fails loading and names the id.
#[test]
fn t_18_140_missing_evidence_fails_loading_naming_the_id() {
    let text = r#"
[[case]]
id = "EC-TST-901"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "R-01 2.4: all five stars set both day star flags."
source = "MOD-03 EC-VIX-001"
"#;
    let temp = TempFixture::new("missing-evidence", text);
    let rows = temp.rows().expect("temporary TOML parses");
    let error = lint_rows(&rows, &BTreeSet::new()).expect_err("missing evidence must fail");
    assert!(error.contains("EC-TST-901"), "error was {error}");
    assert!(error.contains("evidence"), "error was {error}");
}

/// The real edge fixtures must pass the evidence lint with the committed manifest.
#[test]
fn edge_fixture_rows_pass_the_evidence_lint() {
    let root = repo_root();
    let rows = load_fixture_rows().expect("fixtures/edge loads");
    let known = known_foreign_oracles(&root).expect("oracle manifest loads");
    lint_rows(&rows, &known).expect("every edge row must pass the evidence lint");
}

/// T-18-141 / EC-TST-020: a hand derivation with a transcript phrase fails the lint.
#[test]
fn t_18_141_hand_derivation_with_transcript_phrase_fails_lint() {
    let text = r#"
[[case]]
id = "EC-TST-902"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "the program prints that five stars are accepted, so it must be right"
source = "MOD-03 EC-VIX-001"
evidence = "hand"
"#;
    let temp = TempFixture::new("transcript", text);
    let rows = temp.rows().expect("temporary TOML parses");
    let error = lint_rows(&rows, &BTreeSet::new()).expect_err("a transcript phrase must fail");
    assert!(error.contains("EC-TST-902"), "error was {error}");
    assert!(error.contains("transcript phrase"), "error was {error}");
}

/// T-18-142 / EC-TST-021: a hand row the oracle contradicts fails triangulation and prints both values.
#[test]
fn t_18_142_hand_row_contradicted_by_oracle_fails_triangulation() {
    let text = r#"
[[case]]
id = "EC-TST-903"
op = "eq"
now = "2026-12-18T18:00:00Z"
left = { expr = "0 0 * * *", dialect = "vixie", runtime = "cronie" }
right = { expr = "0 0 * * *", dialect = "vixie", runtime = "cronie" }
expect = { exit = 1, verdict = "not_equal", witness = "2026-12-19T00:00:00Z", certified = true }
derivation = "R-05 2.1: this deliberately wrong row claims two equal schedules differ at the witness."
source = "hand"
evidence = "hand"
"#;
    let temp = TempFixture::new("contradiction", text);
    let rows = temp.rows().expect("temporary TOML parses");
    let error = triangulate_hand_rows(&rows).expect_err("the oracle must contradict the row");
    assert!(error.contains("EC-TST-903"), "error was {error}");
    assert!(error.contains("left=true right=true"), "error was {error}");
    assert!(
        error.contains("deliberately wrong row"),
        "error was {error}"
    );
}

/// T-18-143 / EC-TST-022: an area with five or more all-hand rows fails the area floor.
#[test]
fn t_18_143_area_with_five_hand_rows_fails_area_floor() {
    let mut text = String::new();
    for number in 1..=5 {
        text.push_str(&sample_row(&format!("EC-ABC-{number:03}"), "hand"));
        text.push('\n');
    }
    let temp = TempFixture::new("area-floor", &text);
    let rows = temp.rows().expect("temporary TOML parses");
    let error = area_floor(&rows).expect_err("five all-hand rows must fail the floor");
    assert!(error.contains("ABC"), "error was {error}");
    assert!(error.contains('5'), "error was {error}");
}

/// The real edge fixtures must satisfy the area floor after the evidence audit.
#[test]
fn edge_fixtures_meet_the_area_floor() {
    let rows = load_fixture_rows().expect("fixtures/edge loads");
    area_floor(&rows).expect("every area with five or more rows has a non-hand row");
}

/// T-18-144 / EC-TST-021: the profile counts every row and reports cross-graded hand rows.
#[test]
fn t_18_144_evidence_profile_counts_every_row_and_cross_graded_hand_rows() {
    let mut text = sample_row("EC-TST-911", "hand");
    text.push('\n');
    text.push_str(
        r#"[[case]]
id = "EC-TST-912"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "R-02 G7: five stars are accepted by the GitHub Actions grammar."
source = "spec"
evidence = "spec"
cites = ["R-02 G7"]

[[case]]
id = "EC-TST-913"
op = "parse"
expr = "* * * * *"
dialect = "k8s"
expect = { ok = true }
derivation = "foreign:robfig-v3.0.1: five stars parse as an all-fields schedule."
source = "spec"
evidence = "foreign:robfig-v3.0.1"
"#,
    );
    let temp = TempFixture::new("profile", &text);
    let rows = temp.rows().expect("temporary TOML parses");
    let known: BTreeSet<String> = ["robfig-v3.0.1".to_owned()].into_iter().collect();
    lint_rows(&rows, &known).expect("the synthetic profile rows are valid");
    let profile = evidence_profile(&rows, 1);
    assert_eq!(profile.total, 3);
    assert_eq!(profile.counts.get("hand").copied(), Some(1));
    assert_eq!(profile.counts.get("spec").copied(), Some(1));
    assert_eq!(
        profile.counts.get("foreign:robfig-v3.0.1").copied(),
        Some(1)
    );
    assert_eq!(profile.cross_graded, 1);
    let line = profile.line();
    assert!(line.contains("rows=3"), "line was {line}");
    assert!(line.contains("hand cross-graded=1"), "line was {line}");
}

/// Every hand decision row in the real fixtures must be recomputed by the oracle.
#[test]
fn hand_decision_rows_are_triangulated_by_the_oracle() {
    let rows = load_fixture_rows().expect("fixtures/edge loads");
    let cross_graded =
        triangulate_hand_rows(&rows).expect("hand decision rows must agree with the oracle");
    assert!(cross_graded > 0, "no hand decision row was triangulated");
    let profile = evidence_profile(&rows, cross_graded);
    println!("evidence profile: {}", profile.line());
    assert_eq!(profile.total, rows.iter().filter(|row| !row.exempt).count());
    assert_eq!(
        profile.counts.values().sum::<usize>(),
        profile.total,
        "the profile must count every row exactly once"
    );
}
