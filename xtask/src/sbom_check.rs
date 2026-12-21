//! `cargo xtask sbom-check FILE`: the SBOM component set must equal the build
//! graph of the shipped Linux binary, not a subset and not a superset.

use crate::check_deps::repo_root;
use crate::supply_chain::{self, EdgeKinds};
use anyhow::{Context, Result};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: cargo xtask sbom-check FILE";
const TARGET: &str = "x86_64-unknown-linux-musl";
const ROOT: &str = "chronotary-cli";

fn components(
    sbom: &Value,
    root: Option<(&str, &str)>,
) -> Result<BTreeSet<(String, String)>, String> {
    if sbom.get("bomFormat").and_then(Value::as_str) != Some("CycloneDX") {
        return Err("SBOM bomFormat is not CycloneDX".to_string());
    }
    if sbom.get("specVersion").and_then(Value::as_str) != Some("1.5") {
        return Err(format!(
            "SBOM specVersion is {:?}, expected 1.5",
            sbom.get("specVersion").and_then(Value::as_str)
        ));
    }
    let entries = sbom
        .get("components")
        .and_then(Value::as_array)
        .ok_or_else(|| "SBOM has no components array".to_string())?;
    let mut set = BTreeSet::new();
    for entry in entries {
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "SBOM component without a name".to_string())?;
        let version = entry
            .get("version")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("SBOM component `{name}` has no version"))?;
        if root == Some((name, version)) {
            continue;
        }
        set.insert((name.to_string(), version.to_string()));
    }
    Ok(set)
}

/// Compare the SBOM's `(name, version)` set with the normal+build walk from the CLI.
///
/// The edge kinds are the measured cargo-cyclonedx 0.5.10 result: normal plus build
/// edges for `x86_64-unknown-linux-musl`, with the workspace crates included and the
/// root package excluded. Dev-dependencies are never part of the set.
pub(crate) fn compare(sbom_json: &str, metadata_json: &str) -> Result<(), String> {
    let sbom: Value =
        serde_json::from_str(sbom_json).map_err(|error| format!("SBOM JSON: {error}"))?;
    let metadata: Value =
        serde_json::from_str(metadata_json).map_err(|error| format!("metadata JSON: {error}"))?;
    let packages = supply_chain::package_map(&metadata);
    let root_id = supply_chain::root_id(&metadata, ROOT)
        .ok_or_else(|| format!("metadata has no workspace package `{ROOT}`"))?;
    let root = packages
        .get(&root_id)
        .map(|package| (package.name.as_str(), package.version.as_str()));
    let reachable = supply_chain::reachable_ids(
        &metadata,
        &BTreeSet::from([root_id.clone()]),
        EdgeKinds::NormalBuild,
    );
    let expected: BTreeSet<(String, String)> = reachable
        .iter()
        .filter(|id| **id != root_id)
        .filter_map(|id| packages.get(id))
        .map(|package| (package.name.clone(), package.version.clone()))
        .collect();
    let actual = components(&sbom, root)?;
    let mut problems = Vec::new();
    for (name, version) in actual.difference(&expected) {
        problems.push(format!(
            "{name} {version}: in SBOM, not in the build graph of the shipped binary"
        ));
    }
    for (name, version) in expected.difference(&actual) {
        problems.push(format!(
            "{name} {version}: in the build graph of the shipped binary, not in the SBOM"
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("\n"))
    }
}

fn parse_file(args: &[String]) -> std::result::Result<&Path, String> {
    match args {
        [file] => Ok(Path::new(file)),
        _ => Err(USAGE.to_string()),
    }
}

/// Run the SBOM check and return exit code 0, 1 or 64.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let path = match parse_file(args) {
        Ok(path) => path,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    let sbom = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let metadata = supply_chain::load_metadata(&root, false, Some(TARGET))?;
    let metadata = serde_json::to_string(&metadata).context("serialize cargo metadata")?;
    match compare(&sbom, &metadata) {
        Ok(()) => {
            println!("xtask sbom-check: OK");
            Ok(ExitCode::SUCCESS)
        }
        Err(message) => {
            for problem in message.lines() {
                println!("problem: {problem}");
            }
            println!(
                "xtask sbom-check: FAILED ({} problems)",
                message.lines().filter(|line| !line.is_empty()).count()
            );
            Ok(ExitCode::from(1))
        }
    }
}
