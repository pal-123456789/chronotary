//! `cargo xtask web-check <site dir>`: refuse a site that breaks the deployment contract.

use anyhow::{Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use walkdir::WalkDir;

use crate::check_deps::{display_path, repo_root};

/// The binding CSP content value.
pub(crate) const CSP_CONTENT: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'";
/// The binding CSP meta tag.
pub(crate) const CSP_META: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'\">";
/// The referrer meta tag every page must carry.
pub(crate) const REFERRER_META: &str = "<meta name=\"referrer\" content=\"no-referrer\">";
/// The stale-page guard text that boot.js must contain.
pub(crate) const GUARD_TEXT: &str = "This page was updated while open; reload";
/// The unsupported-browser message that boot.js must contain.
pub(crate) const BROWSER_TEXT: &str =
    "This browser cannot run the playground; use the release binaries";
/// The internal-error guard text that app.js must contain.
pub(crate) const INTERNAL_GUARD_TEXT: &str = "internal error (E901); reload the page";
/// The demo clock that every example carries.
const DEMO_NOW_LITERAL: &str = "nowMs: 1797616800000";
/// The number of binding playground examples.
const EXAMPLE_COUNT: usize = 6;

/// The wasm size budget in bytes.
const WASM_BUDGET: u64 = 2 * 1024 * 1024;
/// The whole-site size budget in bytes.
const SITE_BUDGET: u64 = 5 * 1024 * 1024;
/// The DOM sinks that must never appear in shipped JavaScript.
const BANNED_SINKS: [&str; 6] = [
    "innerHTML",
    "outerHTML",
    "insertAdjacentHTML",
    "document.write",
    "eval(",
    "new Function",
];

/// Runs the site checks and returns 0, 1 or 64.
pub fn run(args: &[String]) -> ExitCode {
    if args.len() != 1 {
        eprintln!("usage: cargo xtask web-check <site dir>");
        return ExitCode::from(64);
    }
    let root = repo_root();
    let site = resolve(&root, &args[0]);
    let mut problems = Vec::new();
    check_site(&site, &mut problems);
    for problem in &problems {
        println!("problem: {problem}");
    }
    if problems.is_empty() {
        println!("xtask web-check: OK");
        ExitCode::SUCCESS
    } else {
        println!("xtask web-check: FAILED ({} problems)", problems.len());
        ExitCode::from(1)
    }
}

fn resolve(root: &Path, arg: &str) -> PathBuf {
    let path = Path::new(arg);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn check_site(site: &Path, problems: &mut Vec<String>) {
    if !site.is_dir() {
        problems.push(format!("site directory not found: {}", site.display()));
        return;
    }
    for name in ["index.html", "boot.js", "build.json"] {
        if !site.join(name).is_file() {
            problems.push(format!("missing required root file: {name}"));
        }
    }
    check_build_json(site, problems);
    if site.join("boot.js").is_file() {
        check_boot(&site.join("boot.js"), problems);
    }
    if site.join("index.html").is_file() {
        check_playground_html(&site.join("index.html"), problems);
    }
    let mut total = 0u64;
    let entries = WalkDir::new(site).follow_links(false).sort_by_file_name();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = display_path(site, path);
        let byte_count = entry.metadata().map_or(0, |meta| meta.len());
        total = total.saturating_add(byte_count);
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => check_html(site, path, problems),
            Some("js") => {
                if let Ok(text) = fs::read_to_string(path) {
                    check_js(&rel, &text, problems);
                }
            }
            Some("wasm") if byte_count > WASM_BUDGET => {
                problems.push(format!(
                    "{rel}: wasm is {byte_count} bytes; budget is {WASM_BUDGET}"
                ));
            }
            _ => {}
        }
    }
    if total > SITE_BUDGET {
        problems.push(format!("site is {total} bytes; budget is {SITE_BUDGET}"));
    }
}

fn check_build_json(site: &Path, problems: &mut Vec<String>) {
    let path = site.join("build.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(build) = serde_json::from_str::<Value>(&text) else {
        problems.push("build.json is not valid JSON".to_string());
        return;
    };
    if build.get("schema").and_then(Value::as_str) != Some("chronotary/build/v1") {
        problems.push("build.json schema is not chronotary/build/v1".to_string());
    }
    let asset_dir = build.get("asset_dir").and_then(Value::as_str).unwrap_or("");
    if asset_dir.is_empty() {
        problems.push("build.json has no asset_dir".to_string());
    } else if !site.join(asset_dir).is_dir() {
        problems.push(format!("build.json asset_dir is missing: {asset_dir}"));
    }
    let wasm_sha = build
        .get("wasm_sha256")
        .and_then(Value::as_str)
        .unwrap_or("");
    if wasm_sha.is_empty() {
        problems.push("build.json has no wasm_sha256".to_string());
    }
    let Some(assets) = build.get("assets").and_then(Value::as_object) else {
        problems.push("build.json has no assets object".to_string());
        return;
    };
    check_assets(site, assets, asset_dir, wasm_sha, problems);
}

fn check_assets(
    site: &Path,
    assets: &serde_json::Map<String, Value>,
    asset_dir: &str,
    wasm_sha: &str,
    problems: &mut Vec<String>,
) {
    for (rel, expected) in assets {
        let Some(expected) = expected.as_str() else {
            continue;
        };
        let full = site.join(rel);
        if !full.is_file() {
            problems.push(format!("referenced asset is missing: {rel}"));
            continue;
        }
        match sha256_file(&full) {
            Ok(actual) if actual != expected => {
                problems.push(format!("asset hash differs from build.json: {rel}"));
            }
            Ok(_) => {}
            Err(error) => problems.push(format!("cannot hash {rel}: {error}")),
        }
    }
    if asset_dir.is_empty() {
        return;
    }
    let wasm_rel = format!("{asset_dir}/chronotary_wasm_bg.wasm");
    let wasm_path = site.join(&wasm_rel);
    if !wasm_path.is_file() {
        problems.push(format!("referenced wasm is missing: {wasm_rel}"));
    } else if let Ok(actual) = sha256_file(&wasm_path)
        && !wasm_sha.is_empty()
        && actual != wasm_sha
    {
        problems.push(format!(
            "wasm hash differs from build.json wasm_sha256: {wasm_rel}"
        ));
    }
    if !assets.contains_key(&wasm_rel) {
        problems.push(format!("build.json assets lacks {wasm_rel}"));
    }
}

fn check_html(site: &Path, page: &Path, problems: &mut Vec<String>) {
    let rel = display_path(site, page);
    let Ok(html) = fs::read_to_string(page) else {
        problems.push(format!("{rel}: cannot read the page"));
        return;
    };
    if !html.contains(CSP_META) {
        problems.push(format!("{rel}: CSP meta differs from the binding string"));
    }
    if !html.contains(REFERRER_META) {
        problems.push(format!("{rel}: referrer meta is missing"));
    }
    for (name, text) in tags(&html) {
        match name {
            "script" => {
                let Some(src) = attr_value(text, "src") else {
                    problems.push(format!("{rel}: inline script is not allowed"));
                    continue;
                };
                if src != "./boot.js" && src != "boot.js" {
                    problems.push(format!(
                        "{rel}: page loads script {src}; only ./boot.js is allowed"
                    ));
                }
                check_reference(site, page, &rel, &src, problems);
            }
            "link" => {
                if let Some(href) = attr_value(text, "href") {
                    check_reference(site, page, &rel, &href, problems);
                }
            }
            "img" => {
                if let Some(src) = attr_value(text, "src") {
                    check_reference(site, page, &rel, &src, problems);
                }
            }
            _ => {}
        }
    }
}

fn tags(html: &str) -> Vec<(&'static str, &str)> {
    let lower = html.to_ascii_lowercase();
    let mut found = Vec::new();
    let mut search = 0;
    while let Some(pos) = lower[search..].find('<') {
        let start = search + pos;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_rel;
        let text = &html[start..=end];
        let lower_tag = &lower[start..=end];
        for name in ["script", "link", "img"] {
            let prefix = format!("<{name}");
            if lower_tag.starts_with(&prefix) {
                let after = lower_tag.as_bytes().get(prefix.len()).copied();
                if after
                    .is_none_or(|byte| byte.is_ascii_whitespace() || byte == b'>' || byte == b'/')
                {
                    found.push((name, text));
                }
            }
        }
        search = end + 1;
    }
    found
}

fn attr_value(tag: &str, attr: &str) -> Option<String> {
    let prefix = format!("{attr}=");
    for raw in tag.split_whitespace() {
        let token = raw.trim_end_matches('>').trim_end_matches('/');
        let lower = token.to_ascii_lowercase();
        if lower.starts_with(&prefix) {
            let value = &token[prefix.len()..];
            return Some(value.trim_matches('"').trim_matches('\'').to_string());
        }
    }
    None
}

fn check_reference(site: &Path, page: &Path, rel: &str, value: &str, problems: &mut Vec<String>) {
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("//") {
        problems.push(format!("{rel}: external URL in script/link/img: {value}"));
        return;
    }
    if value.is_empty()
        || value.starts_with('#')
        || lower.starts_with("data:")
        || lower.starts_with("mailto:")
    {
        return;
    }
    let path_part = value.split(['?', '#']).next().unwrap_or(value);
    if path_part.is_empty() {
        return;
    }
    let target = if let Some(rest) = path_part.strip_prefix('/') {
        site.join(rest)
    } else {
        page.parent().unwrap_or(site).join(path_part)
    };
    if !target.is_file() {
        problems.push(format!("{rel}: referenced path is missing: {value}"));
    }
}

fn check_js(rel: &str, text: &str, problems: &mut Vec<String>) {
    for sink in BANNED_SINKS {
        if text.contains(sink) {
            problems.push(format!("{rel}: banned DOM sink {sink}"));
        }
    }
    if rel.ends_with("app.js") {
        check_playground_js(rel, text, problems);
    }
}

fn check_playground_js(rel: &str, text: &str, problems: &mut Vec<String>) {
    if !text.contains(INTERNAL_GUARD_TEXT) {
        problems.push(format!("{rel}: lacks the internal-error guard string"));
    }
    if count_matches(text, DEMO_NOW_LITERAL) < EXAMPLE_COUNT {
        problems.push(format!(
            "{rel}: fewer than {EXAMPLE_COUNT} examples carry the demo clock"
        ));
    }
    for marker in [
        "location.hash",
        "sessionStorage",
        "requestAnimationFrame",
        "textContent",
        "#s=",
    ] {
        if !text.contains(marker) {
            problems.push(format!("{rel}: lacks {marker}"));
        }
    }
    for label in [
        "First Monday in cron",
        "First Monday in Kubernetes",
        "Same text, two runtimes",
        "New York, November",
        "MON-FRI/2",
        "The either-day trap",
    ] {
        if !text.contains(label) {
            problems.push(format!("{rel}: lacks the example {label}"));
        }
    }
}

fn check_playground_html(path: &Path, problems: &mut Vec<String>) {
    let Ok(html) = fs::read_to_string(path) else {
        problems.push("index.html cannot be read".to_string());
        return;
    };
    for id in [
        "op",
        "l-expr",
        "r-expr",
        "l-dialect",
        "r-dialect",
        "l-runtime",
        "r-runtime",
        "l-tz",
        "r-tz",
        "zones",
        "examples",
        "go",
        "verdict",
        "evidence",
        "witness",
        "explain",
        "next",
        "lint",
        "share",
        "cli-line",
        "footer",
    ] {
        let needle = format!("id=\"{id}\"");
        if !html.contains(&needle) {
            problems.push(format!("index.html lacks the element id {id}"));
        }
    }
    if count_matches(&html, "data-example=\"") != EXAMPLE_COUNT {
        problems.push(format!(
            "index.html must carry {EXAMPLE_COUNT} example links"
        ));
    }
    if count_matches(&html, "href=\"#s=") != EXAMPLE_COUNT {
        problems.push(format!(
            "index.html must carry {EXAMPLE_COUNT} share-link examples"
        ));
    }
    let zones = html
        .find("<datalist id=\"zones\">")
        .and_then(|start| html.get(start..))
        .and_then(|rest| rest.find("</datalist>").map(|end| &rest[..end]))
        .map_or(0, |block| count_matches(block, "<option value="));
    if zones != 40 {
        problems.push(format!(
            "index.html datalist#zones has {zones} zones, expected 40"
        ));
    }
}

fn count_matches(text: &str, needle: &str) -> usize {
    text.match_indices(needle).count()
}

fn check_boot(path: &Path, problems: &mut Vec<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        problems.push("boot.js cannot be read".to_string());
        return;
    };
    if !text.contains(GUARD_TEXT) {
        problems.push("boot.js lacks the reload-guard string".to_string());
    }
    if !text.contains(BROWSER_TEXT) {
        problems.push("boot.js lacks the unsupported-browser message".to_string());
    }
}

fn sha256_file(path: &Path) -> Result<String> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    Ok(sha256_hex(&bytes))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::{
        EXAMPLE_COUNT, INTERNAL_GUARD_TEXT, check_playground_html, check_playground_js,
        count_matches, repo_root,
    };
    use std::fs;

    /// T-19-009: the committed playground JavaScript carries the internal-error guard.
    #[test]
    fn t_19_009_playground_js_carries_the_internal_error_guard() {
        let root = repo_root();
        let app = fs::read_to_string(root.join("web/app.js")).expect("web/app.js reads");
        let mut problems = Vec::new();
        check_playground_js("app.js", &app, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        let without = app.replace(INTERNAL_GUARD_TEXT, "");
        let mut broken = Vec::new();
        check_playground_js("app.js", &without, &mut broken);
        assert!(
            broken
                .iter()
                .any(|problem| problem.contains("internal-error guard"))
        );
    }

    /// The committed index page carries the binding ids and six example links.
    #[test]
    fn playground_html_carries_the_binding_ids_and_six_examples() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/index.html")).expect("web/index.html reads");
        let mut problems = Vec::new();
        check_playground_html(&root.join("web/index.html"), &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(count_matches(&html, "data-example=\""), EXAMPLE_COUNT);
    }
}
