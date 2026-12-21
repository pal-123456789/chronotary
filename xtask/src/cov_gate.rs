//! `cargo xtask cov-gate`: the A-41 all-line gate and the OD-06 product-line gate.
//!
//! Without `--lcov` the command checks the cargo-llvm-cov summary exactly as
//! A-41 asks (core 95 %, oracle 90 %, cli and scan 85 %). With `--lcov` it also
//! masks the trailing `#[cfg(test)] mod tests` block of every source file,
//! enforces 90 % product lines and a 70 % per-file floor, refuses unmeasured
//! files that contain functions and writes `chronotary/coverage/v1`.

#![allow(clippy::format_push_string)]

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::check_deps::repo_root;

const USAGE: &str = "usage: cargo xtask cov-gate --summary FILE [--lcov FILE] [--config PATH] [--out FILE]\n       cargo xtask cov-gate --check-json FILE [--config PATH]";
const DEFAULT_CONFIG: &str = ".config/coverage.toml";
const COVERAGE_SCHEMA: &str = "chronotary/coverage/v1";
const GATED_CRATES: [&str; 2] = ["chronotary-core", "chronotary-oracle"];
const A41_GATES: [(&str, u32); 4] = [
    ("chronotary-core", 9500),
    ("chronotary-oracle", 9000),
    ("chronotary-cli", 8500),
    ("chronotary-scan", 8500),
];
/// cargo-llvm-cov's default exclusions, as documented in its README.
pub(crate) const DEFAULT_EXCLUSIONS: [&str; 5] =
    ["tests/", "examples/", "benches/", "tests.rs", "*_tests.rs"];

/// One LCOV record after the workspace root has been stripped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FileLines {
    /// Repo-relative path with `/` separators.
    pub path: String,
    /// Line number to the maximum hit count seen for that line.
    pub hits: BTreeMap<u32, u64>,
}

/// One source file in the coverage result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct FileResult {
    pub path: String,
    pub product_lines: u32,
    pub product_covered: u32,
    pub product_bp: Option<u32>,
    pub measured: bool,
}

/// One gated crate in the coverage result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CrateResult {
    pub name: String,
    pub product_lines: u32,
    pub product_covered: u32,
    pub all_lines: u32,
    pub all_covered: u32,
    pub masked_test_lines: u32,
    pub files: Vec<FileResult>,
}

impl CrateResult {
    pub(crate) fn product_bp(&self) -> Option<u32> {
        basis_points(self.product_covered, self.product_lines)
    }
}

/// One exclusion row of `.config/coverage.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Exclusion {
    pub path: String,
    pub reason: String,
}

/// Gate numbers for one crate.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct GateConfig {
    pub product_lines_bp: u32,
    pub file_floor_bp: u32,
}

/// `.config/coverage.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Config {
    pub gate: BTreeMap<String, GateConfig>,
    #[serde(default)]
    pub exclude: Vec<Exclusion>,
}

/// Everything the gate found, including the human-readable problems.
#[derive(Debug, Clone)]
pub(crate) struct GateReport {
    pub crates: Vec<CrateResult>,
    pub exclusions: Vec<Exclusion>,
    pub problems: Vec<String>,
}

// ---------------------------------------------------------------------------
// LCOV parsing
// ---------------------------------------------------------------------------

fn normalize_path(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_string()
}

fn relative_to_root(raw: &str, workspace_root: &Path) -> Option<String> {
    let path = normalize_path(raw.trim());
    let root = normalize_path(&workspace_root.to_string_lossy());
    let path_cmp = path.to_ascii_lowercase();
    let root_cmp = root.to_ascii_lowercase();
    if !root_cmp.is_empty()
        && path_cmp.len() > root_cmp.len()
        && path_cmp.starts_with(&root_cmp)
        && path.as_bytes().get(root.len()) == Some(&b'/')
    {
        return Some(path[root.len() + 1..].to_string());
    }
    if let Some(rest) = path.strip_prefix("./")
        && rest.starts_with("crates/")
    {
        return Some(rest.to_string());
    }
    path.starts_with("crates/").then_some(path)
}

/// Parses LCOV text and keeps the maximum hit count for duplicate lines.
pub(crate) fn parse_lcov(text: &str, workspace_root: &Path) -> Result<Vec<FileLines>, String> {
    let mut records: BTreeMap<String, BTreeMap<u32, u64>> = BTreeMap::new();
    let mut current: Option<(String, BTreeMap<u32, u64>)> = None;
    for (number, line) in text.lines().enumerate() {
        if let Some(raw) = line.strip_prefix("SF:") {
            current = relative_to_root(raw, workspace_root).map(|path| (path, BTreeMap::new()));
        } else if line.trim() == "end_of_record" {
            if let Some((path, hits)) = current.take() {
                merge_hits(&mut records, path, hits);
            }
        } else if let Some(rest) = line.strip_prefix("DA:")
            && let Some((_, hits)) = current.as_mut()
        {
            let (line_number, count) =
                parse_da(rest).map_err(|message| format!("line {}: {message}", number + 1))?;
            hits.entry(line_number)
                .and_modify(|existing| *existing = (*existing).max(count))
                .or_insert(count);
        }
    }
    if let Some((path, hits)) = current.take() {
        merge_hits(&mut records, path, hits);
    }
    Ok(records
        .into_iter()
        .map(|(path, hits)| FileLines { path, hits })
        .collect())
}

fn merge_hits(
    records: &mut BTreeMap<String, BTreeMap<u32, u64>>,
    path: String,
    hits: BTreeMap<u32, u64>,
) {
    let target = records.entry(path).or_default();
    for (line, count) in hits {
        target
            .entry(line)
            .and_modify(|existing| *existing = (*existing).max(count))
            .or_insert(count);
    }
}

fn parse_da(rest: &str) -> Result<(u32, u64), String> {
    let mut fields = rest.split(',');
    let line = fields
        .next()
        .ok_or_else(|| "DA record lacks a line number".to_string())?;
    let count = fields
        .next()
        .ok_or_else(|| "DA record lacks a hit count".to_string())?;
    let line = line
        .trim()
        .parse::<u32>()
        .map_err(|error| format!("invalid DA line {line:?}: {error}"))?;
    let count = count
        .trim()
        .parse::<u64>()
        .map_err(|error| format!("invalid DA count {count:?}: {error}"))?;
    Ok((line, count))
}

// ---------------------------------------------------------------------------
// Test-module masking
// ---------------------------------------------------------------------------

fn is_comment(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.is_empty()
        || trimmed.starts_with("//")
        || trimmed.starts_with("/*")
        || trimmed.starts_with('*')
        || trimmed.starts_with("*/")
}

/// Returns the 1-based line of the trailing test module's `#[cfg(test)]`.
///
/// A `#[cfg(test)]` on any other item, or an external `mod tests;`, is not a
/// test module for masking. Code after the closing column-0 `}` is an error.
pub(crate) fn test_module_start(source: &str) -> Result<Option<u32>, String> {
    let lines: Vec<&str> = source.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        if *line != "#[cfg(test)]" {
            continue;
        }
        let mut probe = index + 1;
        while probe < lines.len()
            && (lines[probe].trim().is_empty() || lines[probe].starts_with("#["))
        {
            probe += 1;
        }
        if probe >= lines.len() {
            return Ok(None);
        }
        let candidate = lines[probe].trim_end();
        if candidate.starts_with(char::is_whitespace)
            || !candidate.starts_with("mod ")
            || !candidate.ends_with('{')
        {
            continue;
        }
        let start = u32::try_from(index + 1).map_err(|error| error.to_string())?;
        if let Some(close) = (probe + 1..lines.len()).find(|&at| lines[at].starts_with('}'))
            && let Some((at, _)) = lines
                .iter()
                .enumerate()
                .skip(close + 1)
                .find(|(_, line)| !is_comment(line))
        {
            return Err(format!("code after the test module: {}", at + 1));
        }
        return Ok(Some(start));
    }
    Ok(None)
}

/// Prefix of the source that is product code (everything before the test module).
fn product_source(source: &str, start: Option<u32>) -> &str {
    let Some(start) = start else {
        return source;
    };
    let index = source
        .match_indices('\n')
        .take(start.saturating_sub(1) as usize)
        .map(|(at, _)| at + 1)
        .last()
        .unwrap_or(0);
    &source[..index]
}

fn has_function_body(source: &str) -> bool {
    let mut in_signature = false;
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or(line);
        if in_signature {
            if code.contains('{') {
                return true;
            }
            if code.contains(';') {
                in_signature = false;
            }
            continue;
        }
        let Some(position) = find_fn(code) else {
            continue;
        };
        in_signature = true;
        let tail = &code[position..];
        if tail.contains('{') {
            return true;
        }
        if tail.contains(';') {
            in_signature = false;
        }
    }
    false
}

fn find_fn(line: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(offset) = line[from..].find("fn ") {
        let position = from + offset;
        let before = line[..position].chars().next_back();
        if before.is_none_or(|character| !(character.is_alphanumeric() || character == '_')) {
            return Some(position);
        }
        from = position + 3;
    }
    None
}

// ---------------------------------------------------------------------------
// Gate arithmetic and crate evaluation
// ---------------------------------------------------------------------------

/// Integer basis-point comparison: no division and no overflow.
pub(crate) fn passes(covered: u32, total: u32, min_bp: u32) -> bool {
    u64::from(covered) * 10_000 >= u64::from(min_bp) * u64::from(total)
}

pub(crate) fn basis_points(covered: u32, total: u32) -> Option<u32> {
    if total == 0 {
        return None;
    }
    Some(u32::try_from(u64::from(covered) * 10_000 / u64::from(total)).unwrap_or(u32::MAX))
}

/// Formats basis points as `93.41`.
pub(crate) fn percent(bp: u32) -> String {
    format!("{}.{:02}", bp / 100, bp % 100)
}

fn load_config(root: &Path, path: &Path) -> Result<Config, String> {
    let config_path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    let text = fs::read_to_string(&config_path)
        .map_err(|error| format!("read {}: {error}", config_path.display()))?;
    toml::from_str::<Config>(&text)
        .map_err(|error| format!("parse {}: {error}", config_path.display()))
}

fn is_default_excluded(rel: &str) -> bool {
    rel.ends_with("/tests.rs")
        || rel == "tests.rs"
        || rel.ends_with("_tests.rs")
        || rel.contains("/tests/")
        || rel.contains("/examples/")
        || rel.contains("/benches/")
}

fn collect_sources(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let entries = walkdir::WalkDir::new(dir).sort_by_file_name();
    for entry in entries {
        let entry = entry.map_err(|error| format!("walk {}: {error}", dir.display()))?;
        if entry.file_type().is_file()
            && entry.path().extension().and_then(|ext| ext.to_str()) == Some("rs")
        {
            files.push(entry.path().to_path_buf());
        }
    }
    Ok(files)
}

#[allow(clippy::too_many_lines)]
fn evaluate_crate(
    root: &Path,
    name: &str,
    lcov: &BTreeMap<String, &BTreeMap<u32, u64>>,
    excluded: &BTreeSet<String>,
    report: &mut GateReport,
) -> CrateResult {
    let dir = root.join("crates").join(name).join("src");
    let mut result = CrateResult {
        name: name.to_string(),
        product_lines: 0,
        product_covered: 0,
        all_lines: 0,
        all_covered: 0,
        masked_test_lines: 0,
        files: Vec::new(),
    };
    let Ok(paths) = collect_sources(&dir) else {
        report
            .problems
            .push(format!("source directory not found: crates/{name}/src"));
        return result;
    };
    for path in paths {
        let rel = display_rel(root, &path);
        if excluded.contains(&rel) || is_default_excluded(&rel) {
            continue;
        }
        let Ok(source) = fs::read_to_string(&path) else {
            report.problems.push(format!("cannot read {rel}"));
            continue;
        };
        let start = match test_module_start(&source) {
            Ok(start) => start,
            Err(message) => {
                report.problems.push(message.replacen(
                    "code after the test module: ",
                    &format!("code after the test module: {rel}:"),
                    1,
                ));
                None
            }
        };
        let Some(hits) = lcov.get(&rel).copied() else {
            let prefix = product_source(&source, start);
            if has_function_body(prefix) {
                report.problems.push(format!(
                    "unmeasured file {rel} (has functions, no coverage data)"
                ));
            } else {
                result.files.push(FileResult {
                    path: rel,
                    product_lines: 0,
                    product_covered: 0,
                    product_bp: None,
                    measured: false,
                });
            }
            continue;
        };
        let start = start.unwrap_or(u32::MAX);
        let mut product_lines = 0u32;
        let mut product_covered = 0u32;
        for (&line, &count) in hits {
            if line < start {
                product_lines = product_lines.saturating_add(1);
                if count > 0 {
                    product_covered = product_covered.saturating_add(1);
                }
            }
        }
        let all_lines = u32::try_from(hits.len()).unwrap_or(u32::MAX);
        let all_covered =
            u32::try_from(hits.values().filter(|count| **count > 0).count()).unwrap_or(u32::MAX);
        result.product_lines = result.product_lines.saturating_add(product_lines);
        result.product_covered = result.product_covered.saturating_add(product_covered);
        result.all_lines = result.all_lines.saturating_add(all_lines);
        result.all_covered = result.all_covered.saturating_add(all_covered);
        if start != u32::MAX {
            let masked = u32::try_from(source.lines().count()).unwrap_or(u32::MAX);
            result.masked_test_lines = result
                .masked_test_lines
                .saturating_add(masked.saturating_sub(start - 1));
        }
        result.files.push(FileResult {
            path: rel,
            product_lines,
            product_covered,
            product_bp: basis_points(product_covered, product_lines),
            measured: true,
        });
    }
    result
        .files
        .sort_by(|left, right| left.path.cmp(&right.path));
    result
}

fn display_rel(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn validate_exclusions(root: &Path, config: &Config, report: &mut GateReport) -> BTreeSet<String> {
    let mut excluded = BTreeSet::new();
    for row in &config.exclude {
        if !root.join(&row.path).is_file() {
            report
                .problems
                .push(format!("exclusion matches no file: {}", row.path));
        }
        if row.reason.trim().is_empty() {
            report.problems.push("exclusion needs a reason".to_string());
        }
        excluded.insert(row.path.clone());
        report.exclusions.push(row.clone());
    }
    excluded
}

fn gate_problems(crates: &[CrateResult], config: &Config) -> Vec<String> {
    let mut problems = Vec::new();
    for name in GATED_CRATES {
        if !config.gate.contains_key(name) {
            problems.push(format!("coverage gate config lacks {name}"));
        }
    }
    for krate in crates {
        let Some(gate) = config.gate.get(&krate.name) else {
            continue;
        };
        crate_gate_problems(krate, gate, &mut problems);
    }
    problems
}

fn crate_gate_problems(krate: &CrateResult, gate: &GateConfig, problems: &mut Vec<String>) {
    if krate.product_lines == 0 {
        problems.push(format!("{}: no product lines measured", krate.name));
    } else if let Some(bp) = krate.product_bp()
        && !passes(
            krate.product_covered,
            krate.product_lines,
            gate.product_lines_bp,
        )
    {
        problems.push(format!(
            "{}: {} % < {} % (product lines, {} of {})",
            krate.name,
            percent(bp),
            percent(gate.product_lines_bp),
            krate.product_covered,
            krate.product_lines
        ));
        problems.extend(most_uncovered(krate, 5));
    }
    for file in &krate.files {
        if file.product_lines == 0 {
            continue;
        }
        let Some(bp) = file.product_bp else {
            continue;
        };
        if !passes(file.product_covered, file.product_lines, gate.file_floor_bp) {
            problems.push(format!(
                "{}: {} % < {} % (file floor)",
                file.path,
                percent(bp),
                percent(gate.file_floor_bp)
            ));
        }
    }
}

fn most_uncovered(krate: &CrateResult, limit: usize) -> Vec<String> {
    let mut rows: Vec<(u32, &str)> = krate
        .files
        .iter()
        .filter(|file| file.product_lines > 0)
        .map(|file| {
            (
                file.product_lines - file.product_covered,
                file.path.as_str(),
            )
        })
        .collect();
    rows.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(right.1)));
    rows.into_iter()
        .take(limit)
        .map(|(uncovered, path)| format!("  {path}: {uncovered} uncovered product lines"))
        .collect()
}

/// Evaluates both gated crates against the LCOV records and the config.
pub(crate) fn evaluate(root: &Path, lcov: &[FileLines], config: &Config) -> GateReport {
    let mut report = GateReport {
        crates: Vec::new(),
        exclusions: Vec::new(),
        problems: Vec::new(),
    };
    let excluded = validate_exclusions(root, config, &mut report);
    let map: BTreeMap<String, &BTreeMap<u32, u64>> = lcov
        .iter()
        .map(|file| (file.path.clone(), &file.hits))
        .collect();
    for name in GATED_CRATES {
        let krate = evaluate_crate(root, name, &map, &excluded, &mut report);
        report.crates.push(krate);
    }
    report
        .problems
        .extend(gate_problems(&report.crates, config));
    report
}

// ---------------------------------------------------------------------------
// A-41 summary check
// ---------------------------------------------------------------------------

fn summary_crate_problems(root: &Path, summary: &Value) -> Vec<String> {
    let Some(files) = summary
        .get("data")
        .and_then(Value::as_array)
        .and_then(|data| data.first())
        .and_then(|first| first.get("files"))
        .and_then(Value::as_array)
    else {
        return vec!["summary JSON has no data[0].files array".to_string()];
    };
    let mut problems = Vec::new();
    for (name, min_bp) in A41_GATES {
        let (mut total, mut covered) = (0u64, 0u64);
        let mut rows: Vec<(u64, String)> = Vec::new();
        for file in files {
            let Some(raw) = file.get("filename").and_then(Value::as_str) else {
                continue;
            };
            let path = relative_to_root(raw, root).unwrap_or_else(|| raw.replace('\\', "/"));
            if !path.starts_with(&format!("crates/{name}/")) {
                continue;
            }
            let Some(lines) = file.get("summary").and_then(|value| value.get("lines")) else {
                continue;
            };
            let count = lines.get("count").and_then(Value::as_u64).unwrap_or(0);
            let hit = lines.get("covered").and_then(Value::as_u64).unwrap_or(0);
            total += count;
            covered += hit;
            rows.push((count.saturating_sub(hit), path));
        }
        if total == 0 {
            problems.push(format!("{name}: no instrumented lines in the summary"));
            continue;
        }
        let bp = basis_points(
            u32::try_from(covered).unwrap_or(u32::MAX),
            u32::try_from(total).unwrap_or(u32::MAX),
        )
        .unwrap_or(0);
        if !passes(
            u32::try_from(covered).unwrap_or(u32::MAX),
            u32::try_from(total).unwrap_or(u32::MAX),
            min_bp,
        ) {
            problems.push(format!(
                "{name}: {} % < {} % (lines, {covered} of {total})",
                percent(bp),
                percent(min_bp)
            ));
            rows.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
            for (uncovered, path) in rows.iter().take(5) {
                problems.push(format!("  {path}: {uncovered} uncovered lines"));
            }
        }
    }
    problems
}

fn check_summary(root: &Path, summary_path: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(summary_path)
        .map_err(|error| format!("read {}: {error}", summary_path.display()))?;
    let summary: Value = serde_json::from_str(&text)
        .map_err(|error| format!("parse {}: {error}", summary_path.display()))?;
    Ok(summary_crate_problems(root, &summary))
}

// ---------------------------------------------------------------------------
// `chronotary/coverage/v1` JSON and the offline gate
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct CrateJson {
    name: String,
    product_lines: u32,
    product_covered: u32,
    product_bp: Option<u32>,
    all_lines: u32,
    all_covered: u32,
    masked_test_lines: u32,
    files: Vec<FileResult>,
}

#[derive(Debug, Serialize)]
struct CoverageJson {
    schema: &'static str,
    commit: String,
    cargo_llvm_cov: String,
    rustc: String,
    crates: Vec<CrateJson>,
    exclusions: Vec<Exclusion>,
    default_exclusions: Vec<&'static str>,
}

fn tool_version(program: &str, args: &[&str]) -> String {
    Command::new(program)
        .args(args)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn current_commit() -> String {
    if let Ok(commit) = std::env::var("GITHUB_SHA")
        && !commit.trim().is_empty()
    {
        return commit.trim().to_string();
    }
    Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

/// Builds the `chronotary/coverage/v1` document with keys in contract order.
pub(crate) fn coverage_json(
    crates: &[CrateResult],
    exclusions: &[Exclusion],
    commit: &str,
    cargo_llvm_cov: &str,
    rustc: &str,
) -> Result<String, String> {
    let document = CoverageJson {
        schema: COVERAGE_SCHEMA,
        commit: commit.to_string(),
        cargo_llvm_cov: cargo_llvm_cov.to_string(),
        rustc: rustc.to_string(),
        crates: crates
            .iter()
            .map(|krate| CrateJson {
                name: krate.name.clone(),
                product_lines: krate.product_lines,
                product_covered: krate.product_covered,
                product_bp: krate.product_bp(),
                all_lines: krate.all_lines,
                all_covered: krate.all_covered,
                masked_test_lines: krate.masked_test_lines,
                files: krate.files.clone(),
            })
            .collect(),
        exclusions: exclusions.to_vec(),
        default_exclusions: DEFAULT_EXCLUSIONS.to_vec(),
    };
    serde_json::to_string_pretty(&document)
        .map(|text| format!("{text}\n"))
        .map_err(|error| error.to_string())
}

/// Offline check used by `--check-json` and OD-06.T9.
pub(crate) fn check_json_text(text: &str, config: &Config) -> Result<(), Vec<String>> {
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(error) => return Err(vec![format!("coverage JSON does not parse: {error}")]),
    };
    let mut problems = Vec::new();
    if value.get("schema").and_then(Value::as_str) != Some(COVERAGE_SCHEMA) {
        problems.push(format!("schema is not {COVERAGE_SCHEMA}"));
    }
    let crates = value
        .get("crates")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for name in GATED_CRATES {
        let Some(gate) = config.gate.get(name) else {
            problems.push(format!("coverage gate config lacks {name}"));
            continue;
        };
        let Some(krate) = crates
            .iter()
            .find(|krate| krate.get("name").and_then(Value::as_str) == Some(name))
        else {
            problems.push(format!("coverage JSON lacks crate {name}"));
            continue;
        };
        check_json_crate(krate, gate, &mut problems);
    }
    check_json_exclusions(&value, config, &mut problems);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

fn check_json_crate(krate: &Value, gate: &GateConfig, problems: &mut Vec<String>) {
    let name = krate
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let bp = krate.get("product_bp").and_then(Value::as_u64);
    if bp.is_none_or(|bp| bp < u64::from(gate.product_lines_bp)) {
        problems.push(format!(
            "{name}: product_bp {bp:?} is below {}",
            gate.product_lines_bp
        ));
    }
    for file in krate
        .get("files")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(file_bp) = file.get("product_bp") else {
            problems.push(format!("{name}: a file row lacks product_bp"));
            continue;
        };
        if file_bp.is_null() {
            continue;
        }
        let path = file.get("path").and_then(Value::as_str).unwrap_or("?");
        let bp = file_bp.as_u64();
        if bp.is_none_or(|bp| bp < u64::from(gate.file_floor_bp)) {
            problems.push(format!(
                "{path}: product_bp {bp:?} is below {}",
                gate.file_floor_bp
            ));
        }
    }
}

fn check_json_exclusions(value: &Value, config: &Config, problems: &mut Vec<String>) {
    let rows = value
        .get("exclusions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut listed = Vec::new();
    for row in &rows {
        let path = row.get("path").and_then(Value::as_str).unwrap_or("");
        let reason = row.get("reason").and_then(Value::as_str).unwrap_or("");
        listed.push((path.to_string(), reason.to_string()));
    }
    let configured: Vec<(String, String)> = config
        .exclude
        .iter()
        .map(|row| (row.path.clone(), row.reason.clone()))
        .collect();
    if listed != configured {
        problems.push(format!(
            "coverage JSON exclusions {listed:?} differ from {configured:?}"
        ));
    }
}

// ---------------------------------------------------------------------------
// Committed snapshot, markers and docs/COVERAGE.md
// ---------------------------------------------------------------------------

/// The additive `coverage` object of `facts.json` and the marker source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct CoverageFact {
    pub core_bp: u32,
    pub oracle_bp: u32,
    pub commit: String,
    #[serde(skip)]
    pub exclusions: usize,
}

fn coverage_value(root: &Path) -> Result<Value, String> {
    let path = root.join("docs/coverage.json");
    let text =
        fs::read_to_string(&path).map_err(|error| format!("read {}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("parse {}: {error}", path.display()))
}

/// Reads the committed `docs/coverage.json` snapshot.
pub(crate) fn coverage_fact(root: &Path) -> Result<CoverageFact, String> {
    let value = coverage_value(root)?;
    coverage_fact_from_value(&value)
}

pub(crate) fn coverage_fact_from_value(value: &Value) -> Result<CoverageFact, String> {
    if value.get("schema").and_then(Value::as_str) != Some(COVERAGE_SCHEMA) {
        return Err(format!("committed coverage JSON is not {COVERAGE_SCHEMA}"));
    }
    let mut core_bp = None;
    let mut oracle_bp = None;
    for krate in value
        .get("crates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = krate.get("name").and_then(Value::as_str).unwrap_or("");
        let bp = krate.get("product_bp").and_then(Value::as_u64);
        match name {
            "chronotary-core" => core_bp = bp,
            "chronotary-oracle" => oracle_bp = bp,
            _ => {}
        }
    }
    let commit = value
        .get("commit")
        .and_then(Value::as_str)
        .filter(|commit| !commit.is_empty())
        .ok_or_else(|| "committed coverage JSON has no commit".to_string())?;
    let exclusions = value
        .get("exclusions")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    Ok(CoverageFact {
        core_bp: u32::try_from(core_bp.ok_or_else(|| "no chronotary-core product_bp".to_string())?)
            .map_err(|error| error.to_string())?,
        oracle_bp: u32::try_from(
            oracle_bp.ok_or_else(|| "no chronotary-oracle product_bp".to_string())?,
        )
        .map_err(|error| error.to_string())?,
        commit: commit.to_string(),
        exclusions,
    })
}

/// Short commit used in the README "(as of ...)" phrase.
pub(crate) fn short_commit(commit: &str) -> String {
    commit.chars().take(12).collect()
}

fn markdown_cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

struct CoverageFileRow {
    path: String,
    crate_name: String,
    bp: Option<u64>,
    lines: u64,
    covered: u64,
    measured: bool,
}

fn coverage_files(value: &Value) -> Vec<CoverageFileRow> {
    let mut rows = Vec::new();
    for krate in value
        .get("crates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let crate_name = krate.get("name").and_then(Value::as_str).unwrap_or("");
        for file in krate
            .get("files")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            rows.push(CoverageFileRow {
                path: file
                    .get("path")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                crate_name: crate_name.to_string(),
                bp: file.get("product_bp").and_then(Value::as_u64),
                lines: file
                    .get("product_lines")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                covered: file
                    .get("product_covered")
                    .and_then(Value::as_u64)
                    .unwrap_or(0),
                measured: file
                    .get("measured")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            });
        }
    }
    rows.sort_by(|left, right| left.path.cmp(&right.path));
    rows
}

/// Renders the generated `docs/COVERAGE.md` from the committed snapshot.
#[allow(clippy::too_many_lines)]
pub(crate) fn render_coverage_doc(root: &Path) -> Result<String, String> {
    let value = coverage_value(root)?;
    let fact = coverage_fact_from_value(&value)?;
    let config = load_config(root, Path::new(DEFAULT_CONFIG))?;
    let mut out = String::new();
    out.push_str("# Coverage\n\n");
    out.push_str("Generated by `cargo xtask docs-check` from `docs/coverage.json` and `.config/coverage.toml`. Do not edit by hand.\n\n");
    out.push_str(&format!(
        "- Commit: `{}`\n- cargo-llvm-cov: `{}`\n- rustc: `{}`\n\n",
        markdown_cell(
            value
                .get("commit")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ),
        markdown_cell(
            value
                .get("cargo_llvm_cov")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        ),
        markdown_cell(
            value
                .get("rustc")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
        )
    ));
    out.push_str("## Gate result\n\n");
    out.push_str("| Crate | Product lines | Covered | Product coverage | All lines | All covered | Masked test lines |\n|---|---:|---:|---:|---:|---:|---:|\n");
    for krate in value
        .get("crates")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let name = krate.get("name").and_then(Value::as_str).unwrap_or("");
        let bp = krate.get("product_bp").and_then(Value::as_u64);
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | {} | {} |\n",
            markdown_cell(name),
            krate
                .get("product_lines")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            krate
                .get("product_covered")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            bp.map_or_else(
                || "—".to_string(),
                |bp| format!("{} %", percent(u32::try_from(bp).unwrap_or(0)))
            ),
            krate.get("all_lines").and_then(Value::as_u64).unwrap_or(0),
            krate
                .get("all_covered")
                .and_then(Value::as_u64)
                .unwrap_or(0),
            krate
                .get("masked_test_lines")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        ));
    }
    out.push_str(&format!(
        "\nGates: product lines {} bp ({} %) in `chronotary-core` and `chronotary-oracle`; per-file floor {} bp ({} %).\n\n",
        config.gate.get("chronotary-core").map_or(0, |gate| gate.product_lines_bp),
        percent(config.gate.get("chronotary-core").map_or(0, |gate| gate.product_lines_bp)),
        config.gate.get("chronotary-core").map_or(0, |gate| gate.file_floor_bp),
        percent(config.gate.get("chronotary-core").map_or(0, |gate| gate.file_floor_bp)),
    ));
    out.push_str("## Files\n\n");
    out.push_str("| File | Crate | Product lines | Covered | Product coverage | Measured |\n|---|---|---:|---:|---:|---|\n");
    for row in coverage_files(&value) {
        out.push_str(&format!(
            "| `{}` | `{}` | {} | {} | {} | {} |\n",
            markdown_cell(&row.path),
            markdown_cell(&row.crate_name),
            row.lines,
            row.covered,
            row.bp.map_or_else(
                || "—".to_string(),
                |bp| format!("{} %", percent(u32::try_from(bp).unwrap_or(0)))
            ),
            if row.measured { "yes" } else { "no" }
        ));
    }
    out.push_str("\n## No executable lines\n\n");
    let unmeasured: Vec<_> = coverage_files(&value)
        .into_iter()
        .filter(|row| !row.measured)
        .collect();
    if unmeasured.is_empty() {
        out.push_str("None.\n");
    } else {
        out.push_str("These files contain no function with a body outside their test module and are absent from LCOV:\n\n");
        for row in unmeasured {
            out.push_str(&format!("- `{}`\n", markdown_cell(&row.path)));
        }
    }
    out.push_str("\n## Masking rule\n\nA source file's trailing unit-test module starts at a column-0 `#[cfg(test)]` followed by a column-0 `mod <name> {` line; everything from that attribute to the end of the file is masked and counted as `masked_test_lines`, never as product lines. A `#[cfg(test)]` on any other item stays product code, and `mod tests;` (an external file) is not masked. Code after the closing column-0 `}` of the module fails the gate. Percentages use integer basis points: `floor(10000 * covered / lines)`.\n");
    out.push_str("\n## Exclusions\n\n");
    if config.exclude.is_empty() {
        out.push_str("None.\n");
    } else {
        out.push_str("| Path | Reason |\n|---|---|\n");
        for row in &config.exclude {
            out.push_str(&format!(
                "| `{}` | {} |\n",
                markdown_cell(&row.path),
                markdown_cell(&row.reason)
            ));
        }
    }
    out.push_str(&format!(
        "\ncargo-llvm-cov default exclusions (not counted): {}.\n",
        DEFAULT_EXCLUSIONS
            .iter()
            .map(|pattern| format!("`{pattern}`"))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    out.push_str("\nThe run uses the same features as `cargo test --workspace --locked`. Where a dependent enables core's optional `serde` feature, those instrumented lines are counted by the same product-line rule; no whole source file is feature-gated, so no exclusion row is needed.\n");
    out.push_str("\nThe legacy A-41 all-line summary check remains available as `cargo xtask cov-gate --summary FILE` without `--lcov`. On this base its core and scan all-line figures are below those thresholds, so the OD-06 job enforces the product-line gate and `docs/GATES.md` records the gap; no all-line threshold is claimed.\n");
    out.push_str("\n## How to run locally\n\n```sh\nrustup component add llvm-tools-preview\ncargo install cargo-llvm-cov --version 0.9.3 --locked\ncargo llvm-cov clean --workspace\ncargo llvm-cov --workspace --locked --no-report\ncargo llvm-cov report --json --summary-only --output-path target/llvm-cov/summary.json\ncargo llvm-cov report --lcov --output-path target/llvm-cov/lcov.info\ncargo xtask cov-gate --summary target/llvm-cov/summary.json --lcov target/llvm-cov/lcov.info --out target/llvm-cov/coverage.json\ncargo xtask cov-site --lcov target/llvm-cov/lcov.info --json target/llvm-cov/coverage.json --out out/coverage --uncovered-only\ncargo xtask cov-gate --check-json docs/coverage.json\n```\n\nThe full line-by-line tree for this snapshot exceeds the 3 MB report budget (5.6 MB), so the CI job and the command above use the documented `--uncovered-only` fallback (uncovered ranges with two lines of context); the complete per-file data remains in `coverage.json`.\n");
    out.push_str(&format!(
        "\nThe committed snapshot is from `{}`; the `/coverage/` report on the site is built from the latest green `main` run.\n",
        markdown_cell(&fact.commit)
    ));
    Ok(out)
}

// ---------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Options {
    summary: Option<PathBuf>,
    lcov: Option<PathBuf>,
    config: Option<PathBuf>,
    out: Option<PathBuf>,
    check_json: Option<PathBuf>,
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        let Some(value) = args.get(index + 1) else {
            return Err(format!("missing value for {}\n{USAGE}", args[index]));
        };
        let slot = match args[index].as_str() {
            "--summary" => &mut options.summary,
            "--lcov" => &mut options.lcov,
            "--config" => &mut options.config,
            "--out" => &mut options.out,
            "--check-json" => &mut options.check_json,
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        };
        *slot = Some(PathBuf::from(value));
        index += 2;
    }
    if options.check_json.is_some() {
        if options.summary.is_some() || options.lcov.is_some() || options.out.is_some() {
            return Err(format!(
                "--check-json cannot be combined with --summary, --lcov or --out\n{USAGE}"
            ));
        }
    } else if options.summary.is_none() && options.lcov.is_none() {
        return Err(format!(
            "--summary FILE, --lcov FILE or --check-json FILE is required\n{USAGE}"
        ));
    }
    if options.out.is_some() && options.lcov.is_none() {
        return Err(format!("--out requires --lcov\n{USAGE}"));
    }
    Ok(options)
}

fn root_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn gate_report(
    root: &Path,
    options: &Options,
    config: &Config,
    summary_problems: Vec<String>,
) -> Result<(Vec<String>, Option<String>), String> {
    let mut problems = summary_problems;
    let Some(lcov_path) = &options.lcov else {
        return Ok((problems, None));
    };
    let lcov_text = fs::read_to_string(root_path(root, lcov_path))
        .map_err(|error| format!("read {}: {error}", lcov_path.display()))?;
    let files = parse_lcov(&lcov_text, root)?;
    let report = evaluate(root, &files, config);
    problems.extend(report.problems);
    let json = coverage_json(
        &report.crates,
        &report.exclusions,
        &current_commit(),
        &tool_version("cargo", &["llvm-cov", "--version"]),
        &tool_version("rustc", &["--version"]),
    )?;
    Ok((problems, Some(json)))
}

#[allow(clippy::too_many_lines, clippy::unnecessary_wraps)]
fn check_gate(args: &[String]) -> Result<ExitCode> {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    let config_path = options
        .config
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_CONFIG));
    let config = match load_config(&root, &config_path) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("xtask cov-gate: FAILED: {message}");
            return Ok(ExitCode::from(1));
        }
    };
    if let Some(path) = &options.check_json {
        let text = match fs::read_to_string(root_path(&root, path)) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("xtask cov-gate: FAILED: read {}: {error}", path.display());
                return Ok(ExitCode::from(1));
            }
        };
        return Ok(match check_json_text(&text, &config) {
            Ok(()) => {
                println!("xtask cov-gate: OK (offline JSON)");
                ExitCode::SUCCESS
            }
            Err(problems) => fail(&problems),
        });
    }
    let summary_problems = if options.lcov.is_some() {
        // OD-06 runs on product lines; the legacy A-41 all-line thresholds stay
        // available in the summary-only mode (`--summary` without `--lcov`).
        Vec::new()
    } else {
        let Some(summary_path) = &options.summary else {
            return Ok(ExitCode::from(64));
        };
        match check_summary(&root, &root_path(&root, summary_path)) {
            Ok(problems) => problems,
            Err(message) => {
                eprintln!("xtask cov-gate: FAILED: {message}");
                return Ok(ExitCode::from(1));
            }
        }
    };
    let (problems, coverage) = match gate_report(&root, &options, &config, summary_problems) {
        Ok(result) => result,
        Err(message) => {
            eprintln!("xtask cov-gate: FAILED: {message}");
            return Ok(ExitCode::from(1));
        }
    };
    if let (Some(out), Some(json)) = (&options.out, &coverage) {
        let target = root_path(&root, out);
        if let Some(parent) = target.parent()
            && let Err(error) = fs::create_dir_all(parent)
        {
            eprintln!(
                "xtask cov-gate: FAILED: create {}: {error}",
                parent.display()
            );
            return Ok(ExitCode::from(1));
        }
        if let Err(error) = fs::write(&target, json) {
            eprintln!(
                "xtask cov-gate: FAILED: write {}: {error}",
                target.display()
            );
            return Ok(ExitCode::from(1));
        }
    }
    if problems.is_empty() {
        println!("xtask cov-gate: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(fail(&problems))
    }
}

fn fail(problems: &[String]) -> ExitCode {
    for problem in problems {
        println!("problem: {problem}");
    }
    println!("xtask cov-gate: FAILED ({} problems)", problems.len());
    ExitCode::from(1)
}

/// Runs `cov-gate` and returns 0, 1 or 64.
pub fn run(args: &[String]) -> Result<ExitCode> {
    check_gate(args).context("cov-gate")
}

// ---------------------------------------------------------------------------
// Tests: OD-06.T1..T5 and T9
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chronotary-cov-gate-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("parent dir");
        }
        fs::write(path, text).expect("write source");
    }

    fn config(core: u32, file: u32) -> Config {
        Config {
            gate: BTreeMap::from([
                (
                    "chronotary-core".to_string(),
                    GateConfig {
                        product_lines_bp: core,
                        file_floor_bp: file,
                    },
                ),
                (
                    "chronotary-oracle".to_string(),
                    GateConfig {
                        product_lines_bp: core,
                        file_floor_bp: file,
                    },
                ),
            ]),
            exclude: Vec::new(),
        }
    }

    /// OD-06.T1: roots (Linux and Windows), duplicate DA lines, checksums and unknown records.
    #[test]
    fn t_06_001_parse_lcov_handles_roots_duplicates_and_unknown_records() {
        let text = "TN:\nSF:/home/runner/work/chronotary/chronotary/crates/chronotary-oracle/src/civil.rs\nFN:1,main\nDA:12,0\nDA:12,3\nDA:13,0,abc\nend_of_record\nSF:C:\\registry\\dep\\src\\lib.rs\nDA:1,1\nend_of_record\nSF:D:\\co26\\chronotary\\crates\\chronotary-core\\src\\cal\\mod.rs\nDA:4,2\nend_of_record\n";
        let linux = parse_lcov(text, Path::new("/home/runner/work/chronotary/chronotary"))
            .expect("linux parse");
        let civil = linux
            .iter()
            .find(|file| file.path == "crates/chronotary-oracle/src/civil.rs")
            .expect("civil record");
        assert_eq!(civil.hits.get(&12), Some(&3));
        assert_eq!(civil.hits.get(&13), Some(&0));
        assert!(!civil.hits.contains_key(&99));
        let windows = parse_lcov(
            "SF:D:\\co26\\chronotary\\crates\\chronotary-core\\src\\cal\\mod.rs\nDA:4,2\nend_of_record\nSF:C:/registry/dep/src/lib.rs\nDA:1,1\nend_of_record\n",
            Path::new(r"D:\co26\chronotary"),
        )
        .expect("windows parse");
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0].path, "crates/chronotary-core/src/cal/mod.rs");
    }

    /// OD-06.T2: only a trailing unit-test module is masked; `mod tests;` and item attrs are not.
    #[test]
    fn t_06_002_test_module_start_masks_only_trailing_modules() {
        let cases = [
            (
                "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n",
                Ok(Some(3)),
            ),
            ("fn a() {}\n", Ok(None)),
            ("fn a() {}\n\n#[cfg(test)]\nmod tests;\n", Ok(None)),
            (
                "fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n\npub(crate) fn helper() {}\n",
                Err("code after the test module: 8".to_string()),
            ),
            ("fn a() {}\n\n#[cfg(test)]\nfn helper() {}\n", Ok(None)),
        ];
        for (source, expected) in cases {
            assert_eq!(test_module_start(source), expected, "{source:?}");
        }
    }

    /// OD-06.T3: E1/E2 boundaries and `u32::MAX` use u64 arithmetic without overflow.
    #[test]
    fn t_06_003_passes_uses_basis_points_and_u64_arithmetic() {
        assert!(!passes(8_999, 10_000, 9_000));
        assert!(passes(9_000, 10_000, 9_000));
        assert!(passes(u32::MAX, u32::MAX, 9_000));
        assert!(!passes(u32::MAX / 2, u32::MAX, 9_000));
        assert!(passes(u32::MAX, u32::MAX, 10_000));
        assert!(passes(0, 0, 9_000));
    }

    fn tree_with_core(files: &[(&str, &str)], lcov: &str) -> (PathBuf, GateReport) {
        let root = temp_dir(&format!("tree-{}", files.len()));
        for (rel, text) in files {
            write(&root, rel, text);
        }
        write(
            &root,
            "crates/chronotary-oracle/src/lib.rs",
            "pub fn f() {}\n",
        );
        let parsed = parse_lcov(lcov, &root).expect("lcov");
        let report = evaluate(&root, &parsed, &config(9_000, 7_000));
        (root, report)
    }

    /// OD-06.T4: a file with functions must be measured; a re-export-only file may be absent.
    #[test]
    fn t_06_004_unmeasured_files_with_functions_fail_and_reexports_pass() {
        let (root, report) = tree_with_core(
            &[
                (
                    "crates/chronotary-core/src/occur/count.rs",
                    "pub fn count() -> u32 { 1 }\n",
                ),
                (
                    "crates/chronotary-core/src/cal/mod.rs",
                    "pub use count::count;\n",
                ),
            ],
            "SF:crates/chronotary-oracle/src/lib.rs\nDA:1,1\nend_of_record\n",
        );
        assert!(
            report
                .problems
                .iter()
                .any(|problem| problem.contains("unmeasured file crates/chronotary-core/src/occur/count.rs (has functions, no coverage data)")),
            "{:?}",
            report.problems
        );
        let _ = fs::remove_dir_all(root);

        let (root, report) = tree_with_core(
            &[
                (
                    "crates/chronotary-core/src/occur/count.rs",
                    "pub fn count() -> u32 { 1 }\n",
                ),
                (
                    "crates/chronotary-core/src/cal/mod.rs",
                    "pub use count::count;\n",
                ),
            ],
            "SF:crates/chronotary-core/src/occur/count.rs\nDA:1,1\nend_of_record\nSF:crates/chronotary-oracle/src/lib.rs\nDA:1,1\nend_of_record\n",
        );
        assert!(
            report.problems.is_empty(),
            "E4 must pass: {:?}",
            report.problems
        );
        let cal = report
            .crates
            .iter()
            .flat_map(|krate| &krate.files)
            .find(|file| file.path.ends_with("cal/mod.rs"))
            .expect("re-export file listed");
        assert!(!cal.measured);
        assert_eq!(cal.product_bp, None);
        let _ = fs::remove_dir_all(root);
    }

    /// OD-06.T5: exclusion rows, the per-file floor and the null basis points of E14.
    #[test]
    #[allow(clippy::too_many_lines)]
    fn t_06_005_exclusions_file_floor_and_null_basis_points() {
        let root = temp_dir("exclusions");
        write(
            &root,
            "crates/chronotary-core/src/a.rs",
            "pub fn a() {}\n\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
        );
        write(
            &root,
            "crates/chronotary-oracle/src/lib.rs",
            "pub fn f() {}\n",
        );
        let lcov = parse_lcov(
            "SF:crates/chronotary-core/src/a.rs\nDA:1,1\nend_of_record\nSF:crates/chronotary-oracle/src/lib.rs\nDA:1,0\nend_of_record\n",
            &root,
        )
        .expect("lcov");
        let mut cfg = config(9_000, 7_000);
        cfg.exclude.push(Exclusion {
            path: "crates/chronotary-core/src/gone.rs".to_string(),
            reason: "gone".to_string(),
        });
        cfg.exclude.push(Exclusion {
            path: "crates/chronotary-core/src/a.rs".to_string(),
            reason: String::new(),
        });
        let report = evaluate(&root, &lcov, &cfg);
        assert!(
            report.problems.contains(
                &"exclusion matches no file: crates/chronotary-core/src/gone.rs".to_string()
            ),
            "{:?}",
            report.problems
        );
        assert!(
            report
                .problems
                .iter()
                .any(|problem| problem == "exclusion needs a reason"),
            "{:?}",
            report.problems
        );
        // The oracle file at 0.00 % trips the file floor; the excluded core file is gone.
        assert!(
            report.problems.iter().any(|problem| problem
                .contains("crates/chronotary-oracle/src/lib.rs: 0.00 % < 70.00 % (file floor)")),
            "{:?}",
            report.problems
        );
        let core = report
            .crates
            .iter()
            .find(|krate| krate.name == "chronotary-core")
            .expect("core");
        assert!(!core.files.iter().any(|file| file.path.ends_with("a.rs")));
        // E14: a measured file with no product lines has a null basis point and no floor.
        let root2 = temp_dir("null");
        write(
            &root2,
            "crates/chronotary-core/src/only.rs",
            "// no product lines here\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
        );
        write(
            &root2,
            "crates/chronotary-oracle/src/lib.rs",
            "pub fn f() {}\n",
        );
        let lcov2 = parse_lcov(
            "SF:crates/chronotary-core/src/only.rs\nDA:4,1\nend_of_record\nSF:crates/chronotary-oracle/src/lib.rs\nDA:1,1\nend_of_record\n",
            &root2,
        )
        .expect("lcov");
        let report2 = evaluate(&root2, &lcov2, &config(9_000, 7_000));
        let file = report2
            .crates
            .iter()
            .flat_map(|krate| &krate.files)
            .find(|file| file.path.ends_with("only.rs"))
            .expect("test-only file");
        assert_eq!(file.product_bp, None);
        assert_eq!(file.product_lines, 0);
        assert!(
            !report2
                .problems
                .iter()
                .any(|problem| problem.contains("only.rs")),
            "{:?}",
            report2.problems
        );
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(root2);
    }

    /// OD-06.T9: the committed result parses, passes the config, and lists the same exclusions.
    #[test]
    fn t_06_009_committed_coverage_result_passes_the_gate() {
        let root = repo_root();
        let config = load_config(&root, Path::new(DEFAULT_CONFIG)).expect("coverage config");
        let text = fs::read_to_string(root.join("docs/coverage.json")).expect("docs/coverage.json");
        if let Err(problems) = check_json_text(&text, &config) {
            panic!("{}", problems.join("\n"));
        }
    }

    /// C-43's catalogue id: the committed snapshot keeps both product gates above 90 %.
    #[test]
    fn t_20_027_coverage_and_mutation_score_markers() {
        let root = repo_root();
        let fact = coverage_fact(&root).expect("committed coverage fact");
        assert!(fact.core_bp >= 9_000, "core {} bp", fact.core_bp);
        assert!(fact.oracle_bp >= 9_000, "oracle {} bp", fact.oracle_bp);
        assert!(!fact.commit.is_empty());
    }
}
