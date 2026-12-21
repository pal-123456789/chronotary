//! `cargo xtask docs-check [--verify]`: rewrite `<!--V:name-->value<!--/V-->` markers.

use crate::cov_gate;
use crate::mutants;
use crate::readme_check;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask docs-check [--verify] [--mutants FILE]";
const MARKER_OPEN: &str = "<!--V:";
const MARKER_CLOSE: &str = "<!--/V-->";
const MARKER_NAMES: &[&str] = &[
    "advisories",
    "advisories_ignored",
    "agree_unruled",
    "book_commands",
    "census_classes",
    "corpus_crond_rows",
    "corpus_crontab_rows",
    "corpus_date",
    "corpus_dst_hypothetical_berlin",
    "corpus_dst_hypothetical_ny",
    "corpus_dst_zoned",
    "corpus_dst_zoned_hit",
    "corpus_gha_minute0",
    "corpus_gha_never_runs",
    "corpus_gha_never_runs_n",
    "corpus_gha_parse_errors",
    "corpus_gha_rows",
    "corpus_k8s_rows",
    "corpus_lints_table",
    "corpus_not_measured",
    "corpus_parse_ok",
    "corpus_quartz_lwh",
    "corpus_quartz_numbering",
    "corpus_quartz_qmark",
    "corpus_quartz_six_seven",
    "corpus_rows",
    "corpus_top_table",
    "corpus_yaml_errors",
    "cov_core",
    "cov_exclusions",
    "cov_oracle",
    "day_rules",
    "dep_count",
    "dep_unsafe",
    "div_count",
    "ec_count",
    "ec_fixture_rows",
    "evidence_profile",
    "fuzz_corpus_files",
    "kani_year_max",
    "kani_year_min",
    "mutation_kill",
    "mutants_as_of",
    "mutants_equivalent",
    "mutants_total",
    "oracle_agree",
    "oracle_count",
    "oracle_names",
    "oracle_lines",
    "oracle_table",
    "repro_sha256",
    "small_scope_strings",
    "supply_chain_as_of",
    "test_count",
];

/// One oracle entry of the aggregate fixture manifest.
#[derive(Debug, Deserialize)]
struct ManifestOracle {
    oracle: String,
    answer_file: String,
    answer_lines: usize,
}

/// The aggregate fixture manifest, limited to the keys the markers need.
#[derive(Debug, Deserialize)]
struct Manifest {
    schema: String,
    oracles: Vec<ManifestOracle>,
}

/// One `summary` line printed by the P-015 comparator.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SummaryRow {
    oracle: String,
    answers: usize,
    agree: usize,
    ruled: usize,
    mismatch: usize,
    not_computable: usize,
}

/// Per-oracle totals used by the count and table markers.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct OracleStats {
    answers: usize,
    agree: usize,
    ruled: usize,
    mismatch: usize,
    not_computable: usize,
}

/// One foreign oracle's measured totals, copied into `facts.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct OracleFact {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) queries: usize,
    pub(crate) agree: usize,
    pub(crate) ruled: usize,
}

/// Marker values together with the per-oracle rows and unruled total for facts.
pub(crate) struct Collected {
    pub(crate) values: BTreeMap<String, String>,
    pub(crate) oracles: Vec<OracleFact>,
    pub(crate) unruled: usize,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn load_manifest(root: &Path) -> Result<Manifest, String> {
    let path = root.join("fixtures/oracle/manifest.json");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    if manifest.schema != "chronotary/oracle-manifest/v1" {
        return Err(format!(
            "{}: schema {:?} is not chronotary/oracle-manifest/v1",
            path.display(),
            manifest.schema
        ));
    }
    Ok(manifest)
}

fn count_answer_lines(
    root: &Path,
    manifest: &Manifest,
) -> Result<(usize, BTreeMap<String, usize>), String> {
    let mut total = 0usize;
    let mut per_oracle = BTreeMap::new();
    for entry in &manifest.oracles {
        let path = root.join(&entry.answer_file);
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut lines = text.lines();
        lines
            .next()
            .ok_or_else(|| format!("{} is empty", entry.answer_file))?;
        let count = lines.filter(|line| !line.trim().is_empty()).count();
        if count != entry.answer_lines {
            return Err(format!(
                "{}: {count} answer lines, manifest says {}",
                entry.answer_file, entry.answer_lines
            ));
        }
        total = total.saturating_add(count);
        per_oracle.insert(entry.oracle.clone(), count);
    }
    Ok((total, per_oracle))
}

fn parse_number(key: &str, value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .map_err(|error| format!("comparator {key}={value:?}: {error}"))
}

fn parse_summary_row(line: &str) -> Result<Option<SummaryRow>, String> {
    let Some(rest) = line.strip_prefix("summary ") else {
        return Ok(None);
    };
    let Some((head, tail)) = rest.split_once(": ") else {
        return Err(format!("malformed comparator summary: {line}"));
    };
    let head_fields: Vec<&str> = head.split_whitespace().collect();
    if head_fields.len() != 3 {
        return Err(format!("malformed comparator summary head: {line}"));
    }
    let mut agree = None;
    let mut ruled = None;
    let mut mismatch = None;
    let mut not_computable = None;
    let mut answers = None;
    for token in tail.split_whitespace() {
        let Some((key, value)) = token.split_once('=') else {
            continue;
        };
        match key {
            "agree" => agree = Some(parse_number(key, value)?),
            "ruled" => ruled = Some(parse_number(key, value)?),
            "mismatch" => mismatch = Some(parse_number(key, value)?),
            "not-computable" => not_computable = Some(parse_number(key, value)?),
            "agree+ruled" => {
                let Some((_decided, rows_and_percent)) = value.split_once('/') else {
                    return Err(format!("malformed comparator decision token: {token}"));
                };
                let rows_text = rows_and_percent
                    .split_once('=')
                    .map_or(rows_and_percent, |(rows, _)| rows);
                answers = Some(parse_number("rows", rows_text)?);
            }
            _ => {}
        }
    }
    Ok(Some(SummaryRow {
        oracle: head_fields[0].to_string(),
        answers: answers.ok_or_else(|| format!("comparator summary lacks rows: {line}"))?,
        agree: agree.ok_or_else(|| format!("comparator summary lacks agree: {line}"))?,
        ruled: ruled.ok_or_else(|| format!("comparator summary lacks ruled: {line}"))?,
        mismatch: mismatch.ok_or_else(|| format!("comparator summary lacks mismatch: {line}"))?,
        not_computable: not_computable
            .ok_or_else(|| format!("comparator summary lacks not-computable: {line}"))?,
    }))
}

fn parse_summary(stdout: &str) -> Result<Vec<SummaryRow>, String> {
    let mut rows = Vec::new();
    for line in stdout.lines() {
        if let Some(row) = parse_summary_row(line)? {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        return Err("the comparator printed no summary rows".to_string());
    }
    Ok(rows)
}

/// One completed P-015 comparator run, with stdout kept even on failure.
pub(crate) struct ComparatorRun {
    pub(crate) success: bool,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

/// Run the P-015 comparator test and capture its output.
pub(crate) fn run_comparator_raw(root: &Path) -> Result<ComparatorRun, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "test",
            "--locked",
            "-p",
            "chronotary-core",
            "--test",
            "it",
            "oracle_differential_parse",
            "--",
            "--nocapture",
            "--test-threads=1",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("run the P-015 comparator test: {error}"))?;
    let stdout = String::from_utf8(output.stdout)
        .map_err(|error| format!("the comparator output is not UTF-8: {error}"))?;
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Ok(ComparatorRun {
        success: output.status.success(),
        stdout,
        stderr,
    })
}

fn run_comparator(root: &Path) -> Result<String, String> {
    let run = run_comparator_raw(root)?;
    if !run.success {
        return Err(format!(
            "the P-015 comparator test failed:\n{}",
            tail(run.stderr.trim(), 2_000)
        ));
    }
    Ok(run.stdout)
}

fn tail(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    let mut start = text.len() - limit;
    while start < text.len() && !text.is_char_boundary(start) {
        start += 1;
    }
    &text[start..]
}

fn oracle_fact(id: &str, stat: &OracleStats) -> OracleFact {
    let version = id
        .split_once('-')
        .map_or(id.to_string(), |(_, version)| version.to_string());
    OracleFact {
        name: display_name(id),
        version,
        queries: stat.answers,
        agree: stat.agree,
        ruled: stat.ruled,
    }
}

fn display_name(id: &str) -> String {
    match id {
        "robfig-v3.0.1" => "robfig/cron v3.0.1".to_string(),
        "quartz-2.5.2" => "Quartz 2.5.2".to_string(),
        "cronsim-2.9" => "cronsim 2.9".to_string(),
        "croniter-7.0.0" => "croniter 7.0.0".to_string(),
        "cron-parser-5.10.7" => "cron-parser 5.10.7".to_string(),
        "croner-11.0.1" => "croner 11.0.1".to_string(),
        other => other.to_string(),
    }
}

fn aggregate_rows(rows: &[SummaryRow]) -> BTreeMap<String, OracleStats> {
    let mut stats: BTreeMap<String, OracleStats> = BTreeMap::new();
    for row in rows {
        let entry = stats.entry(row.oracle.clone()).or_default();
        entry.answers = entry.answers.saturating_add(row.answers);
        entry.agree = entry.agree.saturating_add(row.agree);
        entry.ruled = entry.ruled.saturating_add(row.ruled);
        entry.mismatch = entry.mismatch.saturating_add(row.mismatch);
        entry.not_computable = entry.not_computable.saturating_add(row.not_computable);
    }
    stats
}

struct OracleTable {
    table: String,
    counted: Vec<String>,
    totals: OracleStats,
    facts: Vec<OracleFact>,
}

fn add_stats(totals: &mut OracleStats, stat: &OracleStats) {
    totals.answers = totals.answers.saturating_add(stat.answers);
    totals.agree = totals.agree.saturating_add(stat.agree);
    totals.ruled = totals.ruled.saturating_add(stat.ruled);
    totals.mismatch = totals.mismatch.saturating_add(stat.mismatch);
    totals.not_computable = totals.not_computable.saturating_add(stat.not_computable);
}

fn build_oracle_table(
    manifest: &Manifest,
    stats: &BTreeMap<String, OracleStats>,
    answer_counts: &BTreeMap<String, usize>,
    answer_lines: usize,
) -> Result<OracleTable, String> {
    let mut totals = OracleStats::default();
    let mut table = String::from(
        "| Oracle | Answers | Agree | Ruled | Unruled | Not computable |\n\
         |---|---:|---:|---:|---:|---:|\n",
    );
    let mut counted = Vec::new();
    let mut facts = Vec::new();
    for entry in &manifest.oracles {
        let Some(stat) = stats.get(&entry.oracle) else {
            return Err(format!(
                "the comparator printed no summary rows for {}",
                entry.oracle
            ));
        };
        let committed = answer_counts.get(&entry.oracle).copied().unwrap_or(0);
        if stat.answers != committed || committed != entry.answer_lines {
            return Err(format!(
                "{}: comparator rows {}, committed answers {}, manifest answers {}",
                entry.oracle, stat.answers, committed, entry.answer_lines
            ));
        }
        facts.push(oracle_fact(&entry.oracle, stat));
        if stat.mismatch == 0 && committed > 0 {
            counted.push(display_name(&entry.oracle));
        }
        let _ = writeln!(
            table,
            "| {} | {} | {} | {} | {} | {} |",
            display_name(&entry.oracle),
            stat.answers,
            stat.agree,
            stat.ruled,
            stat.mismatch,
            stat.not_computable
        );
        add_stats(&mut totals, stat);
    }
    if totals.answers != answer_lines {
        return Err(format!(
            "the comparator read {} rows but the manifest commits {answer_lines}",
            totals.answers
        ));
    }
    let _ = writeln!(
        table,
        "| **total** | {} | {} | {} | {} | {} |",
        totals.answers, totals.agree, totals.ruled, totals.mismatch, totals.not_computable
    );
    Ok(OracleTable {
        table,
        counted,
        totals,
        facts,
    })
}

struct OracleResult {
    values: BTreeMap<String, String>,
    facts: Vec<OracleFact>,
    unruled: usize,
}

fn oracle_result(root: &Path, comparator_stdout: &str) -> Result<OracleResult, String> {
    let manifest = load_manifest(root)?;
    let (answer_lines, answer_counts) = count_answer_lines(root, &manifest)?;
    let rows = parse_summary(comparator_stdout)?;
    let stats = aggregate_rows(&rows);
    let built = build_oracle_table(&manifest, &stats, &answer_counts, answer_lines)?;
    let mut values = BTreeMap::new();
    values.insert("oracle_count".to_string(), built.counted.len().to_string());
    values.insert("oracle_names".to_string(), built.counted.join(", "));
    values.insert("oracle_table".to_string(), built.table);
    values.insert("oracle_agree".to_string(), built.totals.agree.to_string());
    values.insert("oracle_lines".to_string(), answer_lines.to_string());
    values.insert(
        "agree_unruled".to_string(),
        built.totals.mismatch.to_string(),
    );
    Ok(OracleResult {
        values,
        facts: built.facts,
        unruled: built.totals.mismatch,
    })
}

#[cfg(test)]
fn oracle_values(root: &Path, comparator_stdout: &str) -> Result<BTreeMap<String, String>, String> {
    oracle_result(root, comparator_stdout).map(|result| result.values)
}

fn divergence_count(root: &Path) -> Result<String, String> {
    let path = root.join("fixtures/oracle/divergences.toml");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let count = value
        .get("ruling")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    Ok(count.to_string())
}

fn evidence_profile(root: &Path) -> Result<String, String> {
    let directory = root.join("fixtures/edge");
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .collect();
    files.sort();
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut missing = 0usize;
    let mut unknown = 0usize;
    for path in files {
        if path.file_name().and_then(|name| name.to_str()) == Some("judges.toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let value: toml::Value =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        let Some(cases) = value.get("case").and_then(toml::Value::as_array) else {
            continue;
        };
        for case in cases {
            match case.get("evidence").and_then(toml::Value::as_str) {
                Some("hand") => *counts.entry("hand").or_default() += 1,
                Some("oracle") => *counts.entry("oracle").or_default() += 1,
                Some("iana") => *counts.entry("iana").or_default() += 1,
                Some("spec") => *counts.entry("spec").or_default() += 1,
                Some("property") => *counts.entry("property").or_default() += 1,
                Some(evidence) if evidence.starts_with("foreign:") => {
                    *counts.entry("foreign").or_default() += 1;
                }
                Some(_) => unknown += 1,
                None => missing += 1,
            }
        }
    }
    let mut text = format!(
        "hand={}, oracle={}, foreign={}, iana={}, spec={}, property={}",
        counts.get("hand").copied().unwrap_or(0),
        counts.get("oracle").copied().unwrap_or(0),
        counts.get("foreign").copied().unwrap_or(0),
        counts.get("iana").copied().unwrap_or(0),
        counts.get("spec").copied().unwrap_or(0),
        counts.get("property").copied().unwrap_or(0)
    );
    if missing > 0 {
        let _ = write!(text, ", missing={missing}");
    }
    if unknown > 0 {
        let _ = write!(text, ", unknown={unknown}");
    }
    Ok(text)
}

fn edge_catalogue_count(root: &Path) -> Result<String, String> {
    let path = root.join("docs/EDGE_CASES.md");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut count = 0usize;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## Planned, not shipped") {
            break;
        }
        if trimmed.starts_with("| EC-") {
            count += 1;
        }
    }
    Ok(count.to_string())
}

/// Counts every committed differential-fuzz input across the three targets.
fn fuzz_corpus_files(root: &Path) -> Result<String, String> {
    let directory = root.join("fixtures/fuzz-corpus");
    if !directory.is_dir() {
        return Err(format!("{}: missing corpus directory", directory.display()));
    }
    let mut count = 0usize;
    for entry in walkdir::WalkDir::new(&directory) {
        let entry = entry.map_err(|error| format!("{}: {error}", directory.display()))?;
        if entry.file_type().is_file() {
            count = count.saturating_add(1);
        }
    }
    Ok(count.to_string())
}

fn fixture_row_count(root: &Path) -> Result<String, String> {
    let directory = root.join("fixtures/edge");
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "toml")
        })
        .collect();
    files.sort();
    let mut count = 0usize;
    for path in files {
        if path.file_name().and_then(|name| name.to_str()) == Some("judges.toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let value: toml::Value =
            toml::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        if let Some(cases) = value.get("case").and_then(toml::Value::as_array) {
            count += cases.len();
        }
    }
    Ok(count.to_string())
}

/// The Kani year bound from `proofs.rs`, so the claim marker can never drift from the proof.
fn kani_bound(root: &Path, name: &str) -> Result<String, String> {
    let path = root.join("crates/chronotary-core/src/proofs.rs");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let needle = format!("const {name}: i32 =");
    text.lines()
        .find_map(|line| {
            let rest = line.trim().strip_prefix(&needle)?;
            Some(rest.trim().trim_end_matches(';').trim().to_string())
        })
        .ok_or_else(|| format!("{}: missing `{needle}`", path.display()))
}

fn test_count(root: &Path) -> Result<String, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args([
            "test",
            "--workspace",
            "--locked",
            "--",
            "--list",
            "--format",
            "terse",
        ])
        .current_dir(root)
        .output()
        .map_err(|error| format!("run cargo test --list: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "cargo test --list failed:\n{}",
            tail(stderr.trim(), 2_000)
        ));
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|error| format!("cargo test --list output is not UTF-8: {error}"))?;
    Ok(count_test_lines(&stdout).to_string())
}

fn count_test_lines(text: &str) -> usize {
    text.lines()
        .filter(|line| line.trim_end().ends_with(": test"))
        .count()
}

/// Reads a marker that is already present in README or a docs page.
fn existing_marker(root: &Path, name: &str) -> Option<String> {
    for relative in ["README.md", "docs/TESTING.md", "docs/MUTANTS.md"] {
        let Ok(text) = std::fs::read_to_string(root.join(relative)) else {
            continue;
        };
        let open = format!("<!--V:{name}-->");
        let Some(start) = text.find(&open) else {
            continue;
        };
        let after = &text[start + open.len()..];
        let Some(end) = after.find("<!--/V-->") else {
            continue;
        };
        return Some(after[..end].to_owned());
    }
    None
}

/// The three small-scope counts, from `target/chronotary/small_scope.json`.
///
/// A machine that has not run the small-scope test yet (the CI xtask job) keeps
/// the markers already in README/TESTING.md; when the result file exists it is
/// the single source. A malformed or partial result file is an error.
fn small_scope_values(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let target = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => root.join("target"),
    };
    let target = if target.is_absolute() {
        target
    } else {
        root.join(target)
    };
    let path = target.join("chronotary/small_scope.json");
    if !path.is_file() {
        let mut values = BTreeMap::new();
        for marker in ["small_scope_strings", "day_rules", "census_classes"] {
            let value = existing_marker(root, marker).ok_or_else(|| {
                format!(
                    "{}: missing and README/docs has no {marker} marker",
                    path.display()
                )
            })?;
            values.insert(marker.to_string(), value);
        }
        return Ok(values);
    }
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    if value.get("schema").and_then(serde_json::Value::as_str) != Some("chronotary/small-scope/v1")
    {
        return Err(format!(
            "{}: schema is not chronotary/small-scope/v1",
            path.display()
        ));
    }
    let mut values = BTreeMap::new();
    for (key, marker) in [
        ("strings", "small_scope_strings"),
        ("day_rules", "day_rules"),
        ("census_classes", "census_classes"),
    ] {
        let number = value
            .get(key)
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| format!("{}: missing numeric {key}", path.display()))?;
        values.insert(marker.to_string(), number.to_string());
    }
    Ok(values)
}

/// The supply-chain markers, read from `docs/supply-chain.json`.
///
/// The file is refreshed from CI artifacts by a human; the slow values therefore
/// carry the file's `as_of_date` beside them in README and REPRODUCE.md.
fn supply_chain_values(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let path = root.join("docs/supply-chain.json");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    if value.get("schema").and_then(serde_json::Value::as_str) != Some("chronotary/supply-chain/v1")
    {
        return Err(format!(
            "{}: schema is not chronotary/supply-chain/v1",
            path.display()
        ));
    }
    let number = |pointer: &str| -> Result<u64, String> {
        value
            .pointer(pointer)
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| format!("{}: missing numeric {pointer}", path.display()))
    };
    let with_build = number("/deps/with_build")?;
    let ours = number("/unsafe/ours")?;
    let cargo_deny = number("/advisories/cargo_deny")?;
    let cargo_audit = number("/advisories/cargo_audit")?;
    if cargo_deny != cargo_audit {
        return Err(format!(
            "{}: advisories.cargo_deny {cargo_deny} != cargo_audit {cargo_audit}",
            path.display()
        ));
    }
    let ignored = value
        .pointer("/advisories/ignored")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| format!("{}: missing advisories.ignored array", path.display()))?;
    let as_of = value
        .get("as_of_date")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| format!("{}: missing as_of_date", path.display()))?;
    let sha = value
        .pointer("/repro/sha256")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let repro = if sha.is_empty() {
        "not recorded".to_string()
    } else {
        sha.to_string()
    };
    let mut values = BTreeMap::new();
    values.insert("dep_count".to_string(), with_build.to_string());
    values.insert("dep_unsafe".to_string(), ours.to_string());
    values.insert("advisories".to_string(), cargo_deny.to_string());
    values.insert("advisories_ignored".to_string(), ignored.len().to_string());
    values.insert("supply_chain_as_of".to_string(), as_of.to_string());
    values.insert("repro_sha256".to_string(), repro);
    Ok(values)
}

/// The mutation markers, read from `docs/mutants/summary.json` when it exists.
///
/// `--mutants FILE` still accepts a raw cargo-mutants `outcomes.json` for the
/// P1 score, but the committed summary is the normal source of all four values.
fn mutation_values(
    root: &Path,
    outcomes: Option<&Path>,
) -> Result<BTreeMap<String, String>, String> {
    let mut values = BTreeMap::new();
    let summary_path = root.join(mutants::DEFAULT_SUMMARY);
    if summary_path.is_file() {
        let summary = mutants::Summary::load(&summary_path)
            .map_err(|error| format!("{}: {error}", summary_path.display()))?;
        let triage_path = root.join(mutants::DEFAULT_TRIAGE);
        let triage = mutants::load_triage(&triage_path)
            .map_err(|error| format!("{}: {error}", triage_path.display()))?;
        values.insert(
            "mutation_kill".to_string(),
            summary
                .score_permille
                .map_or_else(|| "not recorded".to_string(), mutants::format_permille),
        );
        values.insert(
            "mutants_total".to_string(),
            summary
                .caught
                .saturating_add(summary.missed)
                .saturating_add(summary.timeout)
                .to_string(),
        );
        values.insert(
            "mutants_equivalent".to_string(),
            mutants::equivalent_count(&summary, &triage).to_string(),
        );
        values.insert("mutants_as_of".to_string(), summary.commit.clone());
    }
    if let Some(path) = outcomes {
        let counts = mutants::counts_from_outcomes_file(path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        values.insert(
            "mutation_kill".to_string(),
            counts
                .score_permille()
                .map_or_else(|| "not recorded".to_string(), mutants::format_permille),
        );
        values.insert("mutants_total".to_string(), counts.viable().to_string());
    }
    for name in [
        "mutation_kill",
        "mutants_total",
        "mutants_equivalent",
        "mutants_as_of",
    ] {
        if !values.contains_key(name) {
            let fallback = match name {
                "mutants_total" | "mutants_equivalent" => "0",
                _ => "not recorded",
            };
            let value = existing_marker(root, name).unwrap_or_else(|| fallback.to_string());
            values.insert(name.to_string(), value);
        }
    }
    Ok(values)
}

/// Collects every marker value and the oracle rows used by `facts.json`.
pub(crate) fn collect_all(root: &Path) -> Result<Collected, Vec<String>> {
    collect_all_with(root, None)
}

#[expect(clippy::too_many_lines)]
fn collect_all_with(root: &Path, outcomes: Option<&Path>) -> Result<Collected, Vec<String>> {
    let mut values = BTreeMap::new();
    let mut problems = Vec::new();
    let mut oracles = Vec::new();
    let mut unruled = 0usize;
    for (name, result) in [
        ("div_count", divergence_count(root)),
        ("evidence_profile", evidence_profile(root)),
        ("ec_count", edge_catalogue_count(root)),
        ("ec_fixture_rows", fixture_row_count(root)),
        ("fuzz_corpus_files", fuzz_corpus_files(root)),
        ("test_count", test_count(root)),
        ("kani_year_min", kani_bound(root, "Y_MIN")),
        ("kani_year_max", kani_bound(root, "Y_MAX")),
    ] {
        match result {
            Ok(value) => {
                values.insert(name.to_string(), value);
            }
            Err(message) => problems.push(message),
        }
    }
    match small_scope_values(root) {
        Ok(result) => values.extend(result),
        Err(message) => problems.push(message),
    }
    match supply_chain_values(root) {
        Ok(result) => values.extend(result),
        Err(message) => problems.push(message),
    }
    match crate::corpus::stats::marker_values(root) {
        Ok(result) => values.extend(result),
        Err(message) => problems.push(message),
    }
    match cov_gate::coverage_fact(root) {
        Ok(fact) => {
            let as_of = cov_gate::short_commit(&fact.commit);
            values.insert(
                "cov_core".to_string(),
                format!("{} % (as of {as_of})", cov_gate::percent(fact.core_bp)),
            );
            values.insert(
                "cov_oracle".to_string(),
                format!("{} % (as of {as_of})", cov_gate::percent(fact.oracle_bp)),
            );
            values.insert("cov_exclusions".to_string(), fact.exclusions.to_string());
        }
        Err(message) => problems.push(message),
    }
    match readme_check::book_annotated_count(root) {
        Ok(count) => {
            values.insert("book_commands".to_string(), count.to_string());
        }
        Err(error) => problems.push(format!("book commands: {error}")),
    }
    match mutation_values(root, outcomes) {
        Ok(result) => values.extend(result),
        Err(message) => problems.push(message),
    }
    match run_comparator(root) {
        Ok(stdout) => match oracle_result(root, &stdout) {
            Ok(result) => {
                values.extend(result.values);
                oracles = result.facts;
                unruled = result.unruled;
            }
            Err(message) => problems.push(message),
        },
        Err(message) => problems.push(message),
    }
    if problems.is_empty() {
        Ok(Collected {
            values,
            oracles,
            unruled,
        })
    } else {
        Err(problems)
    }
}

fn collect_values_with(
    root: &Path,
    outcomes: Option<&Path>,
) -> Result<BTreeMap<String, String>, Vec<String>> {
    collect_all_with(root, outcomes).map(|collected| collected.values)
}

fn rewrite_markers(text: &str, values: &BTreeMap<String, String>) -> (String, Vec<String>, usize) {
    let mut output = String::new();
    let mut rest = text;
    let mut problems = Vec::new();
    let mut replaced = 0usize;
    while let Some(open) = rest.find(MARKER_OPEN) {
        output.push_str(&rest[..open]);
        let after_open = &rest[open + MARKER_OPEN.len()..];
        let Some(name_end) = after_open.find("-->") else {
            problems.push("unterminated marker opening tag".to_string());
            output.push_str(&rest[open..]);
            return (output, problems, replaced);
        };
        let name = &after_open[..name_end];
        let after_tag = &after_open[name_end + 3..];
        let Some(close) = after_tag.find(MARKER_CLOSE) else {
            problems.push(format!("unclosed marker `{name}`"));
            output.push_str(&rest[open..]);
            return (output, problems, replaced);
        };
        let marker_end = open + MARKER_OPEN.len() + name_end + 3 + close + MARKER_CLOSE.len();
        if let Some(value) = values.get(name) {
            let _ = write!(output, "{MARKER_OPEN}{name}-->{value}{MARKER_CLOSE}");
            replaced += 1;
        } else {
            problems.push(format!("unknown marker `{name}`"));
            output.push_str(&rest[open..marker_end]);
        }
        rest = &rest[marker_end..];
    }
    output.push_str(rest);
    (output, problems, replaced)
}

pub(crate) fn unified_diff(path: &str, old: &str, new: &str) -> String {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < old_lines.len().saturating_sub(prefix)
        && suffix < new_lines.len().saturating_sub(prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let context = 3usize;
    let start = prefix.saturating_sub(context);
    let old_end = old_lines.len().saturating_sub(suffix);
    let new_end = new_lines.len().saturating_sub(suffix);
    let after = suffix.min(context);
    let mut out = String::new();
    let _ = writeln!(out, "--- a/{path}");
    let _ = writeln!(out, "+++ b/{path}");
    let _ = writeln!(
        out,
        "@@ -{},{} +{},{} @@",
        start + 1,
        (old_end - start) + after,
        start + 1,
        (new_end - start) + after
    );
    for line in &old_lines[start..prefix] {
        let _ = writeln!(out, " {line}");
    }
    for line in &old_lines[prefix..old_end] {
        let _ = writeln!(out, "-{line}");
    }
    for line in &new_lines[prefix..new_end] {
        let _ = writeln!(out, "+{line}");
    }
    for line in old_lines.iter().skip(old_end).take(after) {
        let _ = writeln!(out, " {line}");
    }
    out
}

fn marker_files(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = vec![root.join("README.md"), root.join("CHANGELOG.md")];
    let docs = root.join("docs");
    if docs.is_dir() {
        for entry in walkdir::WalkDir::new(&docs) {
            let entry = entry.map_err(|error| error.to_string())?;
            if entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "md")
            {
                files.push(entry.path().to_path_buf());
            }
        }
    }
    files.retain(|path| path.is_file());
    files.sort();
    Ok(files)
}

struct Change {
    path: PathBuf,
    old: String,
    new: String,
}

fn parse_options(args: &[String]) -> std::result::Result<(bool, Option<PathBuf>), String> {
    let mut verify = false;
    let mut mutants = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--verify" => {
                verify = true;
                index += 1;
            }
            "--mutants" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --mutants\n{USAGE}"));
                };
                mutants = Some(PathBuf::from(value));
                index += 2;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok((verify, mutants))
}

fn display_file(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn fail(problems: &[String]) -> ExitCode {
    for problem in problems {
        println!("problem: {problem}");
    }
    println!("xtask docs-check: FAILED ({} problems)", problems.len());
    ExitCode::from(1)
}

fn collect_changes(
    root: &Path,
    values: &BTreeMap<String, String>,
) -> Result<(Vec<String>, Vec<Change>, usize), String> {
    let mut problems = Vec::new();
    let mut changes = Vec::new();
    let mut replaced = 0usize;
    for path in marker_files(root)? {
        let old = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let (new, marker_problems, count) = rewrite_markers(&old, values);
        for problem in marker_problems {
            problems.push(format!("{}: {problem}", display_file(root, &path)));
        }
        if new != old {
            replaced = replaced.saturating_add(count);
            changes.push(Change { path, old, new });
        }
    }
    Ok((problems, changes, replaced))
}

fn coverage_doc_change(root: &Path, changes: &mut Vec<Change>) -> Result<(), String> {
    let expected = cov_gate::render_coverage_doc(root)?;
    let path = root.join("docs/COVERAGE.md");
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    if old != expected {
        changes.push(Change {
            path,
            old,
            new: expected,
        });
    }
    Ok(())
}

fn verify_changes(root: &Path, changes: &[Change]) -> ExitCode {
    if changes.is_empty() {
        println!("xtask docs-check: OK");
        return ExitCode::SUCCESS;
    }
    for change in changes {
        print!(
            "{}",
            unified_diff(&display_file(root, &change.path), &change.old, &change.new)
        );
    }
    println!("xtask docs-check: FAILED ({} problems)", changes.len());
    ExitCode::from(1)
}

fn write_changes(changes: &[Change], replaced: usize) -> Result<ExitCode> {
    for change in changes {
        std::fs::write(&change.path, &change.new)
            .with_context(|| format!("write {}", change.path.display()))?;
    }
    println!(
        "xtask docs-check: OK ({replaced} markers in {} files updated)",
        changes.len()
    );
    Ok(ExitCode::SUCCESS)
}

/// Run the docs marker check and return exit code 0 or 1.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let (verify, mutants_path) = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    let readme_code = readme_check::run(&[])?;
    if readme_code != ExitCode::SUCCESS {
        return Ok(readme_code);
    }
    let values = match collect_values_with(&root, mutants_path.as_deref()) {
        Ok(values) => values,
        Err(problems) => return Ok(fail(&problems)),
    };
    if let Some(name) = values
        .keys()
        .find(|name| !MARKER_NAMES.contains(&name.as_str()))
    {
        return Ok(fail(&[format!(
            "collector produced an unregistered marker `{name}`"
        )]));
    }
    let (problems, mut changes, replaced) = match collect_changes(&root, &values) {
        Ok(result) => result,
        Err(message) => return Ok(fail(&[message])),
    };
    if !problems.is_empty() {
        return Ok(fail(&problems));
    }
    if let Err(message) = coverage_doc_change(&root, &mut changes) {
        return Ok(fail(&[message]));
    }
    if verify {
        Ok(verify_changes(&root, &changes))
    } else {
        write_changes(&changes, replaced)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        count_test_lines, divergence_count, evidence_profile, marker_files, oracle_values,
        parse_summary, rewrite_markers, unified_diff,
    };
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    fn values() -> BTreeMap<String, String> {
        BTreeMap::from([
            ("agree_unruled".to_string(), "0".to_string()),
            ("div_count".to_string(), "12".to_string()),
            (
                "evidence_profile".to_string(),
                "hand=162, oracle=0, foreign=8, iana=0, spec=5, property=0".to_string(),
            ),
            ("oracle_agree".to_string(), "18551".to_string()),
            ("oracle_count".to_string(), "4".to_string()),
            (
                "oracle_names".to_string(),
                "robfig/cron v3.0.1, Quartz 2.5.2, cronsim 2.9, croniter 7.0.0".to_string(),
            ),
            ("oracle_lines".to_string(), "44436".to_string()),
        ])
    }

    fn temp_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chronotary-xtask-docs-check-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        path
    }

    /// A known marker is replaced with the supplied computed value only.
    #[test]
    fn marker_rewrite_replaces_known_values_and_keeps_the_rest() {
        let text = "before <!--V:oracle_count-->0<!--/V--> after\n";
        let (out, problems, count) = rewrite_markers(text, &values());
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(out, "before <!--V:oracle_count-->4<!--/V--> after\n");
        assert_eq!(count, 1);
    }

    /// An unknown marker name must fail, naming the marker.
    #[test]
    fn t_20_024_unknown_marker_name_fails_the_docs_check() {
        let text = "<!--V:unknown-->x<!--/V-->";
        let (out, problems, count) = rewrite_markers(text, &values());
        assert_eq!(out, text);
        assert_eq!(count, 0);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("unknown marker `unknown`"));
    }

    /// An unclosed marker must fail instead of being silently left alone.
    #[test]
    fn unclosed_marker_is_a_problem() {
        let (_, problems, _) = rewrite_markers("<!--V:oracle_count-->4", &values());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("unclosed marker"));
    }

    /// A stale marker value produces a diff that --verify can print.
    #[test]
    fn t_20_003_stale_marker_value_is_detected_by_the_diff() {
        let old = "<!--V:oracle_count-->3<!--/V-->";
        let (new, problems, _) = rewrite_markers(old, &values());
        assert!(problems.is_empty());
        let diff = unified_diff("README.md", old, &new);
        assert!(diff.contains("--- a/README.md"));
        assert!(diff.contains("+++ b/README.md"));
        assert!(diff.contains("-<!--V:oracle_count-->3<!--/V-->"));
        assert!(diff.contains("+<!--V:oracle_count-->4<!--/V-->"));
    }

    /// Multiline values such as the oracle table still rewrite and diff cleanly.
    #[test]
    fn multiline_marker_values_rewrite_and_diff() {
        let mut table_values = values();
        table_values.insert(
            "oracle_table".to_string(),
            "| Oracle | Agree |\n|---|---:|\n| total | 3 |".to_string(),
        );
        let old = "head\n<!--V:oracle_table-->old<!--/V-->\ntail\n";
        let (new, problems, _) = rewrite_markers(old, &table_values);
        assert!(problems.is_empty());
        assert!(new.contains("| Oracle | Agree |"));
        let diff = unified_diff("README.md", old, &new);
        assert!(diff.contains("+|---|---:|"));
        assert!(diff.contains("+| total | 3 |"));
    }

    /// The comparator summary parser must turn printed rows into counts.
    #[test]
    fn comparator_summary_lines_are_parsed_into_counts() {
        let stdout = "\
summary robfig-v3.0.1 robfig k8s: agree=2 ruled=0 mismatch=0 not-computable=0 deferred=0 agree+ruled=2/2=100.00%
noise
summary cronsim-2.9 cronsim vixie: agree=1 ruled=2 mismatch=3 not-computable=4 deferred=0 agree+ruled=3/10=30.00%
";
        let rows = parse_summary(stdout).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].oracle, "robfig-v3.0.1");
        assert_eq!(rows[0].answers, 2);
        assert_eq!(rows[0].agree, 2);
        assert_eq!(rows[0].ruled, 0);
        assert_eq!(rows[0].mismatch, 0);
        assert_eq!(rows[0].not_computable, 0);
        assert_eq!(rows[1].answers, 10);
        assert_eq!(rows[1].ruled, 2);
        assert_eq!(rows[1].mismatch, 3);
        assert_eq!(rows[1].not_computable, 4);
    }

    /// Markers are computed from the synthetic manifest, answers and comparator output.
    #[test]
    fn oracle_markers_are_computed_from_data_not_typed() {
        let root = temp_root("oracle-values");
        let oracle_dir = root.join("fixtures/oracle");
        let answers = oracle_dir.join("answers");
        fs::create_dir_all(&answers).unwrap();
        fs::write(
            oracle_dir.join("manifest.json"),
            r#"{"schema":"chronotary/oracle-manifest/v1","oracles":[
                {"oracle":"robfig-v3.0.1","answer_file":"fixtures/oracle/answers/robfig.jsonl","answer_lines":2},
                {"oracle":"cronsim-2.9","answer_file":"fixtures/oracle/answers/cronsim.jsonl","answer_lines":3}
            ]}"#,
        )
        .unwrap();
        fs::write(
            answers.join("robfig.jsonl"),
            "{}\n{\"qid\":\"a\"}\n{\"qid\":\"b\"}\n",
        )
        .unwrap();
        fs::write(
            answers.join("cronsim.jsonl"),
            "{}\n{\"qid\":\"c\"}\n{\"qid\":\"d\"}\n{\"qid\":\"e\"}\n",
        )
        .unwrap();
        let stdout = "\
summary robfig-v3.0.1 robfig k8s: agree=2 ruled=0 mismatch=0 not-computable=0 deferred=0 agree+ruled=2/2=100.00%
summary cronsim-2.9 cronsim vixie: agree=1 ruled=1 mismatch=1 not-computable=1 deferred=0 agree+ruled=2/3=66.67%
";
        let values = oracle_values(&root, stdout).unwrap();
        assert_eq!(values["oracle_count"].as_str(), "1");
        assert_eq!(values["oracle_names"].as_str(), "robfig/cron v3.0.1");
        assert_eq!(values["oracle_lines"].as_str(), "5");
        assert_eq!(values["oracle_agree"].as_str(), "3");
        assert_eq!(values["agree_unruled"].as_str(), "1");
        assert!(values["oracle_table"].contains("| robfig/cron v3.0.1 | 2 | 2 | 0 | 0 | 0 |"));
        assert!(values["oracle_table"].contains("| **total** | 5 | 3 | 1 | 1 | 1 |"));
        let _ = fs::remove_dir_all(&root);
    }

    /// Divergence and evidence markers come from committed fixture files.
    #[test]
    fn divergence_and_evidence_markers_are_computed_from_fixtures() {
        let root = temp_root("fixtures");
        let oracle_dir = root.join("fixtures/oracle");
        let edge_dir = root.join("fixtures/edge");
        fs::create_dir_all(&oracle_dir).unwrap();
        fs::create_dir_all(&edge_dir).unwrap();
        fs::write(
            oracle_dir.join("divergences.toml"),
            "[[ruling]]\nid = \"DIV-A-01\"\n[[ruling]]\nid = \"DIV-B-01\"\n",
        )
        .unwrap();
        fs::write(
            edge_dir.join("a.toml"),
            "[[case]]\nid = \"EC-A-001\"\nevidence = \"hand\"\n[[case]]\nid = \"EC-A-002\"\nevidence = \"spec\"\n",
        )
        .unwrap();
        fs::write(
            edge_dir.join("b.toml"),
            "[[case]]\nid = \"EC-B-001\"\nevidence = \"foreign:robfig-v3.0.1\"\n",
        )
        .unwrap();
        assert_eq!(divergence_count(&root).unwrap(), "2");
        assert_eq!(
            evidence_profile(&root).unwrap(),
            "hand=1, oracle=0, foreign=1, iana=0, spec=1, property=0"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// README and CHANGELOG markers must equal the values computed from the repo.
    #[test]
    fn repo_readme_and_changelog_markers_match_computed_values() {
        let root = super::repo_root();
        let readme = fs::read_to_string(root.join("README.md")).unwrap();
        let changelog = fs::read_to_string(root.join("CHANGELOG.md")).unwrap();
        let manifest = super::load_manifest(&root).unwrap();
        let (lines, _) = super::count_answer_lines(&root, &manifest).unwrap();
        let expected = [
            ("oracle_lines", lines.to_string()),
            ("div_count", divergence_count(&root).unwrap()),
            ("evidence_profile", evidence_profile(&root).unwrap()),
        ];
        for (name, text) in [("README.md", &readme), ("CHANGELOG.md", &changelog)] {
            let markers = markers_in(text);
            for (marker, value) in &expected {
                assert_eq!(
                    markers.get(*marker).map(String::as_str),
                    Some(value.as_str()),
                    "{name} marker {marker} is missing or stale"
                );
            }
            for marker in [
                "oracle_count",
                "oracle_names",
                "oracle_agree",
                "agree_unruled",
            ] {
                assert!(
                    markers.contains_key(marker),
                    "{name} does not use the {marker} marker"
                );
            }
            for marker in markers.keys() {
                assert!(
                    super::MARKER_NAMES.contains(&marker.as_str()),
                    "{name} uses unregistered marker {marker}"
                );
            }
        }
        assert!(markers_in(&readme).contains_key("oracle_table"));
    }

    fn markers_in(text: &str) -> BTreeMap<String, String> {
        let mut markers = BTreeMap::new();
        let mut rest = text;
        while let Some(open) = rest.find(super::MARKER_OPEN) {
            let after = &rest[open + super::MARKER_OPEN.len()..];
            let Some(name_end) = after.find("-->") else {
                break;
            };
            let name = &after[..name_end];
            let value_part = &after[name_end + 3..];
            let Some(close) = value_part.find(super::MARKER_CLOSE) else {
                break;
            };
            markers.insert(name.to_string(), value_part[..close].to_string());
            rest = &value_part[close + super::MARKER_CLOSE.len()..];
        }
        markers
    }

    /// The marker file list always includes README and CHANGELOG plus docs pages.
    #[test]
    fn marker_files_cover_readme_changelog_and_docs() {
        let root = super::repo_root();
        let files = marker_files(&root).unwrap();
        assert!(files.iter().any(|path| path.ends_with("README.md")));
        assert!(files.iter().any(|path| path.ends_with("CHANGELOG.md")));
        assert!(files.iter().any(|path| path.ends_with("docs/GATES.md")));
    }

    /// Only lines ending in `: test` count as tests; summaries and noise do not.
    #[test]
    fn test_count_counts_only_test_list_lines() {
        let text =
            "alpha::one: test\nalpha::two: test\n\n3 tests, 0 benchmarks\nbeta::bench: benchmark\n";
        assert_eq!(count_test_lines(text), 2);
        assert_eq!(count_test_lines(""), 0);
    }

    /// T-20-009: agreement markers are computed from committed answers, not typed.
    #[test]
    fn t_20_009_agreement_markers_are_computed_from_committed_answers() {
        let root = super::repo_root();
        let manifest = super::load_manifest(&root).expect("manifest");
        let (total, _) = super::count_answer_lines(&root, &manifest).expect("answer lines");
        let committed = manifest
            .oracles
            .iter()
            .filter(|entry| entry.answer_lines > 0 && root.join(&entry.answer_file).is_file())
            .count();
        let readme = fs::read_to_string(root.join("README.md")).expect("README");
        let markers = markers_in(&readme);
        let committed_text = committed.to_string();
        let total_text = total.to_string();
        let div_text = super::divergence_count(&root).expect("divergences");
        assert_eq!(
            markers.get("oracle_count").map(String::as_str),
            Some(committed_text.as_str())
        );
        assert_eq!(
            markers.get("oracle_lines").map(String::as_str),
            Some(total_text.as_str())
        );
        assert_eq!(markers.get("agree_unruled").map(String::as_str), Some("0"));
        assert_eq!(
            markers.get("div_count").map(String::as_str),
            Some(div_text.as_str())
        );
        let names = markers.get("oracle_names").expect("oracle_names marker");
        assert!(names.contains("cronsim"), "{names}");
        assert!(names.contains("robfig"), "{names}");
    }

    /// The four mutation markers come from the committed summary and triage ledger.
    #[test]
    fn mutation_markers_are_read_from_the_committed_summary() {
        let root = temp_root("mutation-markers");
        fs::create_dir_all(root.join("docs/mutants")).expect("mutants dir");
        fs::create_dir_all(root.join("tests")).expect("tests dir");
        let key = "src/civil.rs: replace + with - in f #1";
        let summary = serde_json::json!({
            "schema": "chronotary/mutants/v1",
            "commit": "abc1234",
            "run_url": "",
            "cargo_mutants": "27.1.0",
            "mode": "full",
            "shards": 8,
            "scope": ["src/**/*.rs"],
            "scope_sha256": "hash",
            "total": 1000,
            "caught": 900,
            "missed": 100,
            "timeout": 0,
            "unviable": 0,
            "score_permille": 900,
            "survivors": [{"key": key, "name": "src/civil.rs:42:17: replace + with - in f", "outcome": "missed"}],
            "seen": [key]
        });
        fs::write(
            root.join("docs/mutants/summary.json"),
            serde_json::to_string_pretty(&summary).expect("summary JSON"),
        )
        .expect("summary");
        fs::write(
            root.join("tests/mutants-triage.toml"),
            format!(
                "[[survivor]]\nkey = \"{key}\"\nstatus = \"equivalent\"\nkind = \"performance-only\"\nargument = \"allocation only\"\nreviewed_by = \"human\"\nfirst_seen = \"abc1234\"\n"
            ),
        )
        .expect("triage");
        let values = super::mutation_values(&root, None).expect("mutation markers");
        assert_eq!(
            values.get("mutation_kill").map(String::as_str),
            Some("90.0%")
        );
        assert_eq!(
            values.get("mutants_total").map(String::as_str),
            Some("1000")
        );
        assert_eq!(
            values.get("mutants_equivalent").map(String::as_str),
            Some("1")
        );
        assert_eq!(
            values.get("mutants_as_of").map(String::as_str),
            Some("abc1234")
        );
        let _ = fs::remove_dir_all(&root);
    }
}
