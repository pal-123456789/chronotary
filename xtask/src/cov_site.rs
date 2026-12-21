//! `cargo xtask cov-site`: render the static line-by-line coverage report.
//!
//! The report is plain HTML and CSS (no JavaScript, no timestamps), so the same
//! LCOV input renders to byte-identical files on every run.

#![allow(clippy::format_push_string, clippy::cast_precision_loss)]

use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::check_deps::repo_root;
use crate::cov_gate::{
    self, CrateResult, Exclusion, FileLines, FileResult, percent, test_module_start,
};
use crate::web_check::{CSP_META, REFERRER_META};

const USAGE: &str =
    "usage: cargo xtask cov-site --lcov FILE --json FILE --out DIR [--uncovered-only]";
const COVERAGE_BUDGET: u64 = 3 * 1024 * 1024;
const STYLE_CSS: &str = "\
:root{color-scheme:light dark}body{font:15px/1.45 system-ui,sans-serif;margin:0;padding:1.5rem;max-width:70rem}\
h1,h2{line-height:1.2}table{border-collapse:collapse;width:100%;margin:1rem 0}\
th,td{border:1px solid #8888;padding:.25rem .45rem;text-align:left;vertical-align:top}\
td.num,th.num{text-align:right;font-variant-numeric:tabular-nums}\
code,pre,.source{font-family:ui-monospace,monospace}\
.source{border-collapse:collapse}.source td{padding:0 .5rem;white-space:pre-wrap;word-break:break-word}\
.source .ln{color:#888;text-align:right;user-select:none;width:1%}\
.source tr.c td.code{background:#1a7f3722}.source tr.u td.code{background:#cf222e33}\
.source tr.t td.code{color:#888}.source tr.n td.code{color:#777}\
.muted{color:#777}.note{border-left:3px solid #888;padding:.25rem .75rem}\
";

/// Metadata plus source text and LCOV hits used by `render_site`.
#[derive(Debug, Default)]
pub(crate) struct SourceIndex {
    pub files: BTreeMap<String, String>,
    pub hits: BTreeMap<String, BTreeMap<u32, u64>>,
    pub commit: String,
    pub cargo_llvm_cov: String,
    pub rustc: String,
    pub exclusions: Vec<Exclusion>,
}

/// Totals of one rendered report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SiteStats {
    pub bytes: u64,
    pub pages: usize,
}

#[derive(Debug, Deserialize)]
struct CoverageDoc {
    schema: String,
    commit: String,
    cargo_llvm_cov: String,
    rustc: String,
    crates: Vec<CrateDoc>,
    exclusions: Vec<Exclusion>,
}

#[derive(Debug, Deserialize)]
struct CrateDoc {
    name: String,
    product_lines: u32,
    product_covered: u32,
    all_lines: u32,
    all_covered: u32,
    masked_test_lines: u32,
    files: Vec<FileDoc>,
}

#[derive(Debug, Deserialize)]
struct FileDoc {
    path: String,
    product_lines: u32,
    product_covered: u32,
    product_bp: Option<u32>,
    measured: bool,
}

/// HTML-escapes `& < > " '` in source text and metadata.
pub(crate) fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            other => escaped.push(other),
        }
    }
    escaped
}

fn page_prefix(crate_name: &str, file_path: &str) -> String {
    let prefix = format!("crates/{crate_name}/");
    file_path
        .strip_prefix(&prefix)
        .unwrap_or(file_path)
        .to_string()
}

fn file_page_rel(crate_name: &str, file_path: &str) -> String {
    format!("f/{crate_name}/{}.html", page_prefix(crate_name, file_path))
}

fn relative_to_root(depth: usize, target: &str) -> String {
    format!("{}{target}", "../".repeat(depth))
}

fn stylesheet_href(depth: usize) -> String {
    relative_to_root(depth, "style.css")
}

fn index_href(depth: usize) -> String {
    relative_to_root(depth, "index.html")
}

fn head(title: &str, stylesheet: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>{CSP_META}{REFERRER_META}<meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><link rel=\"stylesheet\" href=\"{}\"></head>\n",
        escape_html(title),
        escape_html(stylesheet)
    )
}

fn line_class(
    line: u32,
    test_start: Option<u32>,
    hits: Option<&BTreeMap<u32, u64>>,
) -> &'static str {
    if test_start.is_some_and(|start| line >= start) {
        return "t";
    }
    match hits.and_then(|map| map.get(&line)) {
        Some(count) if *count > 0 => "c",
        Some(_) => "u",
        None => "n",
    }
}

fn uncovered_ranges(lines: &[&str], classes: &[&'static str]) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for (index, class) in classes.iter().enumerate() {
        if *class != "u" {
            continue;
        }
        let start = index.saturating_sub(2);
        let end = (index + 2).min(lines.len().saturating_sub(1));
        if let Some(last) = ranges.last_mut()
            && start <= last.1 + 1
        {
            last.1 = last.1.max(end);
            continue;
        }
        ranges.push((start, end));
    }
    ranges
}

fn render_source_rows(lines: &[&str], classes: &[&'static str], uncovered_only: bool) -> String {
    let ranges = if uncovered_only {
        uncovered_ranges(lines, classes)
    } else if lines.is_empty() {
        Vec::new()
    } else {
        vec![(0, lines.len() - 1)]
    };
    if ranges.is_empty() {
        return "<p class=\"note\">No uncovered product lines.</p>\n".to_string();
    }
    let mut html = String::from("<table class=\"source\">\n<tbody>\n");
    for (range_index, (start, end)) in ranges.iter().enumerate() {
        if range_index > 0 {
            html.push_str(
                "<tr class=\"gap\"><td class=\"ln\">…</td><td class=\"code\">…</td></tr>\n",
            );
        }
        for index in *start..=*end {
            let number = index + 1;
            let class = classes[index];
            let text = escape_html(lines[index]);
            html.push_str(&format!(
                "<tr id=\"L{number}\" class=\"{class}\"><td class=\"ln\"><a href=\"#L{number}\">{number}</a></td><td class=\"code {class}\">{text}</td></tr>\n"
            ));
        }
    }
    html.push_str("</tbody>\n</table>\n");
    html
}

fn bp_cell(bp: Option<u32>) -> String {
    bp.map_or_else(|| "—".to_string(), |bp| format!("{} %", percent(bp)))
}

#[allow(clippy::too_many_lines)]
fn render_index(results: &[CrateResult], sources: &SourceIndex) -> String {
    let mut html = head("Coverage · Chronotary", "style.css");
    html.push_str("<body>\n<main>\n<h1>Coverage</h1>\n");
    html.push_str(&format!(
        "<p class=\"muted\">Commit <code>{}</code> · cargo-llvm-cov <code>{}</code> · <code>{}</code></p>\n",
        escape_html(&sources.commit),
        escape_html(&sources.cargo_llvm_cov),
        escape_html(&sources.rustc)
    ));
    html.push_str(
        "<p class=\"note\">Product lines exclude the trailing <code>#[cfg(test)] mod tests</code> block of each file. \
         Lines are <code>c</code> covered, <code>u</code> uncovered, <code>n</code> not instrumented and \
         <code>t</code> masked test module. Percentages are floor(10000 × covered / lines).</p>\n",
    );
    html.push_str("<h2>Crates</h2>\n<table>\n<thead><tr><th>Crate</th><th class=\"num\">Product lines</th><th class=\"num\">Covered</th><th class=\"num\">Product coverage</th><th class=\"num\">All lines</th><th class=\"num\">All covered</th><th class=\"num\">Masked test lines</th></tr></thead>\n<tbody>\n");
    for krate in results {
        html.push_str(&format!(
            "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>\n",
            escape_html(&krate.name),
            krate.product_lines,
            krate.product_covered,
            bp_cell(krate.product_bp()),
            krate.all_lines,
            krate.all_covered,
            krate.masked_test_lines
        ));
    }
    html.push_str("</tbody>\n</table>\n");
    html.push_str("<h2>Files</h2>\n<table>\n<thead><tr><th>File</th><th class=\"num\">Product lines</th><th class=\"num\">Covered</th><th class=\"num\">Product coverage</th><th>Measured</th></tr></thead>\n<tbody>\n");
    for krate in results {
        for file in &krate.files {
            let label = if file.measured {
                format!(
                    "<a href=\"{}\">{}</a>",
                    escape_html(&file_page_rel(&krate.name, &file.path)),
                    escape_html(&file.path)
                )
            } else {
                escape_html(&file.path)
            };
            html.push_str(&format!(
                "<tr><td>{label}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td>{}</td></tr>\n",
                file.product_lines,
                file.product_covered,
                bp_cell(file.product_bp),
                if file.measured { "yes" } else { "no executable lines" }
            ));
        }
    }
    html.push_str("</tbody>\n</table>\n");
    html.push_str("<h2>Exclusions</h2>\n");
    if sources.exclusions.is_empty() {
        html.push_str("<p>No exclusions.</p>\n");
    } else {
        html.push_str("<table>\n<thead><tr><th>Path</th><th>Reason</th></tr></thead>\n<tbody>\n");
        for row in &sources.exclusions {
            html.push_str(&format!(
                "<tr><td><code>{}</code></td><td>{}</td></tr>\n",
                escape_html(&row.path),
                escape_html(&row.reason)
            ));
        }
        html.push_str("</tbody>\n</table>\n");
    }
    html.push_str(&format!(
        "<p class=\"muted\">cargo-llvm-cov default exclusions: {}. <a href=\"coverage.json\">coverage.json</a></p>\n",
        escape_html(&cov_gate::DEFAULT_EXCLUSIONS.join(", "))
    ));
    html.push_str("</main>\n</body>\n</html>\n");
    html
}

fn tree_bytes(dir: &Path) -> Result<u64, String> {
    let mut total = 0u64;
    for entry in walkdir::WalkDir::new(dir).sort_by_file_name() {
        let entry = entry.map_err(|error| error.to_string())?;
        if entry.file_type().is_file() {
            total =
                total.saturating_add(entry.metadata().map_err(|error| error.to_string())?.len());
        }
    }
    Ok(total)
}

/// Renders `out` from the LCOV hits and source text in `sources`.
#[allow(clippy::too_many_lines)]
pub(crate) fn render_site(
    results: &[CrateResult],
    sources: &SourceIndex,
    out: &Path,
    uncovered_only: bool,
) -> Result<SiteStats, String> {
    if out.exists() {
        fs::remove_dir_all(out).map_err(|error| format!("clean {}: {error}", out.display()))?;
    }
    fs::create_dir_all(out).map_err(|error| format!("create {}: {error}", out.display()))?;
    fs::write(out.join("style.css"), STYLE_CSS).map_err(|error| error.to_string())?;
    fs::write(out.join("index.html"), render_index(results, sources))
        .map_err(|error| error.to_string())?;
    let json = cov_gate::coverage_json(
        results,
        &sources.exclusions,
        &sources.commit,
        &sources.cargo_llvm_cov,
        &sources.rustc,
    )?;
    fs::write(out.join("coverage.json"), json).map_err(|error| error.to_string())?;
    let mut pages = 3usize;
    for krate in results {
        for file in &krate.files {
            if !file.measured {
                continue;
            }
            let source = sources
                .files
                .get(&file.path)
                .ok_or_else(|| format!("source not found for {}", file.path))?;
            let start = test_module_start(source)?;
            let lines: Vec<&str> = source.lines().collect();
            let hits = sources.hits.get(&file.path);
            let classes: Vec<&'static str> = (1..=lines.len())
                .map(|number| line_class(u32::try_from(number).unwrap_or(u32::MAX), start, hits))
                .collect();
            let rel = file_page_rel(&krate.name, &file.path);
            let depth = rel.matches('/').count();
            let title = format!("{} · {}", file.path, krate.name);
            let mut html = head(&title, &stylesheet_href(depth));
            html.push_str("<body>\n<main>\n");
            html.push_str(&format!(
                "<p><a href=\"{}\">Coverage index</a></p>\n",
                escape_html(&index_href(depth))
            ));
            html.push_str(&format!("<h1>{}</h1>\n", escape_html(&file.path)));
            html.push_str(&format!(
                "<p class=\"muted\">{} product lines, {} covered, {} product coverage; masked test module: {}.</p>\n",
                file.product_lines,
                file.product_covered,
                bp_cell(file.product_bp),
                start.map_or_else(|| "none".to_string(), |line| format!("from line {line}"))
            ));
            html.push_str(&render_source_rows(&lines, &classes, uncovered_only));
            html.push_str("</main>\n</body>\n</html>\n");
            let target = out.join(&rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(&target, html).map_err(|error| error.to_string())?;
            pages += 1;
        }
    }
    let bytes = tree_bytes(out)?;
    if bytes > COVERAGE_BUDGET {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        return Err(format!(
            "coverage report {mb:.1} MB > 3 MB; use --uncovered-only"
        ));
    }
    Ok(SiteStats { bytes, pages })
}

// ---------------------------------------------------------------------------
// Command line
// ---------------------------------------------------------------------------

struct Options {
    lcov: PathBuf,
    json: PathBuf,
    out: PathBuf,
    uncovered_only: bool,
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut lcov = None;
    let mut json = None;
    let mut out = None;
    let mut uncovered_only = false;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--uncovered-only" {
            uncovered_only = true;
            index += 1;
            continue;
        }
        let Some(value) = args.get(index + 1) else {
            return Err(format!("missing value for {}\n{USAGE}", args[index]));
        };
        let slot = match args[index].as_str() {
            "--lcov" => &mut lcov,
            "--json" => &mut json,
            "--out" => &mut out,
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        };
        *slot = Some(PathBuf::from(value));
        index += 2;
    }
    let (Some(lcov), Some(json), Some(out)) = (lcov, json, out) else {
        return Err(format!("--lcov, --json and --out are required\n{USAGE}"));
    };
    Ok(Options {
        lcov,
        json,
        out,
        uncovered_only,
    })
}

fn root_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn results_from_doc(doc: &CoverageDoc) -> Vec<CrateResult> {
    doc.crates
        .iter()
        .map(|krate| CrateResult {
            name: krate.name.clone(),
            product_lines: krate.product_lines,
            product_covered: krate.product_covered,
            all_lines: krate.all_lines,
            all_covered: krate.all_covered,
            masked_test_lines: krate.masked_test_lines,
            files: krate
                .files
                .iter()
                .map(|file| FileResult {
                    path: file.path.clone(),
                    product_lines: file.product_lines,
                    product_covered: file.product_covered,
                    product_bp: file.product_bp,
                    measured: file.measured,
                })
                .collect(),
        })
        .collect()
}

fn collect_sources(root: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for name in ["chronotary-core", "chronotary-oracle"] {
        let dir = root.join("crates").join(name).join("src");
        for entry in walkdir::WalkDir::new(&dir).sort_by_file_name() {
            let Ok(entry) = entry else {
                continue;
            };
            if !entry.file_type().is_file()
                || entry.path().extension().and_then(|ext| ext.to_str()) != Some("rs")
            {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(root)
                .unwrap_or(entry.path())
                .to_string_lossy()
                .replace('\\', "/");
            if let Ok(text) = fs::read_to_string(entry.path()) {
                files.insert(rel, text);
            }
        }
    }
    files
}

fn build_source_index(root: &Path, doc: &CoverageDoc, lcov: &[FileLines]) -> SourceIndex {
    SourceIndex {
        files: collect_sources(root),
        hits: lcov
            .iter()
            .map(|file| (file.path.clone(), file.hits.clone()))
            .collect(),
        commit: doc.commit.clone(),
        cargo_llvm_cov: doc.cargo_llvm_cov.clone(),
        rustc: doc.rustc.clone(),
        exclusions: doc.exclusions.clone(),
    }
}

#[allow(clippy::too_many_lines, clippy::unnecessary_wraps)]
fn run_site(args: &[String]) -> Result<ExitCode> {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    let json_text = match fs::read_to_string(root_path(&root, &options.json)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "xtask cov-site: FAILED: read {}: {error}",
                options.json.display()
            );
            return Ok(ExitCode::from(1));
        }
    };
    let doc: CoverageDoc = match serde_json::from_str(&json_text) {
        Ok(doc) => doc,
        Err(error) => {
            eprintln!("xtask cov-site: FAILED: parse coverage JSON: {error}");
            return Ok(ExitCode::from(1));
        }
    };
    if doc.schema != "chronotary/coverage/v1" {
        eprintln!(
            "xtask cov-site: FAILED: schema {:?} is not chronotary/coverage/v1",
            doc.schema
        );
        return Ok(ExitCode::from(1));
    }
    let lcov_text = match fs::read_to_string(root_path(&root, &options.lcov)) {
        Ok(text) => text,
        Err(error) => {
            eprintln!(
                "xtask cov-site: FAILED: read {}: {error}",
                options.lcov.display()
            );
            return Ok(ExitCode::from(1));
        }
    };
    let lcov = match cov_gate::parse_lcov(&lcov_text, &root) {
        Ok(lcov) => lcov,
        Err(error) => {
            eprintln!("xtask cov-site: FAILED: {error}");
            return Ok(ExitCode::from(1));
        }
    };
    let results = results_from_doc(&doc);
    let sources = build_source_index(&root, &doc, &lcov);
    let out = root_path(&root, &options.out);
    match render_site(&results, &sources, &out, options.uncovered_only) {
        Ok(stats) => {
            println!(
                "xtask cov-site: OK ({} pages, {} bytes, {})",
                stats.pages,
                stats.bytes,
                out.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Err(message) => {
            eprintln!("xtask cov-site: FAILED: {message}");
            Ok(ExitCode::from(1))
        }
    }
}

/// Runs `cov-site` and returns 0, 1 or 64.
pub fn run(args: &[String]) -> Result<ExitCode> {
    run_site(args).context("cov-site")
}

// ---------------------------------------------------------------------------
// Tests: OD-06.T6 and T7
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("chronotary-cov-site-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn sample_source() -> String {
        [
            "pub fn one() -> u32 { 1 }",
            "pub fn two() -> u32 { 2 }",
            "const S: &str = \"</td><script>alert(1)</script>\";",
            "pub fn three() -> u32 { 3 }",
            "pub fn four() -> u32 { 4 }",
            "pub fn five() -> u32 { 5 }",
            "pub fn six() -> u32 { 6 }",
            "pub fn seven() -> u32 { 7 }",
            "",
            "#[cfg(test)]",
            "mod tests {",
            "    fn t() {}",
            "}",
        ]
        .join("\n")
            + "\n"
    }

    fn sample_index(source: &str) -> (SourceIndex, Vec<CrateResult>) {
        let path = "crates/chronotary-core/src/lib.rs".to_string();
        let hits = BTreeMap::from([
            (1, 1),
            (2, 0),
            (4, 3),
            (5, 1),
            (6, 1),
            (7, 1),
            (8, 1),
            (11, 1),
            (12, 1),
            (13, 1),
        ]);
        let file = FileResult {
            path: path.clone(),
            product_lines: 8,
            product_covered: 6,
            product_bp: Some(7_500),
            measured: true,
        };
        let krate = CrateResult {
            name: "chronotary-core".to_string(),
            product_lines: 8,
            product_covered: 6,
            all_lines: 11,
            all_covered: 9,
            masked_test_lines: 4,
            files: vec![file],
        };
        let sources = SourceIndex {
            files: BTreeMap::from([(path.clone(), source.to_string())]),
            hits: BTreeMap::from([(path, hits)]),
            commit: "0123456789abcdef".to_string(),
            cargo_llvm_cov: "cargo-llvm-cov 0.9.3".to_string(),
            rustc: "rustc 1.98.0".to_string(),
            exclusions: Vec::new(),
        };
        (sources, vec![krate])
    }

    fn files_under(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut files = BTreeMap::new();
        for entry in walkdir::WalkDir::new(dir).sort_by_file_name() {
            let entry = entry.expect("walk");
            if entry.file_type().is_file() {
                let rel = entry
                    .path()
                    .strip_prefix(dir)
                    .unwrap_or(entry.path())
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(rel, fs::read(entry.path()).expect("read rendered file"));
            }
        }
        files
    }

    /// OD-06.T6: escaping, line classes, CSP first child and byte-identical renders.
    #[test]
    fn t_06_006_render_site_escapes_and_is_deterministic() {
        let source = sample_source();
        let (sources, results) = sample_index(&source);
        let out = temp_dir("render");
        let stats = render_site(&results, &sources, &out, false).expect("render");
        assert!(stats.pages >= 4);
        let index = fs::read_to_string(out.join("index.html")).expect("index");
        assert!(index.starts_with("<!doctype html>\n<html lang=\"en\">\n<head>"));
        assert!(index.contains(&format!("<head>{CSP_META}{REFERRER_META}")));
        let page = fs::read_to_string(out.join("f/chronotary-core/src/lib.rs.html")).expect("page");
        assert!(page.contains(&format!("<head>{CSP_META}{REFERRER_META}")));
        assert!(page.contains("&lt;/td&gt;&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(!page.contains("<script"));
        assert!(!page.to_ascii_lowercase().contains("style="));
        for (line, class) in [(1, "c"), (2, "u"), (3, "n"), (4, "c"), (10, "t"), (12, "t")] {
            let needle = format!("<tr id=\"L{line}\" class=\"{class}\">");
            assert!(page.contains(&needle), "missing {needle} in {page}");
        }
        let out2 = temp_dir("render2");
        render_site(&results, &sources, &out2, false).expect("render again");
        assert_eq!(files_under(&out), files_under(&out2));
        let _ = fs::remove_dir_all(out);
        let _ = fs::remove_dir_all(out2);
    }

    /// OD-06.T7: a report over 3 MB is refused; `--uncovered-only` brings it under.
    #[test]
    fn t_06_007_size_budget_and_uncovered_only() {
        let mut source = String::new();
        for _ in 0..25_000 {
            source.push_str("pub fn covered_line_with_a_long_name_for_the_size_budget() -> u32 { 1234567890 }\n");
        }
        source.push_str(
            "pub fn uncovered_line_with_a_long_name_for_the_size_budget() -> u32 { 1234567890 }\n",
        );
        let path = "crates/chronotary-core/src/big.rs".to_string();
        let line_count = 25_001u32;
        let hits: BTreeMap<u32, u64> = (1..=line_count)
            .map(|line| (line, u64::from(line != line_count)))
            .collect();
        let file = FileResult {
            path: path.clone(),
            product_lines: line_count,
            product_covered: line_count - 1,
            product_bp: Some(9_999),
            measured: true,
        };
        let krate = CrateResult {
            name: "chronotary-core".to_string(),
            product_lines: line_count,
            product_covered: line_count - 1,
            all_lines: line_count,
            all_covered: line_count - 1,
            masked_test_lines: 0,
            files: vec![file],
        };
        let sources = SourceIndex {
            files: BTreeMap::from([(path.clone(), source)]),
            hits: BTreeMap::from([(path, hits)]),
            commit: "0123456789abcdef".to_string(),
            cargo_llvm_cov: "cargo-llvm-cov 0.9.3".to_string(),
            rustc: "rustc 1.98.0".to_string(),
            exclusions: Vec::new(),
        };
        let out = temp_dir("big");
        let error = render_site(std::slice::from_ref(&krate), &sources, &out, false)
            .expect_err("over budget must fail");
        assert!(error.contains("> 3 MB; use --uncovered-only"), "{error}");
        let stats = render_site(std::slice::from_ref(&krate), &sources, &out, true)
            .expect("uncovered-only must fit");
        assert!(stats.bytes < COVERAGE_BUDGET);
        let page = fs::read_to_string(out.join("f/chronotary-core/src/big.rs.html")).expect("page");
        assert!(page.contains("id=\"L25001\""));
        assert!(!page.contains("id=\"L1\""));
        let _ = fs::remove_dir_all(out);
    }
}
