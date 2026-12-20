//! `cargo xtask wasm [--site <dir>]`: build the wasm slice and the hashed site layout.

use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use walkdir::WalkDir;

use crate::check_deps::{display_path, repo_root};
use crate::web_check::CSP_CONTENT;

const USAGE: &str = "usage: cargo xtask wasm [--site <dir>]";
/// The tzdata release pinned by the workspace.
const TZDATA: &str = "2026f";

#[derive(Serialize)]
struct BuildJson {
    schema: &'static str,
    chronotary: &'static str,
    tag: String,
    commit: String,
    run_url: String,
    tzdata: &'static str,
    wasm_sha256: String,
    asset_dir: String,
    assets: BTreeMap<String, String>,
    built_at: String,
}

/// Builds the wasm slice and writes the hashed site layout.
pub fn run(args: &[String]) -> ExitCode {
    let mut site = PathBuf::from("out/site");
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--site" => {
                index += 1;
                let Some(value) = args.get(index) else {
                    eprintln!("{USAGE}");
                    return ExitCode::from(64);
                };
                site = PathBuf::from(value);
            }
            other => {
                eprintln!("unknown argument: {other}\n{USAGE}");
                return ExitCode::from(64);
            }
        }
        index += 1;
    }
    let root = repo_root();
    let site_dir = if site.is_absolute() {
        site
    } else {
        root.join(site)
    };
    match build(&root, &site_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask wasm: FAILED: {error:#}");
            ExitCode::from(1)
        }
    }
}

fn build(root: &Path, site_dir: &Path) -> Result<()> {
    check_lockstep(root)?;
    let commit = git(root, &["rev-parse", "HEAD"])?;
    let built_at = git(root, &["show", "-s", "--format=%cI", "HEAD"])?;
    let target_dir = target_dir(root);
    let stage = root.join("out").join("wasm-stage");
    reset_dir(&stage)?;
    build_wasm(root, &commit)?;
    bindgen(root, &target_dir, &stage)?;
    copy_web_assets(root, &stage)?;
    let assets = hash_assets(&stage)?;
    let asset_hash = compute_asset_hash(&assets);
    let asset_dir = format!("b/{asset_hash}");
    let wasm_rel = "chronotary_wasm_bg.wasm";
    let wasm_sha256 = assets
        .get(wasm_rel)
        .cloned()
        .ok_or_else(|| anyhow!("wasm-bindgen did not produce {wasm_rel}"))?;
    if root.starts_with(site_dir) {
        bail!("refusing to use the repository root as the site directory");
    }
    reset_dir(site_dir)?;
    let mut site_assets = BTreeMap::new();
    for (rel, hash) in &assets {
        let from = stage.join(rel);
        let to = site_dir.join(&asset_dir).join(rel);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create {}", display_path(site_dir, parent)))?;
        }
        fs::copy(&from, &to)
            .with_context(|| format!("copy {} to {}", from.display(), to.display()))?;
        site_assets.insert(format!("{asset_dir}/{rel}"), hash.clone());
    }
    copy_root_file(root, site_dir, "index.html")?;
    copy_root_file(root, site_dir, "verify.html")?;
    copy_root_file(root, site_dir, "boot.js")?;
    fs::write(site_dir.join("_headers"), headers_text()).context("write the site _headers file")?;
    let build = BuildJson {
        schema: "chronotary/build/v1",
        chronotary: chronotary_core::VERSION,
        tag: std::env::var("CHRONOTARY_TAG").unwrap_or_default(),
        commit,
        run_url: std::env::var("CHRONOTARY_RUN_URL").unwrap_or_default(),
        tzdata: TZDATA,
        wasm_sha256,
        asset_dir,
        assets: site_assets,
        built_at,
    };
    let text = serde_json::to_string(&build).context("encode build.json")?;
    fs::write(site_dir.join("build.json"), format!("{text}\n")).context("write build.json")?;
    fs::remove_dir_all(&stage).context("remove the wasm stage directory")?;
    println!(
        "xtask wasm: OK (asset_dir {}, wasm {}, commit {})",
        build.asset_dir, build.wasm_sha256, build.commit
    );
    Ok(())
}

fn reset_dir(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_dir_all(path)
            .with_context(|| format!("remove {}", display_path(&repo_root(), path)))?;
    }
    fs::create_dir_all(path)
        .with_context(|| format!("create {}", display_path(&repo_root(), path)))?;
    Ok(())
}

fn copy_root_file(root: &Path, site_dir: &Path, name: &str) -> Result<()> {
    let from = root.join("web").join(name);
    let to = site_dir.join(name);
    fs::copy(&from, &to).with_context(|| format!("copy web/{name}"))?;
    Ok(())
}

fn copy_web_assets(root: &Path, stage: &Path) -> Result<()> {
    for name in ["app.js", "timeline.js", "tape.js", "verify.js", "style.css"] {
        let from = root.join("web").join(name);
        if !from.is_file() {
            bail!("missing required web asset: web/{name}");
        }
        fs::copy(&from, stage.join(name)).with_context(|| format!("copy web/{name}"))?;
    }
    Ok(())
}

fn build_wasm(root: &Path, commit: &str) -> Result<()> {
    let status = Command::new("cargo")
        .args([
            "build",
            "-p",
            "chronotary-wasm",
            "--target",
            "wasm32-unknown-unknown",
            "--profile",
            "wasm",
        ])
        .current_dir(root)
        .env("CHRONOTARY_COMMIT", commit)
        .status()
        .context("run cargo build for chronotary-wasm")?;
    if !status.success() {
        bail!(
            "cargo build -p chronotary-wasm --target wasm32-unknown-unknown --profile wasm failed"
        );
    }
    Ok(())
}

fn bindgen(root: &Path, target_dir: &Path, stage: &Path) -> Result<()> {
    let wasm = target_dir
        .join("wasm32-unknown-unknown")
        .join("wasm")
        .join("chronotary_wasm.wasm");
    let status = Command::new("wasm-bindgen")
        .args(["--target", "web", "--no-typescript", "--out-dir"])
        .arg(stage)
        .arg(&wasm)
        .current_dir(root)
        .status()
        .context("run wasm-bindgen (install wasm-bindgen-cli --version 0.2.130)")?;
    if !status.success() {
        bail!("wasm-bindgen failed for {}", wasm.display());
    }
    Ok(())
}

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) => PathBuf::from(value),
        None => root.join("target"),
    }
}

fn check_lockstep(root: &Path) -> Result<()> {
    let lock_version = lock_wasm_bindgen_version(root)?;
    let output = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .context("run wasm-bindgen --version (install wasm-bindgen-cli --version 0.2.130)")?;
    if !output.status.success() {
        bail!("wasm-bindgen --version failed");
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let cli_version = text.split_whitespace().last().unwrap_or("");
    if let Some(problem) = lockstep_problem(&lock_version, cli_version) {
        return Err(anyhow!(problem));
    }
    Ok(())
}

fn lock_wasm_bindgen_version(root: &Path) -> Result<String> {
    let path = root.join("Cargo.lock");
    let text = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    let lock: toml::Value = toml::from_str(&text).context("parse Cargo.lock")?;
    let packages = lock
        .get("package")
        .and_then(toml::Value::as_array)
        .context("Cargo.lock has no package array")?;
    packages
        .iter()
        .find(|package| package.get("name").and_then(toml::Value::as_str) == Some("wasm-bindgen"))
        .and_then(|package| package.get("version").and_then(toml::Value::as_str))
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Cargo.lock has no wasm-bindgen package"))
}

fn lockstep_problem(lock_version: &str, cli_version: &str) -> Option<String> {
    if lock_version == cli_version {
        None
    } else {
        Some(format!(
            "wasm-bindgen CLI {cli_version} does not match Cargo.lock {lock_version}; install wasm-bindgen-cli --locked --version {lock_version}"
        ))
    }
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .context("run git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn hash_assets(stage: &Path) -> Result<BTreeMap<String, String>> {
    let mut assets = BTreeMap::new();
    for entry in WalkDir::new(stage).follow_links(false).sort_by_file_name() {
        let entry = entry.with_context(|| format!("walk {}", stage.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = path
            .strip_prefix(stage)
            .with_context(|| format!("relative path of {}", path.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
        assets.insert(rel, sha256_hex(&bytes));
    }
    if assets.is_empty() {
        bail!("no assets were produced in {}", stage.display());
    }
    Ok(assets)
}

fn compute_asset_hash(assets: &BTreeMap<String, String>) -> String {
    let mut text = String::new();
    for (path, hash) in assets {
        text.push_str(hash);
        text.push_str("  ");
        text.push_str(path);
        text.push('\n');
    }
    sha256_hex(text.as_bytes()).chars().take(16).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn headers_text() -> String {
    format!(
        "/*\n  Content-Security-Policy: {CSP_CONTENT}; frame-ancestors 'none'\n  X-Content-Type-Options: nosniff\n  Referrer-Policy: no-referrer\n  Permissions-Policy: camera=(), microphone=(), geolocation=()\n"
    )
}

#[cfg(test)]
mod tests {
    use super::lockstep_problem;

    /// A wasm-bindgen CLI version that differs from the lockfile must be refused.
    #[test]
    fn t_19_001_wasm_bindgen_cli_version_must_match_the_lockfile() {
        assert!(lockstep_problem("0.2.130", "0.2.130").is_none());
        let problem = lockstep_problem("0.2.130", "0.2.129").expect("a mismatch must fail");
        assert!(problem.contains("0.2.129"));
        assert!(problem.contains("0.2.130"));
        assert!(problem.contains("wasm-bindgen-cli"));
    }
}
