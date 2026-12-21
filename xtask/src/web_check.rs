//! `cargo xtask web-check <site dir>`: refuse a site that breaks the deployment contract.

use anyhow::{Context, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use walkdir::WalkDir;

use crate::book::Allowlist;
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
/// The ST-5 playground markers that tie the page to the occurrences export.
const PLAYGROUND_CHART_MARKERS: [&str; 14] = [
    "occurrences",
    "timelineMarks",
    "heatmapCells",
    "MAX_FIRINGS",
    "TIMELINE_DAYS",
    "timeline-canvas",
    "heatmap-canvas",
    "timeline-legend",
    "heatmap-legend",
    "timeline-summary",
    "heatmap-summary",
    "showing the first 2,000 firings",
    "blue = first schedule only",
    "orange = second schedule only",
];
/// The pure-function markers the timeline module must carry.
const TIMELINE_JS_MARKERS: [&str; 8] = [
    "TIMELINE_DAYS = 30",
    "MINUTES_PER_DAY = 1440",
    "MAX_FIRINGS = 2000",
    "DAY_MS = 86400000",
    "export function timelineMarks",
    "export function localClock",
    "export function heatmapCells",
    "export function weekdayName",
];
/// The 2D-tape markers that tie the page to the pure wall-clock geometry.
const PLAYGROUND_TAPE_MARKERS: [&str; 11] = [
    "tapeWindow",
    "tapeAnchor",
    "tapeTransitions",
    "tapeSide",
    "tapeTracks",
    "tapeSummary",
    "tape-canvas",
    "tape-summary",
    "drawTape",
    "TAPE_LAYER_PX",
    "24-hour 2D tape",
];
/// The pure-function markers the tape module must carry.
const TAPE_JS_MARKERS: [&str; 13] = [
    "TAPE_HOURS = 24",
    "TAPE_MINUTES = 1440",
    "TAPE_MS = 86400000",
    "TAPE_LAYER_PX = 10",
    "TAPE_MAX_FIRINGS = 2000",
    "export function tapeWindow",
    "export function tapeTransitions",
    "export function tapeAnchor",
    "export function tapePieces",
    "export function tapeSide",
    "export function tapeTracks",
    "export function tapeSummary",
    "showing the first 2,000 firings",
];
/// The demo clock that every example carries.
const DEMO_NOW_LITERAL: &str = "nowMs: 1797616800000";
/// The number of binding playground examples.
const EXAMPLE_COUNT: usize = 6;
/// Element ids that make the verify page inspectable by a headless browser.
const VERIFY_IDS: [&str; 21] = [
    "status",
    "build-version",
    "build-tag",
    "build-commit",
    "build-run",
    "build-tzdata",
    "build-wasm-sha256",
    "wasm-hash-computed",
    "wasm-hash-status",
    "hash-note",
    "facts-status",
    "fact-tests",
    "fact-edge-cases",
    "fact-evidence-profile",
    "fact-meta-test",
    "fact-oracles",
    "fact-unruled",
    "fact-small-scope",
    "fact-audit-selftest",
    "fact-mutation",
    "footer",
];
/// Commands and limitations the verify page must show to a reader.
const VERIFY_STRINGS: [&str; 11] = [
    "sha256sum -c --ignore-missing SHA256SUMS",
    "Get-FileHash .\\chronotary-x86_64-pc-windows-msvc.zip -Algorithm SHA256",
    "gh attestation verify chronotary-x86_64-unknown-linux-musl.tar.gz -R",
    "gh attestation verify site-v1.0.0.tar.gz -R",
    "chronotary selftest",
    "chronotary selftest --seed 1",
    "chronotary eq \"0 9 * * 1-5\" \"0 9 * * MON-FRI\"",
    "cargo test --workspace --locked",
    "What this page does not prove",
    "chronotary selftest --hostile",
    "Not in this build",
];
/// Contract strings that verify.js must carry for the hash panel and facts panel.
const VERIFY_JS_STRINGS: [&str; 11] = [
    "wasm-hash-status",
    "MISMATCH",
    "hash unavailable here; use sha256sum",
    "unavailable",
    "facts.json",
    "build.json",
    "chronotary_wasm_bg.wasm",
    "textContent",
    "crypto.subtle",
    "data-ready",
    "match",
];
/// The asset names every build of the site must contain under the asset directory.
const REQUIRED_ASSETS: [&str; 7] = [
    "app.js",
    "timeline.js",
    "tape.js",
    "verify.js",
    "style.css",
    "chronotary_wasm.js",
    "chronotary_wasm_bg.wasm",
];
/// The facts keys the verify page reads.
const FACTS_KEYS: [&str; 15] = [
    "schema",
    "commit",
    "run_url",
    "tzdata",
    "tests",
    "edge_cases",
    "evidence_profile",
    "meta_test",
    "oracles",
    "unruled",
    "small_scope",
    "audit_selftest",
    "mutation",
    "wasm_sha256",
    "coverage",
];

/// The wasm size budget in bytes.
const WASM_BUDGET: u64 = 2 * 1024 * 1024;
/// The whole-site size budget in bytes.
const SITE_BUDGET: u64 = 5 * 1024 * 1024;
/// The coverage report subtree budget in bytes, counted outside `SITE_BUDGET`.
const COVERAGE_BUDGET: u64 = 3 * 1024 * 1024;

/// The book's own size budget in bytes (2.5 MB). `book.json` is excluded because
/// it hashes the other files.
const BOOK_BUDGET: u64 = 2_621_440;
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
    check_root_files(site, problems);
    check_coverage(site, problems);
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
        if rel.starts_with("coverage/") || rel.starts_with("book/") {
            continue;
        }
        let byte_count = entry.metadata().map_or(0, |meta| meta.len());
        total = total.saturating_add(byte_count);
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => check_html(site, path, problems),
            Some("js") => {
                if let Ok(text) = fs::read_to_string(path) {
                    check_js(&rel, &text, problems);
                }
            }
            Some("wasm") => {
                if let Some(problem) = wasm_size_problem(&rel, byte_count) {
                    problems.push(problem);
                }
            }
            _ => {}
        }
    }
    if let Some(problem) = site_size_problem(total) {
        problems.push(problem);
    }
    let allowlist_path = repo_root().join("book/js-allowlist.toml");
    match Allowlist::load(&allowlist_path) {
        Ok(allowlist) => check_book(site, &allowlist, problems),
        Err(error) => problems.push(format!("book/js-allowlist.toml: {error}")),
    }
}

/// Rules for the `/book/` subtree (OD-10 section 4.4).
fn check_book(site: &Path, allowlist: &Allowlist, problems: &mut Vec<String>) {
    let root = site.join("book");
    if !root.is_dir() {
        problems.push("book/ directory missing".to_string());
        return;
    }
    if root.join("book.json").is_file() {
        check_book_json(&root, problems);
    } else {
        problems.push("book/book.json is missing".to_string());
    }
    let mut total = 0u64;
    let entries = WalkDir::new(&root).follow_links(false).sort_by_file_name();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = display_path(&root, path);
        let byte_count = entry.metadata().map_or(0, |meta| meta.len());
        if rel != "book.json" {
            total = total.saturating_add(byte_count);
        }
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => check_book_html(&root, path, &rel, problems),
            Some("js") => check_book_js(&root, &rel, path, allowlist, problems),
            _ => {}
        }
    }
    if total > BOOK_BUDGET {
        problems.push(format!("book is {total} bytes; budget is {BOOK_BUDGET}"));
    }
}

#[allow(clippy::too_many_lines)]
fn check_book_json(root: &Path, problems: &mut Vec<String>) {
    let path = root.join("book.json");
    let Ok(text) = fs::read_to_string(&path) else {
        problems.push("book/book.json cannot be read".to_string());
        return;
    };
    let Ok(document) = serde_json::from_str::<Value>(&text) else {
        problems.push("book/book.json is not valid JSON".to_string());
        return;
    };
    if document.get("schema").and_then(Value::as_str) != Some("chronotary/book/v1") {
        problems.push("book/book.json schema is not chronotary/book/v1".to_string());
    }
    let commit = document.get("commit").and_then(Value::as_str).unwrap_or("");
    if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        problems.push("book/book.json commit is not 40 hex characters".to_string());
    }
    if document.get("mdbook").and_then(Value::as_str) != Some("0.5.4") {
        problems.push("book/book.json mdbook is not 0.5.4".to_string());
    }
    let Some(files) = document.get("files").and_then(Value::as_object) else {
        problems.push("book/book.json has no files object".to_string());
        return;
    };
    if files.contains_key("book.json") {
        problems.push("book/book.json lists itself".to_string());
    }
    let mut pages = 0usize;
    let mut bytes = 0u64;
    for (rel, expected) in files {
        let Some(expected) = expected.as_str() else {
            problems.push(format!("book/book.json files.{rel} is not a string"));
            continue;
        };
        let file = root.join(rel);
        if !file.is_file() {
            problems.push(format!("book/book.json lists missing file {rel}"));
            continue;
        }
        if let Ok(meta) = fs::metadata(&file) {
            bytes = bytes.saturating_add(meta.len());
        }
        if Path::new(rel)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("html"))
        {
            pages += 1;
        }
        match sha256_file(&file) {
            Ok(actual) if actual != expected => {
                problems.push(format!("book/{rel}: hash differs from book.json"));
            }
            Ok(_) => {}
            Err(error) => problems.push(format!("book/{rel}: cannot hash: {error}")),
        }
    }
    if document.get("pages").and_then(Value::as_u64) != Some(pages as u64) {
        problems.push(format!("book/book.json pages does not match {pages}"));
    }
    if document.get("bytes").and_then(Value::as_u64) != Some(bytes) {
        problems.push(format!("book/book.json bytes does not match {bytes}"));
    }
}

#[allow(clippy::too_many_lines)]
fn check_book_html(root: &Path, page: &Path, rel: &str, problems: &mut Vec<String>) {
    let Ok(html) = fs::read_to_string(page) else {
        problems.push(format!("book/{rel}: cannot read the page"));
        return;
    };
    if !html.contains(CSP_META) {
        problems.push(format!(
            "book/{rel}: CSP meta differs from the binding string"
        ));
    }
    if !html.contains(REFERRER_META) {
        problems.push(format!("book/{rel}: referrer meta is missing"));
    }
    for (name, text) in tags(&html) {
        match name {
            "script" => {
                let Some(src) = attr_value(text, "src") else {
                    problems.push(format!("book/{rel}: inline script in book/{rel}"));
                    continue;
                };
                if is_external_reference(&src) {
                    problems.push(format!("book/{rel}: external URL in script: {src}"));
                    continue;
                }
                check_book_reference(root, page, rel, &src, problems);
            }
            "link" => {
                if let Some(href) = attr_value(text, "href") {
                    if is_external_reference(&href) {
                        problems.push(format!("book/{rel}: external URL in link: {href}"));
                    } else {
                        check_book_reference(root, page, rel, &href, problems);
                    }
                }
            }
            "img" => {
                if let Some(src) = attr_value(text, "src") {
                    if is_external_reference(&src) {
                        problems.push(format!("book/{rel}: external URL in img: {src}"));
                    } else if !src.to_ascii_lowercase().starts_with("data:") {
                        check_book_reference(root, page, rel, &src, problems);
                    }
                }
            }
            "a" => {
                if let Some(href) = attr_value(text, "href")
                    && !is_external_link(&href)
                {
                    check_book_reference(root, page, rel, &href, problems);
                }
            }
            "iframe" => {
                problems.push(format!(
                    "book/{rel}: iframe is not allowed under default-src 'none'"
                ));
            }
            "style" => {
                problems.push(format!("book/{rel}: <style> element is not allowed"));
            }
            _ => {}
        }
    }
}

fn is_external_reference(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("//")
}

fn is_external_link(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("//")
        || lower.starts_with("mailto:")
        || lower.starts_with('#')
}

fn check_book_reference(
    root: &Path,
    page: &Path,
    rel: &str,
    value: &str,
    problems: &mut Vec<String>,
) {
    let lower = value.to_ascii_lowercase();
    if lower.starts_with("data:") || lower.starts_with("mailto:") || value.starts_with('#') {
        return;
    }
    if value.starts_with('/') {
        problems.push(format!("book/{rel}: link leaves book/: {value}"));
        return;
    }
    let path_part = value.split(['?', '#']).next().unwrap_or(value);
    if path_part.is_empty() {
        return;
    }
    let target = page.parent().unwrap_or(root).join(path_part);
    if !target.is_file() {
        problems.push(format!("book/{rel}: referenced path is missing: {value}"));
    }
}

fn check_book_js(
    root: &Path,
    rel: &str,
    path: &Path,
    allowlist: &Allowlist,
    problems: &mut Vec<String>,
) {
    let Ok(text) = fs::read_to_string(path) else {
        problems.push(format!("book/{rel}: cannot read the script"));
        return;
    };
    if rel == "toc.js" {
        check_toc(root, rel, &text, &allowlist.toc.template_sha256, problems);
        return;
    }
    if let Some(expected) = allowlist.file_hash(rel) {
        let actual = sha256_hex(text.as_bytes());
        if actual != expected {
            problems.push(format!("book/{rel}: sha256 not in book/js-allowlist.toml"));
        }
        return;
    }
    for sink in BANNED_SINKS {
        if text.contains(sink) {
            problems.push(format!("book/{rel}: banned DOM sink {sink}"));
        }
    }
}

fn js_string_literal(text: &str, marker: &str) -> Option<(usize, usize, String)> {
    let start = text.find(marker)? + marker.len();
    let bytes = text.as_bytes();
    let quote = *bytes.get(start)?;
    if quote != b'\'' && quote != b'"' {
        return None;
    }
    let mut value = String::new();
    let mut index = start + 1;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\\' {
            let next = *bytes.get(index + 1)?;
            match next {
                b'n' => value.push('\n'),
                b't' => value.push('\t'),
                b'r' => value.push('\r'),
                other => value.push(char::from(other)),
            }
            index += 2;
            continue;
        }
        if byte == quote {
            return Some((start, index + 1, value));
        }
        value.push(char::from(byte));
        index += 1;
    }
    None
}

fn check_toc(
    root: &Path,
    rel: &str,
    text: &str,
    expected_template: &str,
    problems: &mut Vec<String>,
) {
    let marker = "this.innerHTML = ";
    let occurrences = text.match_indices(marker).count();
    if occurrences != 1 {
        problems.push(format!(
            "book/{rel}: expected exactly one this.innerHTML literal, found {occurrences}"
        ));
        return;
    }
    let Some((start, end, literal)) = js_string_literal(text, marker) else {
        problems.push(format!(
            "book/{rel}: this.innerHTML is not a string literal"
        ));
        return;
    };
    let mut template = String::with_capacity(text.len());
    template.push_str(&text[..start]);
    template.push_str("''");
    template.push_str(&text[end..]);
    let actual = sha256_hex(template.as_bytes());
    if expected_template.is_empty() || actual != expected_template {
        problems.push(format!(
            "book/{rel}: template sha256 not in book/js-allowlist.toml"
        ));
        return;
    }
    check_toc_literal(root, rel, &literal, problems);
}

#[allow(clippy::too_many_lines)]
fn check_toc_literal(root: &Path, rel: &str, literal: &str, problems: &mut Vec<String>) {
    let mut cursor = 0usize;
    while let Some(lt) = literal[cursor..].find('<') {
        let start = cursor + lt;
        let rest = &literal[start..];
        if rest.starts_with("<!--") {
            let Some(end) = rest.find("-->") else {
                problems.push(format!("book/{rel}: unterminated comment in toc literal"));
                return;
            };
            cursor = start + end + 3;
            continue;
        }
        let Some(gt) = rest.find('>') else {
            problems.push(format!("book/{rel}: unterminated tag in toc literal"));
            return;
        };
        let tag = &rest[..=gt];
        let closing = tag.starts_with("</");
        let inner = tag
            .trim_start_matches('<')
            .trim_start_matches('/')
            .trim_end_matches('>')
            .trim_end_matches('/');
        let name = inner
            .split(|character: char| character.is_whitespace() || character == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if !["ol", "li", "a", "span", "strong", "div"].contains(&name.as_str()) {
            problems.push(format!(
                "book/{rel}: toc literal has disallowed element <{name}>"
            ));
            cursor = start + gt + 1;
            continue;
        }
        if closing {
            if inner.split_whitespace().count() > 1 {
                problems.push(format!("book/{rel}: closing tag </{name}> has attributes"));
            }
            cursor = start + gt + 1;
            continue;
        }
        let attributes = tag_attributes(inner);
        for (attr_name, value) in attributes {
            if attr_name != "class" && attr_name != "href" {
                problems.push(format!(
                    "book/{rel}: toc literal has disallowed attribute {attr_name}"
                ));
                continue;
            }
            if attr_name == "href" {
                let value = value.unwrap_or_default();
                let lower = value.to_ascii_lowercase();
                if lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("//")
                    || value.starts_with('/')
                {
                    problems.push(format!(
                        "book/{rel}: toc literal href is not relative: {value}"
                    ));
                    continue;
                }
                let path_part = value.split(['?', '#']).next().unwrap_or(&value);
                if path_part.is_empty() || !root.join(path_part).is_file() {
                    problems.push(format!(
                        "book/{rel}: toc literal href does not resolve: {value}"
                    ));
                }
            }
        }
        cursor = start + gt + 1;
    }
}

fn tag_attributes(inner: &str) -> Vec<(String, Option<String>)> {
    let bytes = inner.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    let mut attributes = Vec::new();
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'/' {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = inner[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let mut value = None;
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = Some(inner[value_start..index].to_string());
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                    index += 1;
                }
                value = Some(inner[value_start..index].to_string());
            }
        }
        if !name.is_empty() {
            attributes.push((name, value));
        }
    }
    attributes
}

fn all_tags(html: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut search = 0;
    while let Some(offset) = html[search..].find('<') {
        let start = search + offset;
        let Some(end_offset) = html[start..].find('>') else {
            break;
        };
        let end = start + end_offset;
        found.push(&html[start..=end]);
        search = end + 1;
    }
    found
}

fn attribute_values(html: &str, attr: &str) -> Vec<String> {
    let mut values = Vec::new();
    for tag in all_tags(html) {
        let lower = tag.to_ascii_lowercase();
        let needle = format!("{attr}=");
        let mut from = 0;
        while let Some(offset) = lower[from..].find(&needle) {
            let position = from + offset;
            let boundary = position == 0
                || tag
                    .as_bytes()
                    .get(position - 1)
                    .is_some_and(u8::is_ascii_whitespace);
            if boundary {
                let value = &tag[position + needle.len()..];
                let value = value.trim_start();
                let value = value
                    .strip_prefix('"')
                    .and_then(|rest| rest.split('"').next())
                    .or_else(|| {
                        value
                            .strip_prefix('\'')
                            .and_then(|rest| rest.split('\'').next())
                    })
                    .unwrap_or_else(|| {
                        value
                            .split_whitespace()
                            .next()
                            .unwrap_or("")
                            .trim_end_matches('>')
                            .trim_end_matches('/')
                    });
                values.push(value.to_string());
                break;
            }
            from = position + needle.len();
        }
    }
    values
}

fn has_attribute(html: &str, attr: &str) -> bool {
    all_tags(html).iter().any(|tag| {
        let tag_lower = tag.to_ascii_lowercase();
        let needle = format!("{attr}=");
        let mut from = 0;
        while let Some(offset) = tag_lower[from..].find(&needle) {
            let position = from + offset;
            if position == 0
                || tag_lower
                    .as_bytes()
                    .get(position - 1)
                    .is_some_and(u8::is_ascii_whitespace)
            {
                return true;
            }
            from = position + needle.len();
        }
        false
    })
}

fn coverage_commit(dir: &Path, problems: &mut Vec<String>) -> Option<String> {
    let path = dir.join("coverage.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return None;
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        problems.push("coverage/coverage.json is not valid JSON".to_string());
        return None;
    };
    if value.get("schema").and_then(Value::as_str) != Some("chronotary/coverage/v1") {
        problems.push("coverage/coverage.json schema is not chronotary/coverage/v1".to_string());
    }
    value
        .get("commit")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn check_coverage(site: &Path, problems: &mut Vec<String>) {
    let dir = site.join("coverage");
    if !dir.is_dir() {
        return;
    }
    for name in ["index.html", "style.css", "coverage.json"] {
        if !dir.join(name).is_file() {
            problems.push(format!("missing required coverage file: coverage/{name}"));
        }
    }
    let commit = coverage_commit(&dir, problems);
    let mut total = 0u64;
    let entries = WalkDir::new(&dir).follow_links(false).sort_by_file_name();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let rel = display_path(site, path);
        let bytes = entry.metadata().map_or(0, |meta| meta.len());
        total = total.saturating_add(bytes);
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("html") => check_coverage_html(site, path, &rel, commit.as_deref(), problems),
            Some("css" | "json") => {}
            _ => problems.push(format!(
                "{rel}: only HTML, CSS and JSON belong under coverage/"
            )),
        }
    }
    if total > COVERAGE_BUDGET {
        problems.push(format!(
            "coverage report is {total} bytes; budget is {COVERAGE_BUDGET} (3 MB)"
        ));
    }
}

fn check_coverage_html(
    site: &Path,
    page: &Path,
    rel: &str,
    commit: Option<&str>,
    problems: &mut Vec<String>,
) {
    let Ok(html) = fs::read_to_string(page) else {
        problems.push(format!("{rel}: cannot read the page"));
        return;
    };
    let lower = html.to_ascii_lowercase();
    if !html.contains(CSP_META) {
        problems.push(format!("{rel}: CSP meta differs from the binding string"));
    }
    if !html.contains(REFERRER_META) {
        problems.push(format!("{rel}: referrer meta is missing"));
    }
    let first_child = html
        .find("<head>")
        .is_some_and(|at| html[at + "<head>".len()..].starts_with(CSP_META));
    if !first_child {
        problems.push(format!("{rel}: CSP meta is not the first child of <head>"));
    }
    if lower.contains("<script") {
        problems.push(format!("{rel}: <script is not allowed under coverage/"));
    }
    if lower.contains("<style") {
        problems.push(format!("{rel}: <style is not allowed under coverage/"));
    }
    if has_attribute(&html, "style") {
        problems.push(format!(
            "{rel}: style= attribute is not allowed under coverage/"
        ));
    }
    if has_attribute(&html, "src") {
        problems.push(format!(
            "{rel}: src= attribute is not allowed under coverage/"
        ));
    }
    for banned in [
        "<img", "<iframe", "<object", "<embed", "<video", "<audio", "<svg",
    ] {
        if lower.contains(banned) {
            problems.push(format!("{rel}: {banned} is not allowed under coverage/"));
        }
    }
    check_coverage_links(site, page, rel, &html, commit, problems);
}

fn check_coverage_links(
    site: &Path,
    page: &Path,
    rel: &str,
    html: &str,
    commit: Option<&str>,
    problems: &mut Vec<String>,
) {
    let expected_css = site.join("coverage/style.css");
    for tag in all_tags(html) {
        let lower = tag.to_ascii_lowercase();
        if lower.starts_with("<link") {
            let Some(href) = attribute_values(tag, "href").into_iter().next() else {
                problems.push(format!("{rel}: a <link> has no href"));
                continue;
            };
            let is_stylesheet = lower.contains("rel=\"stylesheet\"")
                || lower.contains("rel='stylesheet'")
                || lower.contains("rel=stylesheet");
            if !is_stylesheet {
                problems.push(format!(
                    "{rel}: only a stylesheet link is allowed under coverage/"
                ));
                continue;
            }
            if href.starts_with('/')
                || href.starts_with("http:")
                || href.starts_with("https:")
                || href.starts_with("//")
                || !resolves_to(site, page, &href, &expected_css)
            {
                problems.push(format!(
                    "{rel}: the only stylesheet must be the relative coverage/style.css link (got {href})"
                ));
            }
        }
    }
    for href in attribute_values(html, "href") {
        check_coverage_reference(site, page, rel, &href, commit, problems);
    }
}

fn resolves_to(site: &Path, page: &Path, value: &str, expected: &Path) -> bool {
    let path_part = value.split(['?', '#']).next().unwrap_or(value);
    if path_part.is_empty() {
        return false;
    }
    let target = if let Some(rest) = path_part.strip_prefix('/') {
        site.join(rest)
    } else {
        page.parent().unwrap_or(site).join(path_part)
    };
    let (Ok(target), Ok(expected)) = (target.canonicalize(), expected.canonicalize()) else {
        return false;
    };
    target == expected
}

fn check_coverage_reference(
    site: &Path,
    page: &Path,
    rel: &str,
    value: &str,
    commit: Option<&str>,
    problems: &mut Vec<String>,
) {
    let lower = value.to_ascii_lowercase();
    if value.starts_with('#') || value.is_empty() {
        return;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("//") {
        let allowed = lower.starts_with("https://github.com/")
            && commit.is_some_and(|commit| {
                value
                    .strip_prefix("https://github.com/")
                    .and_then(|rest| rest.split_once('/'))
                    .is_some_and(|(owner, rest)| {
                        !owner.is_empty() && rest.starts_with(&format!("chronotary/blob/{commit}/"))
                    })
            });
        if !allowed {
            problems.push(format!("{rel}: external URL is not allowed: {value}"));
        }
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
        return;
    }
    let (Ok(target), Ok(site_root)) = (target.canonicalize(), site.canonicalize()) else {
        return;
    };
    if !target.starts_with(site_root) {
        problems.push(format!("{rel}: href resolves outside the site: {value}"));
    }
}

fn check_root_files(site: &Path, problems: &mut Vec<String>) {
    for name in [
        "index.html",
        "verify.html",
        "boot.js",
        "build.json",
        "facts.json",
        "_headers",
    ] {
        if !site.join(name).is_file() {
            problems.push(format!("missing required root file: {name}"));
        }
    }
    check_build_json(site, problems);
    check_facts_json(site, problems);
    if site.join("boot.js").is_file() {
        check_boot(&site.join("boot.js"), problems);
    }
    if site.join("index.html").is_file() {
        check_playground_html(&site.join("index.html"), problems);
    }
    if site.join("verify.html").is_file() {
        check_verify_html(&site.join("verify.html"), problems);
    }
    if site.join("_headers").is_file() {
        check_headers(&site.join("_headers"), problems);
    }
}

fn wasm_size_problem(rel: &str, bytes: u64) -> Option<String> {
    (bytes > WASM_BUDGET).then(|| format!("{rel}: wasm is {bytes} bytes; budget is {WASM_BUDGET}"))
}

fn site_size_problem(total: u64) -> Option<String> {
    (total > SITE_BUDGET).then(|| format!("site is {total} bytes; budget is {SITE_BUDGET}"))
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
    for name in REQUIRED_ASSETS {
        let rel = format!("{asset_dir}/{name}");
        if !assets.contains_key(&rel) {
            problems.push(format!("build.json assets lacks {rel}"));
        }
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

fn check_facts_json(site: &Path, problems: &mut Vec<String>) {
    let path = site.join("facts.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(facts) = serde_json::from_str::<Value>(&text) else {
        problems.push("facts.json is not valid JSON".to_string());
        return;
    };
    if facts.get("schema").and_then(Value::as_str) != Some("chronotary/facts/v1") {
        problems.push("facts.json schema is not chronotary/facts/v1".to_string());
    }
    for key in FACTS_KEYS {
        if facts.get(key).is_none() {
            problems.push(format!("facts.json lacks the key {key}"));
        }
    }
    if let Some(oracles) = facts.get("oracles").and_then(Value::as_array) {
        for oracle in oracles {
            for key in ["name", "version", "queries", "agree", "ruled"] {
                if oracle.get(key).is_none() {
                    problems.push(format!("facts.json oracle lacks the key {key}"));
                }
            }
        }
    }
    if let Some(mutation) = facts.get("mutation") {
        for key in ["score", "as_of"] {
            if mutation.get(key).is_none() {
                problems.push(format!("facts.json mutation lacks the key {key}"));
            }
        }
    }
    if let Some(coverage) = facts.get("coverage") {
        for key in ["core_bp", "oracle_bp", "commit"] {
            if coverage.get(key).is_none() {
                problems.push(format!("facts.json coverage lacks the key {key}"));
            }
        }
    }
    check_facts_identity(site, &facts, problems);
}

fn check_facts_identity(site: &Path, facts: &Value, problems: &mut Vec<String>) {
    let path = site.join("build.json");
    let Ok(text) = fs::read_to_string(&path) else {
        return;
    };
    let Ok(build) = serde_json::from_str::<Value>(&text) else {
        return;
    };
    for key in ["commit", "run_url", "tzdata", "wasm_sha256"] {
        let build_value = build.get(key);
        let fact_value = facts.get(key);
        if build_value.is_some() && fact_value.is_some() && build_value != fact_value {
            problems.push(format!("facts.json {key} differs from build.json"));
        }
    }
}

fn check_verify_html(path: &Path, problems: &mut Vec<String>) {
    let Ok(html) = fs::read_to_string(path) else {
        problems.push("verify.html cannot be read".to_string());
        return;
    };
    for id in VERIFY_IDS {
        let needle = format!("id=\"{id}\"");
        if !html.contains(&needle) {
            problems.push(format!("verify.html lacks the element id {id}"));
        }
    }
    for value in VERIFY_STRINGS {
        if !html.contains(value) {
            problems.push(format!(
                "verify.html lacks the verify contract string {value}"
            ));
        }
    }
    if !html.contains("wasm-hash-status") {
        problems.push("verify.html lacks the wasm hash status".to_string());
    }
}

fn check_headers(path: &Path, problems: &mut Vec<String>) {
    let Ok(text) = fs::read_to_string(path) else {
        problems.push("_headers cannot be read".to_string());
        return;
    };
    for needle in [
        CSP_CONTENT,
        "frame-ancestors 'none'",
        "X-Content-Type-Options: nosniff",
        "Referrer-Policy: no-referrer",
    ] {
        if !text.contains(needle) {
            problems.push(format!("_headers lacks {needle}"));
        }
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
        for name in ["script", "link", "img", "canvas", "a", "iframe", "style"] {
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
    if rel.ends_with("timeline.js") {
        check_timeline_js(rel, text, problems);
    }
    if rel.ends_with("tape.js") {
        check_tape_js(rel, text, problems);
    }
    if rel.ends_with("verify.js") {
        check_verify_js(rel, text, problems);
    }
}

fn check_timeline_js(rel: &str, text: &str, problems: &mut Vec<String>) {
    for needle in TIMELINE_JS_MARKERS {
        if !text.contains(needle) {
            problems.push(format!("{rel}: lacks {needle}"));
        }
    }
}

fn check_tape_js(rel: &str, text: &str, problems: &mut Vec<String>) {
    for needle in TAPE_JS_MARKERS {
        if !text.contains(needle) {
            problems.push(format!("{rel}: lacks {needle}"));
        }
    }
}

fn check_verify_js(rel: &str, text: &str, problems: &mut Vec<String>) {
    for needle in VERIFY_JS_STRINGS {
        if !text.contains(needle) {
            problems.push(format!("{rel}: lacks {needle}"));
        }
    }
    if !text.contains("HASH_UNAVAILABLE") && !text.contains("use sha256sum") {
        problems.push(format!("{rel}: lacks the crypto.subtle fallback text"));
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
    for marker in PLAYGROUND_CHART_MARKERS {
        if !text.contains(marker) {
            problems.push(format!("{rel}: lacks the timeline marker {marker}"));
        }
    }
    for marker in PLAYGROUND_TAPE_MARKERS {
        if !text.contains(marker) {
            problems.push(format!("{rel}: lacks the tape marker {marker}"));
        }
    }
}

fn check_playground_ids(html: &str, problems: &mut Vec<String>) {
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
        "tape",
        "tape-heading",
        "tape-note",
        "tape-canvas",
        "tape-summary",
        "visuals",
        "timeline-heading",
        "timeline-legend",
        "timeline-canvas",
        "timeline-summary",
        "heatmap-heading",
        "heatmap-legend",
        "heatmap-canvas",
        "heatmap-summary",
    ] {
        let needle = format!("id=\"{id}\"");
        if !html.contains(&needle) {
            problems.push(format!("index.html lacks the element id {id}"));
        }
    }
}

fn check_playground_html(path: &Path, problems: &mut Vec<String>) {
    let Ok(html) = fs::read_to_string(path) else {
        problems.push("index.html cannot be read".to_string());
        return;
    };
    check_playground_ids(&html, problems);
    check_canvas_contract(&html, problems);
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

fn check_canvas_contract(html: &str, problems: &mut Vec<String>) {
    for (id, label) in [
        ("tape-canvas", "24-hour 2D tape of both schedules"),
        ("timeline-canvas", "30-day firing timeline"),
        ("heatmap-canvas", "24 by 7 firing heatmap"),
    ] {
        let canvas = tags(html).into_iter().find(|(name, text)| {
            *name == "canvas" && attr_value(text, "id").as_deref() == Some(id)
        });
        let Some((_, text)) = canvas else {
            problems.push(format!("index.html lacks the canvas {id}"));
            continue;
        };
        if attr_value(text, "role").as_deref() != Some("img") {
            problems.push(format!("index.html canvas {id} lacks role=img"));
        }
        if !text.contains(&format!("aria-label=\"{label}\"")) {
            problems.push(format!("index.html canvas {id} lacks aria-label {label}"));
        }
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
        CSP_META, EXAMPLE_COUNT, INTERNAL_GUARD_TEXT, PLAYGROUND_CHART_MARKERS,
        PLAYGROUND_TAPE_MARKERS, REFERRER_META, REQUIRED_ASSETS, SITE_BUDGET, TAPE_JS_MARKERS,
        TIMELINE_JS_MARKERS, WASM_BUDGET, check_coverage, check_html, check_js,
        check_playground_html, check_playground_js, check_tape_js, check_timeline_js,
        check_verify_html, check_verify_js, count_matches, repo_root, site_size_problem,
        wasm_size_problem,
    };
    use std::fs;
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chronotary-web-check-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp site directory");
        path
    }

    fn page_with(body: &str, csp: &str) -> String {
        format!("<!doctype html><html><head>{csp}{REFERRER_META}</head><body>{body}</body></html>")
    }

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

    /// EC-WASM-010: an external URL in a script, link or img is refused before deploy.
    #[test]
    fn t_20_010_external_url_in_page_assets_fails_the_web_check() {
        let root = temp_dir("external-url");
        let page = root.join("index.html");
        let html = page_with(
            "<script src=\"https://example.invalid/x.js\"></script><link rel=\"stylesheet\" href=\"http://example.invalid/s.css\"><img src=\"//example.invalid/i.png\">",
            CSP_META,
        );
        fs::write(&page, html).expect("write page");
        let mut problems = Vec::new();
        check_html(&root, &page, &mut problems);
        assert_eq!(
            problems
                .iter()
                .filter(|problem| problem.contains("external URL"))
                .count(),
            3,
            "{problems:?}"
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// EC-REL-016: an altered CSP meta differs from the binding string and is refused.
    #[test]
    fn t_20_011_altered_csp_meta_fails_the_web_check() {
        let root = temp_dir("csp");
        let page = root.join("index.html");
        let altered = CSP_META.replace("default-src 'none'", "default-src *");
        fs::write(&page, page_with("", &altered)).expect("write page");
        let mut problems = Vec::new();
        check_html(&root, &page, &mut problems);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("CSP meta differs"))
        );
        let _ = fs::remove_dir_all(&root);
    }

    /// A DOM injection sink in shipped JavaScript is refused, including in verify.js.
    #[test]
    fn t_20_012_dom_sinks_in_shipped_javascript_fail_the_web_check() {
        let mut problems = Vec::new();
        check_js(
            "verify.js",
            "node.innerHTML = '<p>x</p>'; node.insertAdjacentHTML('beforeend', 'x'); eval('1'); new Function('return 1'); node.outerHTML = ''; document.write('x');",
            &mut problems,
        );
        for sink in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            "document.write",
            "eval(",
            "new Function",
        ] {
            assert!(
                problems
                    .iter()
                    .any(|problem| problem.contains("banned DOM sink") && problem.contains(sink)),
                "missing {sink}: {problems:?}"
            );
        }
    }

    /// EC-WASM-008: the wasm and whole-site size budgets fail loudly when exceeded.
    #[test]
    fn t_20_013_size_budgets_fail_loudly() {
        assert!(wasm_size_problem("b/x/chronotary_wasm_bg.wasm", WASM_BUDGET).is_none());
        let problem = wasm_size_problem("b/x/chronotary_wasm_bg.wasm", WASM_BUDGET + 1)
            .expect("over budget wasm must fail");
        assert!(problem.contains("budget"));
        assert!(site_size_problem(SITE_BUDGET).is_none());
        let problem = site_size_problem(SITE_BUDGET + 1).expect("over budget site must fail");
        assert!(problem.contains("budget"));
    }

    /// The committed verify page and script carry the inspectable ids and fallback strings.
    #[test]
    fn verify_page_and_script_carry_the_contract() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/verify.html")).expect("verify page reads");
        let js = fs::read_to_string(root.join("web/verify.js")).expect("verify script reads");
        let mut problems = Vec::new();
        check_verify_html(&root.join("web/verify.html"), &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        let mut js_problems = Vec::new();
        check_verify_js("verify.js", &js, &mut js_problems);
        assert!(js_problems.is_empty(), "{js_problems:?}");
        assert!(html.contains("id=\"wasm-hash-status\""));
        assert!(js.contains("hash unavailable here; use sha256sum"));
        let broken = html.replace("id=\"wasm-hash-status\"", "id=\"not-there\"");
        assert!(!broken.contains("id=\"wasm-hash-status\""));
        let mut missing = Vec::new();
        check_verify_js(
            "verify.js",
            &js.replace("crypto.subtle", "nothing"),
            &mut missing,
        );
        assert!(
            missing
                .iter()
                .any(|problem| problem.contains("crypto.subtle"))
        );
    }

    /// T-19-015: the committed playground carries the ST-5 timeline and heatmap contract.
    #[test]
    fn t_19_015_playground_carries_the_timeline_and_heatmap_contract() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/index.html")).expect("web/index.html reads");
        let app = fs::read_to_string(root.join("web/app.js")).expect("web/app.js reads");
        let timeline =
            fs::read_to_string(root.join("web/timeline.js")).expect("web/timeline.js reads");
        let mut problems = Vec::new();
        check_playground_html(&root.join("web/index.html"), &mut problems);
        check_playground_js("app.js", &app, &mut problems);
        check_timeline_js("timeline.js", &timeline, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(REQUIRED_ASSETS.contains(&"timeline.js"));
        for id in [
            "visuals",
            "timeline-canvas",
            "heatmap-canvas",
            "timeline-legend",
            "heatmap-legend",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing {id}");
        }
        assert!(html.contains("role=\"img\""));
        assert!(html.contains("aria-live=\"polite\""));
        assert!(app.contains("showing the first 2,000 firings"));
        for marker in PLAYGROUND_CHART_MARKERS {
            assert!(app.contains(marker), "missing {marker}");
        }
        for marker in TIMELINE_JS_MARKERS {
            assert!(timeline.contains(marker), "missing {marker}");
        }
    }

    fn missing_html_problems(
        html: &str,
        needle: &str,
        replacement: &str,
        name: &str,
    ) -> Vec<String> {
        let dir = temp_dir(name);
        let page = dir.join("index.html");
        fs::write(&page, html.replace(needle, replacement)).expect("write page");
        let mut problems = Vec::new();
        check_playground_html(&page, &mut problems);
        let _ = fs::remove_dir_all(&dir);
        problems
    }

    fn missing_app_problems(app: &str, needle: &str, replacement: &str) -> Vec<String> {
        let mut problems = Vec::new();
        check_playground_js("app.js", &app.replace(needle, replacement), &mut problems);
        problems
    }

    fn missing_timeline_problems(text: &str, needle: &str, replacement: &str) -> Vec<String> {
        let mut problems = Vec::new();
        check_timeline_js(
            "timeline.js",
            &text.replace(needle, replacement),
            &mut problems,
        );
        problems
    }

    /// T-19-016: removing a timeline or heatmap contract marker fails the web check.
    #[test]
    fn t_19_016_missing_timeline_contract_fails_the_web_check() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/index.html")).expect("web/index.html reads");
        let app = fs::read_to_string(root.join("web/app.js")).expect("web/app.js reads");
        let timeline =
            fs::read_to_string(root.join("web/timeline.js")).expect("web/timeline.js reads");

        let html_problems = missing_html_problems(
            &html,
            "id=\"timeline-canvas\"",
            "id=\"timeline-removed\"",
            "timeline-missing",
        );
        assert!(
            html_problems
                .iter()
                .any(|problem| problem.contains("timeline-canvas")),
            "{html_problems:?}"
        );

        let role_problems = missing_html_problems(
            &html,
            "role=\"img\" aria-label=\"30-day firing timeline\"",
            "aria-label=\"30-day firing timeline\"",
            "timeline-role",
        );
        assert!(
            role_problems
                .iter()
                .any(|problem| problem.contains("lacks role=img")),
            "{role_problems:?}"
        );

        let app_problems =
            missing_app_problems(&app, "showing the first 2,000 firings", "showing a cap");
        assert!(
            app_problems
                .iter()
                .any(|problem| problem.contains("showing the first 2,000 firings")),
            "{app_problems:?}"
        );

        let marker_problems = missing_app_problems(&app, "heatmapCells", "heatmapGone");
        assert!(
            marker_problems
                .iter()
                .any(|problem| problem.contains("heatmapCells")),
            "{marker_problems:?}"
        );

        let timeline_problems =
            missing_timeline_problems(&timeline, "MAX_FIRINGS = 2000", "MAX_FIRINGS = 500");
        assert!(
            timeline_problems
                .iter()
                .any(|problem| problem.contains("MAX_FIRINGS = 2000")),
            "{timeline_problems:?}"
        );
    }

    fn missing_tape_problems(text: &str, needle: &str, replacement: &str) -> Vec<String> {
        let mut problems = Vec::new();
        check_tape_js("tape.js", &text.replace(needle, replacement), &mut problems);
        problems
    }

    /// T-19-017: the committed playground carries the 2D tape contract.
    #[test]
    fn t_19_017_playground_carries_the_two_dimensional_tape_contract() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/index.html")).expect("web/index.html reads");
        let app = fs::read_to_string(root.join("web/app.js")).expect("web/app.js reads");
        let tape = fs::read_to_string(root.join("web/tape.js")).expect("web/tape.js reads");
        let mut problems = Vec::new();
        check_playground_html(&root.join("web/index.html"), &mut problems);
        check_playground_js("app.js", &app, &mut problems);
        check_tape_js("tape.js", &tape, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(REQUIRED_ASSETS.contains(&"tape.js"));
        for id in ["tape", "tape-heading", "tape-canvas", "tape-summary"] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing {id}");
        }
        assert!(html.contains("role=\"img\""));
        assert!(html.contains("aria-live=\"polite\""));
        assert!(html.contains("24-hour 2D tape of both schedules"));
        for marker in PLAYGROUND_TAPE_MARKERS {
            assert!(app.contains(marker), "missing {marker}");
        }
        for marker in TAPE_JS_MARKERS {
            assert!(tape.contains(marker), "missing {marker}");
        }
        assert!(tape.contains("export function tapePieces"));
        assert!(tape.contains("TAPE_LAYER_PX = 10"));
    }

    /// T-19-018: removing a 2D tape contract marker fails the web check.
    #[test]
    fn t_19_018_missing_tape_contract_fails_the_web_check() {
        let root = repo_root();
        let html = fs::read_to_string(root.join("web/index.html")).expect("web/index.html reads");
        let app = fs::read_to_string(root.join("web/app.js")).expect("web/app.js reads");
        let tape = fs::read_to_string(root.join("web/tape.js")).expect("web/tape.js reads");

        let html_problems = missing_html_problems(
            &html,
            "id=\"tape-canvas\"",
            "id=\"tape-removed\"",
            "tape-missing",
        );
        assert!(
            html_problems
                .iter()
                .any(|problem| problem.contains("tape-canvas")),
            "{html_problems:?}"
        );

        let role_problems = missing_html_problems(
            &html,
            "role=\"img\" aria-label=\"24-hour 2D tape of both schedules\"",
            "aria-label=\"24-hour 2D tape of both schedules\"",
            "tape-role",
        );
        assert!(
            role_problems
                .iter()
                .any(|problem| problem.contains("lacks role=img")),
            "{role_problems:?}"
        );

        let app_problems = missing_app_problems(&app, "tapeSummary", "tapeGone");
        assert!(
            app_problems
                .iter()
                .any(|problem| problem.contains("tapeSummary")),
            "{app_problems:?}"
        );

        let layer_problems =
            missing_tape_problems(&tape, "TAPE_LAYER_PX = 10", "TAPE_LAYER_PX = 1");
        assert!(
            layer_problems
                .iter()
                .any(|problem| problem.contains("TAPE_LAYER_PX = 10")),
            "{layer_problems:?}"
        );

        let cap_problems =
            missing_tape_problems(&tape, "showing the first 2,000 firings", "showing a cap");
        assert!(
            cap_problems
                .iter()
                .any(|problem| problem.contains("showing the first 2,000 firings")),
            "{cap_problems:?}"
        );
    }

    fn coverage_fixture(site: &std::path::Path) {
        let dir = site.join("coverage");
        fs::create_dir_all(dir.join("f/chronotary-core/src")).expect("coverage dir");
        fs::write(dir.join("style.css"), "body{}\n").expect("style");
        fs::write(
            dir.join("coverage.json"),
            "{\"schema\":\"chronotary/coverage/v1\",\"commit\":\"0123456789abcdef\"}\n",
        )
        .expect("json");
        let index = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>{CSP_META}{REFERRER_META}<meta charset=\"utf-8\"><title>Coverage</title><link rel=\"stylesheet\" href=\"style.css\"></head>\n<body><a href=\"coverage.json\">json</a> <a href=\"f/chronotary-core/src/lib.rs.html\">lib.rs</a></body>\n</html>\n"
        );
        fs::write(dir.join("index.html"), index).expect("index");
        let page = format!(
            "<!doctype html>\n<html lang=\"en\">\n<head>{CSP_META}{REFERRER_META}<meta charset=\"utf-8\"><title>lib.rs</title><link rel=\"stylesheet\" href=\"../../../style.css\"></head>\n<body><a href=\"../../../index.html\">Coverage index</a><table><tr id=\"L1\" class=\"c\"><td class=\"ln\"><a href=\"#L1\">1</a></td><td class=\"code c\">x</td></tr></table></body>\n</html>\n"
        );
        fs::write(dir.join("f/chronotary-core/src/lib.rs.html"), page).expect("page");
    }

    /// OD-06.T8: a valid coverage subtree passes; an inline script or style attribute is refused.
    #[test]
    fn t_06_008_coverage_subtree_rules_refuse_scripts_and_styles() {
        let site = temp_dir("coverage-valid");
        coverage_fixture(&site);
        let mut problems = Vec::new();
        check_coverage(&site, &mut problems);
        assert!(problems.is_empty(), "{problems:?}");

        let index = site.join("coverage/index.html");
        let valid = fs::read_to_string(&index).expect("index");
        fs::write(
            &index,
            valid.replace("</body>", "<script>alert(1)</script></body>"),
        )
        .expect("inline script");
        let mut problems = Vec::new();
        check_coverage(&site, &mut problems);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("coverage/index.html")
                    && problem.contains("<script")),
            "{problems:?}"
        );

        fs::write(
            &index,
            valid.replace("<body>", "<body><p style=\"color:red\">x</p>"),
        )
        .expect("style attribute");
        let mut problems = Vec::new();
        check_coverage(&site, &mut problems);
        assert!(
            problems.iter().any(
                |problem| problem.contains("coverage/index.html") && problem.contains("style=")
            ),
            "{problems:?}"
        );
        let _ = fs::remove_dir_all(site);
    }

    /// OD-10.T6 / E4: an allowlisted hash passes; one changed byte is refused.
    #[test]
    fn t_10_006_book_allowlist_hash_passes_and_one_byte_change_is_refused() {
        let site = temp_dir("book-allowlist");
        let book = site.join("book");
        fs::create_dir_all(&book).expect("book dir");
        let original = "console.log('ok');\n";
        fs::write(book.join("book.js"), original).expect("write js");
        let allowlist = crate::book::Allowlist {
            files: vec![crate::book::AllowFile {
                path: "book.js".to_string(),
                sha256: super::sha256_hex(original.as_bytes()),
                reason: "test".to_string(),
            }],
            toc: crate::book::TocSpec::default(),
            rewrites: Vec::new(),
        };
        let mut problems = Vec::new();
        super::check_book_js(
            &book,
            "book.js",
            &book.join("book.js"),
            &allowlist,
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
        fs::write(book.join("book.js"), "console.log('no');\n").expect("rewrite js");
        let mut problems = Vec::new();
        super::check_book_js(
            &book,
            "book.js",
            &book.join("book.js"),
            &allowlist,
            &mut problems,
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("sha256 not in book/js-allowlist.toml")),
            "{problems:?}"
        );
        let _ = fs::remove_dir_all(&site);
    }

    fn toc_fixture(literal: &str) -> String {
        format!(
            "// Populate the sidebar\nclass Scrollbox {{\n    connectedCallback() {{\n        this.innerHTML = '{literal}';\n    }}\n}}\n"
        )
    }

    /// OD-10.T10 / E15: a renamed title passes because the literal is blanked;
    /// an `<img>` or `onclick=` in the literal is refused.
    #[test]
    fn t_10_010_toc_template_hash_and_literal_checks() {
        let site = temp_dir("toc");
        let book = site.join("book");
        fs::create_dir_all(&book).expect("book dir");
        fs::write(book.join("introduction.html"), "<html></html>").expect("page");
        let literal = "<ol class=\"chapter\"><li class=\"chapter-item expanded \"><span class=\"chapter-link-wrapper\"><a href=\"introduction.html\">Introduction</a></span></li></ol>";
        let renamed = literal.replace(">Introduction<", ">Introduction renamed<");
        let template = super::sha256_hex(toc_fixture("").as_bytes());
        let mut problems = Vec::new();
        super::check_toc(
            &book,
            "toc.js",
            &toc_fixture(literal),
            &template,
            &mut problems,
        );
        assert!(problems.is_empty(), "{problems:?}");
        let mut problems = Vec::new();
        super::check_toc(
            &book,
            "toc.js",
            &toc_fixture(&renamed),
            &template,
            &mut problems,
        );
        assert!(problems.is_empty(), "renamed title must pass: {problems:?}");
        let with_img = literal.replace("</ol>", "<img src=x></ol>");
        let mut problems = Vec::new();
        super::check_toc(
            &book,
            "toc.js",
            &toc_fixture(&with_img),
            &template,
            &mut problems,
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("disallowed element")),
            "{problems:?}"
        );
        let with_onclick = literal.replace(
            "<a href=\"introduction.html\">",
            "<a href=\"introduction.html\" onclick=\"x()\">",
        );
        let mut problems = Vec::new();
        super::check_toc(
            &book,
            "toc.js",
            &toc_fixture(&with_onclick),
            &template,
            &mut problems,
        );
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("disallowed attribute onclick")),
            "{problems:?}"
        );
        let _ = fs::remove_dir_all(&site);
    }
}
