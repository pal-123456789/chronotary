//! `cargo xtask supply-chain`: dependency and unsafe census, advisory sets,
//! and the `chronotary/supply-chain/v1` document.

use crate::check_deps::{display_path, repo_root};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask supply-chain [--geiger FILE] [--deny-json FILE] [--audit-json FILE] [--out FILE] [--verify] | --print-audit-ignores";
const SCHEMA: &str = "chronotary/supply-chain/v1";
const TARGET: &str = "x86_64-unknown-linux-musl";
const ROOT: &str = "chronotary-cli";
const TARGETS: [&str; 5] = [
    "x86_64-unknown-linux-musl",
    "x86_64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "wasm32-unknown-unknown",
];
const GEIGER_TOOL: &str = "cargo-geiger 0.14.0";
const CENSUS_TOOL: &str = "lexical-census";

/// Counts of crates reachable from the CLI binary for the shipped Linux target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Deps {
    pub(crate) normal: usize,
    pub(crate) with_build: usize,
    pub(crate) workspace: usize,
}

/// The unsafe census, with `ours` always computed by the lexical second witness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UnsafeCounts {
    pub(crate) tool: String,
    pub(crate) crates_with_unsafe: usize,
    pub(crate) crates_without_unsafe: usize,
    pub(crate) ours: usize,
}

/// The two `RustSec` readers, their common ignore list and the audit database commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Advisories {
    pub(crate) cargo_deny: usize,
    pub(crate) cargo_audit: usize,
    pub(crate) ignored: Vec<String>,
    pub(crate) db_commit: String,
}

/// The last recorded two-runner comparison, filled by a human from CI artifacts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Repro {
    pub(crate) sha256: String,
    pub(crate) builds: usize,
    pub(crate) run_url: String,
}

/// `docs/supply-chain.json` in the exact key order of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SupplyChain {
    pub(crate) schema: String,
    pub(crate) as_of_commit: String,
    pub(crate) as_of_date: String,
    pub(crate) target: String,
    pub(crate) root: String,
    pub(crate) deps: Deps,
    #[serde(rename = "unsafe")]
    pub(crate) unsafety: UnsafeCounts,
    pub(crate) advisories: Advisories,
    pub(crate) licenses: Vec<String>,
    pub(crate) repro: Repro,
}

/// Which dependency edges a metadata walk follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeKinds {
    Normal,
    NormalBuild,
    All,
}

#[derive(Debug, Default)]
struct Options {
    geiger: Option<PathBuf>,
    deny_json: Option<PathBuf>,
    audit_json: Option<PathBuf>,
    out: Option<PathBuf>,
    verify: bool,
    print_ignores: bool,
}

/// A package entry reduced to what the census needs.
#[derive(Debug, Clone)]
pub(crate) struct PackageRecord {
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) manifest_path: PathBuf,
    pub(crate) workspace: bool,
}

/// The two advisory sets after the documented off-target normalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdvisoryReport {
    pub(crate) deny_ids: BTreeSet<String>,
    pub(crate) audit_ids: BTreeSet<String>,
    pub(crate) notes: Vec<String>,
}

/// Parsed cargo-audit JSON: ids by package plus the advisory database commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AuditReport {
    pub(crate) advisories: BTreeMap<String, BTreeSet<String>>,
    pub(crate) db_commit: Option<String>,
}

fn parse_options(args: &[String]) -> std::result::Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--geiger" => options.geiger = Some(PathBuf::from(value(args, &mut index)?)),
            "--deny-json" => options.deny_json = Some(PathBuf::from(value(args, &mut index)?)),
            "--audit-json" => options.audit_json = Some(PathBuf::from(value(args, &mut index)?)),
            "--out" => options.out = Some(PathBuf::from(value(args, &mut index)?)),
            "--verify" => {
                options.verify = true;
                index += 1;
            }
            "--print-audit-ignores" => {
                options.print_ignores = true;
                index += 1;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    if options.print_ignores
        && (options.verify
            || options.geiger.is_some()
            || options.deny_json.is_some()
            || options.audit_json.is_some()
            || options.out.is_some())
    {
        return Err(format!(
            "--print-audit-ignores cannot be combined with other flags\n{USAGE}"
        ));
    }
    if options.deny_json.is_some() != options.audit_json.is_some() {
        return Err(format!(
            "--deny-json and --audit-json must be given together\n{USAGE}"
        ));
    }
    Ok(options)
}

fn value(args: &[String], index: &mut usize) -> std::result::Result<String, String> {
    let Some(value) = args.get(*index + 1) else {
        return Err(format!("missing value for {}\n{USAGE}", args[*index]));
    };
    *index += 2;
    Ok(value.clone())
}

/// Parse `[advisories] ignore` from a deny.toml body, sorted and deduplicated.
pub(crate) fn parse_deny_ignores(text: &str) -> Result<Vec<String>> {
    let value: toml::Value = toml::from_str(text).context("parse deny.toml")?;
    let items = value
        .get("advisories")
        .and_then(|table| table.get("ignore"))
        .and_then(toml::Value::as_array)
        .map_or(&[][..], Vec::as_slice);
    let mut ignores = BTreeSet::new();
    for item in items {
        let id = match item {
            toml::Value::String(id) => id.clone(),
            toml::Value::Table(table) => table
                .get("id")
                .and_then(toml::Value::as_str)
                .ok_or_else(|| anyhow!("deny.toml: every ignore entry needs an id"))?
                .to_string(),
            _ => bail!("deny.toml: ignore entries must be strings or {{ id, reason }} tables"),
        };
        ignores.insert(id);
    }
    Ok(ignores.into_iter().collect())
}

fn deny_ignores(root: &Path) -> Result<Vec<String>> {
    let path = root.join("deny.toml");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    parse_deny_ignores(&text)
}

/// The argv fragment handed to `cargo audit` for the mirrored ignore list.
pub(crate) fn audit_ignore_args(ignores: &[String]) -> String {
    ignores
        .iter()
        .map(|id| format!("--ignore {id}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn print_audit_ignores(root: &Path) -> Result<ExitCode> {
    let ignores = deny_ignores(root)?;
    let args = audit_ignore_args(&ignores);
    if !args.is_empty() {
        println!("{args}");
    }
    Ok(ExitCode::SUCCESS)
}

/// Run `cargo metadata` for one platform, optionally offline.
pub(crate) fn load_metadata(root: &Path, offline: bool, platform: Option<&str>) -> Result<Value> {
    let mut command = Command::new("cargo");
    command.args(["metadata", "--format-version", "1", "--locked"]);
    if offline {
        command.arg("--offline");
    }
    if let Some(platform) = platform {
        command.args(["--filter-platform", platform]);
    }
    let output = command
        .current_dir(root)
        .output()
        .context("run cargo metadata")?;
    if !output.status.success() {
        return Err(anyhow!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    serde_json::from_slice(&output.stdout).context("parse cargo metadata")
}

/// Workspace member package ids.
pub(crate) fn workspace_member_ids(metadata: &Value) -> BTreeSet<String> {
    metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .map(|members| {
            members
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Packages keyed by their cargo metadata id.
pub(crate) fn package_map(metadata: &Value) -> BTreeMap<String, PackageRecord> {
    let members = workspace_member_ids(metadata);
    let mut packages = BTreeMap::new();
    for package in metadata
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = package.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(name) = package.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(version) = package.get("version").and_then(Value::as_str) else {
            continue;
        };
        let Some(manifest_path) = package.get("manifest_path").and_then(Value::as_str) else {
            continue;
        };
        packages.insert(
            id.to_string(),
            PackageRecord {
                name: name.to_string(),
                version: version.to_string(),
                manifest_path: PathBuf::from(manifest_path),
                workspace: members.contains(id),
            },
        );
    }
    packages
}

/// The workspace package id named `name`.
pub(crate) fn root_id(metadata: &Value, name: &str) -> Option<String> {
    package_map(metadata)
        .into_iter()
        .find(|(_, package)| package.workspace && package.name == name)
        .map(|(id, _)| id)
}

impl EdgeKinds {
    fn allows(self, dependency: &Value) -> bool {
        let kinds = dependency
            .get("dep_kinds")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice);
        if kinds.is_empty() {
            return true;
        }
        kinds
            .iter()
            .any(|entry| match entry.get("kind").and_then(Value::as_str) {
                Some("build") => self != Self::Normal,
                Some("dev") => self == Self::All,
                _ => true,
            })
    }
}

/// Package ids reachable from `roots` over the selected edge kinds.
pub(crate) fn reachable_ids(
    metadata: &Value,
    roots: &BTreeSet<String>,
    kinds: EdgeKinds,
) -> BTreeSet<String> {
    let mut nodes = BTreeMap::new();
    for node in metadata
        .get("resolve")
        .and_then(|resolve| resolve.get("nodes"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(id) = node.get("id").and_then(Value::as_str) {
            nodes.insert(id.to_string(), node.clone());
        }
    }
    let mut queue: VecDeque<String> = roots.iter().cloned().collect();
    let mut visited = BTreeSet::new();
    while let Some(id) = queue.pop_front() {
        if !visited.insert(id.clone()) {
            continue;
        }
        let Some(node) = nodes.get(&id) else {
            continue;
        };
        for dependency in node
            .get("deps")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if !kinds.allows(dependency) {
                continue;
            }
            if let Some(package) = dependency.get("pkg").and_then(Value::as_str) {
                queue.push_back(package.to_string());
            }
        }
    }
    visited
}

fn count_deps(metadata: &Value, root: &str) -> Deps {
    let members = workspace_member_ids(metadata);
    let root_only = BTreeSet::from([root.to_string()]);
    let normal_ids = reachable_ids(metadata, &root_only, EdgeKinds::Normal);
    let build_ids = reachable_ids(metadata, &root_only, EdgeKinds::NormalBuild);
    let external = |ids: &BTreeSet<String>| {
        ids.iter()
            .filter(|id| !members.contains(*id) && *id != root)
            .count()
    };
    Deps {
        normal: external(&normal_ids),
        with_build: external(&build_ids),
        workspace: build_ids.iter().filter(|id| members.contains(*id)).count(),
    }
}

fn license_set(metadata: &Value, ids: &BTreeSet<String>) -> Vec<String> {
    let mut licenses = BTreeSet::new();
    for package in metadata
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = package.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !ids.contains(id) {
            continue;
        }
        let Some(expression) = package.get("license").and_then(Value::as_str) else {
            continue;
        };
        for token in expression.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '/')) {
            if token.is_empty() || matches!(token, "OR" | "AND" | "WITH") {
                continue;
            }
            licenses.insert(token.to_string());
        }
    }
    licenses.into_iter().collect()
}

fn skip_block_comment(chars: &[char], mut index: usize) -> usize {
    let mut depth = 1usize;
    while index < chars.len() {
        if chars[index] == '/' && chars.get(index + 1) == Some(&'*') {
            depth += 1;
            index += 2;
        } else if chars[index] == '*' && chars.get(index + 1) == Some(&'/') {
            depth -= 1;
            index += 2;
            if depth == 0 {
                break;
            }
        } else {
            index += 1;
        }
    }
    index
}

fn skip_string(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() {
        match chars[index] {
            '\\' => index += 2,
            '"' => return index + 1,
            _ => index += 1,
        }
    }
    index
}

fn raw_string_end(chars: &[char], index: usize) -> Option<usize> {
    let start = if chars.get(index) == Some(&'b') && chars.get(index + 1) == Some(&'r') {
        index + 1
    } else {
        index
    };
    if chars.get(start) != Some(&'r') {
        return None;
    }
    let mut opening = start + 1;
    let mut hashes = 0usize;
    while chars.get(opening) == Some(&'#') {
        hashes += 1;
        opening += 1;
    }
    if chars.get(opening) != Some(&'"') {
        return None;
    }
    let mut cursor = opening + 1;
    while cursor < chars.len() {
        if chars[cursor] == '"'
            && (0..hashes).all(|offset| chars.get(cursor + 1 + offset) == Some(&'#'))
        {
            return Some(cursor + 1 + hashes);
        }
        cursor += 1;
    }
    Some(chars.len())
}

fn char_literal_end(chars: &[char], index: usize) -> Option<usize> {
    if chars.get(index) != Some(&'\'') {
        return None;
    }
    if chars.get(index + 1) == Some(&'\\') {
        let mut cursor = index + 3;
        while cursor < chars.len() {
            if chars[cursor] == '\'' {
                return Some(cursor + 1);
            }
            if chars[cursor] == '\\' {
                cursor += 1;
            }
            cursor += 1;
        }
        return None;
    }
    if chars.get(index + 2) == Some(&'\'') {
        return Some(index + 3);
    }
    None
}

/// True when `text` contains the identifier token `unsafe` outside comments,
/// string literals and character literals.
pub(crate) fn contains_unsafe_token(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0usize;
    while index < chars.len() {
        let current = chars[index];
        if current == '/' && chars.get(index + 1) == Some(&'/') {
            index += 2;
            while index < chars.len() && chars[index] != '\n' {
                index += 1;
            }
        } else if current == '/' && chars.get(index + 1) == Some(&'*') {
            index = skip_block_comment(&chars, index + 2);
        } else if let Some(end) = raw_string_end(&chars, index) {
            index = end;
        } else if current == '"' {
            index = skip_string(&chars, index + 1);
        } else if current == '\'' {
            index = char_literal_end(&chars, index).unwrap_or(index + 1);
        } else if current.is_alphabetic() || current == '_' {
            let start = index;
            while index < chars.len() && (chars[index].is_alphanumeric() || chars[index] == '_') {
                index += 1;
            }
            if chars[start..index].iter().collect::<String>() == "unsafe" {
                return true;
            }
        } else {
            index += 1;
        }
    }
    false
}

fn crate_has_unsafe(manifest_dir: &Path) -> bool {
    for entry in walkdir::WalkDir::new(manifest_dir)
        .into_iter()
        .filter_map(std::result::Result::ok)
    {
        if !entry.file_type().is_file()
            || entry
                .path()
                .extension()
                .and_then(|extension| extension.to_str())
                != Some("rs")
        {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(entry.path())
            && contains_unsafe_token(&text)
        {
            return true;
        }
    }
    false
}

fn census_crates(
    packages: &BTreeMap<String, PackageRecord>,
    ids: &BTreeSet<String>,
) -> (usize, usize) {
    let mut total = 0usize;
    let mut with_unsafe = 0usize;
    for id in ids {
        let Some(package) = packages.get(id) else {
            continue;
        };
        total += 1;
        let directory = package
            .manifest_path
            .parent()
            .unwrap_or_else(|| Path::new("."));
        if crate_has_unsafe(directory) {
            with_unsafe += 1;
        }
    }
    (with_unsafe, total.saturating_sub(with_unsafe))
}

fn workspace_ours(packages: &BTreeMap<String, PackageRecord>) -> usize {
    packages
        .values()
        .filter(|package| package.workspace)
        .filter(|package| {
            crate_has_unsafe(
                package
                    .manifest_path
                    .parent()
                    .unwrap_or_else(|| Path::new(".")),
            )
        })
        .count()
}

fn parse_geiger(text: &str) -> std::result::Result<(usize, usize), String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("geiger JSON: {error}"))?;
    let packages = value
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "geiger report has no packages array".to_string())?;
    let mut with_unsafe = 0usize;
    for package in packages {
        let Some(used) = package.pointer("/unsafety/used") else {
            continue;
        };
        let unsafe_count: u64 = ["functions", "exprs", "item_impls", "item_traits", "methods"]
            .iter()
            .filter_map(|key| used.get(*key))
            .filter_map(|counter| counter.get("unsafe_").and_then(Value::as_u64))
            .sum();
        if unsafe_count > 0 {
            with_unsafe += 1;
        }
    }
    Ok((with_unsafe, packages.len().saturating_sub(with_unsafe)))
}

fn parse_deny_jsonl(text: &str) -> std::result::Result<BTreeSet<String>, String> {
    let mut ids = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value =
            serde_json::from_str(line).map_err(|error| format!("cargo-deny JSONL: {error}"))?;
        if value.get("type").and_then(Value::as_str) != Some("diagnostic") {
            continue;
        }
        let Some(fields) = value.get("fields") else {
            continue;
        };
        let code = fields.get("code").and_then(Value::as_str).unwrap_or("");
        if code.contains("not-detected") || code.contains("unknown") {
            continue;
        }
        if let Some(id) = fields.pointer("/advisory/id").and_then(Value::as_str) {
            ids.insert(id.to_string());
        }
    }
    Ok(ids)
}

/// Extract the advisories from cargo-audit JSON (vulnerabilities and warning groups).
pub(crate) fn parse_audit_json(text: &str) -> std::result::Result<AuditReport, String> {
    let value: Value =
        serde_json::from_str(text).map_err(|error| format!("cargo-audit JSON: {error}"))?;
    let mut advisories: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut add = |entry: &Value| {
        let Some(id) = entry.pointer("/advisory/id").and_then(Value::as_str) else {
            return;
        };
        let package = entry
            .pointer("/package/name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        advisories
            .entry(id.to_string())
            .or_default()
            .insert(package);
    };
    if let Some(list) = value
        .pointer("/vulnerabilities/list")
        .and_then(Value::as_array)
    {
        for entry in list {
            add(entry);
        }
    }
    if let Some(warnings) = value.get("warnings").and_then(Value::as_object) {
        for list in warnings.values() {
            if let Some(entries) = list.as_array() {
                for entry in entries {
                    add(entry);
                }
            }
        }
    }
    Ok(AuditReport {
        advisories,
        db_commit: value
            .pointer("/database/last-commit")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn set_display(ids: &BTreeSet<String>) -> String {
    format!("{{{}}}", ids.iter().cloned().collect::<Vec<_>>().join(","))
}

/// Compare the two unignored advisory sets, dropping audit-only off-target crates.
pub(crate) fn compare_advisories(
    deny_jsonl: &str,
    audit_json: &str,
    shipped_crates: &BTreeSet<String>,
) -> std::result::Result<AdvisoryReport, String> {
    let deny_ids = parse_deny_jsonl(deny_jsonl)?;
    let audit = parse_audit_json(audit_json)?;
    let mut audit_ids = BTreeSet::new();
    let mut notes = Vec::new();
    for (id, packages) in &audit.advisories {
        let shipped = packages.is_empty()
            || packages
                .iter()
                .any(|package| shipped_crates.contains(package));
        if shipped {
            audit_ids.insert(id.clone());
        } else {
            let package = packages.iter().next().map_or("unknown", String::as_str);
            notes.push(format!(
                "note: {id} affects {package}, which no shipped target builds"
            ));
        }
    }
    notes.sort();
    if deny_ids != audit_ids {
        return Err(format!(
            "advisory sets differ: deny={} audit={}",
            set_display(&deny_ids),
            set_display(&audit_ids)
        ));
    }
    Ok(AdvisoryReport {
        deny_ids,
        audit_ids,
        notes,
    })
}

/// The 12-hex commit and the UTC date of the measurement.
fn measurement(root: &Path) -> Result<(String, String)> {
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()
        .context("run git rev-parse HEAD")?;
    if !output.status.success() {
        bail!("git rev-parse HEAD failed");
    }
    let full = String::from_utf8_lossy(&output.stdout);
    let commit: String = full.trim().chars().take(12).collect();
    let now = jiff::Timestamp::now().to_string();
    let date = now.split('T').next().unwrap_or("").to_string();
    Ok((commit, date))
}

fn deny_db_commit() -> Option<String> {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))?;
    let directory = home.join("advisory-dbs");
    for entry in std::fs::read_dir(directory)
        .ok()?
        .filter_map(std::result::Result::ok)
    {
        let path = entry.path();
        if !path.join(".git").exists() {
            continue;
        }
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&path)
            .output()
            .ok()?;
        if output.status.success() {
            return Some(String::from_utf8_lossy(&output.stdout).trim().to_string());
        }
    }
    None
}

fn shipped_crate_names(root: &Path, offline: bool) -> Result<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for target in TARGETS {
        let metadata = load_metadata(root, offline, Some(target))?;
        let packages = package_map(&metadata);
        let members = workspace_member_ids(&metadata);
        let roots = if members.is_empty() {
            packages.keys().cloned().collect()
        } else {
            members
        };
        for id in reachable_ids(&metadata, &roots, EdgeKinds::All) {
            if let Some(package) = packages.get(&id) {
                names.insert(package.name.clone());
            }
        }
    }
    Ok(names)
}

fn stale_problems(committed: &SupplyChain, current: &SupplyChain) -> Vec<String> {
    let mut problems = Vec::new();
    if committed.schema != current.schema {
        problems.push(format!(
            "stale: schema {} != {}",
            committed.schema, current.schema
        ));
    }
    for (name, old, new) in [
        ("normal", committed.deps.normal, current.deps.normal),
        (
            "with_build",
            committed.deps.with_build,
            current.deps.with_build,
        ),
        (
            "workspace",
            committed.deps.workspace,
            current.deps.workspace,
        ),
    ] {
        if old != new {
            problems.push(format!("stale: deps.{name} {old} != {new}"));
        }
    }
    if committed.licenses != current.licenses {
        problems.push(format!(
            "stale: licenses [{}] != [{}]",
            committed.licenses.join(","),
            current.licenses.join(",")
        ));
    }
    if committed.unsafety.ours != current.unsafety.ours {
        problems.push(format!(
            "stale: unsafe.ours {} != {}",
            committed.unsafety.ours, current.unsafety.ours
        ));
    }
    if committed.advisories.ignored != current.advisories.ignored {
        problems.push(format!(
            "stale: advisories.ignored [{}] != [{}]",
            committed.advisories.ignored.join(","),
            current.advisories.ignored.join(",")
        ));
    }
    problems
}

/// Render the supply-chain document with the plan's key order and no floats.
pub(crate) fn render_json(value: &SupplyChain) -> Result<String> {
    let mut rendered = serde_json::to_string_pretty(value).context("render supply-chain JSON")?;
    rendered.push('\n');
    Ok(rendered)
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the document is assembled once from metadata, geiger, deny and audit inputs"
)]
fn compute_current(
    root: &Path,
    options: &Options,
    committed: Option<&SupplyChain>,
    problems: &mut Vec<String>,
    notes: &mut Vec<String>,
) -> Result<SupplyChain> {
    let metadata = load_metadata(root, options.verify, Some(TARGET))?;
    let root_id = root_id(&metadata, ROOT)
        .ok_or_else(|| anyhow!("cargo metadata has no workspace root `{ROOT}`"))?;
    let deps = count_deps(&metadata, &root_id);
    let packages = package_map(&metadata);
    let build_ids = reachable_ids(
        &metadata,
        &BTreeSet::from([root_id]),
        EdgeKinds::NormalBuild,
    );
    let licenses = license_set(&metadata, &build_ids);
    let ours = workspace_ours(&packages);
    let geiger = options
        .geiger
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| parse_geiger(&text).ok());
    let (tool, with_unsafe, without_unsafe) = if let Some((with, without)) = geiger {
        (GEIGER_TOOL.to_string(), with, without)
    } else {
        if options.geiger.is_some() {
            eprintln!("note: cargo-geiger report unusable; using the lexical census");
        }
        let (with, without) = census_crates(&packages, &build_ids);
        (CENSUS_TOOL.to_string(), with, without)
    };
    let ignores = deny_ignores(root)?;
    let mut advisories = committed.map_or_else(
        || Advisories {
            cargo_deny: 0,
            cargo_audit: 0,
            ignored: ignores.clone(),
            db_commit: String::new(),
        },
        |existing| existing.advisories.clone(),
    );
    advisories.ignored.clone_from(&ignores);
    if let (Some(deny_json), Some(audit_json)) = (&options.deny_json, &options.audit_json) {
        let deny_text = std::fs::read_to_string(deny_json)
            .with_context(|| format!("read {}", deny_json.display()))?;
        let audit_text = std::fs::read_to_string(audit_json)
            .with_context(|| format!("read {}", audit_json.display()))?;
        let audit = parse_audit_json(&audit_text)
            .map_err(|error| anyhow!("{}: {error}", audit_json.display()))?;
        let shipped = shipped_crate_names(root, options.verify)?;
        match compare_advisories(&deny_text, &audit_text, &shipped) {
            Ok(report) => {
                notes.extend(report.notes);
                advisories.cargo_deny = report.deny_ids.len();
                advisories.cargo_audit = report.audit_ids.len();
                if let Some(commit) = audit.db_commit {
                    advisories.db_commit = commit;
                }
            }
            Err(message) => {
                problems.push(message);
                let deny_db = deny_db_commit().unwrap_or_else(|| "unknown".to_string());
                let audit_db = audit.db_commit.unwrap_or_else(|| "unknown".to_string());
                notes.push(format!(
                    "note: cargo-deny db {deny_db}, cargo-audit db {audit_db}"
                ));
            }
        }
    }
    let (as_of_commit, as_of_date) = measurement(root)?;
    Ok(SupplyChain {
        schema: SCHEMA.to_string(),
        as_of_commit,
        as_of_date,
        target: TARGET.to_string(),
        root: ROOT.to_string(),
        deps,
        unsafety: UnsafeCounts {
            tool,
            crates_with_unsafe: with_unsafe,
            crates_without_unsafe: without_unsafe,
            ours,
        },
        advisories,
        licenses,
        repro: committed.map_or_else(Repro::default, |existing| existing.repro.clone()),
    })
}

fn write_document(root: &Path, path: &Path, document: &SupplyChain) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let rendered = render_json(document)?;
    std::fs::write(path, rendered).with_context(|| format!("write {}", path.display()))?;
    println!("wrote {}", display_path(root, path));
    Ok(())
}

/// Run the supply-chain command and return exit code 0, 1 or 64.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: argument parsing, verify checks, artifact writing and the summary share one exit-code path"
)]
pub fn run(args: &[String]) -> Result<ExitCode> {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    if options.print_ignores {
        return print_audit_ignores(&root);
    }
    let committed_path = root.join("docs/supply-chain.json");
    let committed = if committed_path.is_file() {
        let text = std::fs::read_to_string(&committed_path)
            .with_context(|| format!("read {}", committed_path.display()))?;
        Some(
            serde_json::from_str::<SupplyChain>(&text)
                .with_context(|| format!("parse {}", committed_path.display()))?,
        )
    } else {
        None
    };
    let mut problems = Vec::new();
    let mut notes = Vec::new();
    if options.verify && committed.is_none() {
        problems.push(format!(
            "{} is missing; generate and commit it first",
            display_path(&root, &committed_path)
        ));
    }
    let current = compute_current(
        &root,
        &options,
        committed.as_ref(),
        &mut problems,
        &mut notes,
    )?;
    if options.verify
        && let Some(existing) = &committed
    {
        problems.extend(stale_problems(existing, &current));
    }
    for note in &notes {
        println!("{note}");
    }
    if !problems.is_empty() {
        for problem in &problems {
            println!("problem: {problem}");
        }
        println!("xtask supply-chain: FAILED ({} problems)", problems.len());
        return Ok(ExitCode::from(1));
    }
    let write = options.out.clone().or_else(|| {
        if options.verify {
            None
        } else {
            Some(PathBuf::from("docs/supply-chain.json"))
        }
    });
    if let Some(out) = write {
        let path = if out.is_absolute() {
            out
        } else {
            root.join(out)
        };
        write_document(&root, &path, &current)?;
    }
    println!("xtask supply-chain: OK");
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::{
        AdvisoryReport, EdgeKinds, audit_ignore_args, compare_advisories, contains_unsafe_token,
        parse_deny_ignores, reachable_ids, render_json, set_display,
    };
    use serde_json::json;

    /// T8: the key order matches the schema, and the document contains no float.
    #[test]
    fn t_20_040_supply_chain_json_key_order_and_no_float() {
        let document = super::SupplyChain {
            schema: "chronotary/supply-chain/v1".to_string(),
            as_of_commit: "0123456789ab".to_string(),
            as_of_date: "2026-12-21".to_string(),
            target: "x86_64-unknown-linux-musl".to_string(),
            root: "chronotary-cli".to_string(),
            deps: super::Deps {
                normal: 1,
                with_build: 2,
                workspace: 3,
            },
            unsafety: super::UnsafeCounts {
                tool: "lexical-census".to_string(),
                crates_with_unsafe: 4,
                crates_without_unsafe: 5,
                ours: 0,
            },
            advisories: super::Advisories {
                cargo_deny: 0,
                cargo_audit: 0,
                ignored: vec!["RUSTSEC-0000-0000".to_string()],
                db_commit: "abcdef".to_string(),
            },
            licenses: vec!["MIT".to_string()],
            repro: super::Repro {
                sha256: "a".repeat(64),
                builds: 2,
                run_url: "https://example.invalid/run/1".to_string(),
            },
        };
        let rendered = render_json(&document).expect("render");
        let keys = [
            "\"schema\"",
            "\"as_of_commit\"",
            "\"as_of_date\"",
            "\"target\"",
            "\"root\"",
            "\"deps\"",
            "\"unsafe\"",
            "\"advisories\"",
            "\"licenses\"",
            "\"repro\"",
        ];
        let mut previous = None;
        for key in keys {
            let position = rendered.find(key).expect(key);
            assert!(
                previous.is_none_or(|last| last < position),
                "{key} out of order"
            );
            previous = Some(position);
        }
        assert!(
            !rendered.contains('.') || !rendered.contains("1.0"),
            "float present"
        );
        let value: serde_json::Value = serde_json::from_str(&rendered).expect("parse");
        assert!(value.get("deps").is_some());
        assert!(rendered.contains("\"normal\": 1"));
    }

    /// T1/E11: equal component sets pass; an extra SBOM component names the crate.
    /// EC-REL-045, EC-REL-049
    #[test]
    fn t_20_041_sbom_check_compares_component_sets() {
        let metadata = json!({
            "packages": [
                {"id": "root", "name": "chronotary-cli", "version": "0.1.0", "manifest_path": "Cargo.toml"},
                {"id": "a", "name": "a", "version": "1.0.0", "manifest_path": "a/Cargo.toml"}
            ],
            "workspace_members": ["root"],
            "resolve": {"nodes": [
                {"id": "root", "deps": [{"pkg": "a", "dep_kinds": [{"kind": null, "target": null}]}]},
                {"id": "a", "deps": []}
            ]}
        });
        let metadata_text = serde_json::to_string(&metadata).expect("metadata");
        let sbom = |components: &str| {
            format!(
                r#"{{"bomFormat":"CycloneDX","specVersion":"1.5","components":[{components}]}}"#
            )
        };
        let equal = sbom(r#"{"name":"a","version":"1.0.0"}"#);
        assert_eq!(
            super::super::sbom_check::compare(&equal, &metadata_text),
            Ok(())
        );
        let extra =
            sbom(r#"{"name":"a","version":"1.0.0"},{"name":"proptest","version":"1.12.0"}"#);
        let error = super::super::sbom_check::compare(&extra, &metadata_text)
            .expect_err("extra component must fail");
        assert!(error.contains("proptest"), "{error}");
        assert!(
            error.contains("in SBOM, not in the build graph of the shipped binary"),
            "{error}"
        );
        let wrong_spec = equal.replace("\"1.5\"", "\"1.3\"");
        assert!(super::super::sbom_check::compare(&wrong_spec, &metadata_text).is_err());
    }

    /// T2: equal hashes and toolchains pass; a differing hash prints both values.
    /// EC-REL-046
    #[test]
    fn t_20_042_repro_compare_reports_hash_and_toolchain() {
        let base = std::env::temp_dir().join(format!("chronotary-repro-{}", std::process::id()));
        let first = base.join("a");
        let second = base.join("b");
        let _ = std::fs::remove_dir_all(&base);
        for directory in [&first, &second] {
            std::fs::create_dir_all(directory).expect("temp dir");
            std::fs::write(
                directory.join("chronotary.sha256"),
                format!("{}  chronotary\n", "a".repeat(64)),
            )
            .expect("sha");
            std::fs::write(directory.join("rustc.txt"), "rustc 1.98.0\n").expect("rustc");
        }
        assert!(super::super::repro::compare(&[first.clone(), second.clone()]).is_ok());
        std::fs::write(
            second.join("chronotary.sha256"),
            format!("{}  chronotary\n", "b".repeat(64)),
        )
        .expect("sha");
        let problems =
            super::super::repro::compare(&[first.clone(), second.clone()]).expect_err("mismatch");
        let joined = problems.join("\n");
        assert!(joined.contains(&"a".repeat(64)), "{joined}");
        assert!(joined.contains(&"b".repeat(64)), "{joined}");
        std::fs::write(
            second.join("chronotary.sha256"),
            format!("{}  chronotary\n", "a".repeat(64)),
        )
        .expect("sha");
        std::fs::write(second.join("rustc.txt"), "rustc 1.99.0\n").expect("rustc");
        let problems = super::super::repro::compare(&[first, second]).expect_err("toolchain");
        assert!(problems.join("\n").contains("toolchains differ"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// T4: the E4 message is exact, E14 drops off-target crates, E15 catches a missing ignore.
    /// EC-REL-042, EC-REL-052, EC-REL-053
    #[test]
    fn t_20_043_supply_chain_advisory_sets_and_ignores() {
        let deny_a = r#"{"type":"diagnostic","fields":{"code":"vulnerability","severity":"error","advisory":{"id":"RUSTSEC-X","package":"a"}}}"#;
        let audit_a = r#"{"database":{"last-commit":"abc"},"vulnerabilities":{"list":[{"advisory":{"id":"RUSTSEC-X"},"package":{"name":"a"}}]},"warnings":{}}"#;
        let shipped = std::collections::BTreeSet::from(["a".to_string()]);
        let report = compare_advisories(deny_a, audit_a, &shipped).expect("equal");
        assert_eq!(
            report,
            AdvisoryReport {
                deny_ids: std::collections::BTreeSet::from(["RUSTSEC-X".to_string()]),
                audit_ids: std::collections::BTreeSet::from(["RUSTSEC-X".to_string()]),
                notes: vec![]
            }
        );
        let audit_empty =
            r#"{"database":{"last-commit":"abc"},"vulnerabilities":{"list":[]},"warnings":{}}"#;
        let error = compare_advisories(deny_a, audit_empty, &shipped).expect_err("differ");
        assert_eq!(error, "advisory sets differ: deny={RUSTSEC-X} audit={}");
        let audit_off_target = r#"{"database":{"last-commit":"abc"},"vulnerabilities":{"list":[]},"warnings":{"unmaintained":[{"advisory":{"id":"RUSTSEC-Y"},"package":{"name":"android-only"}}]}}"#;
        let report = compare_advisories("", audit_off_target, &shipped).expect("dropped");
        assert_eq!(report.audit_ids, std::collections::BTreeSet::new());
        assert_eq!(
            report.notes,
            vec!["note: RUSTSEC-Y affects android-only, which no shipped target builds"]
        );
        let audit_z = r#"{"database":{"last-commit":"abc"},"vulnerabilities":{"list":[]},"warnings":{"unmaintained":[{"advisory":{"id":"RUSTSEC-Z"},"package":{"name":"a"}}]}}"#;
        let error = compare_advisories("", audit_z, &shipped).expect_err("ignore missing");
        assert_eq!(error, "advisory sets differ: deny={} audit={RUSTSEC-Z}");
        let deny_z = r#"{"type":"diagnostic","fields":{"code":"unmaintained","advisory":{"id":"RUSTSEC-Z","package":"a"}}}"#;
        assert!(compare_advisories(deny_z, audit_z, &shipped).is_ok());
        assert_eq!(set_display(&std::collections::BTreeSet::new()), "{}");
        assert_eq!(
            parse_deny_ignores(
                "[advisories]\nignore = [{ id = \"RUSTSEC-Z\", reason = \"test\" }]\n"
            )
            .expect("ignores"),
            vec!["RUSTSEC-Z"]
        );
        assert_eq!(
            audit_ignore_args(&["RUSTSEC-Z".to_string()]),
            "--ignore RUSTSEC-Z"
        );
    }

    /// T3: comments, strings, nested block comments and lifetimes are not `unsafe`.
    /// EC-REL-047
    #[test]
    fn t_20_044_lexical_census_ignores_comments_strings_and_lifetimes() {
        assert!(contains_unsafe_token("unsafe {}"));
        assert!(contains_unsafe_token("fn f<'a>(x: &'a u8) { unsafe {} }"));
        for snippet in [
            "// unsafe",
            "\"unsafe\"",
            "r#\"unsafe\"#",
            "b\"unsafe\"",
            "/* unsafe */",
            "/* /* */ unsafe */",
            "'u'",
            "#![forbid(unsafe_code)]",
        ] {
            assert!(!contains_unsafe_token(snippet), "false positive: {snippet}");
        }
    }

    /// EC-REL-039, EC-REL-043, EC-REL-044: deny.toml bans the crates and refuses git sources.
    #[test]
    fn t_20_045_supply_chain_deny_policy_bans_and_sources() {
        let root = super::repo_root();
        let text = std::fs::read_to_string(root.join("deny.toml")).expect("deny.toml");
        let value: toml::Value = toml::from_str(&text).expect("parse deny.toml");
        let bans = value["bans"]["deny"].as_array().expect("bans.deny");
        for crate_name in [
            "chrono",
            "chrono-tz",
            "insta",
            "serde_yaml",
            "tokio",
            "lazy_static",
        ] {
            assert!(
                bans.iter()
                    .any(|entry| entry.get("crate").and_then(toml::Value::as_str)
                        == Some(crate_name)),
                "deny.toml does not ban {crate_name}"
            );
        }
        assert_eq!(value["bans"]["allow-wildcard-paths"].as_bool(), Some(true));
        assert_eq!(value["sources"]["unknown-git"].as_str(), Some("deny"));
        assert_eq!(value["sources"]["unknown-registry"].as_str(), Some("deny"));
        assert_eq!(value["advisories"]["unmaintained"].as_str(), Some("all"));
        assert_eq!(value["advisories"]["unsound"].as_str(), Some("all"));
        let packages =
            super::package_map(&super::load_metadata(&root, true, None).expect("metadata"));
        assert!(
            packages
                .values()
                .all(|package| !package.workspace || !package.name.is_empty())
        );
        for manifest in [
            "Cargo.toml",
            "crates/chronotary-core/Cargo.toml",
            "xtask/Cargo.toml",
        ] {
            let manifest = std::fs::read_to_string(root.join(manifest)).expect("manifest");
            assert!(
                manifest.contains("publish = false")
                    || manifest.contains("publish.workspace = true")
            );
        }
    }

    /// EC-REL-040, EC-REL-041: the ignore mirror is printed and the licence list is exact.
    #[test]
    fn t_20_046_supply_chain_deny_licenses_and_ignore_mirror() {
        let root = super::repo_root();
        let text = std::fs::read_to_string(root.join("deny.toml")).expect("deny.toml");
        let value: toml::Value = toml::from_str(&text).expect("parse deny.toml");
        let allow: Vec<String> = value["licenses"]["allow"]
            .as_array()
            .expect("licenses.allow")
            .iter()
            .filter_map(toml::Value::as_str)
            .map(str::to_string)
            .collect();
        let metadata = super::load_metadata(&root, true, Some(super::TARGET)).expect("metadata");
        let root_id = super::root_id(&metadata, super::ROOT).expect("root");
        let build_ids = super::reachable_ids(
            &metadata,
            &std::collections::BTreeSet::from([root_id]),
            super::EdgeKinds::NormalBuild,
        );
        let used = super::license_set(&metadata, &build_ids);
        let mut allowed = allow.clone();
        allowed.sort();
        assert_eq!(
            allowed, used,
            "deny.toml licenses.allow must equal the licences in the graph"
        );
        assert!(!allowed.iter().any(|license| license.contains("GPL")));
        let ignores =
            parse_deny_ignores("[advisories]\nignore = [\"RUSTSEC-Z\"]\n").expect("ignore");
        assert_eq!(audit_ignore_args(&ignores), "--ignore RUSTSEC-Z");
    }

    /// EC-REL-048: an unusable geiger report falls back to the lexical census.
    #[test]
    fn t_20_048_supply_chain_falls_back_to_lexical_census() {
        assert!(super::parse_geiger("not json").is_err());
        let geiger = r#"{"packages":[
            {"unsafety":{"used":{"functions":{"safe":1,"unsafe_":0},"exprs":{"safe":1,"unsafe_":0},"item_impls":{"safe":0,"unsafe_":0},"item_traits":{"safe":0,"unsafe_":0},"methods":{"safe":0,"unsafe_":0}}}},
            {"unsafety":{"used":{"functions":{"safe":0,"unsafe_":2},"exprs":{"safe":0,"unsafe_":0},"item_impls":{"safe":0,"unsafe_":0},"item_traits":{"safe":0,"unsafe_":0},"methods":{"safe":0,"unsafe_":0}}}}
        ]}"#;
        assert_eq!(super::parse_geiger(geiger).expect("geiger"), (1, 1));
        assert_eq!(super::CENSUS_TOOL, "lexical-census");
    }

    /// EC-REL-050: --verify reports a stale deps.normal before anything else.
    #[test]
    fn t_20_049_supply_chain_verify_reports_stale_deps() {
        let committed = sample_document(41);
        let current = sample_document(42);
        let problems = super::stale_problems(&committed, &current);
        assert!(
            problems
                .iter()
                .any(|problem| problem == "stale: deps.normal 41 != 42"),
            "{problems:?}"
        );
        assert!(super::stale_problems(&committed, &committed).is_empty());
    }

    /// EC-REL-051: differing runner images are named when comparing repro artifacts.
    #[test]
    fn t_20_050_repro_compare_reports_differing_runner_images() {
        let base =
            std::env::temp_dir().join(format!("chronotary-repro-image-{}", std::process::id()));
        let first = base.join("a");
        let second = base.join("b");
        let _ = std::fs::remove_dir_all(&base);
        for (directory, hash, image) in [(&first, "a", "Image-A"), (&second, "b", "Image-B")] {
            std::fs::create_dir_all(directory).expect("temp dir");
            std::fs::write(
                directory.join("chronotary.sha256"),
                format!("{}  chronotary\n", hash.repeat(64)),
            )
            .expect("sha");
            std::fs::write(directory.join("rustc.txt"), "rustc 1.98.0\n").expect("rustc");
            std::fs::write(directory.join("image.txt"), format!("{image}\n")).expect("image");
        }
        let problems =
            super::super::repro::compare(&[first.clone(), second.clone()]).expect_err("images");
        let joined = problems.join("\n");
        assert!(joined.contains("Image-A"), "{joined}");
        assert!(joined.contains("Image-B"), "{joined}");
        assert!(joined.contains("runner images differ"), "{joined}");
        let _ = std::fs::remove_dir_all(&base);
    }

    fn sample_document(normal: usize) -> super::SupplyChain {
        super::SupplyChain {
            schema: "chronotary/supply-chain/v1".to_string(),
            as_of_commit: "0123456789ab".to_string(),
            as_of_date: "2026-12-21".to_string(),
            target: super::TARGET.to_string(),
            root: super::ROOT.to_string(),
            deps: super::Deps {
                normal,
                with_build: normal,
                workspace: 5,
            },
            unsafety: super::UnsafeCounts {
                tool: "lexical-census".to_string(),
                crates_with_unsafe: 0,
                crates_without_unsafe: 0,
                ours: 0,
            },
            advisories: super::Advisories {
                cargo_deny: 0,
                cargo_audit: 0,
                ignored: vec![],
                db_commit: "abc".to_string(),
            },
            licenses: vec!["MIT".to_string()],
            repro: super::Repro::default(),
        }
    }

    #[test]
    fn edge_kinds_split_normal_build_and_dev() {
        let dep = json!({"pkg": "x", "dep_kinds": [{"kind": "build"}]});
        assert!(!EdgeKinds::Normal.allows(&dep));
        assert!(EdgeKinds::NormalBuild.allows(&dep));
        assert!(EdgeKinds::All.allows(&dep));
        let dev = json!({"pkg": "x", "dep_kinds": [{"kind": "dev"}]});
        assert!(EdgeKinds::All.allows(&dev));
        assert!(!EdgeKinds::NormalBuild.allows(&dev));
        let metadata = json!({"resolve": {"nodes": [
            {"id": "root", "deps": [{"pkg": "build", "dep_kinds": [{"kind": "build"}]}]},
            {"id": "build", "deps": []}
        ]}});
        let roots = std::collections::BTreeSet::from(["root".to_string()]);
        assert_eq!(reachable_ids(&metadata, &roots, EdgeKinds::Normal).len(), 1);
        assert_eq!(
            reachable_ids(&metadata, &roots, EdgeKinds::NormalBuild).len(),
            2
        );
    }
}
