//! `cargo xtask check-deps`: dependency layers, banned crates and lockstep pins.

use anyhow::{Context, Result, anyhow};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The repository root that contains this xtask crate.
pub(crate) fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// A root-relative path with forward slashes for messages.
pub(crate) fn display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn load_metadata(root: &Path) -> Result<Value> {
    let output = Command::new("cargo")
        .args(["metadata", "--format-version", "1"])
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

fn workspace_names(metadata: &Value) -> Result<BTreeMap<String, String>> {
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .context("metadata packages")?;
    let members = metadata
        .get("workspace_members")
        .and_then(Value::as_array)
        .context("metadata workspace_members")?;
    let member_ids: BTreeSet<&str> = members.iter().filter_map(Value::as_str).collect();
    let mut names = BTreeMap::new();
    for package in packages {
        let Some(id) = package.get("id").and_then(Value::as_str) else {
            continue;
        };
        let Some(name) = package.get("name").and_then(Value::as_str) else {
            continue;
        };
        if member_ids.contains(id) {
            names.insert(name.to_string(), id.to_string());
        }
    }
    Ok(names)
}

fn allowed_normal(name: &str) -> Option<&'static [&'static str]> {
    match name {
        "chronotary-core" | "chronotary-oracle" => Some(&[]),
        "chronotary-engine" => Some(&["chronotary-core", "chronotary-oracle"]),
        "chronotary-scan" => Some(&["chronotary-core"]),
        "chronotary-cli" => Some(&[
            "chronotary-core",
            "chronotary-scan",
            "chronotary-oracle",
            "chronotary-engine",
        ]),
        "chronotary-wasm" => Some(&["chronotary-core", "chronotary-engine"]),
        "chronotary-verify" => Some(&["chronotary-oracle"]),
        "chronotary-lsp" => Some(&["chronotary-core", "chronotary-scan"]),
        _ => None,
    }
}

fn allowed_dev(name: &str, dependency: &str) -> bool {
    // The scan crate's integration tests exercise the MOD-15 `Recheck` seam with
    // `engine::cross_parse`; its production graph still depends on core only.
    matches!(
        (name, dependency),
        ("chronotary-core" | "chronotary-scan", "chronotary-oracle")
            | ("chronotary-cli", "chronotary-wasm")
            | ("chronotary-scan", "chronotary-engine")
    )
}

fn check_layers(metadata: &Value, roots: &BTreeMap<String, String>) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(packages) = metadata.get("packages").and_then(Value::as_array) else {
        return vec!["metadata has no packages array".to_string()];
    };
    for package in packages {
        let Some(name) = package.get("name").and_then(Value::as_str) else {
            continue;
        };
        if !roots.contains_key(name) || name == "xtask" {
            continue;
        }
        let Some(dependencies) = package.get("dependencies").and_then(Value::as_array) else {
            continue;
        };
        for dependency in dependencies {
            let Some(dep_name) = dependency.get("name").and_then(Value::as_str) else {
                continue;
            };
            if !roots.contains_key(dep_name) {
                continue;
            }
            let kind = dependency
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("normal");
            let allowed = match kind {
                "dev" => allowed_dev(name, dep_name),
                "build" => false,
                _ => allowed_normal(name).is_some_and(|list| list.contains(&dep_name)),
            };
            if !allowed {
                problems.push(format!(
                    "layer: {name} may not depend on {dep_name} ({kind})"
                ));
            }
        }
    }
    problems
}

fn has_normal_kind(dependency: &Value) -> bool {
    let Some(kinds) = dependency.get("dep_kinds").and_then(Value::as_array) else {
        return false;
    };
    kinds.iter().any(|kind| match kind.get("kind") {
        None | Some(Value::Null) => true,
        Some(Value::String(kind)) => kind == "normal",
        _ => false,
    })
}

type GraphIndex<'a> = (
    BTreeMap<&'a str, &'a str>,
    BTreeMap<&'a str, &'a Value>,
    String,
);

fn graph_index<'a>(metadata: &'a Value, root_name: &str) -> Option<GraphIndex<'a>> {
    let roots = workspace_names(metadata).ok()?;
    let root_id = roots.get(root_name)?.clone();
    let nodes = metadata.get("resolve")?.get("nodes")?.as_array()?;
    let packages = metadata.get("packages")?.as_array()?;
    let mut id_to_name = BTreeMap::new();
    for package in packages {
        if let (Some(id), Some(name)) = (
            package.get("id").and_then(Value::as_str),
            package.get("name").and_then(Value::as_str),
        ) {
            id_to_name.insert(id, name);
        }
    }
    let mut node_by_id = BTreeMap::new();
    for node in nodes {
        if let Some(id) = node.get("id").and_then(Value::as_str) {
            node_by_id.insert(id, node);
        }
    }
    Some((id_to_name, node_by_id, root_id))
}

fn graph_hits(metadata: &Value, root_name: &str, banned: &[&str]) -> Vec<String> {
    let Some((id_to_name, node_by_id, root_id)) = graph_index(metadata, root_name) else {
        return Vec::new();
    };
    let mut queue: VecDeque<(&str, Vec<String>)> = VecDeque::new();
    queue.push_back((root_id.as_str(), vec![root_name.to_string()]));
    let mut visited: BTreeSet<&str> = BTreeSet::new();
    let mut problems = Vec::new();
    while let Some((id, path)) = queue.pop_front() {
        if !visited.insert(id) {
            continue;
        }
        let Some(node) = node_by_id.get(id) else {
            continue;
        };
        let Some(dependencies) = node.get("deps").and_then(Value::as_array) else {
            continue;
        };
        for dependency in dependencies {
            if !has_normal_kind(dependency) {
                continue;
            }
            let Some(package_id) = dependency.get("pkg").and_then(Value::as_str) else {
                continue;
            };
            let Some(dep_name) = id_to_name.get(package_id).copied() else {
                continue;
            };
            if banned.contains(&dep_name) {
                let mut full = path.clone();
                full.push(dep_name.to_string());
                problems.push(format!(
                    "banned crate `{dep_name}` in the normal graph of `{root_name}`: {}",
                    full.join(" -> ")
                ));
                continue;
            }
            let mut next_path = path.clone();
            next_path.push(dep_name.to_string());
            queue.push_back((package_id, next_path));
        }
    }
    problems
}

fn check_banned(metadata: &Value, roots: &BTreeMap<String, String>) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let mut oracle_problems = Vec::new();
    for root in [
        "chronotary-core",
        "chronotary-oracle",
        "chronotary-engine",
        "chronotary-scan",
        "chronotary-wasm",
        "chronotary-lsp",
        "chronotary-verify",
    ] {
        if !roots.contains_key(root) {
            continue;
        }
        let mut banned = vec!["chrono", "chrono-tz", "serde_yaml", "tokio", "insta"];
        if root == "chronotary-core" {
            banned.push("regex");
        }
        if root == "chronotary-wasm" {
            banned.push("getrandom");
        }
        let hits = graph_hits(metadata, root, &banned);
        if root == "chronotary-oracle" {
            oracle_problems.extend(hits.iter().cloned());
        }
        problems.extend(hits);
    }
    let oracle_specific = graph_hits(
        metadata,
        "chronotary-oracle",
        &["chronotary-core", "jiff", "jiff-tzdb", "croner"],
    );
    oracle_problems.extend(oracle_specific.iter().cloned());
    problems.extend(oracle_specific);
    (problems, oracle_problems)
}

fn check_tzdata(metadata: &Value) -> (Vec<String>, Option<(String, String)>) {
    let Some(packages) = metadata.get("packages").and_then(Value::as_array) else {
        return (vec!["metadata has no packages array".to_string()], None);
    };
    let versions = |name: &str| -> Vec<String> {
        packages
            .iter()
            .filter(|package| package.get("name").and_then(Value::as_str) == Some(name))
            .filter_map(|package| package.get("version").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    };
    let jiff_tzdb = versions("jiff-tzdb");
    let tzdb_data = versions("tzdb_data");
    let mut problems = Vec::new();
    if jiff_tzdb.is_empty() || jiff_tzdb.iter().any(|version| version != "1.0.0") {
        problems.push(format!(
            "tzdata lockstep: jiff-tzdb must be exactly 1.0.0, found {jiff_tzdb:?}"
        ));
    }
    if tzdb_data.is_empty() || tzdb_data.iter().any(|version| version != "0.2.6") {
        problems.push(format!(
            "tzdata lockstep: tzdb_data must be exactly 0.2.6, found {tzdb_data:?}"
        ));
    }
    if problems.is_empty() {
        (problems, Some(("1.0.0".to_string(), "0.2.6".to_string())))
    } else {
        (problems, None)
    }
}

fn unsafe_source_path(root: &Path, name: &str) -> PathBuf {
    match name {
        "chronotary-cli" => root.join("crates/chronotary-cli/src/main.rs"),
        "chronotary-lsp" => root.join("crates/chronotary-lsp/src/main.rs"),
        "chronotary-verify" => root.join("crates/chronotary-verify/src/main.rs"),
        _ => root.join("crates").join(name).join("src/lib.rs"),
    }
}

fn check_unsafe(root: &Path, roots: &BTreeMap<String, String>) -> Vec<String> {
    let mut problems = Vec::new();
    for name in [
        "chronotary-core",
        "chronotary-oracle",
        "chronotary-engine",
        "chronotary-scan",
        "chronotary-cli",
        "chronotary-lsp",
        "chronotary-verify",
    ] {
        if !roots.contains_key(name) {
            continue;
        }
        let path = unsafe_source_path(root, name);
        let Ok(text) = std::fs::read_to_string(&path) else {
            problems.push(format!(
                "forbid unsafe_code: cannot read {}",
                display_path(root, &path)
            ));
            continue;
        };
        if !text
            .lines()
            .take(20)
            .any(|line| line.trim_start().starts_with("#![forbid(unsafe_code)]"))
        {
            problems.push(format!(
                "forbid unsafe_code: {} lacks #![forbid(unsafe_code)]",
                display_path(root, &path)
            ));
        }
    }
    if roots.contains_key("chronotary-wasm") {
        let path = root.join("crates/chronotary-wasm/src/lib.rs");
        let Ok(text) = std::fs::read_to_string(&path) else {
            problems.push(format!(
                "forbid unsafe_code: cannot read {}",
                display_path(root, &path)
            ));
            return problems;
        };
        if !text
            .lines()
            .take(20)
            .any(|line| line.trim_start().starts_with("#![deny(unsafe_code)]"))
        {
            problems.push(format!(
                "forbid unsafe_code: {} lacks #![deny(unsafe_code)]",
                display_path(root, &path)
            ));
        }
    }
    problems
}

fn status(problems: &[String]) -> &'static str {
    if problems.is_empty() { "ok" } else { "FAILED" }
}

/// Runs the dependency checks and returns exit code 0 or 1.
pub fn run() -> Result<ExitCode> {
    let root = repo_root();
    let metadata = load_metadata(&root)?;
    let roots = workspace_names(&metadata)?;
    let layer_problems = check_layers(&metadata, &roots);
    let (banned_problems, oracle_problems) = check_banned(&metadata, &roots);
    let (tzdata_problems, versions) = check_tzdata(&metadata);
    let unsafe_problems = check_unsafe(&root, &roots);
    let mut oracle_all = oracle_problems.clone();
    for problem in &layer_problems {
        if problem.starts_with("layer: chronotary-oracle ") {
            oracle_all.push(problem.clone());
        }
    }
    let mut problems = Vec::new();
    problems.extend(layer_problems.iter().cloned());
    problems.extend(banned_problems.iter().cloned());
    problems.extend(oracle_problems.iter().cloned());
    problems.extend(tzdata_problems.iter().cloned());
    problems.extend(unsafe_problems.iter().cloned());
    println!("oracle independent: {}", status(&oracle_all));
    println!("dependency layers: {}", status(&layer_problems));
    println!("banned crates: {}", status(&banned_problems));
    match versions {
        Some((jiff, tzdb)) => {
            println!("tzdata lockstep: ok (jiff-tzdb {jiff}, tzdb_data {tzdb})");
        }
        None => println!("tzdata lockstep: FAILED"),
    }
    println!("forbid unsafe_code: {}", status(&unsafe_problems));
    for problem in &problems {
        println!("problem: {problem}");
    }
    if problems.is_empty() {
        println!("xtask check-deps: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("xtask check-deps: FAILED ({} problems)", problems.len());
        Ok(ExitCode::from(1))
    }
}

#[cfg(test)]
mod tests {
    use super::{allowed_dev, allowed_normal};

    /// The layer table must keep engine on core/oracle and verify on the oracle only.
    #[test]
    fn layer_table_matches_the_crate_dependency_rules() {
        assert!(allowed_normal("chronotary-verify").is_some_and(|l| l == ["chronotary-oracle"]));
        assert!(
            allowed_normal("chronotary-engine")
                .is_some_and(|l| l == ["chronotary-core", "chronotary-oracle"])
        );
        assert!(allowed_dev("chronotary-scan", "chronotary-engine"));
        assert!(allowed_dev("chronotary-scan", "chronotary-oracle"));
        assert!(!allowed_dev("chronotary-scan", "chronotary-cli"));
        assert!(
            allowed_normal("chronotary-lsp")
                .is_some_and(|l| l == ["chronotary-core", "chronotary-scan"])
        );
        assert!(!allowed_normal("chronotary-lsp").is_some_and(|l| l.contains(&"chronotary-cli")));
        assert!(
            !allowed_normal("chronotary-lsp").is_some_and(|l| l.contains(&"chronotary-oracle"))
        );
    }

    /// The verifier crate may depend on the oracle and serde only, never core or jiff.
    #[test]
    fn verify_crate_depends_only_on_the_oracle_and_serde() {
        let root = super::repo_root();
        let manifest = std::fs::read_to_string(root.join("crates/chronotary-verify/Cargo.toml"))
            .expect("verify manifest");
        assert!(manifest.contains("chronotary-oracle = { workspace = true }"));
        assert!(manifest.contains("serde             = { workspace = true }"));
        assert!(manifest.contains("serde_json        = { workspace = true }"));
        for banned in [
            "chronotary-core",
            "chronotary-engine",
            "chronotary-scan",
            "chronotary-cli",
            "jiff",
            "chrono",
            "chrono-tz",
        ] {
            assert!(
                !manifest.contains(&format!("{banned} =")),
                "verify must not depend on {banned}"
            );
        }
        let main = std::fs::read_to_string(root.join("crates/chronotary-verify/src/main.rs"))
            .expect("verify main");
        assert!(main.contains("#![forbid(unsafe_code)]"));
        assert!(!main.contains("chronotary_core"));
        assert!(!main.contains("chronotary_engine"));
    }

    /// T-11-031: the oracle crate depends on no core code and no timezone library.
    #[test]
    fn t_11_031_oracle_depends_on_no_core_or_timezone_library() {
        let root = super::repo_root();
        let manifest = std::fs::read_to_string(root.join("crates/chronotary-oracle/Cargo.toml"))
            .expect("oracle manifest");
        for banned in [
            "chronotary-core",
            "jiff",
            "chrono",
            "chrono-tz",
            "chronotary-engine",
        ] {
            assert!(
                !manifest.contains(&format!("{banned} =")),
                "oracle must not depend on {banned}"
            );
        }
        let src = root.join("crates/chronotary-oracle/src");
        let mut files = Vec::new();
        walkdir::WalkDir::new(&src)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().and_then(|e| e.to_str()) == Some("rs"))
            .for_each(|entry| files.push(entry.path().to_path_buf()));
        assert!(!files.is_empty());
        for file in files {
            let text = std::fs::read_to_string(&file).expect("oracle source");
            assert!(
                !text.contains("chronotary_core"),
                "oracle source {} mentions core",
                file.display()
            );
        }
    }
}
