//! `cargo xtask book --out DIR [--check]`: build the mdBook, harden the HTML for
//! the binding CSP, write `book.json` and (with `--check`) prove the build is
//! deterministic and within budget. OD-10.

use crate::web_check::{CSP_META, REFERRER_META};
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use walkdir::WalkDir;

const USAGE: &str = "usage: cargo xtask book --out DIR [--check]";
const MDBOOK_VERSION: &str = "0.5.4";
/// The book's own size budget (2.5 MB). `book.json` is excluded (it hashes the
/// other files, so it cannot include its own digest).
const BOOK_BUDGET: u64 = 2_621_440;

/// The mdBook asset allowlist: `book/js-allowlist.toml`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct Allowlist {
    #[serde(default, rename = "file")]
    pub(crate) files: Vec<AllowFile>,
    #[serde(default)]
    pub(crate) toc: TocSpec,
    #[serde(default, rename = "rewrite")]
    pub(crate) rewrites: Vec<Rewrite>,
}

/// One allowlisted mdBook JavaScript file.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct AllowFile {
    pub(crate) path: String,
    pub(crate) sha256: String,
    #[allow(dead_code)]
    pub(crate) reason: String,
}

/// The `[toc]` template hash for mdBook's generated `toc.js`.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct TocSpec {
    #[serde(default)]
    pub(crate) template_sha256: String,
    #[allow(dead_code)]
    #[serde(default)]
    pub(crate) reason: String,
}

/// One exact-string HTML rewrite row.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Rewrite {
    pub(crate) from: String,
    pub(crate) to: String,
    #[allow(dead_code)]
    pub(crate) reason: String,
}

impl Allowlist {
    /// Load `book/js-allowlist.toml`.
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parse {}", path.display()))
    }

    /// The allowed sha256 for a book-relative JS path.
    pub(crate) fn file_hash(&self, path: &str) -> Option<&str> {
        self.files
            .iter()
            .find(|entry| entry.path == path)
            .map(|entry| entry.sha256.as_str())
    }
}

/// What one `xtask book` build produced.
#[derive(Debug, Clone)]
pub struct BookReport {
    /// HTML pages in the hardened output.
    pub pages: usize,
    /// Inline scripts moved to content-addressed files.
    pub inline_scripts_moved: usize,
    /// Bytes of every output file except `book.json`.
    pub bytes: u64,
}

/// One line of an expanded Markdown source and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LineOrigin {
    pub(crate) file: String,
    pub(crate) line: usize,
    pub(crate) included_by: Option<String>,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn display_path(path: &Path) -> String {
    let root = repo_root();
    let root = root.canonicalize().unwrap_or(root);
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    canonical.strip_prefix(&root).map_or_else(
        |_| path.to_string_lossy().replace('\\', "/"),
        |rel| rel.to_string_lossy().replace('\\', "/"),
    )
}

// ---------------------------------------------------------------------------
// HTML hardening
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Attr {
    name: String,
    value: Option<String>,
}

fn find_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    if from >= haystack.len() {
        return None;
    }
    let lower = haystack[from..].to_ascii_lowercase();
    lower.find(needle).map(|offset| from + offset)
}

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html.as_bytes()[start..].iter().copied().enumerate() {
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(start + offset);
        }
    }
    None
}

fn tag_name(tag: &str) -> &str {
    let rest = tag.strip_prefix('<').unwrap_or(tag);
    let end = rest
        .find(|character: char| character.is_whitespace() || character == '>' || character == '/')
        .unwrap_or(rest.len());
    &rest[..end]
}

#[allow(clippy::too_many_lines)]
fn parse_attrs(tag: &str) -> Vec<Attr> {
    let bytes = tag.as_bytes();
    let mut index = 0usize;
    if bytes.first() == Some(&b'<') {
        index = 1;
    }
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'>'
        && bytes[index] != b'/'
    {
        index += 1;
    }
    let mut attrs = Vec::new();
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' || bytes[index] == b'/' {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'>'
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = tag[name_start..index].to_string();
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
                value = Some(tag[value_start..index].to_string());
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len()
                    && !bytes[index].is_ascii_whitespace()
                    && bytes[index] != b'>'
                {
                    index += 1;
                }
                value = Some(tag[value_start..index].to_string());
            }
        }
        if !name.is_empty() {
            attrs.push(Attr { name, value });
        }
    }
    attrs
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in digest {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn move_inline_scripts(
    html: &str,
    root_rel: &str,
    js_dir: &Path,
    rel: &str,
) -> Result<(String, usize)> {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    let mut moved = 0usize;
    let mut emitted: BTreeSet<String> = BTreeSet::new();
    while let Some(start) = find_ci(html, "<script", cursor) {
        let boundary = html.as_bytes().get(start + 7).copied();
        if !boundary.is_none_or(|byte| byte.is_ascii_whitespace() || byte == b'>' || byte == b'/') {
            out.push_str(&html[cursor..=start + 6]);
            cursor = start + 7;
            continue;
        }
        out.push_str(&html[cursor..start]);
        let open_end = find_tag_end(html, start)
            .ok_or_else(|| anyhow!("{rel}: <script> tag without a closing `>`"))?;
        let open_tag = &html[start..=open_end];
        let close_start = find_ci(html, "</script", open_end + 1)
            .ok_or_else(|| anyhow!("{rel}: <script> tag without </script>"))?;
        let close_end = find_tag_end(html, close_start)
            .ok_or_else(|| anyhow!("{rel}: </script> tag without a closing `>`"))?;
        let attrs = parse_attrs(open_tag);
        let has_src = attrs
            .iter()
            .any(|attr| attr.name.eq_ignore_ascii_case("src"));
        if has_src {
            out.push_str(&html[start..=close_end]);
        } else {
            let body = &html[open_end + 1..close_start];
            let file_name = format!("inline-{}.js", &sha256_hex(body.as_bytes())[..16]);
            let src = format!("{root_rel}js/{file_name}");
            if emitted.insert(src.clone()) {
                fs::create_dir_all(js_dir)
                    .with_context(|| format!("create {}", js_dir.display()))?;
                let path = js_dir.join(&file_name);
                if path.is_file() {
                    let existing = fs::read_to_string(&path)
                        .with_context(|| format!("read {}", path.display()))?;
                    if existing != body {
                        bail!(
                            "{rel}: inline script hash collision for {file_name}; the existing file differs"
                        );
                    }
                } else {
                    fs::write(&path, body).with_context(|| format!("write {}", path.display()))?;
                }
                let _ = write!(out, "<script src=\"{src}\"></script>");
                moved += 1;
            }
        }
        cursor = close_end + 1;
    }
    out.push_str(&html[cursor..]);
    Ok((out, moved))
}

fn insert_csp(html: &str, rel: &str) -> Result<String> {
    let head =
        find_ci(html, "<head", 0).ok_or_else(|| anyhow!("{rel}: page has no <head> element"))?;
    let boundary = html.as_bytes().get(head + 5).copied();
    if !boundary.is_none_or(|byte| byte.is_ascii_whitespace() || byte == b'>') {
        bail!("{rel}: malformed <head> element");
    }
    let head_end = find_tag_end(html, head)
        .ok_or_else(|| anyhow!("{rel}: <head> tag without a closing `>`"))?;
    let mut out = String::with_capacity(html.len() + CSP_META.len() + REFERRER_META.len() + 2);
    out.push_str(&html[..=head_end]);
    out.push_str(CSP_META);
    out.push('\n');
    out.push_str(REFERRER_META);
    out.push_str(&html[head_end + 1..]);
    Ok(out)
}

fn remove_toc_iframes(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0usize;
    while let Some(start) = find_ci(html, "<noscript", cursor) {
        let boundary = html.as_bytes().get(start + 9).copied();
        if !boundary.is_none_or(|byte| byte.is_ascii_whitespace() || byte == b'>') {
            out.push_str(&html[cursor..start + 9]);
            cursor = start + 9;
            continue;
        }
        let Some(open_end) = find_tag_end(html, start) else {
            break;
        };
        let Some(close_start) = find_ci(html, "</noscript", open_end + 1) else {
            break;
        };
        let Some(close_end) = find_tag_end(html, close_start) else {
            break;
        };
        let block = &html[start..=close_end];
        let lower = block.to_ascii_lowercase();
        if lower.contains("<iframe") && lower.contains("toc.html") {
            out.push_str(&html[cursor..start]);
        } else {
            out.push_str(&html[cursor..=close_end]);
        }
        cursor = close_end + 1;
    }
    out.push_str(&html[cursor..]);
    out
}

fn refuse_unsafe_html(html: &str, rel: &str) -> Result<()> {
    let mut cursor = 0usize;
    while let Some(lt) = html[cursor..].find('<') {
        let start = cursor + lt;
        if html[start..].starts_with("<!--") {
            let Some(end) = html[start + 4..].find("-->") else {
                break;
            };
            cursor = start + 4 + end + 3;
            continue;
        }
        if html[start..].starts_with("<!") || html[start..].starts_with("<?") {
            let Some(end) = find_tag_end(html, start) else {
                break;
            };
            cursor = end + 1;
            continue;
        }
        let Some(end) = find_tag_end(html, start) else {
            break;
        };
        let tag = &html[start..=end];
        let name = tag_name(tag).to_ascii_lowercase();
        if name == "style" {
            bail!("{rel}: <style> element is not allowed under style-src 'self'");
        }
        if name == "script" {
            let has_src = parse_attrs(tag)
                .iter()
                .any(|attr| attr.name.eq_ignore_ascii_case("src"));
            if !has_src {
                bail!("{rel}: inline script is not allowed");
            }
        }
        for attr in parse_attrs(tag) {
            let lname = attr.name.to_ascii_lowercase();
            if lname.starts_with("on")
                && lname.len() > 2
                && lname[2..].bytes().all(|byte| byte.is_ascii_alphabetic())
            {
                bail!("{rel}: inline event handler attribute {lname} is not allowed");
            }
            if lname == "style" {
                let value = attr.value.unwrap_or_default();
                bail!("{rel}: style attribute `{value}` is not allowed under style-src 'self'");
            }
            if matches!(lname.as_str(), "href" | "src")
                && attr.value.as_deref().is_some_and(|value| {
                    value.trim().to_ascii_lowercase().starts_with("javascript:")
                })
            {
                bail!("{rel}: javascript: URL in {lname} is not allowed");
            }
        }
        cursor = end + 1;
    }
    Ok(())
}

fn apply_rewrites(html: &str, rewrites: &[Rewrite], matched: &mut [usize]) -> Result<String> {
    let mut out = html.to_string();
    for (index, row) in rewrites.iter().enumerate() {
        if row.from.is_empty() {
            bail!("rewrite row {} has an empty `from`", index + 1);
        }
        let count = out.matches(&row.from).count();
        if count > 0 {
            out = out.replace(&row.from, &row.to);
            if let Some(slot) = matched.get_mut(index) {
                *slot = slot.saturating_add(count);
            }
        }
    }
    Ok(out)
}

/// `harden_html`: move inline scripts, insert the binding CSP/referrer metas,
/// apply the `[[rewrite]]` rows and refuse unsafe markup. Pure except for
/// writing the moved script files into `js_dir`.
#[allow(dead_code)] // public OD-10 API; `book::build` uses the tracked internal form
pub fn harden_html(html: &str, root_rel: &str, js_dir: &Path) -> Result<String> {
    let allowlist = Allowlist::load(&repo_root().join("book/js-allowlist.toml"))?;
    let mut matched = vec![0usize; allowlist.rewrites.len()];
    let (page, _) = harden_page(
        html,
        "page.html",
        root_rel,
        js_dir,
        &allowlist.rewrites,
        &mut matched,
    )?;
    Ok(page)
}

fn harden_page(
    html: &str,
    rel: &str,
    root_rel: &str,
    js_dir: &Path,
    rewrites: &[Rewrite],
    matched: &mut [usize],
) -> Result<(String, usize)> {
    let cleaned = remove_toc_iframes(html);
    let (moved_html, moved) = move_inline_scripts(&cleaned, root_rel, js_dir, rel)?;
    let with_csp = insert_csp(&moved_html, rel)?;
    let rewritten = apply_rewrites(&with_csp, rewrites, matched)?;
    refuse_unsafe_html(&rewritten, rel)?;
    Ok((rewritten, moved))
}

fn rewrite_problem(index: usize, matched: usize) -> Option<String> {
    if matched == 0 {
        Some(format!("rewrite row {} matched 0 pages", index + 1))
    } else {
        None
    }
}

fn check_rewrite_rows(rewrites: &[Rewrite], matched: &[usize]) -> Result<()> {
    for (index, _) in rewrites.iter().enumerate() {
        if let Some(problem) = rewrite_problem(index, matched.get(index).copied().unwrap_or(0)) {
            bail!("{problem}");
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Includes
// ---------------------------------------------------------------------------

fn read_directive(line: &str) -> Option<&str> {
    let start = line.find("{{#")?;
    let rest = &line[start + 3..];
    let end = rest.find("}}")?;
    Some(&rest[..end])
}

#[allow(clippy::too_many_lines)]
fn expand_file(
    path: &Path,
    parent_display: Option<&str>,
    stack: &mut Vec<PathBuf>,
    origins: &mut Vec<LineOrigin>,
) -> Result<String> {
    let canonical = path
        .canonicalize()
        .with_context(|| format!("include file not found: {}", path.display()))?;
    if let Some(position) = stack.iter().position(|entry| entry == &canonical) {
        let chain: Vec<String> = stack[position..]
            .iter()
            .map(|entry| display_path(entry))
            .chain(std::iter::once(display_path(&canonical)))
            .collect();
        bail!("include cycle: {}", chain.join(" -> "));
    }
    stack.push(canonical.clone());
    let text =
        fs::read_to_string(&canonical).with_context(|| format!("read {}", canonical.display()))?;
    let file_display = display_path(&canonical);
    let mut out = String::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if let Some(directive) = read_directive(line) {
            let trimmed = line.trim();
            let whole_line = trimmed.starts_with("{{#") && trimmed.ends_with("}}");
            let body = directive.trim();
            let Some(relative) = body.strip_prefix("include ") else {
                bail!("only whole-file includes are supported ({file_display}:{line_number})");
            };
            let relative = relative.trim();
            if !whole_line
                || relative.is_empty()
                || relative.contains(':')
                || relative.contains("{{")
                || relative.contains("}}")
            {
                bail!("only whole-file includes are supported ({file_display}:{line_number})");
            }
            let include_path = canonical
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(relative);
            let child = expand_file(&include_path, Some(&file_display), stack, origins)?;
            out.push_str(&child);
        } else {
            if line.contains("{{#") || line.contains("{{#include") {
                bail!("only whole-file includes are supported ({file_display}:{line_number})");
            }
            origins.push(LineOrigin {
                file: file_display.clone(),
                line: line_number,
                included_by: parent_display.map(str::to_string),
            });
            out.push_str(line);
            out.push('\n');
        }
    }
    stack.pop();
    Ok(out)
}

/// Expand whole-file `{{#include path}}` directives recursively.
#[allow(dead_code)] // public OD-10 API; the runner uses the origin-tracking form
pub fn expand_includes(md_path: &Path) -> Result<String> {
    let (text, _origins) = expand_includes_with_origins(md_path)?;
    Ok(text)
}

/// Expand includes and keep the source origin of every expanded line.
pub(crate) fn expand_includes_with_origins(md_path: &Path) -> Result<(String, Vec<LineOrigin>)> {
    let mut stack = Vec::new();
    let mut origins = Vec::new();
    let text = expand_file(md_path, None, &mut stack, &mut origins)?;
    Ok((text, origins))
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------

fn mdbook_version() -> Result<String> {
    let output = Command::new("mdbook")
        .arg("--version")
        .output()
        .context("run mdbook --version (install mdbook 0.5.4)")?;
    if !output.status.success() {
        bail!("mdbook --version failed");
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let raw = text.split_whitespace().last().unwrap_or("");
    let version = raw.strip_prefix('v').unwrap_or(raw).to_string();
    if version != MDBOOK_VERSION {
        bail!("mdbook {MDBOOK_VERSION} is required; found {version:?}");
    }
    Ok(version)
}

fn git_head() -> Result<String> {
    let root = repo_root();
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&root)
        .output()
        .context("run git rev-parse HEAD")?;
    if !output.status.success() {
        bail!("git rev-parse HEAD failed");
    }
    let commit = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if commit.len() != 40 || !commit.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("git rev-parse HEAD returned an unexpected commit {commit:?}");
    }
    Ok(commit)
}

struct Built {
    pages: usize,
    inline_scripts_moved: usize,
    bytes: u64,
}

#[derive(Serialize)]
struct BookJson<'a> {
    schema: &'a str,
    commit: &'a str,
    mdbook: &'a str,
    pages: usize,
    bytes: u64,
    files: &'a BTreeMap<String, String>,
}

fn output_files(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut files = Vec::new();
    for entry in WalkDir::new(dir).follow_links(false).sort_by_file_name() {
        let entry = entry.with_context(|| format!("walk {}", dir.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(dir)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        files.push((rel, entry.path().to_path_buf()));
    }
    files.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(files)
}

fn hash_tree(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut files = BTreeMap::new();
    for (rel, path) in output_files(dir)? {
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        files.insert(rel, sha256_hex(&bytes));
    }
    Ok(files)
}

fn tree_bytes(dir: &Path) -> Result<u64> {
    let mut total = 0u64;
    for (rel, path) in output_files(dir)? {
        if rel == "book.json" {
            continue;
        }
        let bytes = fs::metadata(&path).with_context(|| format!("stat {}", path.display()))?;
        total = total.saturating_add(bytes.len());
    }
    Ok(total)
}

fn write_book_json(dir: &Path, commit: &str, version: &str) -> Result<(usize, u64)> {
    let mut files = hash_tree(dir)?;
    files.remove("book.json");
    let pages = files
        .keys()
        .filter(|path| {
            Path::new(path)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("html"))
        })
        .count();
    let bytes = tree_bytes(dir)?;
    let document = BookJson {
        schema: "chronotary/book/v1",
        commit,
        mdbook: version,
        pages,
        bytes,
        files: &files,
    };
    let json = serde_json::to_string(&document).context("serialise book.json")?;
    fs::write(dir.join("book.json"), json)
        .with_context(|| format!("write {}", dir.join("book.json").display()))?;
    Ok((pages, bytes))
}

#[allow(clippy::too_many_lines)]
fn build_into(book_dir: &Path, dest: &Path) -> Result<Built> {
    if !book_dir.is_dir() {
        bail!("book directory not found: {}", book_dir.display());
    }
    let allowlist = Allowlist::load(&book_dir.join("js-allowlist.toml"))?;
    let version = mdbook_version()?;
    let commit = git_head()?;

    let output = Command::new("mdbook")
        .arg("build")
        .arg(book_dir)
        .arg("--dest-dir")
        .arg(dest)
        .output()
        .context("run mdbook build")?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("mdbook build failed:\n{stderr}");
    }

    // mdBook's own 404.html and toc.html are not part of the site contract.
    for name in ["404.html", "toc.html"] {
        let path = dest.join(name);
        if path.is_file() {
            fs::remove_file(&path).with_context(|| format!("remove {}", path.display()))?;
        }
    }

    let js_dir = dest.join("js");
    let mut pages = 0usize;
    let mut inline_scripts_moved = 0usize;
    let mut rewrite_matches = vec![0usize; allowlist.rewrites.len()];
    let mut html_files = Vec::new();
    for (rel, path) in output_files(dest)? {
        if Path::new(&rel)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("html"))
        {
            html_files.push((rel, path));
        }
    }
    for (rel, path) in html_files {
        let html = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let depth = rel.matches('/').count();
        let root_rel = "../".repeat(depth);
        let (hardened, moved) = harden_page(
            &html,
            &rel,
            &root_rel,
            &js_dir,
            &allowlist.rewrites,
            &mut rewrite_matches,
        )?;
        fs::write(&path, hardened).with_context(|| format!("write {}", path.display()))?;
        pages += 1;
        inline_scripts_moved = inline_scripts_moved.saturating_add(moved);
    }
    check_rewrite_rows(&allowlist.rewrites, &rewrite_matches)?;

    let (book_pages, bytes) = write_book_json(dest, &commit, &version)?;
    if pages != book_pages {
        bail!("book page count changed while writing book.json ({pages} != {book_pages})");
    }
    Ok(Built {
        pages,
        inline_scripts_moved,
        bytes,
    })
}

fn temp_dir(tag: &str) -> PathBuf {
    let unique = format!(
        "chronotary-book-{}-{}-{tag}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_nanos())
    );
    std::env::temp_dir().join(unique)
}

fn sync_tree(src: &Path, dst: &Path) -> Result<()> {
    if dst.exists() {
        fs::remove_dir_all(dst).with_context(|| format!("remove {}", dst.display()))?;
    }
    fs::create_dir_all(dst).with_context(|| format!("create {}", dst.display()))?;
    for (rel, path) in output_files(src)? {
        let target = dst.join(&rel);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
        }
        fs::copy(&path, &target)
            .with_context(|| format!("copy {} to {}", path.display(), target.display()))?;
    }
    Ok(())
}

fn first_difference(left: &Path, right: &Path) -> Result<Option<String>> {
    let left_files = hash_tree(left)?;
    let right_files = hash_tree(right)?;
    let left_paths: BTreeSet<&String> = left_files.keys().collect();
    let right_paths: BTreeSet<&String> = right_files.keys().collect();
    if let Some(path) = left_paths.symmetric_difference(&right_paths).next() {
        return Ok(Some((*path).clone()));
    }
    for (path, left_hash) in &left_files {
        if let Some(right_hash) = right_files.get(path)
            && left_hash != right_hash
        {
            return Ok(Some(path.clone()));
        }
    }
    Ok(None)
}

/// Build the book into `out`; with `check`, build twice and compare plus budget.
pub fn build(book_dir: &Path, out: &Path) -> Result<BookReport> {
    let first = temp_dir("build-a");
    let _ = fs::remove_dir_all(&first);
    let built = build_into(book_dir, &first)?;
    sync_tree(&first, out)?;
    let _ = fs::remove_dir_all(&first);
    Ok(BookReport {
        pages: built.pages,
        inline_scripts_moved: built.inline_scripts_moved,
        bytes: built.bytes,
    })
}

fn check_build(book_dir: &Path, out: &Path) -> Result<BookReport> {
    let first = temp_dir("check-a");
    let second = temp_dir("check-b");
    let _ = fs::remove_dir_all(&first);
    let _ = fs::remove_dir_all(&second);
    let built_first = build_into(book_dir, &first)?;
    let built_second = build_into(book_dir, &second)?;
    if let Some(path) = first_difference(&first, &second)? {
        bail!("two consecutive book builds differ at {path}");
    }
    if built_first.pages != built_second.pages || built_first.bytes != built_second.bytes {
        bail!("two consecutive book builds differ in the report");
    }
    if built_first.bytes > BOOK_BUDGET {
        let format_mb = |bytes: u64| {
            format!(
                "{}.{}",
                bytes / 1_048_576,
                (bytes % 1_048_576) * 10 / 1_048_576
            )
        };
        bail!(
            "book {} MB > {} MB",
            format_mb(built_first.bytes),
            format_mb(BOOK_BUDGET)
        );
    }
    sync_tree(&first, out)?;
    let _ = fs::remove_dir_all(&first);
    let _ = fs::remove_dir_all(&second);
    Ok(BookReport {
        pages: built_first.pages,
        inline_scripts_moved: built_first.inline_scripts_moved,
        bytes: built_first.bytes,
    })
}

fn parse_options(args: &[String]) -> std::result::Result<(PathBuf, bool), String> {
    let mut out: Option<PathBuf> = None;
    let mut check = false;
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--out" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --out\n{USAGE}"));
                };
                out = Some(PathBuf::from(value));
                index += 2;
            }
            "--check" => {
                check = true;
                index += 1;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    let Some(out) = out else {
        return Err(format!("missing --out\n{USAGE}"));
    };
    Ok((out, check))
}

/// Run `cargo xtask book --out DIR [--check]`.
pub fn run(args: &[String]) -> ExitCode {
    let (out, check) = match parse_options(args) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(64);
        }
    };
    let root = repo_root();
    let book_dir = root.join("book");
    let out = if out.is_absolute() {
        out
    } else {
        root.join(out)
    };
    let result = if check {
        check_build(&book_dir, &out)
    } else {
        build(&book_dir, &out)
    };
    match result {
        Ok(report) => {
            println!(
                "xtask book: OK ({} pages, {} inline scripts moved, {} bytes{})",
                report.pages,
                report.inline_scripts_moved,
                report.bytes,
                if check { ", deterministic" } else { "" }
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask book: FAILED: {error}");
            ExitCode::from(1)
        }
    }
}

// ---------------------------------------------------------------------------
// Tests (OD-10.T1, T2, T3, T10)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::{
        Allowlist, Rewrite, check_rewrite_rows, expand_includes, harden_html, rewrite_problem,
    };
    use std::fs;
    use std::path::PathBuf;

    fn temp(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "chronotary-book-test-{}-{name}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("temp dir");
        path
    }

    /// OD-10.T1: inline scripts move to content-addressed files, CSP is the
    /// first child of `<head>` and the one style rewrite applies.
    #[test]
    fn t_10_001_harden_html_moves_inline_scripts_and_rewrites_clear() {
        let dir = temp("t1");
        let js = dir.join("js");
        let html = "<!doctype html><html><head><title>x</title></head><body>\
            <div style=\"clear: both\"></div>\
            <script>const first = 1;</script>\
            <p>middle</p>\
            <script>const second = 2;</script>\
            </body></html>";
        let out = harden_html(html, "", &js).expect("harden");
        assert!(!out.contains("<script>const first"));
        assert!(!out.contains("<script>const second"));
        let head = out.find("<head>").expect("head");
        assert!(out[head + 6..].starts_with(super::CSP_META), "{out}");
        assert!(out.contains("<div class=\"chronotary-clear\"></div>"));
        assert!(!out.contains("style="));
        assert!(!out.contains("type=\"module\""));
        let scripts: Vec<&str> = out
            .match_indices("<script src=\"")
            .map(|(index, _)| {
                let rest = &out[index + "<script src=\"".len()..];
                &rest[..rest.find('"').unwrap_or(0)]
            })
            .collect();
        assert_eq!(scripts.len(), 2);
        let mut unique = scripts.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), scripts.len());
        let first_pos = out
            .find(&format!("src=\"{}\"", scripts[0]))
            .expect("first script position");
        let second_pos = out
            .find(&format!("src=\"{}\"", scripts[1]))
            .expect("second script position");
        assert!(first_pos < second_pos);
        assert_eq!(
            fs::read_dir(&js).expect("js dir").count(),
            2,
            "two moved scripts"
        );
        for entry in fs::read_dir(&js).expect("js dir") {
            let path = entry.expect("entry").path();
            let body = fs::read_to_string(path).expect("script reads");
            assert!(body == "const first = 1;" || body == "const second = 2;");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// OD-10.T2: inline handlers, javascript: URLs and `<style>` are refused.
    #[test]
    fn t_10_002_harden_html_refuses_unsafe_markup() {
        let dir = temp("t2");
        let js = dir.join("js");
        let onclick = harden_html(
            "<html><head></head><body><button onclick=\"x()\">x</button></body></html>",
            "",
            &js,
        )
        .expect_err("onclick must fail");
        assert!(
            onclick
                .to_string()
                .contains("inline event handler attribute onclick"),
            "{onclick}"
        );
        let jsurl = harden_html(
            "<html><head></head><body><a href=\"javascript:alert(1)\">x</a></body></html>",
            "",
            &js,
        )
        .expect_err("javascript URL must fail");
        assert!(jsurl.to_string().contains("javascript: URL"), "{jsurl}");
        let style = harden_html(
            "<html><head><style>body{}</style></head><body></body></html>",
            "",
            &js,
        )
        .expect_err("style element must fail");
        assert!(style.to_string().contains("<style> element"), "{style}");
        let style_attr = harden_html(
            "<html><head></head><body><p style=\"color:red\">x</p></body></html>",
            "",
            &js,
        )
        .expect_err("style attribute must fail");
        assert!(
            style_attr.to_string().contains("style attribute"),
            "{style_attr}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// OD-10.T3: whole-file includes expand; anchor includes and cycles fail.
    #[test]
    fn t_10_003_expand_includes_whole_file_anchor_and_cycle() {
        let dir = temp("t3");
        let included = dir.join("included.md");
        fs::write(&included, "line one\nline two\n").expect("write include");
        let main = dir.join("main.md");
        fs::write(&main, "before\n{{#include included.md}}\nafter\n").expect("write main");
        let expanded = expand_includes(&main).expect("expand");
        assert!(
            expanded.contains("before\nline one\nline two\nafter"),
            "{expanded}"
        );
        let anchor = dir.join("anchor.md");
        fs::write(&anchor, "{{#include included.md:flags}}\n").expect("write anchor");
        let error = expand_includes(&anchor).expect_err("anchor must fail");
        assert!(
            error
                .to_string()
                .contains("only whole-file includes are supported"),
            "{error}"
        );
        assert!(error.to_string().contains("anchor.md:1"), "{error}");
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        fs::write(&a, "{{#include b.md}}\n").expect("write a");
        fs::write(&b, "{{#include a.md}}\n").expect("write b");
        let error = expand_includes(&a).expect_err("cycle must fail");
        assert!(error.to_string().contains("include cycle"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// OD-10.E16 / T10: a rewrite row that matches nothing is an error.
    #[test]
    fn t_10_010_rewrite_row_with_zero_matches_errors() {
        let rows = vec![Rewrite {
            from: "<div style=\"clear: both\"></div>".to_string(),
            to: "<div class=\"chronotary-clear\"></div>".to_string(),
            reason: "test".to_string(),
        }];
        assert!(rewrite_problem(0, 0).is_some());
        assert!(rewrite_problem(0, 1).is_none());
        let error = check_rewrite_rows(&rows, &[0]).expect_err("zero matches must fail");
        assert!(
            error.to_string().contains("rewrite row 1 matched 0 pages"),
            "{error}"
        );
        assert!(check_rewrite_rows(&rows, &[2]).is_ok());
    }

    /// The repo allowlist parses and its rows are non-empty.
    #[test]
    fn allowlist_parses_from_the_repo() {
        let path = super::repo_root().join("book/js-allowlist.toml");
        let allowlist = Allowlist::load(&path).expect("allowlist parses");
        assert!(!allowlist.toc.template_sha256.is_empty());
        assert!(!allowlist.rewrites.is_empty());
    }
}
