//! OD-10 book checks: every annotated command in the expanded book and README
//! runs (T4), dialect chapters match the shipped dialects (T5), and the book
//! has no Rust code blocks and keeps `MathJax` off (T9).

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DIALECT_HEADINGS: [&str; 7] = [
    "Fields and ranges",
    "Day-of-month and day-of-week",
    "Names and numbering",
    "Clock changes",
    "What Chronotary refuses",
    "Traps",
    "Edge cases",
];

const BOOK_NOW: &str = "2026-12-18T18:00:00Z";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

#[derive(Debug, Clone)]
struct Origin {
    file: String,
    line: usize,
    included_by: Option<String>,
}

impl Origin {
    fn label(&self) -> String {
        match &self.included_by {
            Some(parent) => format!("{}:{} (included by {parent})", self.file, self.line),
            None => format!("{}:{}", self.file, self.line),
        }
    }
}

fn display_path(root: &Path, path: &Path) -> String {
    path.canonicalize()
        .unwrap_or_else(|_| path.to_path_buf())
        .strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[allow(clippy::too_many_lines)]
fn expand_document(
    root: &Path,
    path: &Path,
    parent: Option<&str>,
    stack: &mut Vec<PathBuf>,
    origins: &mut Vec<Origin>,
) -> Result<String, String> {
    let canonical = path
        .canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))?;
    if let Some(position) = stack.iter().position(|entry| entry == &canonical) {
        let chain: Vec<String> = stack[position..]
            .iter()
            .map(|entry| display_path(root, entry))
            .chain(std::iter::once(display_path(root, &canonical)))
            .collect();
        return Err(format!("include cycle: {}", chain.join(" -> ")));
    }
    stack.push(canonical.clone());
    let text = fs::read_to_string(&canonical)
        .map_err(|error| format!("{}: {error}", canonical.display()))?;
    let file_display = display_path(root, &canonical);
    let mut out = String::new();
    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(start) = line.find("{{#") {
            let rest = &line[start + 3..];
            let Some(end) = rest.find("}}") else {
                return Err(format!(
                    "only whole-file includes are supported ({file_display}:{line_number})"
                ));
            };
            let body = rest[..end].trim();
            let trimmed = line.trim();
            let whole = trimmed.starts_with("{{#") && trimmed.ends_with("}}");
            let Some(relative) = body.strip_prefix("include ") else {
                return Err(format!(
                    "only whole-file includes are supported ({file_display}:{line_number})"
                ));
            };
            let relative = relative.trim();
            if !whole
                || relative.is_empty()
                || relative.contains(':')
                || relative.contains("{{")
                || relative.contains("}}")
            {
                return Err(format!(
                    "only whole-file includes are supported ({file_display}:{line_number})"
                ));
            }
            let include_path = canonical
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(relative);
            let child = expand_document(root, &include_path, Some(&file_display), stack, origins)?;
            out.push_str(&child);
        } else {
            if line.contains("{{#") {
                return Err(format!(
                    "only whole-file includes are supported ({file_display}:{line_number})"
                ));
            }
            origins.push(Origin {
                file: file_display.clone(),
                line: line_number,
                included_by: parent.map(str::to_string),
            });
            out.push_str(line);
            out.push('\n');
        }
    }
    stack.pop();
    Ok(out)
}

fn summary_pages(root: &Path) -> Vec<PathBuf> {
    let book_src = root.join("book/src");
    let Ok(summary) = fs::read_to_string(book_src.join("SUMMARY.md")) else {
        panic!("book/src/SUMMARY.md must be readable");
    };
    let mut pages = Vec::new();
    for line in summary.lines() {
        let mut rest = line;
        while let Some(open) = rest.find("](") {
            let after = &rest[open + 2..];
            let Some(close) = after.find(')') else {
                break;
            };
            let target = after[..close].trim();
            let path_part = target.split('#').next().unwrap_or(target);
            if Path::new(path_part)
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
                && !path_part.starts_with("http")
            {
                pages.push(book_src.join(path_part));
            }
            rest = &after[close + 1..];
        }
    }
    pages
}

fn book_documents(root: &Path) -> Vec<(String, String, Vec<Origin>)> {
    let mut documents = Vec::new();
    for page in summary_pages(root) {
        let mut stack = Vec::new();
        let mut origins = Vec::new();
        let text = expand_document(root, &page, None, &mut stack, &mut origins)
            .unwrap_or_else(|error| panic!("{error}"));
        documents.push((display_path(root, &page), text, origins));
    }
    documents
}

#[derive(Debug)]
struct Block {
    site: String,
    args: Vec<String>,
    output: Vec<String>,
    exit: i32,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
    inside_details: bool,
}

#[derive(Debug, Default)]
struct Document {
    blocks: Vec<Block>,
    problems: Vec<String>,
}

fn fence_marker(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with("```") || trimmed.starts_with("~~~")
}

fn find_closing_fence(lines: &[&str], start: usize) -> Option<usize> {
    (start + 1..lines.len()).find(|&index| fence_marker(lines[index]))
}

fn update_details(depth: usize, line: &str) -> usize {
    let opens = line.match_indices("<details").count();
    let closes = line.match_indices("</details>").count();
    depth.saturating_add(opens).saturating_sub(closes)
}

fn split_words(line: &str) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut in_word = false;
    let mut chars = line.chars();
    while let Some(character) = chars.next() {
        match character {
            character if character.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut current));
                    in_word = false;
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some('"') => current.push('"'),
                            Some(other) => {
                                current.push('\\');
                                current.push(other);
                            }
                            None => return Err("unclosed double quote".to_string()),
                        },
                        Some(other) => current.push(other),
                        None => return Err("unclosed double quote".to_string()),
                    }
                }
            }
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(other) => current.push(other),
                        None => return Err("unclosed single quote".to_string()),
                    }
                }
            }
            other => {
                in_word = true;
                current.push(other);
            }
        }
    }
    if in_word {
        words.push(current);
    }
    Ok(words)
}

fn quoted_value(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('"')?;
    let mut value = String::new();
    loop {
        let character = rest.chars().next()?;
        rest = &rest[character.len_utf8()..];
        match character {
            '"' => return Some((value, rest)),
            '\\' => {
                let escaped = rest.chars().next()?;
                rest = &rest[escaped.len_utf8()..];
                value.push(escaped);
            }
            other => value.push(other),
        }
    }
}

fn first_word(text: &str) -> (&str, &str) {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (&text[..end], text[end..].trim_start())
}

#[derive(Default)]
struct Fields {
    exit: Option<i32>,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
}

fn parse_field<'a>(rest: &'a str, fields: &mut Fields, location: &str) -> Result<&'a str, String> {
    if let Some(after) = rest.strip_prefix("exit=") {
        let (value, tail) = first_word(after);
        let parsed = value
            .parse::<i32>()
            .map_err(|_| format!("{location}: exit must be a number"))?;
        if fields.exit.replace(parsed).is_some() {
            return Err(format!("{location}: duplicate exit"));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("evidence=") {
        let (value, tail) = first_word(after);
        if !["exact", "checked", "runtime-dependent"].contains(&value) {
            return Err(format!("{location}: unknown evidence class `{value}`"));
        }
        if fields.evidence.replace(value.to_string()).is_some() {
            return Err(format!("{location}: duplicate evidence"));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("contains=") {
        let (value, tail) = quoted_value(after)
            .ok_or_else(|| format!("{location}: contains= needs a quoted string"))?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return Err(format!("{location}: unexpected text after contains="));
        }
        if fields.contains.replace(value).is_some() {
            return Err(format!("{location}: duplicate contains"));
        }
        return Ok(tail.trim_start());
    }
    if let Some(after) = rest.strip_prefix("trimmed")
        && (after.is_empty() || after.starts_with(char::is_whitespace))
    {
        fields.trimmed = true;
        return Ok(after.trim_start());
    }
    Err(format!("{location}: unknown annotation token"))
}

fn parse_annotation(
    text: &str,
    location: &str,
) -> Result<(i32, Option<String>, Option<String>, bool), String> {
    let body = text
        .strip_prefix("<!--run ")
        .and_then(|rest| rest.strip_suffix("-->"))
        .ok_or_else(|| format!("{location}: malformed annotation"))?;
    let mut rest = body.trim();
    let mut fields = Fields::default();
    while !rest.is_empty() {
        rest = parse_field(rest, &mut fields, location)?;
    }
    let exit = fields
        .exit
        .ok_or_else(|| format!("{location}: annotation lacks exit=N"))?;
    Ok((exit, fields.evidence, fields.contains, fields.trimmed))
}

fn origins_at(label: &str, origins: Option<&[Origin]>, line: usize) -> Origin {
    if let Some(origins) = origins
        && let Some(origin) = origins.get(line.saturating_sub(1))
    {
        return origin.clone();
    }
    Origin {
        file: label.to_string(),
        line,
        included_by: None,
    }
}

#[allow(clippy::too_many_lines)]
fn parse_document(text: &str, label: &str, origins: Option<&[Origin]>) -> Document {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let mut document = Document::default();
    let mut details = 0usize;
    let mut index = 0usize;
    while index < lines.len() {
        if fence_marker(lines[index]) {
            let Some(end) = find_closing_fence(&lines, index) else {
                document.problems.push(format!(
                    "{}: unclosed fenced block",
                    origins_at(label, origins, index + 1).label()
                ));
                break;
            };
            let content = &lines[index + 1..end];
            let first = content.first().copied().unwrap_or("");
            let is_chronotary = first.starts_with("$ chronotary ");
            let annotation_index = index
                .checked_sub(1)
                .filter(|&previous| lines[previous].trim().starts_with("<!--run"));
            if let Some(annotation_index) = annotation_index {
                let annotation_line = annotation_index + 1;
                let annotation_source = origins_at(label, origins, annotation_line);
                match parse_annotation(lines[annotation_index].trim(), &annotation_source.label()) {
                    Ok((exit, evidence, contains, trimmed)) => {
                        if is_chronotary {
                            let command_line = index + 2;
                            let source = origins_at(label, origins, command_line);
                            let arguments = first.strip_prefix("$ chronotary ").unwrap_or("");
                            match split_words(arguments) {
                                Ok(args) => document.blocks.push(Block {
                                    site: source.label(),
                                    args,
                                    output: content
                                        .iter()
                                        .skip(1)
                                        .map(|line| (*line).to_string())
                                        .collect(),
                                    exit,
                                    evidence,
                                    contains,
                                    trimmed,
                                    inside_details: details > 0,
                                }),
                                Err(problem) => document
                                    .problems
                                    .push(format!("{}: {problem}", source.label())),
                            }
                        } else {
                            document.problems.push(format!(
                                "{}: dangling annotation",
                                annotation_source.label()
                            ));
                        }
                    }
                    Err(problem) => document.problems.push(problem),
                }
            } else if is_chronotary && details == 0 {
                document.problems.push(format!(
                    "{}: unannotated `$ chronotary` block outside <details>",
                    origins_at(label, origins, index + 2).label()
                ));
            }
            index = end + 1;
            continue;
        }
        details = update_details(details, lines[index]);
        if lines[index].trim().starts_with("<!--run") {
            let next_is_fence = lines.get(index + 1).is_some_and(|line| fence_marker(line));
            if !next_is_fence {
                document.problems.push(format!(
                    "{}: dangling annotation (not directly above a fenced block)",
                    origins_at(label, origins, index + 1).label()
                ));
            }
        }
        index += 1;
    }
    document
}

fn normalized(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| line.trim_end().to_string())
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

fn evidence_class(stdout: &str) -> Option<&str> {
    stdout.lines().find_map(|line| {
        let rest = line.strip_prefix("evidence:")?;
        rest.split_whitespace().next()
    })
}

fn run_chronotary(root: &Path, args: &[String]) -> Result<(i32, String, String), String> {
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .current_dir(root)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("NO_COLOR")
        .output()
        .map_err(|error| format!("could not run chronotary: {error}"))?;
    Ok((
        output.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    ))
}

fn execute(document: &Document, root: &Path, problems: &mut Vec<String>) {
    for block in &document.blocks {
        let (code, stdout, _stderr) = match run_chronotary(root, &block.args) {
            Ok(output) => output,
            Err(problem) => {
                problems.push(format!("{}: {problem}", block.site));
                continue;
            }
        };
        if code != block.exit {
            problems.push(format!(
                "{}: exit code {code}, expected {}",
                block.site, block.exit
            ));
        }
        if let Some(contains) = &block.contains
            && !stdout.contains(contains)
        {
            problems.push(format!(
                "{}: stdout does not contain {contains:?}",
                block.site
            ));
        }
        if let Some(expected) = &block.evidence {
            match evidence_class(&stdout) {
                Some(actual) if actual == expected => {}
                Some(actual) => problems.push(format!(
                    "{}: evidence class {actual:?}, expected {expected:?}",
                    block.site
                )),
                None => problems.push(format!(
                    "{}: stdout has no `evidence:` line for evidence={expected}",
                    block.site
                )),
            }
        }
        if !block.trimmed && !block.inside_details {
            let expected = normalized(&block.output.join("\n"));
            let actual = normalized(&stdout);
            if expected != actual {
                let mut message =
                    format!("{}: stdout differs from the documented block", block.site);
                for (index, expected_line) in expected.iter().enumerate() {
                    let actual_line = actual.get(index);
                    if actual_line != Some(expected_line) {
                        let _ = write!(
                            message,
                            "\n  expected {:?}, got {:?}",
                            expected_line,
                            actual_line.map(String::as_str)
                        );
                        break;
                    }
                }
                problems.push(message);
            }
        }
    }
}

/// OD-10.T4: every annotated command in README and the expanded book passes;
/// the book has at least 20 commands, each with the fixed demo clock.
#[test]
fn t_10_004_book_commands_run() {
    let root = repo_root();
    let mut problems = Vec::new();
    let readme = fs::read_to_string(root.join("README.md")).expect("README.md");
    let document = parse_document(&readme, "README.md", None);
    problems.extend(document.problems.iter().cloned());
    execute(&document, &root, &mut problems);
    let mut book_commands = 0usize;
    for (label, text, origins) in book_documents(&root) {
        let document = parse_document(&text, &label, Some(&origins));
        problems.extend(document.problems.iter().cloned());
        book_commands += document.blocks.len();
        for block in &document.blocks {
            if !block
                .args
                .iter()
                .skip(1)
                .collect::<Vec<_>>()
                .windows(2)
                .any(|pair| pair[0] == "--now" && pair[1] == BOOK_NOW)
            {
                problems.push(format!(
                    "{}: book command lacks --now {BOOK_NOW}",
                    block.site
                ));
            }
        }
        execute(&document, &root, &mut problems);
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert!(
        book_commands >= 20,
        "book has only {book_commands} annotated commands; OD-10.T4 requires at least 20"
    );
}

/// OD-10.T5: dialect chapters equal the shipped dialects, each with the seven
/// fixed headings; no chapter exists for an unshipped dialect.
#[test]
#[allow(clippy::too_many_lines)]
fn t_10_005_dialect_chapters_match_shipped_dialects() {
    let root = repo_root();
    let tiers_text = fs::read_to_string(root.join("tests/tiers.toml")).expect("tests/tiers.toml");
    let tiers: toml::Value = toml::from_str(&tiers_text).expect("tiers.toml parses");
    let mapping = [
        ("vixie", "P0", "* * * * *"),
        ("posix", "P0", "* * * * *"),
        ("gha", "P0", "* * * * *"),
        ("k8s", "P0", "* * * * *"),
        ("quartz", "P0", "0 * * * * ?"),
        ("aws", "ST-3", "cron(* * * * ? *)"),
        ("spring", "ST-6", "0 * * * * *"),
        ("systemd", "ST-7", "daily"),
    ];
    let summary = fs::read_to_string(root.join("book/src/SUMMARY.md")).expect("SUMMARY.md");
    let mut shipped = BTreeSet::new();
    for (dialect, tier, probe) in mapping {
        let is_shipped = tiers
            .get("tiers")
            .and_then(|tiers| tiers.get(tier))
            .and_then(|tier| tier.get("shipped"))
            .and_then(toml::Value::as_bool)
            .unwrap_or(false);
        let chapter = root.join("book/src/dialects").join(format!("{dialect}.md"));
        assert_eq!(
            chapter.is_file(),
            is_shipped,
            "chapter for {} dialect {dialect}",
            if is_shipped {
                "missing shipped"
            } else {
                "present unshipped"
            }
        );
        if !is_shipped {
            continue;
        }
        shipped.insert(dialect.to_string());
        assert!(
            summary.contains(&format!("dialects/{dialect}.md")),
            "SUMMARY.md does not list {dialect}"
        );
        let text = fs::read_to_string(&chapter).expect("chapter reads");
        let headings: Vec<&str> = text
            .lines()
            .filter_map(|line| line.strip_prefix("## "))
            .map(str::trim)
            .collect();
        assert_eq!(
            headings,
            DIALECT_HEADINGS.to_vec(),
            "{dialect}.md must have the seven OD-10 headings"
        );
        let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
            .args(["parse", probe, "--dialect", dialect])
            .current_dir(&root)
            .output()
            .expect("run parse probe");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.contains("E034"),
            "{dialect} parse probe returned E034: {stderr}"
        );
    }
    let mut chapters = BTreeSet::new();
    for entry in fs::read_dir(root.join("book/src/dialects")).expect("dialects dir") {
        let path = entry.expect("dir entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("");
        if stem == "README" || stem == "not-shipped" {
            continue;
        }
        chapters.insert(stem.to_string());
    }
    assert_eq!(
        chapters, shipped,
        "dialect chapters must equal the shipped dialects"
    );
}

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("md") {
            out.push(path);
        }
    }
}

/// OD-10.T9: no chapter uses a Rust code block and `MathJax` stays off.
#[test]
fn t_10_009_book_has_no_rust_blocks_and_mathjax_off() {
    let root = repo_root();
    let mut problems = Vec::new();
    let mut files = Vec::new();
    markdown_files(&root.join("book/src"), &mut files);
    for path in &files {
        let text = fs::read_to_string(path).expect("markdown reads");
        let mut in_fence = false;
        for (index, line) in text.lines().enumerate() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                if in_fence {
                    in_fence = false;
                } else {
                    let info = trimmed.trim_start_matches('`').trim();
                    if info.starts_with("rust") {
                        problems.push(format!(
                            "{}:{}: Rust blocks must be text",
                            display_path(&root, path),
                            index + 1
                        ));
                    }
                    in_fence = true;
                }
            }
        }
    }
    let toml_text = fs::read_to_string(root.join("book/book.toml")).expect("book.toml");
    let value: toml::Value = toml::from_str(&toml_text).expect("book.toml parses");
    let mathjax = value
        .get("output")
        .and_then(|output| output.get("html"))
        .and_then(|html| html.get("mathjax-support"))
        .and_then(toml::Value::as_bool);
    assert_eq!(
        mathjax,
        Some(false),
        "book.toml must set mathjax-support = false"
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
