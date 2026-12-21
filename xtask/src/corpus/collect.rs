//! `cargo xtask corpus collect`: search, dedup, fetch, licence filter, rows.
//!
//! Collection runs on a laptop with the human's own `gh` login. CI never
//! collects; it only re-runs `stats` from the committed rows.

use crate::corpus::gh;
use crate::corpus::privacy::{self, Row};
use anyhow::{Context, Result, anyhow, bail};
use chronotary_core::ZoneSpec;
use chronotary_scan::{ScanOptions, extract_in_memory, scan_document};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The corpus kinds; the scan spelling is the committed row spelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CorpusKind {
    /// `.github/workflows/*.yml`.
    Gha,
    /// A Kubernetes `CronJob`.
    K8s,
    /// A user crontab.
    Crontab,
    /// An `/etc/cron.d` entry.
    CronD,
}

impl CorpusKind {
    /// Parse the `--kind` value, with `all` for every collected kind.
    pub fn parse(text: &str) -> Option<Vec<Self>> {
        match text {
            "gha" => Some(vec![Self::Gha]),
            "k8s" => Some(vec![Self::K8s]),
            "crontab" => Some(vec![Self::Crontab]),
            "all" => Some(vec![Self::Gha, Self::K8s, Self::Crontab]),
            _ => None,
        }
    }

    /// The scan `SourceKind` spelling stored in a row.
    pub fn row_kind(self) -> &'static str {
        match self {
            Self::Gha => "gha-workflow",
            Self::K8s => "k8s-cron-job",
            Self::Crontab => "crontab",
            Self::CronD => "cron-d",
        }
    }

    /// The id prefix of a row.
    pub fn id_prefix(self) -> &'static str {
        match self {
            Self::Gha => "CORP-GHA",
            Self::K8s => "CORP-K8S",
            Self::Crontab => "CORP-CRON",
            Self::CronD => "CORP-CROND",
        }
    }

    /// The file the rows are written to.
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Gha => "gha.jsonl",
            Self::K8s => "k8s.jsonl",
            Self::Crontab => "crontab.jsonl",
            Self::CronD => "crond.jsonl",
        }
    }

    /// The path hint that makes the scanner classify the in-memory document.
    fn path_hint(self, remote_path: &str) -> String {
        let name = remote_path.rsplit('/').next().unwrap_or("file");
        match self {
            Self::Gha => format!(".github/workflows/{name}"),
            Self::K8s => "cronjob.yaml".to_string(),
            Self::Crontab => "crontab".to_string(),
            Self::CronD => "cron.d/job".to_string(),
        }
    }

    /// The number of files the default run aims at.
    fn default_target(self) -> usize {
        match self {
            Self::Gha => 3_000,
            Self::K8s => 1_500,
            Self::Crontab | Self::CronD => 1_000,
        }
    }

    fn from_row_kind(text: &str) -> Option<Self> {
        match text {
            "gha-workflow" => Some(Self::Gha),
            "k8s-cron-job" => Some(Self::K8s),
            "crontab" => Some(Self::Crontab),
            "cron-d" => Some(Self::CronD),
            _ => None,
        }
    }
}

/// One schedule extracted from one fetched blob, before it gets an id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingRow {
    /// Corpus kind.
    pub kind: String,
    /// Schedule text.
    pub expr: String,
    /// Explicit zone.
    pub zone: Option<String>,
    /// Zone-source vocabulary value.
    pub zone_source: String,
    /// One-based line in the source.
    pub line: u32,
    /// `owner/repo`; empty in the pure file-to-rows test.
    pub repo: String,
    /// `https://github.com/.../blob/<sha>/<path>` without the line suffix.
    pub source_base: String,
    /// The blob sha of the source file.
    pub blob_sha: String,
    /// The repository licence's SPDX id.
    pub license: String,
}

impl PendingRow {
    fn bare(
        kind: CorpusKind,
        expr: String,
        zone: Option<String>,
        zone_source: String,
        line: u32,
    ) -> Self {
        Self {
            kind: kind.row_kind().to_string(),
            expr,
            zone,
            zone_source,
            line,
            repo: String::new(),
            source_base: String::new(),
            blob_sha: String::new(),
            license: String::new(),
        }
    }
}

/// The rows and file-level counters one fetched blob contributes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileOutcome {
    /// Extracted rows.
    pub rows: Vec<PendingRow>,
    /// YAML files whose YAML parser failed (`SC004`), one per file.
    pub yaml_errors: usize,
    /// The subset of `yaml_errors` from GitHub workflow files.
    pub gha_yaml_errors: usize,
    /// Templated schedule values that were not stored.
    pub templated: usize,
    /// A file that was not UTF-8.
    pub non_utf8: usize,
    /// Invalid explicit zones the scanner rejected (`SC010`).
    pub invalid_zones: usize,
}

/// Extract rows from one in-memory document with the scanner's own code.
///
/// Rows come from `extract_in_memory`, so a schedule that later fails to parse
/// is still stored (E2). File-level findings come from `scan_document`, which
/// is how a workflow that fails YAML parsing (E1) and a Helm template (E3) are
/// counted without storing a row.
#[expect(
    clippy::too_many_lines,
    reason = "one in-memory extraction with file counters"
)]
pub fn file_to_rows(kind: CorpusKind, remote_path: &str, bytes: &[u8]) -> FileOutcome {
    let mut outcome = FileOutcome::default();
    let Ok(text) = std::str::from_utf8(bytes) else {
        outcome.non_utf8 = 1;
        return outcome;
    };
    let path_hint = kind.path_hint(remote_path);
    let extracted = extract_in_memory(&path_hint, text);
    let findings = scan_document(
        "corpus:///document",
        &path_hint,
        text,
        &ScanOptions::default(),
        None,
    )
    .map(|report| report.findings)
    .unwrap_or_default();
    let has_sc004 = findings.iter().any(|finding| finding.rule == "SC004");
    let has_sc012 = findings.iter().any(|finding| finding.rule == "SC012");
    let sc010 = findings
        .iter()
        .filter(|finding| finding.rule == "SC010")
        .count();
    outcome.invalid_zones = sc010;
    if has_sc004 {
        outcome.yaml_errors = 1;
        if kind == CorpusKind::Gha {
            outcome.gha_yaml_errors = 1;
        }
    }
    let zone_name = |zone: &ZoneSpec| -> Option<String> {
        match zone {
            ZoneSpec::Utc => Some("UTC".to_string()),
            ZoneSpec::Iana(name) => Some(name.clone()),
            ZoneSpec::Fixed { .. } => None,
        }
    };
    for schedule in extracted {
        if is_templated(&schedule.expr) {
            outcome.templated += 1;
            continue;
        }
        let zone = schedule.zone.as_ref().and_then(zone_name);
        let zone_source = if zone.is_none() {
            "assumed".to_string()
        } else {
            match kind {
                CorpusKind::Gha => "timezone".to_string(),
                CorpusKind::K8s => "timeZone".to_string(),
                CorpusKind::Crontab | CorpusKind::CronD => "CRON_TZ".to_string(),
            }
        };
        outcome.rows.push(PendingRow::bare(
            kind,
            schedule.expr,
            zone,
            zone_source,
            schedule.line.max(1),
        ));
    }
    // E11: Kubernetes rejects `timeZone: Local`, so the scanner returns no
    // schedule. The study still needs the row and counts it as SC010.
    if outcome.rows.is_empty()
        && kind == CorpusKind::K8s
        && sc010 > 0
        && let Some((expr, zone)) = raw_k8s_schedule_and_zone(text)
        && !is_templated(&expr)
    {
        outcome.rows.push(PendingRow::bare(
            kind,
            expr,
            Some(zone),
            "timeZone".to_string(),
            1,
        ));
    }
    if outcome.rows.is_empty() && (has_sc012 || text.contains("{{")) {
        outcome.templated += 1;
    }
    outcome
}

fn is_templated(expr: &str) -> bool {
    expr.contains("${{") || expr.contains("{{") || expr.contains("$(") || expr.contains('%')
}

/// A narrow line scan for the Kubernetes `timeZone: Local` fallback.
fn raw_k8s_schedule_and_zone(text: &str) -> Option<(String, String)> {
    let mut schedule = None;
    let mut zone = None;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(value) = trimmed.strip_prefix("schedule:") {
            schedule = Some(unquote(value.trim()));
        }
        if let Some(value) = trimmed.strip_prefix("timeZone:") {
            zone = Some(unquote(value.trim()));
        }
    }
    match (schedule, zone) {
        (Some(schedule), Some(zone)) if !schedule.is_empty() && !zone.is_empty() => {
            Some((schedule, zone))
        }
        _ => None,
    }
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    if (text.starts_with('"') && text.ends_with('"') && text.len() >= 2)
        || (text.starts_with('\'') && text.ends_with('\'') && text.len() >= 2)
    {
        return text[1..text.len() - 1].to_string();
    }
    text.split(" #").next().unwrap_or(text).trim().to_string()
}

/// The counters recorded in `manifest.json`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counters {
    /// Search hits seen.
    pub search_hits: u64,
    /// Unique blobs after deduplication.
    pub candidates: u64,
    /// Blobs fetched through GraphQL.
    pub fetched: u64,
    /// Blobs dropped because the licence is missing or not accepted.
    pub dropped_unlicensed: u64,
    /// Blobs with `isTruncated`.
    pub truncated: u64,
    /// Blobs with `isBinary`.
    pub binary: u64,
    /// Files that were not UTF-8.
    pub non_utf8: u64,
    /// Templated schedule values that were not stored.
    pub templated: u64,
    /// YAML parse failures across all fetched files.
    pub yaml_errors: u64,
    /// YAML parse failures in GitHub workflow files.
    pub gha_yaml_errors: u64,
    /// Rows rejected by the privacy validator.
    pub rejected_by_validator: u64,
    /// Invalid explicit zones (`SC010`).
    pub invalid_zones: u64,
    /// Rate-limit waits before a retry.
    pub rate_limit_waits: u64,
    /// Stored rows.
    pub stored_rows: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Candidate {
    kind: String,
    repo: String,
    owner: String,
    name: String,
    path: String,
    html_url: String,
    copies: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ShardRecord {
    low: u64,
    high: u64,
    total_count: u64,
    pages: u32,
    hits: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ActiveShard {
    low: u64,
    high: u64,
    total_count: u64,
    pages_done: u32,
    pages: u32,
    hits: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct QueryState {
    id: String,
    kind: String,
    template: String,
    pending: Vec<(u64, u64)>,
    active: Option<ActiveShard>,
    done: Vec<ShardRecord>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct State {
    schema: String,
    gh_version: String,
    collected: String,
    queries: Vec<QueryState>,
    candidates: BTreeMap<String, Candidate>,
    seen: BTreeSet<String>,
    done: BTreeSet<String>,
    rows: Vec<PendingRow>,
    counters: Counters,
}

/// Parse the collect arguments and run the collection.
#[expect(
    clippy::too_many_lines,
    reason = "one command with argument parsing and phases"
)]
pub fn run(args: &[String]) -> Result<ExitCode> {
    let mut kinds = CorpusKind::parse("all").unwrap_or_default();
    let mut max_files: Option<usize> = None;
    let mut resume = false;
    let mut out = PathBuf::from("fixtures/corpus");
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--kind" => {
                let value = args.get(index + 1).map_or("", String::as_str);
                kinds = CorpusKind::parse(value)
                    .ok_or_else(|| anyhow!("--kind must be gha, k8s, crontab or all"))?;
                index += 2;
            }
            "--max-files" => {
                let value = args.get(index + 1).map_or("", String::as_str);
                max_files = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| anyhow!("--max-files needs a number"))?,
                );
                index += 2;
            }
            "--resume" => {
                resume = true;
                index += 1;
            }
            "--out" => {
                out = PathBuf::from(args.get(index + 1).map_or("", String::as_str));
                index += 2;
            }
            other => bail!("unknown corpus collect argument `{other}`"),
        }
    }
    let root = crate::corpus::repo_root()?;
    if !gh::auth_status() {
        eprintln!("run `gh auth login`; the corpus is collected with your own account");
        return Ok(ExitCode::from(2));
    }
    let state_path = state_path(&root);
    let mut state = if resume {
        load_state(&state_path).unwrap_or_else(new_state)
    } else {
        new_state()
    };
    if state.gh_version.is_empty() {
        state.gh_version = gh::version().unwrap_or_else(|_| "gh (version unknown)".to_string());
    }
    if state.collected.is_empty() {
        state.collected = jiff::Timestamp::now()
            .to_string()
            .chars()
            .take(10)
            .collect();
    }
    state.schema = "chronotary/corpus-state/v1".to_string();
    if state.queries.is_empty() {
        state.queries = initial_queries();
    }
    let targets: BTreeMap<String, usize> = kinds
        .iter()
        .map(|kind| {
            (
                kind.row_kind().to_string(),
                max_files.unwrap_or_else(|| kind.default_target()),
            )
        })
        .collect();
    collect_search(&mut state, &targets, &state_path)?;
    collect_fetch(&mut state, &state_path)?;
    let (rows, dropped) = finalize_rows(&state)?;
    write_corpus(&root, &out, &rows, &state, &targets, dropped)?;
    println!(
        "xtask corpus collect: OK ({} rows; {} candidates, {} search hits, {} dropped unlicensed)",
        rows.len(),
        state.counters.candidates,
        state.counters.search_hits,
        state.counters.dropped_unlicensed
    );
    Ok(ExitCode::SUCCESS)
}

fn new_state() -> State {
    State {
        schema: "chronotary/corpus-state/v1".to_string(),
        ..State::default()
    }
}

fn initial_queries() -> Vec<QueryState> {
    let mut queries = Vec::new();
    for (id, kind, template) in [
        (
            "Q-GHA",
            CorpusKind::Gha,
            "schedule cron path:.github/workflows language:YAML",
        ),
        (
            "Q-K8S",
            CorpusKind::K8s,
            "CronJob schedule batch language:YAML",
        ),
        ("Q-CRON-A", CorpusKind::Crontab, "cron filename:crontab"),
        ("Q-CRON-B", CorpusKind::Crontab, "cron extension:cron"),
        ("Q-CRON-C", CorpusKind::Crontab, "cron extension:crontab"),
    ] {
        queries.push(QueryState {
            id: id.to_string(),
            kind: kind.row_kind().to_string(),
            template: template.to_string(),
            pending: vec![(0, 384_000)],
            active: None,
            done: Vec::new(),
        });
    }
    queries
}

fn state_path(root: &Path) -> PathBuf {
    target_dir(root).join("corpus/state.json")
}

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        _ => root.join("target"),
    }
}

fn load_state(path: &Path) -> Option<State> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_state(path: &Path, state: &State) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let text = serde_json::to_string(state)?;
    std::fs::write(path, text).with_context(|| format!("write {}", path.display()))
}

fn now_epoch() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn search_with_retry(
    query: &str,
    page: u32,
    state: &mut State,
    state_path: &Path,
) -> Result<(u64, Vec<serde_json::Value>)> {
    for _attempt in 0..5 {
        let response = gh::code_search(query, page, 100)?;
        if response.status == 200 {
            let value: serde_json::Value =
                serde_json::from_str(&response.body).with_context(|| "parse search/code JSON")?;
            let total = value
                .get("total_count")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0);
            let items = value
                .get("items")
                .and_then(serde_json::Value::as_array)
                .cloned()
                .unwrap_or_default();
            return Ok((total, items));
        }
        if matches!(response.status, 403 | 429)
            && let Some(seconds) = response.headers.wait_seconds(now_epoch())
        {
            state.counters.rate_limit_waits += 1;
            save_state(state_path, state)?;
            std::thread::sleep(std::time::Duration::from_secs(seconds.min(3_600)));
            continue;
        }
        bail!("search/code answered HTTP {}", response.status);
    }
    save_state(state_path, state)?;
    bail!("rate limit: checkpoint written; resume with --resume")
}

#[expect(clippy::too_many_lines, reason = "one ordered search state machine")]
fn collect_search(
    state: &mut State,
    targets: &BTreeMap<String, usize>,
    state_path: &Path,
) -> Result<()> {
    for query_index in 0..state.queries.len() {
        let kind = state.queries[query_index].kind.clone();
        let Some(target) = targets.get(&kind).copied() else {
            continue;
        };
        let mut queue: VecDeque<(u64, u64)> =
            std::mem::take(&mut state.queries[query_index].pending)
                .into_iter()
                .collect();
        loop {
            let candidate_count = state
                .candidates
                .values()
                .filter(|candidate| candidate.kind == kind)
                .count();
            if candidate_count >= target {
                break;
            }
            if let Some(active) = state.queries[query_index].active.take() {
                if active.pages_done >= active.pages {
                    state.queries[query_index].done.push(ShardRecord {
                        low: active.low,
                        high: active.high,
                        total_count: active.total_count,
                        pages: active.pages_done,
                        hits: active.hits,
                    });
                    state.queries[query_index].pending = queue.iter().copied().collect();
                    save_state(state_path, state)?;
                    continue;
                }
                let page = active.pages_done.saturating_add(1);
                let template = state.queries[query_index].template.clone();
                let query = format!("{template} size:{}..{}", active.low, active.high);
                let (_total, items) = search_with_retry(&query, page, state, state_path)?;
                state.counters.search_hits += items.len() as u64;
                for item in &items {
                    ingest_item(state, &kind, item);
                }
                state.queries[query_index].active = Some(ActiveShard {
                    pages_done: page,
                    hits: active.hits + items.len() as u64,
                    ..active
                });
                state.queries[query_index].pending = queue.iter().copied().collect();
                save_state(state_path, state)?;
                std::thread::sleep(std::time::Duration::from_secs(7));
                continue;
            }
            let Some((low, high)) = queue.pop_front() else {
                break;
            };
            let template = state.queries[query_index].template.clone();
            let query = format!("{template} size:{low}..{high}");
            let (total, items) = search_with_retry(&query, 1, state, state_path)?;
            state.counters.search_hits += items.len() as u64;
            if total >= 1_000 && low < high {
                if let Some([left, right]) = gh::split_shard(low, high, total) {
                    queue.push_back(left);
                    queue.push_back(right);
                }
                state.queries[query_index].done.push(ShardRecord {
                    low,
                    high,
                    total_count: total,
                    pages: 0,
                    hits: items.len() as u64,
                });
                state.queries[query_index].pending = queue.iter().copied().collect();
                save_state(state_path, state)?;
                std::thread::sleep(std::time::Duration::from_secs(7));
                continue;
            }
            let pages = pages_for(total);
            for item in &items {
                ingest_item(state, &kind, item);
            }
            if pages <= 1 {
                state.queries[query_index].done.push(ShardRecord {
                    low,
                    high,
                    total_count: total,
                    pages: 1,
                    hits: items.len() as u64,
                });
                state.queries[query_index].pending = queue.iter().copied().collect();
                save_state(state_path, state)?;
                std::thread::sleep(std::time::Duration::from_secs(7));
                continue;
            }
            state.queries[query_index].active = Some(ActiveShard {
                low,
                high,
                total_count: total,
                pages_done: 1,
                pages,
                hits: items.len() as u64,
            });
            state.queries[query_index].pending = queue.iter().copied().collect();
            save_state(state_path, state)?;
            std::thread::sleep(std::time::Duration::from_secs(7));
        }
    }
    Ok(())
}

fn pages_for(total: u64) -> u32 {
    let pages = total.div_ceil(100);
    u32::try_from(pages.min(10)).unwrap_or(10).max(1)
}

/// A search hit is only a real schedule when its path is a real schedule file.
///
/// `filename:crontab` also matches `crontab_process.py`, and `.GitHub` is not
/// `.github`; keeping those would publish source code as cron data.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the name is lowercased first; the comparison is deliberately ASCII-case-insensitive"
)]
fn genuine_path(kind: &str, path: &str) -> bool {
    let path = path.replace('\\', "/");
    let name = path
        .rsplit('/')
        .next()
        .unwrap_or(&path)
        .to_ascii_lowercase();
    match kind {
        "crontab" | "cron-d" => genuine_crontab_name(&name),
        "gha-workflow" => {
            path.starts_with(".github/workflows/")
                && !path[".github/workflows/".len()..].contains('/')
                && (name.ends_with(".yml") || name.ends_with(".yaml"))
        }
        "k8s-cron-job" => name.ends_with(".yml") || name.ends_with(".yaml"),
        _ => false,
    }
}

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the name is lowercased first; the comparison is deliberately ASCII-case-insensitive"
)]
fn genuine_crontab_name(name: &str) -> bool {
    if name == "crontab" || name.ends_with(".cron") || name.ends_with(".crontab") {
        return true;
    }
    matches!(
        name,
        "crontab.production"
            | "crontab.txt"
            | "crontab.conf"
            | "crontab.example"
            | "crontab.sample"
            | "crontab.in"
            | "crontab.template"
            | "crontab.local"
            | "crontab.dev"
            | "crontab.staging"
            | "crontab.test"
    )
}

fn ingest_item(state: &mut State, kind: &str, item: &serde_json::Value) {
    let Some(sha) = item.get("sha").and_then(serde_json::Value::as_str) else {
        return;
    };
    let Some(html_url) = item.get("html_url").and_then(serde_json::Value::as_str) else {
        return;
    };
    let Some(path) = item.get("path").and_then(serde_json::Value::as_str) else {
        return;
    };
    if !genuine_path(kind, path) {
        return;
    }
    let repository = item.get("repository");
    let Some(full_name) = repository
        .and_then(|value| value.get("full_name"))
        .and_then(serde_json::Value::as_str)
    else {
        return;
    };
    let Some((owner, name)) = full_name.split_once('/') else {
        return;
    };
    let key = format!("{sha}|{html_url}");
    if !state.seen.insert(key) {
        return;
    }
    if let Some(candidate) = state.candidates.get_mut(sha) {
        candidate.copies += 1;
    } else {
        state.candidates.insert(
            sha.to_string(),
            Candidate {
                kind: kind.to_string(),
                repo: full_name.to_string(),
                owner: owner.to_string(),
                name: name.to_string(),
                path: path.to_string(),
                html_url: html_url.to_string(),
                copies: 1,
            },
        );
    }
    state.counters.candidates = state.candidates.len() as u64;
}

#[expect(clippy::too_many_lines, reason = "one batched GraphQL fetch loop")]
fn collect_fetch(state: &mut State, state_path: &Path) -> Result<()> {
    let pending: Vec<String> = state
        .candidates
        .keys()
        .filter(|sha| !state.done.contains(*sha))
        .cloned()
        .collect();
    for batch in pending.chunks(40) {
        let query = build_graphql(batch, state);
        let response = gh::graphql(&query)?;
        if response.status != 200 {
            bail!("graphql answered HTTP {}", response.status);
        }
        let value: serde_json::Value =
            serde_json::from_str(&response.body).with_context(|| "parse graphql JSON")?;
        for (index, sha) in batch.iter().enumerate() {
            let alias = format!("r{index}");
            let node = value.get("data").and_then(|data| data.get(&alias));
            let Some(node) = node else {
                state.done.insert(sha.clone());
                continue;
            };
            let license = node
                .get("licenseInfo")
                .and_then(|info| info.get("spdxId"))
                .and_then(serde_json::Value::as_str);
            let Some(license) = license.filter(|value| privacy::LICENSES.contains(value)) else {
                state.counters.dropped_unlicensed += 1;
                state.done.insert(sha.clone());
                continue;
            };
            let Some(candidate) = state.candidates.get(sha).cloned() else {
                state.done.insert(sha.clone());
                continue;
            };
            let Some(object) = node.get("object").filter(|object| !object.is_null()) else {
                state.done.insert(sha.clone());
                continue;
            };
            if object
                .get("isTruncated")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
            {
                state.counters.truncated += 1;
                state.done.insert(sha.clone());
                continue;
            }
            if object.get("isBinary").and_then(serde_json::Value::as_bool) == Some(true) {
                state.counters.binary += 1;
                state.done.insert(sha.clone());
                continue;
            }
            let Some(text) = object.get("text").and_then(serde_json::Value::as_str) else {
                state.counters.non_utf8 += 1;
                state.done.insert(sha.clone());
                continue;
            };
            state.counters.fetched += 1;
            let Some(kind) = CorpusKind::from_row_kind(&candidate.kind) else {
                state.done.insert(sha.clone());
                continue;
            };
            let outcome = file_to_rows(kind, &candidate.path, text.as_bytes());
            state.counters.yaml_errors += outcome.yaml_errors as u64;
            state.counters.gha_yaml_errors += outcome.gha_yaml_errors as u64;
            state.counters.templated += outcome.templated as u64;
            state.counters.non_utf8 += outcome.non_utf8 as u64;
            state.counters.invalid_zones += outcome.invalid_zones as u64;
            for mut row in outcome.rows {
                row.repo.clone_from(&candidate.repo);
                row.source_base.clone_from(&candidate.html_url);
                row.blob_sha.clone_from(sha);
                row.license = license.to_string();
                let source = format!("{}#L{}", row.source_base, row.line);
                let candidate_row = Row {
                    id: format!("{}-000000", kind.id_prefix()),
                    kind: row.kind.clone(),
                    expr: row.expr.clone(),
                    zone: row.zone.clone(),
                    zone_source: row.zone_source.clone(),
                    source,
                    blob_sha: row.blob_sha.clone(),
                    copies: candidate.copies,
                    license: license.to_string(),
                    collected: state.collected.clone(),
                };
                if privacy::validate_row(&serde_json::to_string(&candidate_row)?).is_err() {
                    state.counters.rejected_by_validator += 1;
                    continue;
                }
                state.rows.push(row);
            }
            state.done.insert(sha.clone());
        }
        state.counters.stored_rows = state.rows.len() as u64;
        save_state(state_path, state)?;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    Ok(())
}

#[expect(clippy::format_push_string, reason = "building one GraphQL document")]
fn build_graphql(batch: &[String], state: &State) -> String {
    let mut query = String::from("query {");
    for (index, sha) in batch.iter().enumerate() {
        let Some(candidate) = state.candidates.get(sha) else {
            continue;
        };
        query.push_str(&format!(
            " r{index}: repository(owner:\"{}\", name:\"{}\") {{ licenseInfo {{ spdxId }} object(oid:\"{}\") {{ ... on Blob {{ text isBinary isTruncated byteSize }} }} }}",
            candidate.owner, candidate.name, sha
        ));
    }
    query.push_str(" }");
    query
}

fn finalize_rows(state: &State) -> Result<(Vec<Row>, usize)> {
    let mut grouped: BTreeMap<&'static str, Vec<&PendingRow>> = BTreeMap::new();
    for row in &state.rows {
        if let Some(kind) = CorpusKind::from_row_kind(&row.kind) {
            grouped.entry(kind.id_prefix()).or_default().push(row);
        }
    }
    let mut rows = Vec::new();
    let mut dropped = 0usize;
    for (prefix, mut pending) in grouped {
        pending.sort_by(|left, right| {
            (
                left.source_base.as_str(),
                left.expr.as_str(),
                left.zone.as_deref(),
            )
                .cmp(&(
                    right.source_base.as_str(),
                    right.expr.as_str(),
                    right.zone.as_deref(),
                ))
        });
        let mut kept = Vec::new();
        for row in pending {
            if genuine_path(&row.kind, source_path(&row.source_base)) {
                kept.push(row);
            } else {
                dropped += 1;
            }
        }
        for (index, row) in kept.iter().enumerate() {
            let row = Row {
                id: format!("{prefix}-{:06}", index + 1),
                kind: row.kind.clone(),
                expr: row.expr.clone(),
                zone: row.zone.clone(),
                zone_source: row.zone_source.clone(),
                source: format!("{}#L{}", row.source_base, row.line),
                blob_sha: row.blob_sha.clone(),
                copies: state
                    .candidates
                    .get(&row.blob_sha)
                    .map_or(1, |candidate| candidate.copies),
                license: row.license.clone(),
                collected: state.collected.clone(),
            };
            privacy::validate_row(&serde_json::to_string(&row)?)
                .map_err(|error| anyhow!("{error}"))?;
            rows.push(row);
        }
    }
    Ok((rows, dropped))
}

fn source_path(source_base: &str) -> &str {
    source_base
        .split_once("/blob/")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map_or("", |(_, path)| path)
}

#[derive(Serialize)]
struct ManifestShard {
    low: u64,
    high: u64,
    total_count: u64,
    pages: u32,
    hits: u64,
}

#[derive(Serialize)]
struct ManifestQuery {
    id: String,
    kind: String,
    query: String,
    shards: Vec<ManifestShard>,
}

#[derive(Serialize)]
struct Manifest {
    schema: String,
    collected: String,
    gh_version: String,
    queries: Vec<ManifestQuery>,
    counters: Counters,
    targets: BTreeMap<String, usize>,
    rows: usize,
    dropped_by_path_filter: usize,
}

#[expect(
    clippy::too_many_lines,
    reason = "one deterministic file and manifest writer"
)]
fn write_corpus(
    root: &Path,
    out: &Path,
    rows: &[Row],
    state: &State,
    targets: &BTreeMap<String, usize>,
    dropped_by_path_filter: usize,
) -> Result<()> {
    let directory = if out.is_absolute() {
        out.to_path_buf()
    } else {
        root.join(out)
    };
    std::fs::create_dir_all(&directory)
        .with_context(|| format!("create {}", directory.display()))?;
    for kind in [
        CorpusKind::Gha,
        CorpusKind::K8s,
        CorpusKind::Crontab,
        CorpusKind::CronD,
    ] {
        let mut text = String::new();
        for row in rows.iter().filter(|row| row.kind == kind.row_kind()) {
            text.push_str(&serde_json::to_string(row)?);
            text.push('\n');
        }
        let path = directory.join(kind.file_name());
        std::fs::write(&path, text).with_context(|| format!("write {}", path.display()))?;
    }
    let mut queries = Vec::new();
    for query in &state.queries {
        let mut shards: Vec<ManifestShard> = query
            .done
            .iter()
            .map(|shard| ManifestShard {
                low: shard.low,
                high: shard.high,
                total_count: shard.total_count,
                pages: shard.pages,
                hits: shard.hits,
            })
            .collect();
        if let Some(active) = &query.active {
            shards.push(ManifestShard {
                low: active.low,
                high: active.high,
                total_count: active.total_count,
                pages: active.pages_done,
                hits: active.hits,
            });
        }
        queries.push(ManifestQuery {
            id: query.id.clone(),
            kind: query.kind.clone(),
            query: query.template.clone(),
            shards,
        });
    }
    let mut counters = state.counters.clone();
    counters.stored_rows = u64::try_from(rows.len()).unwrap_or(u64::MAX);
    let manifest = Manifest {
        schema: "chronotary/corpus-manifest/v1".to_string(),
        collected: state.collected.clone(),
        gh_version: state.gh_version.clone(),
        queries,
        counters,
        targets: targets.clone(),
        rows: rows.len(),
        dropped_by_path_filter,
    };
    let path = directory.join("manifest.json");
    let mut text = serde_json::to_string_pretty(&manifest)?;
    text.push('\n');
    std::fs::write(&path, text).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}
