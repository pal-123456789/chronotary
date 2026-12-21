//! Mutation-testing bookkeeping: mutant names, keys, merge, gate, report and
//! triage. The workflow and docs use these commands as the single source of
//! truth for the `chronotary/mutants/v1` summary.

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use walkdir::WalkDir;

/// The only summary schema this module reads or writes.
pub(crate) const SCHEMA: &str = "chronotary/mutants/v1";
/// The default triage ledger, relative to the repository root.
pub(crate) const DEFAULT_TRIAGE: &str = "tests/mutants-triage.toml";
/// The default configuration, relative to the repository root.
pub(crate) const DEFAULT_CONFIG: &str = ".cargo/mutants.toml";
/// The default committed summary, relative to the repository root.
pub(crate) const DEFAULT_SUMMARY: &str = "docs/mutants/summary.json";
/// The pinned cargo-mutants release used by CI.
pub(crate) const CARGO_MUTANTS: &str = "27.1.0";

const MERGE_USAGE: &str = "usage: cargo xtask mutants-merge --list-file FILE --shards N [--full-list FILE] --out DIR [--commit REV] [--run-url URL] [--config FILE] SHARD_DIR...";
const GATE_USAGE: &str = "usage: cargo xtask mutants-gate SUMMARY [--triage FILE] [--min-permille N] [--fresh] [--diff-only]";
const REPORT_USAGE: &str = "usage: cargo xtask mutants-report SUMMARY --out FILE [--verify] [--triage FILE] | --pending --out FILE [--verify]";
const REKEY_USAGE: &str = "usage: cargo xtask mutants-rekey SUMMARY [--triage FILE]";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// One parsed cargo-mutants mutant name: `<file>:<line>:<col>: <description>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MutantName {
    pub(crate) file: String,
    pub(crate) line: u32,
    pub(crate) col: u32,
    pub(crate) description: String,
}

impl MutantName {
    /// The exact name cargo-mutants printed, used as the human-readable value.
    pub(crate) fn display(&self) -> String {
        format!(
            "{}:{}:{}: {}",
            self.file, self.line, self.col, self.description
        )
    }

    /// The line-free key prefix; the ordinal is appended over the full list.
    fn key_base(&self) -> String {
        format!("{}: {}", self.file, self.description)
    }

    fn order(&self) -> (&str, &str, u32, u32) {
        (&self.file, &self.description, self.line, self.col)
    }
}

/// The outcome cargo-mutants recorded for one mutant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Caught,
    Missed,
    Timeout,
    Unviable,
}

impl Outcome {
    fn from_file(name: &str) -> Option<Self> {
        match name {
            "caught.txt" => Some(Self::Caught),
            "missed.txt" => Some(Self::Missed),
            "timeout.txt" => Some(Self::Timeout),
            "unviable.txt" => Some(Self::Unviable),
            _ => None,
        }
    }
}

/// Split a cargo-mutants name at the first `:<digits>:<digits>: ` delimiter.
pub(crate) fn parse_name(line: &str) -> Result<MutantName, String> {
    let line = line.trim_end_matches(['\r', '\n']);
    let bytes = line.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b':' {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        let line_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == line_start || cursor >= bytes.len() || bytes[cursor] != b':' {
            index += 1;
            continue;
        }
        let line_text = &line[line_start..cursor];
        cursor += 1;
        let col_start = cursor;
        while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        if cursor == col_start || cursor + 1 >= bytes.len() {
            index += 1;
            continue;
        }
        if bytes[cursor] != b':' || bytes[cursor + 1] != b' ' {
            index += 1;
            continue;
        }
        let file = &line[..index];
        let col_text = &line[col_start..cursor];
        let description = &line[cursor + 2..];
        if file.is_empty() || description.is_empty() {
            return Err(format!("cannot parse mutant name: {line:?}"));
        }
        let line_number = line_text
            .parse::<u32>()
            .map_err(|_| format!("cannot parse mutant name: {line:?}"))?;
        let column = col_text
            .parse::<u32>()
            .map_err(|_| format!("cannot parse mutant name: {line:?}"))?;
        return Ok(MutantName {
            file: file.to_string(),
            line: line_number,
            col: column,
            description: description.to_string(),
        });
    }
    Err(format!("cannot parse mutant name: {line:?}"))
}

/// Assign stable keys over the full mutant list, then sort by key.
pub(crate) fn assign_keys(all: Vec<(MutantName, Outcome)>) -> Vec<(String, MutantName, Outcome)> {
    let names: Vec<MutantName> = all.iter().map(|(name, _)| name.clone()).collect();
    let keys = key_map(&names);
    let mut keyed: Vec<(String, MutantName, Outcome)> = all
        .into_iter()
        .map(|(name, outcome)| {
            let key = keys
                .get(&name.display())
                .cloned()
                .unwrap_or_else(|| format!("{} #0", name.key_base()));
            (key, name, outcome)
        })
        .collect();
    keyed.sort_by(|left, right| left.0.cmp(&right.0));
    keyed
}

fn key_map(names: &[MutantName]) -> BTreeMap<String, String> {
    let mut ordered: Vec<&MutantName> = names.iter().collect();
    ordered.sort_by(|left, right| left.order().cmp(&right.order()));
    let mut keys = BTreeMap::new();
    let mut previous: Option<String> = None;
    let mut ordinal = 0u32;
    for name in ordered {
        let base = name.key_base();
        if previous.as_deref() == Some(base.as_str()) {
            ordinal = ordinal.saturating_add(1);
        } else {
            ordinal = 1;
            previous = Some(base.clone());
        }
        keys.insert(name.display(), format!("{base} #{ordinal}"));
    }
    keys
}

/// `floor(1000 * caught / (caught + missed + timeout))`; `None` for no viable mutants.
pub(crate) fn score_permille(caught: u64, missed: u64, timeout: u64) -> Option<u64> {
    let viable = caught.saturating_add(missed).saturating_add(timeout);
    if viable == 0 {
        return None;
    }
    caught.checked_mul(1000).map(|scaled| scaled / viable)
}

/// Format permille as one decimal without rounding up.
pub(crate) fn format_permille(permille: u64) -> String {
    format!("{}.{}%", permille / 10, permille % 10)
}

/// Outcome totals from one or more cargo-mutants runs.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Counts {
    pub(crate) caught: u64,
    pub(crate) missed: u64,
    pub(crate) timeout: u64,
    pub(crate) unviable: u64,
}

impl Counts {
    pub(crate) fn add(&mut self, other: Self) {
        self.caught = self.caught.saturating_add(other.caught);
        self.missed = self.missed.saturating_add(other.missed);
        self.timeout = self.timeout.saturating_add(other.timeout);
        self.unviable = self.unviable.saturating_add(other.unviable);
    }

    pub(crate) fn viable(self) -> u64 {
        self.caught
            .saturating_add(self.missed)
            .saturating_add(self.timeout)
    }

    pub(crate) fn score_permille(self) -> Option<u64> {
        score_permille(self.caught, self.missed, self.timeout)
    }
}

fn is_baseline(item: &Value) -> bool {
    match item.get("scenario") {
        Some(Value::String(name)) => name.eq_ignore_ascii_case("baseline"),
        Some(Value::Object(map)) => map.keys().any(|key| key.eq_ignore_ascii_case("baseline")),
        _ => false,
    }
}

fn summary_text(item: &Value) -> Result<&str> {
    match item.get("summary") {
        Some(Value::String(text)) => Ok(text.as_str()),
        Some(Value::Object(map)) => map
            .keys()
            .next()
            .map(String::as_str)
            .ok_or_else(|| anyhow!("outcome has an empty summary object")),
        _ => Err(anyhow!("outcome has no summary field")),
    }
}

fn classify_outcome(summary: &str) -> Result<Outcome> {
    let lower = summary.to_ascii_lowercase();
    if lower.contains("caught") {
        Ok(Outcome::Caught)
    } else if lower.contains("missed") {
        Ok(Outcome::Missed)
    } else if lower.contains("timeout") || lower.contains("timed out") {
        Ok(Outcome::Timeout)
    } else if lower.contains("unviable") {
        Ok(Outcome::Unviable)
    } else {
        Err(anyhow!("unknown outcome summary {summary:?}"))
    }
}

/// Count the outcomes in a cargo-mutants `outcomes.json` value.
pub(crate) fn counts_from_outcomes(value: &Value) -> Result<Counts> {
    let items = match value {
        Value::Array(items) => items.as_slice(),
        Value::Object(map) => map
            .get("outcomes")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("expected an array of outcomes"))?
            .as_slice(),
        _ => return Err(anyhow!("expected an array of outcomes")),
    };
    let mut counts = Counts::default();
    for item in items {
        if is_baseline(item) {
            continue;
        }
        match classify_outcome(summary_text(item)?)? {
            Outcome::Caught => counts.caught = counts.caught.saturating_add(1),
            Outcome::Missed => counts.missed = counts.missed.saturating_add(1),
            Outcome::Timeout => counts.timeout = counts.timeout.saturating_add(1),
            Outcome::Unviable => counts.unviable = counts.unviable.saturating_add(1),
        }
    }
    Ok(counts)
}

/// Read one cargo-mutants `outcomes.json` file.
pub(crate) fn counts_from_outcomes_file(path: &Path) -> Result<Counts> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let value: Value =
        serde_json::from_str(&text).with_context(|| format!("parse {} as JSON", path.display()))?;
    counts_from_outcomes(&value).with_context(|| format!("read outcomes in {}", path.display()))
}

/// The old one-line summary printed by `mutants-summary`.
pub(crate) fn format_score(counts: Counts, permille: u64) -> String {
    format!(
        "mutation score: {}.{}% of {} mutants (caught {}, missed {}, timeout {}, unviable {})",
        permille / 10,
        permille % 10,
        counts.viable(),
        counts.caught,
        counts.missed,
        counts.timeout,
        counts.unviable
    )
}

/// One surviving mutant in the committed summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Survivor {
    pub(crate) key: String,
    pub(crate) name: String,
    pub(crate) outcome: Outcome,
}

/// `chronotary/mutants/v1` in the exact key order of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Summary {
    pub(crate) schema: String,
    pub(crate) commit: String,
    pub(crate) run_url: String,
    pub(crate) cargo_mutants: String,
    pub(crate) mode: String,
    pub(crate) shards: u32,
    pub(crate) scope: Vec<String>,
    pub(crate) scope_sha256: String,
    pub(crate) total: u64,
    pub(crate) caught: u64,
    pub(crate) missed: u64,
    pub(crate) timeout: u64,
    pub(crate) unviable: u64,
    pub(crate) score_permille: Option<u64>,
    pub(crate) survivors: Vec<Survivor>,
    pub(crate) seen: Vec<String>,
}

impl Summary {
    /// Load and validate one committed summary.
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        let summary: Self =
            serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        if summary.schema != SCHEMA {
            bail!(
                "{}: schema {:?} is not {SCHEMA}",
                path.display(),
                summary.schema
            );
        }
        if summary.mode != "full" && summary.mode != "partial" {
            bail!("{}: unknown mode {:?}", path.display(), summary.mode);
        }
        Ok(summary)
    }

    fn survivor_keys(&self) -> BTreeSet<&str> {
        self.survivors
            .iter()
            .map(|survivor| survivor.key.as_str())
            .collect()
    }

    fn seen_keys(&self) -> BTreeSet<&str> {
        self.seen.iter().map(String::as_str).collect()
    }
}

/// Triage status for one survivor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Status {
    Killed,
    Equivalent,
}

/// The three allowed equivalence arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum EquivKind {
    UnreachableByInvariant,
    SameObservableBehaviour,
    PerformanceOnly,
}

impl EquivKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::UnreachableByInvariant => "unreachable-by-invariant",
            Self::SameObservableBehaviour => "same-observable-behaviour",
            Self::PerformanceOnly => "performance-only",
        }
    }
}

/// One `[[survivor]]` row in `tests/mutants-triage.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TriageRow {
    pub(crate) key: String,
    pub(crate) status: Status,
    #[serde(default)]
    pub(crate) test: Option<String>,
    #[serde(default)]
    pub(crate) kind: Option<EquivKind>,
    #[serde(default)]
    pub(crate) argument: Option<String>,
    #[serde(default)]
    pub(crate) reviewed_by: Option<String>,
    pub(crate) first_seen: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TriageFile {
    #[serde(default)]
    survivor: Vec<TriageRow>,
}

/// Parse a triage ledger, rejecting unknown fields, statuses and kinds.
pub(crate) fn parse_triage(text: &str) -> Result<Vec<TriageRow>, String> {
    let file: TriageFile = toml::from_str(text).map_err(|error| error.to_string())?;
    Ok(file.survivor)
}

/// Read the triage ledger at `path`.
pub(crate) fn load_triage(path: &Path) -> Result<Vec<TriageRow>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    parse_triage(&text).map_err(|error| anyhow!("{}: {error}", path.display()))
}

/// Test functions and fixture ids that a `killed` row may name.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct SourceIndex {
    pub(crate) functions: BTreeSet<String>,
    pub(crate) property_tests: BTreeSet<String>,
    pub(crate) fixtures: BTreeSet<String>,
}

impl SourceIndex {
    /// Build the index from `crates/**/*.rs` and `fixtures/edge/*.toml`.
    pub(crate) fn build(root: &Path) -> Result<Self> {
        let mut index = Self::default();
        for entry in WalkDir::new(root.join("crates")) {
            let entry = entry.map_err(|error| anyhow!("walk crates: {error}"))?;
            if entry.file_type().is_file()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|extension| extension == "rs")
            {
                let text = std::fs::read_to_string(entry.path())
                    .with_context(|| format!("read {}", entry.path().display()))?;
                index.add_source(&text);
            }
        }
        let edge = root.join("fixtures/edge");
        if edge.is_dir() {
            for entry in WalkDir::new(&edge) {
                let entry = entry.map_err(|error| anyhow!("walk fixtures: {error}"))?;
                if entry.file_type().is_file()
                    && entry
                        .path()
                        .extension()
                        .is_some_and(|extension| extension == "toml")
                {
                    let text = std::fs::read_to_string(entry.path())
                        .with_context(|| format!("read {}", entry.path().display()))?;
                    index.add_fixtures(&text)?;
                }
            }
        }
        Ok(index)
    }

    fn add_source(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut cursor = 0usize;
        while cursor < bytes.len() {
            if !is_ident_start(bytes[cursor]) {
                cursor += 1;
                continue;
            }
            let start = cursor;
            cursor += 1;
            while cursor < bytes.len() && is_ident_continue(bytes[cursor]) {
                cursor += 1;
            }
            let word = &text[start..cursor];
            if word != "fn" {
                continue;
            }
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            let name_start = cursor;
            while cursor < bytes.len() && is_ident_continue(bytes[cursor]) {
                cursor += 1;
            }
            if cursor == name_start {
                continue;
            }
            let name = &text[name_start..cursor];
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor >= bytes.len() || bytes[cursor] != b'(' {
                continue;
            }
            let open = cursor;
            let Some(close) = matching_paren(bytes, open) else {
                continue;
            };
            self.functions.insert(name.to_string());
            let signature = &text[open + 1..close];
            if contains_proptest_in(signature) {
                self.property_tests.insert(name.to_string());
            }
        }
    }

    fn add_fixtures(&mut self, text: &str) -> Result<()> {
        let value: toml::Value = toml::from_str(text).context("parse fixture TOML")?;
        if let Some(cases) = value.get("case").and_then(toml::Value::as_array) {
            for case in cases {
                if let Some(id) = case.get("id").and_then(toml::Value::as_str) {
                    self.fixtures.insert(id.to_string());
                }
            }
        }
        Ok(())
    }
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_continue(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn matching_paren(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, byte) in bytes.iter().enumerate().skip(open) {
        match byte {
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn contains_proptest_in(signature: &str) -> bool {
    let trimmed = signature.trim();
    trimmed.starts_with("in ") || trimmed.contains(" in ")
}

fn is_ec_id(test: &str) -> bool {
    let Some(rest) = test.strip_prefix("EC-") else {
        return false;
    };
    let Some((area, digits)) = rest.rsplit_once('-') else {
        return false;
    };
    !area.is_empty()
        && area.bytes().all(|byte| byte.is_ascii_uppercase())
        && digits.len() == 3
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// Options for the gate; the mode flags are explicit so every rule is testable.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct GateOptions<'a> {
    pub(crate) min_permille: u64,
    pub(crate) diff_only: bool,
    pub(crate) fresh: bool,
    pub(crate) current_scope_sha256: Option<&'a str>,
}

/// Apply every gate rule in the documented order and return all problems.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns the ordered gate rules and their exact messages"
)]
pub(crate) fn gate(
    summary: &Summary,
    triage: &[TriageRow],
    options: &GateOptions<'_>,
    src: &SourceIndex,
) -> Vec<String> {
    let mut problems = Vec::new();
    let partial = summary.mode == "partial";
    let full = summary.mode == "full";
    if partial && (!options.diff_only || options.fresh) {
        problems.push("partial summary: use --diff-only".to_string());
    }
    if full && options.diff_only {
        problems.push("full summary: run without --diff-only".to_string());
    }
    let check_score = full && !options.diff_only;
    if check_score {
        match summary.score_permille {
            None => problems.push("no viable mutants in scope; check examine_globs".to_string()),
            Some(score) if score < options.min_permille => problems.push(format!(
                "mutation score {} < {} (caught {} of {})",
                format_permille(score),
                format_permille(options.min_permille),
                summary.caught,
                summary
                    .caught
                    .saturating_add(summary.missed)
                    .saturating_add(summary.timeout)
            )),
            Some(_) => {}
        }
    }
    let survivors = summary.survivor_keys();
    let seen = summary.seen_keys();
    let by_key: BTreeMap<&str, &TriageRow> =
        triage.iter().map(|row| (row.key.as_str(), row)).collect();
    for survivor in &summary.survivors {
        if !by_key.contains_key(survivor.key.as_str()) {
            problems.push(format!(
                "untriaged survivor: {} ({})",
                survivor.key, survivor.name
            ));
        }
    }
    for row in triage {
        if row.status == Status::Killed && survivors.contains(row.key.as_str()) {
            problems.push(format!(
                "triage says killed by {}, but {} survived",
                row.test.as_deref().unwrap_or("?"),
                row.key
            ));
        }
    }
    for row in triage {
        if row.status != Status::Killed {
            continue;
        }
        let Some(test) = row.test.as_deref().filter(|test| !test.is_empty()) else {
            problems.push(format!("killed row {} needs test", row.key));
            continue;
        };
        if is_ec_id(test) {
            if !src.fixtures.contains(test) {
                problems.push(format!("test {test} not found"));
            }
        } else if !src.functions.contains(test) {
            problems.push(format!("test {test} not found"));
        } else if src.property_tests.contains(test) {
            problems.push(format!(
                "{test} is a property test; a killing test must be deterministic"
            ));
        }
    }
    for row in triage {
        if row.status == Status::Equivalent
            && seen.contains(row.key.as_str())
            && !survivors.contains(row.key.as_str())
        {
            problems.push(format!(
                "equivalence argument refuted: {} is caught; delete the row",
                row.key
            ));
        }
    }
    for row in triage {
        if row.status != Status::Equivalent {
            continue;
        }
        if row
            .argument
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            problems.push(format!("equivalent row {} needs argument", row.key));
        }
        if row.kind.is_none() {
            problems.push(format!("equivalent row {} needs kind", row.key));
        }
        if row
            .reviewed_by
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            problems.push(format!(
                "equivalent row {} needs reviewed_by (human)",
                row.key
            ));
        }
    }
    if full && !options.diff_only {
        for row in triage {
            if !seen.contains(row.key.as_str()) {
                problems.push(format!(
                    "stale triage row {}; run cargo xtask mutants-rekey",
                    row.key
                ));
            }
        }
    }
    if options.fresh && full {
        match options.current_scope_sha256 {
            Some(current) if current != summary.scope_sha256 => problems.push(format!(
                "summary is stale: scope files changed since {}",
                summary.commit
            )),
            Some(_) => {}
            None => problems.push("cannot compute the scope hash".to_string()),
        }
    }
    problems
}

/// Number of equivalent triage rows whose mutant still survives.
pub(crate) fn equivalent_count(summary: &Summary, triage: &[TriageRow]) -> usize {
    let survivors = summary.survivor_keys();
    triage
        .iter()
        .filter(|row| row.status == Status::Equivalent && survivors.contains(row.key.as_str()))
        .count()
}

/// Configuration keys read from `.cargo/mutants.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MutantsConfig {
    examine_globs: Vec<String>,
    #[serde(default)]
    exclude_re: Vec<String>,
    #[serde(default)]
    sharding: Option<String>,
}

fn load_config(path: &Path) -> Result<MutantsConfig> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let config: MutantsConfig =
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
    let _ = (&config.exclude_re, &config.sharding);
    Ok(config)
}

fn segment_match(pattern: &[u8], text: &[u8]) -> bool {
    if pattern.is_empty() {
        return text.is_empty();
    }
    if pattern[0] == b'*' {
        return segment_match(&pattern[1..], text)
            || (!text.is_empty() && segment_match(pattern, &text[1..]));
    }
    if text.is_empty() || pattern[0] != text[0] {
        return false;
    }
    segment_match(&pattern[1..], &text[1..])
}

fn glob_match(pattern: &[&str], path: &[&str]) -> bool {
    if pattern.is_empty() {
        return path.is_empty();
    }
    if pattern[0] == "**" {
        if glob_match(&pattern[1..], path) {
            return true;
        }
        return !path.is_empty() && glob_match(pattern, &path[1..]);
    }
    if path.is_empty() {
        return false;
    }
    if !segment_match(pattern[0].as_bytes(), path[0].as_bytes()) {
        return false;
    }
    glob_match(&pattern[1..], &path[1..])
}

fn matches_any(globs: &[String], relative: &str) -> bool {
    let path: Vec<&str> = relative.split('/').collect();
    globs.iter().any(|glob| {
        let pattern: Vec<&str> = glob.split('/').collect();
        glob_match(&pattern, &path)
    })
}

/// Expand `examine_globs` over the tree and return the sorted relative paths.
pub(crate) fn scope_files(root: &Path, globs: &[String]) -> Result<Vec<String>> {
    let mut files = Vec::new();
    for entry in WalkDir::new(root).into_iter().filter_entry(|entry| {
        let name = entry.file_name().to_string_lossy();
        !matches!(
            name.as_ref(),
            ".git" | "target" | "out" | "node_modules" | "mutants.out"
        )
    }) {
        let entry = entry.map_err(|error| anyhow!("walk scope: {error}"))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = display_path(root, entry.path());
        if matches_any(globs, &relative) {
            files.push(relative);
        }
    }
    files.sort();
    files.dedup();
    Ok(files)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

/// SHA-256 over the sorted `"<sha256>  <path>\\n"` lines of the scope files.
pub(crate) fn scope_hash(root: &Path, globs: &[String]) -> Result<String> {
    let files = scope_files(root, globs)?;
    let mut lines = String::new();
    for relative in files {
        let bytes =
            std::fs::read(root.join(&relative)).with_context(|| format!("read {relative}"))?;
        let _ = writeln!(lines, "{}  {}", sha256_hex(&bytes), relative);
    }
    Ok(sha256_hex(lines.as_bytes()))
}

fn format_count(value: u64) -> String {
    let digits = value.to_string();
    let mut formatted = String::new();
    for (index, character) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(character);
    }
    formatted
}

fn shard_index(path: &Path) -> Result<u32> {
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let digits: String = name
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        bail!("cannot read shard index from {}", path.display());
    }
    digits
        .parse::<u32>()
        .map_err(|_| anyhow!("cannot read shard index from {}", path.display()))
}

fn read_lines(path: &Path) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

fn read_list(path: &Path) -> Result<Vec<MutantName>> {
    let file_name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let lines = read_lines(path)?;
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for (index, line) in lines.iter().enumerate() {
        let name = parse_name(line)
            .map_err(|_| anyhow!("cannot parse mutant name at {file_name}:{}", index + 1))?;
        let display = name.display();
        if !seen.insert(display.clone()) {
            bail!("duplicate mutant {display}");
        }
        names.push(name);
    }
    Ok(names)
}

fn read_shard(path: &Path) -> Result<(u32, Vec<(MutantName, Outcome)>)> {
    let index = shard_index(path)?;
    let outcomes_dir = if path.join("mutants.out").is_dir() {
        path.join("mutants.out")
    } else {
        path.to_path_buf()
    };
    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();
    for file_name in ["caught.txt", "missed.txt", "timeout.txt", "unviable.txt"] {
        let outcome = Outcome::from_file(file_name)
            .ok_or_else(|| anyhow!("unknown outcome file {file_name}"))?;
        let file = outcomes_dir.join(file_name);
        let lines = read_lines(&file)
            .with_context(|| format!("read {} for shard {index}", file.display()))?;
        for (line_index, line) in lines.iter().enumerate() {
            let name = parse_name(line).map_err(|_| {
                anyhow!("cannot parse mutant name at {file_name}:{}", line_index + 1)
            })?;
            let display = name.display();
            if !seen.insert(display.clone()) {
                bail!("duplicate mutant {display}");
            }
            entries.push((name, outcome));
        }
    }
    Ok((index, entries))
}

/// Inputs for `mutants-merge`.
pub(crate) struct MergeRequest {
    pub(crate) root: PathBuf,
    pub(crate) list_file: PathBuf,
    pub(crate) full_list: Option<PathBuf>,
    pub(crate) shards: u32,
    pub(crate) shard_dirs: Vec<PathBuf>,
    pub(crate) commit: Option<String>,
    pub(crate) run_url: Option<String>,
    pub(crate) config: PathBuf,
}

fn git_commit(root: &Path) -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

fn run_url() -> String {
    let server = std::env::var("GITHUB_SERVER_URL").unwrap_or_else(|_| "https://github.com".into());
    let repository = std::env::var("GITHUB_REPOSITORY").unwrap_or_default();
    let run_id = std::env::var("GITHUB_RUN_ID").unwrap_or_default();
    if repository.is_empty() || run_id.is_empty() {
        return String::new();
    }
    format!("{server}/{repository}/actions/runs/{run_id}")
}

fn resolve_commit(request: &MergeRequest) -> String {
    if let Some(commit) = request
        .commit
        .as_deref()
        .filter(|commit| !commit.is_empty())
    {
        return commit.to_string();
    }
    std::env::var("GITHUB_SHA")
        .ok()
        .filter(|commit| !commit.is_empty())
        .unwrap_or_else(|| git_commit(&request.root))
}

/// Merge shard outcomes into a `chronotary/mutants/v1` summary.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns shard completeness, union checks, keys and summary assembly"
)]
pub(crate) fn merge(request: &MergeRequest) -> Result<Summary> {
    let list_names = read_list(&request.list_file)?;
    let full_names = match &request.full_list {
        Some(path) => read_list(path)?,
        None => list_names.clone(),
    };
    let mut by_index: BTreeMap<u32, Vec<(MutantName, Outcome)>> = BTreeMap::new();
    for dir in &request.shard_dirs {
        let (index, entries) = read_shard(dir)?;
        if index >= request.shards {
            bail!("unexpected shard {index} of {}", request.shards);
        }
        if by_index.insert(index, entries).is_some() {
            bail!("duplicate shard {index}");
        }
    }
    let missing: Vec<u32> = (0..request.shards)
        .filter(|index| !by_index.contains_key(index))
        .collect();
    if !missing.is_empty() {
        let lines: Vec<String> = missing
            .iter()
            .map(|index| format!("shard {index} of {} missing", request.shards))
            .collect();
        bail!("{}", lines.join("\n"));
    }
    let mut outcomes: BTreeMap<String, (MutantName, Outcome)> = BTreeMap::new();
    for entries in by_index.into_values() {
        for (name, outcome) in entries {
            let display = name.display();
            if outcomes.insert(display.clone(), (name, outcome)).is_some() {
                bail!("duplicate mutant {display}");
            }
        }
    }
    let list_displays: BTreeSet<String> = list_names.iter().map(MutantName::display).collect();
    let outcome_displays: BTreeSet<String> = outcomes.keys().cloned().collect();
    if outcome_displays.len() != list_displays.len() {
        bail!(
            "merged {} mutants, list has {}",
            format_count(outcome_displays.len() as u64),
            format_count(list_displays.len() as u64)
        );
    }
    if outcome_displays != list_displays {
        let missing_name = list_displays
            .difference(&outcome_displays)
            .next()
            .cloned()
            .unwrap_or_default();
        let extra_name = outcome_displays
            .difference(&list_displays)
            .next()
            .cloned()
            .unwrap_or_default();
        if !missing_name.is_empty() {
            bail!("mutant not in outcomes: {missing_name}");
        }
        bail!("mutant not in list: {extra_name}");
    }
    let keys = if request.full_list.is_some() {
        key_map(&full_names)
    } else {
        let entries: Vec<(MutantName, Outcome)> = list_names
            .iter()
            .filter_map(|name| {
                outcomes
                    .get(&name.display())
                    .map(|(_, outcome)| (name.clone(), *outcome))
            })
            .collect();
        assign_keys(entries)
            .into_iter()
            .map(|(key, name, _)| (name.display(), key))
            .collect()
    };
    let full_displays: BTreeSet<String> = full_names.iter().map(MutantName::display).collect();
    for display in &list_displays {
        if !full_displays.contains(display) {
            bail!("mutant not in full list: {display}");
        }
    }
    let tested: Vec<(String, MutantName, Outcome)> = list_names
        .iter()
        .filter_map(|name| {
            let display = name.display();
            let (_, outcome) = outcomes.get(&display)?;
            let key = keys.get(&display)?.clone();
            Some((key, name.clone(), *outcome))
        })
        .collect();
    let mut caught = 0u64;
    let mut missed = 0u64;
    let mut timeout = 0u64;
    let mut unviable = 0u64;
    let mut survivors = Vec::new();
    let mut seen = Vec::new();
    for (key, name, outcome) in &tested {
        seen.push(key.clone());
        match outcome {
            Outcome::Caught => caught = caught.saturating_add(1),
            Outcome::Missed => {
                missed = missed.saturating_add(1);
                survivors.push(Survivor {
                    key: key.clone(),
                    name: name.display(),
                    outcome: *outcome,
                });
            }
            Outcome::Timeout => {
                timeout = timeout.saturating_add(1);
                survivors.push(Survivor {
                    key: key.clone(),
                    name: name.display(),
                    outcome: *outcome,
                });
            }
            Outcome::Unviable => unviable = unviable.saturating_add(1),
        }
    }
    survivors.sort_by(|left, right| left.key.cmp(&right.key));
    seen.sort();
    let config = load_config(&request.config)?;
    let score = score_permille(caught, missed, timeout);
    Ok(Summary {
        schema: SCHEMA.to_string(),
        commit: resolve_commit(request),
        run_url: request
            .run_url
            .clone()
            .filter(|url| !url.is_empty())
            .unwrap_or_else(run_url),
        cargo_mutants: std::env::var("CARGO_MUTANTS_VERSION")
            .ok()
            .filter(|version| !version.is_empty())
            .unwrap_or_else(|| CARGO_MUTANTS.to_string()),
        mode: if request.full_list.is_some() {
            "partial".to_string()
        } else {
            "full".to_string()
        },
        shards: request.shards,
        scope: config.examine_globs.clone(),
        scope_sha256: scope_hash(&request.root, &config.examine_globs)?,
        total: caught.saturating_add(missed).saturating_add(timeout),
        caught,
        missed,
        timeout,
        unviable,
        score_permille: score,
        survivors,
        seen,
    })
}

fn write_summary(path: &Path, summary: &Summary) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(summary).context("serialise summary")?;
    text.push('\n');
    std::fs::write(path, text).with_context(|| format!("write {}", path.display()))
}

/// One line of a markdown table cell, with pipes and newlines escaped.
fn cell(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace(['\n', '\r'], " ")
}

fn survivor_line(name: &str) -> String {
    match parse_name(name) {
        Ok(parsed) => format!("{}:{}", parsed.line, parsed.col),
        Err(_) => "-".to_string(),
    }
}

/// Render `docs/MUTANTS.md` from a summary and triage ledger.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns the complete deterministic report layout"
)]
pub(crate) fn render_report(summary: &Summary, triage: &[TriageRow]) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Mutation testing\n");
    let _ = writeln!(
        out,
        "Scope: calendar, decider, occurrence, `tz/resolve.rs`, the dialect parsers, \
         `precheck.rs` and `cursor.rs`, as listed in `examine_globs` of \
         `.cargo/mutants.toml`. Score: `floor(1000 * caught / (caught + missed + timeout))`; \
         unviable mutants are outside the denominator and timeouts count as not caught. \
         Every survivor is triaged in `tests/mutants-triage.toml`: killed by a deterministic \
         test or recorded as equivalent with a human-reviewed argument.\n"
    );
    let equivalent = equivalent_count(summary, triage);
    let score = summary
        .score_permille
        .map_or_else(|| "not recorded".to_string(), format_permille);
    let run = if summary.run_url.is_empty() {
        "-".to_string()
    } else {
        format!("[run]({})", summary.run_url)
    };
    let _ = writeln!(
        out,
        "| Total | Caught | Missed | Timeout | Unviable | Score | Equivalent | Commit | Run |"
    );
    let _ = writeln!(out, "|---:|---:|---:|---:|---:|---:|---:|---|---|");
    let _ = writeln!(
        out,
        "| <!--V:mutants_total-->{}<!--/V--> | {} | {} | {} | {} | \
         <!--V:mutation_kill-->{}<!--/V--> | <!--V:mutants_equivalent-->{}<!--/V--> | \
         <!--V:mutants_as_of-->{}<!--/V--> | {} |",
        summary.caught + summary.missed + summary.timeout,
        summary.caught,
        summary.missed,
        summary.timeout,
        summary.unviable,
        score,
        equivalent,
        summary.commit,
        run
    );
    let _ = writeln!(out, "\n## Survivors\n");
    let _ = writeln!(
        out,
        "| Key | Line at that commit | Outcome | Kind | Argument |"
    );
    let _ = writeln!(out, "|---|---:|---|---|---|");
    let by_key: BTreeMap<&str, &TriageRow> =
        triage.iter().map(|row| (row.key.as_str(), row)).collect();
    for survivor in &summary.survivors {
        let row = by_key.get(survivor.key.as_str());
        let kind = row
            .and_then(|row| row.kind)
            .map_or_else(|| "-".to_string(), |kind| kind.as_str().to_string());
        let argument = row.and_then(|row| row.argument.as_deref()).unwrap_or("-");
        let outcome = match survivor.outcome {
            Outcome::Missed => "missed",
            Outcome::Timeout => "timeout",
            Outcome::Caught => "caught",
            Outcome::Unviable => "unviable",
        };
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            cell(&survivor.key),
            survivor_line(&survivor.name),
            outcome,
            cell(&kind),
            cell(argument)
        );
    }
    let _ = writeln!(out, "\n## Closed by a new test\n");
    let _ = writeln!(out, "| Key | Test | First seen |");
    let _ = writeln!(out, "|---|---|---|");
    let survivors: BTreeSet<&str> = summary
        .survivors
        .iter()
        .map(|survivor| survivor.key.as_str())
        .collect();
    let mut closed: Vec<&TriageRow> = triage
        .iter()
        .filter(|row| row.status == Status::Killed && !survivors.contains(row.key.as_str()))
        .collect();
    closed.sort_by(|left, right| left.key.cmp(&right.key));
    for row in closed {
        let _ = writeln!(
            out,
            "| {} | {} | {} |",
            cell(&row.key),
            cell(row.test.as_deref().unwrap_or("-")),
            cell(&row.first_seen)
        );
    }
    let file = summary
        .survivors
        .first()
        .and_then(|survivor| parse_name(&survivor.name).ok())
        .map_or_else(
            || "crates/chronotary-core/src/cal/civil.rs".to_string(),
            |name| name.file,
        );
    let _ = writeln!(
        out,
        "\n## Reproduce one row locally\n\n```sh\nPROPTEST_CASES=32 cargo mutants -p chronotary-core -f {file} -j 1\n```"
    );
    out
}

/// Render the honest pre-measurement report used until a full run completes.
pub(crate) fn render_pending_report() -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Mutation testing\n");
    let _ = writeln!(
        out,
        "Status: no full mutation run has completed in this tree, so no score is \
         claimed. The workflow, merge, gate, report and triage machinery is present; \
         the committed summary is written only from a completed full run.\n"
    );
    let _ = writeln!(
        out,
        "| Total | Caught | Missed | Timeout | Unviable | Score | Equivalent | Commit | Run |"
    );
    let _ = writeln!(out, "|---:|---:|---:|---:|---:|---:|---:|---|---|");
    let _ = writeln!(
        out,
        "| <!--V:mutants_total-->0<!--/V--> | 0 | 0 | 0 | 0 | \
         <!--V:mutation_kill-->not recorded<!--/V--> | \
         <!--V:mutants_equivalent-->0<!--/V--> | \
         <!--V:mutants_as_of-->not recorded<!--/V--> | - |"
    );
    let _ = writeln!(
        out,
        "\nScope: calendar, decider, occurrence, `tz/resolve.rs`, the dialect parsers, \
         `precheck.rs` and `cursor.rs`, as listed in `examine_globs` of \
         `.cargo/mutants.toml`. Score: `floor(1000 * caught / (caught + missed + timeout))`; \
         unviable mutants are outside the denominator and timeouts count as not caught.\n"
    );
    let _ = writeln!(out, "## Survivors\n");
    let _ = writeln!(
        out,
        "| Key | Line at that commit | Outcome | Kind | Argument |"
    );
    let _ = writeln!(out, "|---|---:|---|---|---|");
    let _ = writeln!(out, "\n## Closed by a new test\n");
    let _ = writeln!(out, "| Key | Test | First seen |");
    let _ = writeln!(out, "|---|---|---|");
    let _ = writeln!(
        out,
        "\n## Reproduce one row locally\n\n```sh\nPROPTEST_CASES=32 cargo mutants -p chronotary-core -f <file> -j 1\n```"
    );
    let _ = writeln!(
        out,
        "\nRun `cargo xtask mutants-merge`, then `cargo xtask mutants-gate --fresh`, then \
         `cargo xtask mutants-report docs/mutants/summary.json --out docs/MUTANTS.md` \
         after a successful full `mutants.yml` run."
    );
    out
}

fn verify_or_write(path: &Path, text: &str, verify: bool) -> Result<ExitCode> {
    if verify {
        let existing = match std::fs::read_to_string(path) {
            Ok(existing) => existing,
            Err(error) => {
                eprintln!("mutants-report: cannot read {}: {error}", path.display());
                return Ok(ExitCode::from(1));
            }
        };
        if existing != text {
            eprintln!("mutants-report: {} is stale", path.display());
            return Ok(ExitCode::from(1));
        }
        println!("mutants-report: OK");
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    std::fs::write(path, text).with_context(|| format!("write {}", path.display()))?;
    println!("mutants-report: wrote {}", path.display());
    Ok(ExitCode::SUCCESS)
}

fn parse_flag_value(args: &[String], index: &mut usize, flag: &str, usage: &str) -> Result<String> {
    let Some(value) = args.get(*index + 1) else {
        bail!("missing value for {flag}\n{usage}");
    };
    *index += 2;
    Ok(value.clone())
}

fn report_options(args: &[String]) -> Result<(Option<PathBuf>, PathBuf, Option<PathBuf>, bool)> {
    let mut summary = None;
    let mut out = None;
    let mut triage = None;
    let mut verify = false;
    let mut pending = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--out" => {
                let value = parse_flag_value(args, &mut index, "--out", REPORT_USAGE)?;
                out = Some(PathBuf::from(value));
            }
            "--triage" => {
                let value = parse_flag_value(args, &mut index, "--triage", REPORT_USAGE)?;
                triage = Some(PathBuf::from(value));
            }
            "--verify" => {
                verify = true;
                index += 1;
            }
            "--pending" => {
                pending = true;
                index += 1;
            }
            other if other.starts_with('-') => bail!("unknown argument `{other}`\n{REPORT_USAGE}"),
            other => {
                if summary.is_some() {
                    bail!("unexpected argument `{other}`\n{REPORT_USAGE}");
                }
                summary = Some(PathBuf::from(other));
                index += 1;
            }
        }
    }
    let Some(out) = out else {
        bail!("missing --out\n{REPORT_USAGE}");
    };
    if pending && summary.is_some() {
        bail!("--pending takes no summary\n{REPORT_USAGE}");
    }
    if !pending && summary.is_none() {
        bail!("missing SUMMARY\n{REPORT_USAGE}");
    }
    Ok((summary, out, triage, verify))
}

fn rekey_report(summary: &Summary, triage: &[TriageRow]) -> String {
    let seen: BTreeSet<&str> = summary.seen.iter().map(String::as_str).collect();
    let survivors: BTreeMap<&str, &Survivor> = summary
        .survivors
        .iter()
        .map(|survivor| (survivor.key.as_str(), survivor))
        .collect();
    let mut out = String::new();
    for row in triage {
        if seen.contains(row.key.as_str()) {
            continue;
        }
        let _ = writeln!(out, "stale: {}", row.key);
        let base = row
            .key
            .rsplit_once(" #")
            .map_or(row.key.as_str(), |(base, _)| base);
        let suggestions: Vec<&str> = survivors
            .keys()
            .filter(|key| {
                key.rsplit_once(" #")
                    .is_some_and(|(candidate, _)| candidate == base)
            })
            .copied()
            .collect();
        if suggestions.is_empty() {
            let _ = writeln!(out, "  no survivor in the same file and function");
        } else {
            for suggestion in suggestions {
                let _ = writeln!(out, "  try: {suggestion}");
            }
        }
    }
    out
}

/// Run `mutants-merge`.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns the merge command's argument grammar"
)]
pub(crate) fn run_merge(args: &[String]) -> Result<ExitCode> {
    let mut list_file = None;
    let mut full_list = None;
    let mut shards = None;
    let mut out = None;
    let mut commit = None;
    let mut run_url_value = None;
    let mut config = None;
    let mut shard_dirs = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--list-file" => {
                let value = parse_flag_value(args, &mut index, "--list-file", MERGE_USAGE)?;
                list_file = Some(PathBuf::from(value));
            }
            "--full-list" => {
                let value = parse_flag_value(args, &mut index, "--full-list", MERGE_USAGE)?;
                full_list = Some(PathBuf::from(value));
            }
            "--shards" => {
                let value = parse_flag_value(args, &mut index, "--shards", MERGE_USAGE)?;
                shards = Some(
                    value
                        .parse::<u32>()
                        .map_err(|_| anyhow!("--shards needs an integer\n{MERGE_USAGE}"))?,
                );
            }
            "--out" => {
                let value = parse_flag_value(args, &mut index, "--out", MERGE_USAGE)?;
                out = Some(PathBuf::from(value));
            }
            "--commit" => {
                let value = parse_flag_value(args, &mut index, "--commit", MERGE_USAGE)?;
                commit = Some(value);
            }
            "--run-url" => {
                let value = parse_flag_value(args, &mut index, "--run-url", MERGE_USAGE)?;
                run_url_value = Some(value);
            }
            "--config" => {
                let value = parse_flag_value(args, &mut index, "--config", MERGE_USAGE)?;
                config = Some(PathBuf::from(value));
            }
            other if other.starts_with('-') => bail!("unknown argument `{other}`\n{MERGE_USAGE}"),
            other => {
                shard_dirs.push(PathBuf::from(other));
                index += 1;
            }
        }
    }
    let (Some(list_file), Some(shards), Some(out)) = (list_file, shards, out) else {
        bail!("missing required option\n{MERGE_USAGE}");
    };
    if shards == 0 {
        bail!("--shards must be positive\n{MERGE_USAGE}");
    }
    let root = repo_root();
    let request = MergeRequest {
        root: root.clone(),
        list_file,
        full_list,
        shards,
        shard_dirs,
        commit,
        run_url: run_url_value,
        config: config.unwrap_or_else(|| root.join(DEFAULT_CONFIG)),
    };
    let summary = merge(&request)?;
    let path = out.join("summary.json");
    write_summary(&path, &summary)?;
    println!("mutants-merge: wrote {}", path.display());
    Ok(ExitCode::SUCCESS)
}

/// Run `mutants-gate`.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function owns the gate command's argument grammar and source index"
)]
pub(crate) fn run_gate(args: &[String]) -> Result<ExitCode> {
    let mut summary_path = None;
    let mut triage_path = None;
    let mut min_permille = 900u64;
    let mut fresh = false;
    let mut diff_only = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--triage" => {
                let value = parse_flag_value(args, &mut index, "--triage", GATE_USAGE)?;
                triage_path = Some(PathBuf::from(value));
            }
            "--min-permille" => {
                let value = parse_flag_value(args, &mut index, "--min-permille", GATE_USAGE)?;
                min_permille = value
                    .parse::<u64>()
                    .map_err(|_| anyhow!("--min-permille needs an integer\n{GATE_USAGE}"))?;
            }
            "--fresh" => {
                fresh = true;
                index += 1;
            }
            "--diff-only" => {
                diff_only = true;
                index += 1;
            }
            other if other.starts_with('-') => bail!("unknown argument `{other}`\n{GATE_USAGE}"),
            other => {
                if summary_path.is_some() {
                    bail!("unexpected argument `{other}`\n{GATE_USAGE}");
                }
                summary_path = Some(PathBuf::from(other));
                index += 1;
            }
        }
    }
    let Some(summary_path) = summary_path else {
        bail!("missing SUMMARY\n{GATE_USAGE}");
    };
    let root = repo_root();
    let summary = Summary::load(&summary_path)?;
    let triage_path = triage_path.unwrap_or_else(|| root.join(DEFAULT_TRIAGE));
    let triage = load_triage(&triage_path)?;
    let src = SourceIndex::build(&root)?;
    let current_hash = if fresh && summary.mode == "full" {
        let config = load_config(&root.join(DEFAULT_CONFIG))?;
        Some(scope_hash(&root, &config.examine_globs)?)
    } else {
        None
    };
    let options = GateOptions {
        min_permille,
        diff_only,
        fresh,
        current_scope_sha256: current_hash.as_deref(),
    };
    let problems = gate(&summary, &triage, &options, &src);
    if problems.is_empty() {
        println!("mutants-gate: OK");
        return Ok(ExitCode::SUCCESS);
    }
    for problem in problems {
        println!("{problem}");
    }
    Ok(ExitCode::from(1))
}

/// Run `mutants-report`.
pub(crate) fn run_report(args: &[String]) -> Result<ExitCode> {
    let (summary_path, out, triage_path, verify) = report_options(args)?;
    let root = repo_root();
    let text = match summary_path {
        Some(path) => {
            let summary = Summary::load(&path)?;
            let triage_path = triage_path.unwrap_or_else(|| root.join(DEFAULT_TRIAGE));
            let triage = load_triage(&triage_path)?;
            render_report(&summary, &triage)
        }
        None => render_pending_report(),
    };
    verify_or_write(&out, &text, verify)
}

/// Run `mutants-rekey`.
pub(crate) fn run_rekey(args: &[String]) -> Result<ExitCode> {
    let mut summary_path = None;
    let mut triage_path = None;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--triage" => {
                let value = parse_flag_value(args, &mut index, "--triage", REKEY_USAGE)?;
                triage_path = Some(PathBuf::from(value));
            }
            other if other.starts_with('-') => bail!("unknown argument `{other}`\n{REKEY_USAGE}"),
            other => {
                if summary_path.is_some() {
                    bail!("unexpected argument `{other}`\n{REKEY_USAGE}");
                }
                summary_path = Some(PathBuf::from(other));
                index += 1;
            }
        }
    }
    let Some(summary_path) = summary_path else {
        bail!("missing SUMMARY\n{REKEY_USAGE}");
    };
    let root = repo_root();
    let summary = Summary::load(&summary_path)?;
    let triage_path = triage_path.unwrap_or_else(|| root.join(DEFAULT_TRIAGE));
    let triage = load_triage(&triage_path)?;
    print!("{}", rekey_report(&summary, &triage));
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn name(file: &str, line: u32, col: u32, description: &str) -> MutantName {
        MutantName {
            file: file.to_string(),
            line,
            col,
            description: description.to_string(),
        }
    }

    fn temp_root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chronotary-xtask-mutants-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp root");
        path
    }

    fn source_index() -> SourceIndex {
        SourceIndex {
            functions: ["t_07_141_days_from_civil_year_0".to_string()]
                .into_iter()
                .collect(),
            property_tests: ["t_prop".to_string()].into_iter().collect(),
            fixtures: ["EC-CAL-031".to_string()].into_iter().collect(),
        }
    }

    fn summary(caught: u64, missed: u64, timeout: u64) -> Summary {
        Summary {
            schema: SCHEMA.to_string(),
            commit: "3f2a9c1".to_string(),
            run_url: String::new(),
            cargo_mutants: CARGO_MUTANTS.to_string(),
            mode: "full".to_string(),
            shards: 8,
            scope: vec!["crates/chronotary-core/src/cal/**/*.rs".to_string()],
            scope_sha256: "hash".to_string(),
            total: caught + missed + timeout,
            caught,
            missed,
            timeout,
            unviable: 0,
            score_permille: score_permille(caught, missed, timeout),
            survivors: Vec::new(),
            seen: Vec::new(),
        }
    }

    fn row(key: &str, status: Status) -> TriageRow {
        TriageRow {
            key: key.to_string(),
            status,
            test: None,
            kind: None,
            argument: None,
            reviewed_by: None,
            first_seen: "3f2a9c1".to_string(),
        }
    }

    /// A name with a dash, digits, and a colon in its description still parses.
    #[test]
    fn od_05_t1_parse_name_accepts_the_documented_format() {
        let parsed = parse_name(
            "crates/chronotary-core/src/cal/civil.rs:42:17: replace + with - in days_from_civil",
        )
        .expect("documented line");
        assert_eq!(parsed.file, "crates/chronotary-core/src/cal/civil.rs");
        assert_eq!(parsed.line, 42);
        assert_eq!(parsed.col, 17);
        assert_eq!(parsed.description, "replace + with - in days_from_civil");
        let dashed = parse_name("src/dialect_v2-a/x-1.rs:7:2: replace : with ; in f")
            .expect("dash and colon");
        assert_eq!(dashed.file, "src/dialect_v2-a/x-1.rs");
        assert_eq!(dashed.description, "replace : with ; in f");
        assert!(parse_name("src/x.rs: replace").is_err());
    }

    /// Keys ignore line numbers and keep their ordinals after a line shift.
    #[test]
    fn od_05_t2_assign_keys_are_stable_across_line_shifts() {
        let description = "replace + with - in days_from_civil";
        let before = assign_keys(vec![
            (name("src/civil.rs", 40, 1, description), Outcome::Missed),
            (name("src/civil.rs", 55, 1, description), Outcome::Caught),
        ]);
        assert_eq!(
            before[0].0,
            "src/civil.rs: replace + with - in days_from_civil #1"
        );
        assert_eq!(
            before[1].0,
            "src/civil.rs: replace + with - in days_from_civil #2"
        );
        let after = assign_keys(vec![
            (name("src/civil.rs", 43, 1, description), Outcome::Missed),
            (name("src/civil.rs", 58, 1, description), Outcome::Caught),
        ]);
        assert_eq!(
            before.iter().map(|row| &row.0).collect::<Vec<_>>(),
            after.iter().map(|row| &row.0).collect::<Vec<_>>()
        );
    }

    /// The score floors, excludes unviable mutants, and includes timeouts.
    #[test]
    fn od_05_t3_score_permille_matches_the_edges() {
        assert_eq!(score_permille(900, 100, 0), Some(900));
        assert_eq!(score_permille(899, 100, 1), Some(899));
        assert_eq!(score_permille(0, 0, 0), None);
        assert_eq!(score_permille(95, 0, 10), Some(904));
        assert_eq!(format_permille(899), "89.9%");
        assert_eq!(format_permille(900), "90.0%");
    }

    fn write_shard(root: &Path, index: u32, nested: bool, lines: &[(&str, &str)]) {
        let dir = root.join(format!("mutants-shard-{index}"));
        let outcomes = if nested {
            dir.join("mutants.out")
        } else {
            dir.clone()
        };
        fs::create_dir_all(&outcomes).expect("shard dir");
        for file_name in ["caught.txt", "missed.txt", "timeout.txt", "unviable.txt"] {
            let mut content = String::new();
            for (file, line) in lines {
                if *file == file_name {
                    let _ = writeln!(content, "{line}");
                }
            }
            fs::write(outcomes.join(file_name), content).expect("outcome file");
        }
    }

    fn merge_request(root: &Path, shards: u32, full_list: Option<PathBuf>) -> MergeRequest {
        MergeRequest {
            root: root.to_path_buf(),
            list_file: root.join("mutants-list.txt"),
            full_list,
            shards,
            shard_dirs: (0..shards)
                .map(|index| root.join(format!("mutants-shard-{index}")))
                .collect(),
            commit: Some("abc1234".to_string()),
            run_url: Some("https://example.invalid/run".to_string()),
            config: root.join("mutants.toml"),
        }
    }

    fn write_list(root: &Path, names: &[&str]) {
        fs::write(root.join("mutants-list.txt"), names.join("\n")).expect("list");
    }

    /// Three shards, one nested in mutants.out, merge and score correctly.
    #[test]
    fn od_05_t4_merge_accepts_nested_shards_and_rejects_missing_or_duplicates() {
        let root = temp_root("merge");
        fs::write(
            root.join("mutants.toml"),
            "examine_globs = [\"src/**/*.rs\"]\n",
        )
        .expect("config");
        let a = "src/a.rs:1:1: replace + with - in f";
        let b = "src/a.rs:2:1: replace + with - in g";
        let c = "src/a.rs:3:1: replace + with - in h";
        write_list(&root, &[a, b, c]);
        write_shard(&root, 0, false, &[("caught.txt", a)]);
        write_shard(&root, 1, true, &[("missed.txt", b)]);
        write_shard(&root, 2, false, &[("timeout.txt", c)]);
        let request = merge_request(&root, 3, None);
        let merged = merge(&request).expect("complete merge");
        assert_eq!(merged.mode, "full");
        assert_eq!(merged.total, 3);
        assert_eq!(merged.caught, 1);
        assert_eq!(merged.missed, 1);
        assert_eq!(merged.timeout, 1);
        assert_eq!(merged.score_permille, Some(333));
        let mut missing_request = merge_request(&root, 4, None);
        missing_request.shard_dirs = (0..3)
            .map(|index| root.join(format!("mutants-shard-{index}")))
            .collect();
        let missing = merge(&missing_request);
        assert!(
            missing
                .expect_err("missing shard")
                .to_string()
                .contains("shard 3 of 4 missing")
        );
        write_shard(&root, 2, false, &[("timeout.txt", c), ("timeout.txt", c)]);
        let duplicate = merge(&merge_request(&root, 3, None));
        assert!(
            duplicate
                .expect_err("duplicate")
                .to_string()
                .contains("duplicate mutant")
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// Every gate edge reports exactly its documented problem.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "INVARIANT: one test covers the ordered gate edge table as one table"
    )]
    fn od_05_t5_gate_reports_each_edge_and_accepts_a_clean_summary() {
        let src = source_index();
        let key = "src/civil.rs: replace + with - in days_from_civil #1";
        let full = name(
            "src/civil.rs",
            42,
            17,
            "replace + with - in days_from_civil",
        );
        let mut s = summary(900, 100, 0);
        s.survivors.push(Survivor {
            key: key.to_string(),
            name: full.display(),
            outcome: Outcome::Missed,
        });
        s.seen.push(key.to_string());
        let options = GateOptions {
            min_permille: 900,
            ..GateOptions::default()
        };
        assert_eq!(
            gate(&s, &[], &options, &src),
            vec![format!("untriaged survivor: {key} ({})", full.display())]
        );
        let mut killed = row(key, Status::Killed);
        killed.test = Some("t_07_141_days_from_civil_year_0".to_string());
        assert_eq!(
            gate(&s, &[killed], &options, &src),
            vec![format!(
                "triage says killed by t_07_141_days_from_civil_year_0, but {key} survived"
            )]
        );
        let caught_key = "src/civil.rs: replace - with + in days_from_civil #1";
        let mut caught = summary(1000, 0, 0);
        caught.seen.push(caught_key.to_string());
        let mut wrong_test = row(caught_key, Status::Killed);
        wrong_test.test = Some("t_07_999_nope".to_string());
        assert_eq!(
            gate(&caught, &[wrong_test], &options, &src),
            vec!["test t_07_999_nope not found"]
        );
        let mut stale = row("src/gone.rs: old #1", Status::Killed);
        stale.test = Some("t_07_141_days_from_civil_year_0".to_string());
        assert_eq!(
            gate(&caught, &[stale], &options, &src),
            vec!["stale triage row src/gone.rs: old #1; run cargo xtask mutants-rekey"]
        );
        let mut equivalent = row(key, Status::Equivalent);
        equivalent.kind = Some(EquivKind::PerformanceOnly);
        equivalent.argument = Some("allocation only".to_string());
        assert_eq!(
            gate(&s, &[equivalent.clone()], &options, &src),
            vec![format!("equivalent row {key} needs reviewed_by (human)")]
        );
        let mut caught_equivalent = row(caught_key, Status::Equivalent);
        caught_equivalent.kind = Some(EquivKind::PerformanceOnly);
        caught_equivalent.argument = Some("allocation only".to_string());
        caught_equivalent.reviewed_by = Some("human".to_string());
        assert_eq!(
            gate(&caught, &[caught_equivalent], &options, &src),
            vec![format!(
                "equivalence argument refuted: {caught_key} is caught; delete the row"
            )]
        );
        let mut ec = row(caught_key, Status::Killed);
        ec.test = Some("EC-CAL-031".to_string());
        assert!(gate(&caught, &[ec.clone()], &options, &src).is_empty());
        let mut ec_bad = ec;
        ec_bad.test = Some("EC-CAL-999".to_string());
        assert_eq!(
            gate(&caught, &[ec_bad], &options, &src),
            vec!["test EC-CAL-999 not found"]
        );
        let mut clean = summary(900, 100, 0);
        clean.seen.push(key.to_string());
        clean.survivors.push(Survivor {
            key: key.to_string(),
            name: full.display(),
            outcome: Outcome::Missed,
        });
        let mut signed = row(key, Status::Equivalent);
        signed.kind = Some(EquivKind::PerformanceOnly);
        signed.argument = Some("allocation only".to_string());
        signed.reviewed_by = Some("human".to_string());
        assert!(gate(&clean, &[signed], &options, &src).is_empty());
        let empty = summary(900, 0, 0);
        let partial = Summary {
            mode: "partial".to_string(),
            ..empty.clone()
        };
        assert_eq!(
            gate(&partial, &[], &options, &src),
            vec!["partial summary: use --diff-only"]
        );
        let diff_options = GateOptions {
            diff_only: true,
            ..options
        };
        assert_eq!(
            gate(&empty, &[], &diff_options, &src),
            vec!["full summary: run without --diff-only"]
        );
    }

    /// Freshness hashes the whole scope, including a changed byte and a new file.
    #[test]
    fn od_05_t6_scope_hash_tracks_changes_and_new_files() {
        let root = temp_root("fresh");
        fs::create_dir_all(root.join("src/sub")).expect("scope dir");
        fs::write(root.join("src/a.rs"), "one\n").expect("a");
        fs::write(root.join("src/sub/b.rs"), "two\n").expect("b");
        let globs = vec!["src/**/*.rs".to_string(), "src/*.rs".to_string()];
        let original = scope_hash(&root, &globs).expect("hash");
        assert_eq!(original, scope_hash(&root, &globs).expect("stable"));
        fs::write(root.join("src/a.rs"), "one\nx").expect("edit");
        let changed = scope_hash(&root, &globs).expect("changed hash");
        assert_ne!(original, changed);
        let mut s = summary(1, 0, 0);
        s.scope_sha256 = original.clone();
        let options = GateOptions {
            fresh: true,
            current_scope_sha256: Some(&changed),
            ..GateOptions::default()
        };
        assert_eq!(
            gate(&s, &[], &options, &source_index()),
            vec!["summary is stale: scope files changed since 3f2a9c1"]
        );
        fs::write(root.join("src/new.rs"), "new\n").expect("new");
        let with_new = scope_hash(&root, &globs).expect("new hash");
        assert_ne!(changed, with_new);
        let _ = fs::remove_dir_all(&root);
    }

    /// Report rendering is byte-stable and --verify rejects a one-character edit.
    #[test]
    fn od_05_t7_report_is_stable_and_verify_rejects_edits() {
        let root = temp_root("report");
        let s = summary(900, 100, 0);
        let triage = vec![];
        let first = render_report(&s, &triage);
        let second = render_report(&s, &triage);
        assert_eq!(first, second);
        let summary_path = root.join("summary.json");
        write_summary(&summary_path, &s).expect("summary");
        fs::write(root.join("triage.toml"), "").expect("triage");
        let out = root.join("MUTANTS.md");
        let args = vec![
            summary_path.to_string_lossy().into_owned(),
            "--out".to_string(),
            out.to_string_lossy().into_owned(),
            "--triage".to_string(),
            root.join("triage.toml").to_string_lossy().into_owned(),
        ];
        assert_eq!(run_report(&args).expect("write report"), ExitCode::SUCCESS);
        let mut edited = fs::read_to_string(&out).expect("read report");
        edited.push('x');
        fs::write(&out, edited).expect("edit report");
        let mut verify_args = args;
        verify_args.push("--verify".to_string());
        assert_eq!(
            run_report(&verify_args).expect("verify report"),
            ExitCode::from(1)
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// Unknown triage statuses and fields are rejected by TOML parsing.
    #[test]
    fn od_05_t8_triage_toml_rejects_unknown_status_and_field() {
        let valid =
            "[[survivor]]\nkey = \"k\"\nstatus = \"killed\"\ntest = \"t\"\nfirst_seen = \"abc\"\n";
        assert_eq!(parse_triage(valid).expect("valid").len(), 1);
        let bad_status = valid.replace("killed", "ignored");
        assert!(parse_triage(&bad_status).is_err());
        let bad_key = format!("{valid}unknown = 1\n");
        assert!(parse_triage(&bad_key).is_err());
    }

    /// A partial merge takes keys from the full list and lists only tested keys.
    #[test]
    fn od_05_t12_partial_merge_uses_full_list_keys_and_tested_seen() {
        let root = temp_root("partial");
        fs::write(
            root.join("mutants.toml"),
            "examine_globs = [\"src/**/*.rs\"]\n",
        )
        .expect("config");
        let first = "src/a.rs:40:1: replace + with - in f";
        let second = "src/a.rs:55:1: replace + with - in f";
        fs::write(
            root.join("mutants-full-list.txt"),
            format!("{first}\n{second}\n"),
        )
        .expect("full list");
        fs::write(root.join("mutants-list.txt"), format!("{second}\n")).expect("partial list");
        write_shard(&root, 0, false, &[("missed.txt", second)]);
        let mut request = merge_request(&root, 1, Some(root.join("mutants-full-list.txt")));
        request.list_file = root.join("mutants-list.txt");
        let merged = merge(&request).expect("partial merge");
        assert_eq!(merged.mode, "partial");
        assert_eq!(merged.seen, vec!["src/a.rs: replace + with - in f #2"]);
        assert_eq!(merged.survivors.len(), 1);
        assert_eq!(
            merged.survivors[0].key,
            "src/a.rs: replace + with - in f #2"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
