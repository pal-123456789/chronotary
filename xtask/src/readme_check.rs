//! `cargo xtask readme-check [--first-screen] [--dry-run]`: execute the README examples.

use crate::book::{LineOrigin, expand_includes_with_origins};
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: cargo xtask readme-check [--first-screen] [--dry-run]";

/// G-1 from JUDGE-PANEL-17DEC, character for character (MOD-21 section 18.1).
const G1_LINES: [&str; 3] = [
    "cargo test --workspace --locked                    # the whole suite, one command. Needs Rust >= 1.98 (rustup update stable); the first run downloads crates, later runs are offline",
    "cargo run --locked -p chronotary-cli -- selftest   # the judge set + a differential against the independent oracle, inside the binary",
    "cargo run --locked -p chronotary-cli -- demo       # the guided tour, fixed clock 2026-12-18T18:00:00Z",
];

const EVIDENCE_CLASSES: [&str; 3] = ["exact", "checked", "runtime-dependent"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Annotation {
    exit: i32,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
}

/// Where one source line lives, including the file that included it.
#[derive(Debug, Clone)]
struct SourceRef {
    file: String,
    line: usize,
    included_by: Option<String>,
}

impl SourceRef {
    fn at(&self, line: usize) -> String {
        match &self.included_by {
            Some(parent) => format!("{}:{} (included by {parent})", self.file, line),
            None => format!("{}:{}", self.file, line),
        }
    }
}

fn source_for(label: &str, origins: Option<&[LineOrigin]>, line: usize) -> SourceRef {
    if let Some(origins) = origins
        && let Some(origin) = origins.get(line.saturating_sub(1))
    {
        return SourceRef {
            file: origin.file.clone(),
            line: origin.line,
            included_by: origin.included_by.clone(),
        };
    }
    SourceRef {
        file: label.to_string(),
        line,
        included_by: None,
    }
}

#[derive(Debug, Clone)]
struct Block {
    source: SourceRef,
    args: Vec<String>,
    output: Vec<String>,
    annotation: Annotation,
    inside_details: bool,
}

#[derive(Debug, Default)]
struct ParsedReadme {
    blocks: Vec<Block>,
    problems: Vec<String>,
}

#[derive(Debug)]
struct FirstScreen {
    fence_line: usize,
    lines: Vec<String>,
}

#[derive(Debug, Clone)]
struct CommandOutput {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

#[derive(Debug)]
struct Options {
    first_screen: bool,
    dry_run: bool,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options {
        first_screen: false,
        dry_run: false,
    };
    for argument in args {
        match argument.as_str() {
            "--first-screen" => options.first_screen = true,
            "--dry-run" => options.dry_run = true,
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(options)
}

fn fence_marker(line: &str) -> Option<&'static str> {
    let trimmed = line.trim_start();
    if trimmed.starts_with("```") {
        Some("```")
    } else if trimmed.starts_with("~~~") {
        Some("~~~")
    } else {
        None
    }
}

fn find_closing_fence(lines: &[&str], start: usize, marker: &str) -> Option<usize> {
    (start + 1..lines.len()).find(|&index| lines[index].trim_start().starts_with(marker))
}

fn update_details(depth: usize, line: &str) -> usize {
    let opens = line.match_indices("<details").count();
    let closes = line.match_indices("</details>").count();
    depth.saturating_add(opens).saturating_sub(closes)
}

fn split_first_word(text: &str) -> (&str, &str) {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (&text[..end], text[end..].trim_start())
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

#[derive(Debug, Default)]
struct AnnotationFields {
    exit: Option<i32>,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
}

fn parse_annotation_field<'a>(
    rest: &'a str,
    fields: &mut AnnotationFields,
    text: &str,
    location: &str,
) -> std::result::Result<&'a str, String> {
    if let Some(after) = rest.strip_prefix("exit=") {
        let (value, tail) = split_first_word(after);
        let parsed = value
            .parse::<i32>()
            .map_err(|_| format!("{location}: exit must be a number in annotation `{text}`"))?;
        if fields.exit.replace(parsed).is_some() {
            return Err(format!("{location}: duplicate exit in annotation"));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("evidence=") {
        let (value, tail) = split_first_word(after);
        if !EVIDENCE_CLASSES.contains(&value) {
            return Err(format!(
                "{location}: unknown evidence class `{value}` in annotation"
            ));
        }
        if fields.evidence.replace(value.to_string()).is_some() {
            return Err(format!("{location}: duplicate evidence in annotation"));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("contains=") {
        let (value, tail) = quoted_value(after)
            .ok_or_else(|| format!("{location}: contains= needs a quoted string"))?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return Err(format!(
                "{location}: unexpected text after contains= in annotation"
            ));
        }
        if fields.contains.replace(value).is_some() {
            return Err(format!("{location}: duplicate contains in annotation"));
        }
        return Ok(tail.trim_start());
    }
    if let Some(after) = rest.strip_prefix("trimmed")
        && (after.is_empty() || after.starts_with(char::is_whitespace))
    {
        fields.trimmed = true;
        return Ok(after.trim_start());
    }
    Err(format!("{location}: unknown annotation token in `{text}`"))
}

fn parse_annotation_at(text: &str, location: &str) -> std::result::Result<Annotation, String> {
    let body = text
        .strip_prefix("<!--run ")
        .and_then(|rest| rest.strip_suffix("-->"))
        .ok_or_else(|| format!("{location}: malformed annotation `{text}`"))?;
    let mut rest = body.trim();
    let mut fields = AnnotationFields::default();
    while !rest.is_empty() {
        rest = parse_annotation_field(rest, &mut fields, text, location)?;
    }
    let exit = fields
        .exit
        .ok_or_else(|| format!("{location}: annotation lacks exit=N"))?;
    Ok(Annotation {
        exit,
        evidence: fields.evidence,
        contains: fields.contains,
        trimmed: fields.trimmed,
    })
}

#[cfg(test)]
fn parse_annotation(text: &str, line: usize) -> std::result::Result<Annotation, String> {
    parse_annotation_at(text, &format!("README.md:{line}"))
}

fn split_words(line: &str) -> std::result::Result<Vec<String>, String> {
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

#[allow(clippy::too_many_arguments)]
fn parse_block(
    parsed: &mut ParsedReadme,
    lines: &[&str],
    fence_index: usize,
    content: &[&str],
    annotation_index: Option<usize>,
    inside_details: bool,
    label: &str,
    origins: Option<&[LineOrigin]>,
) {
    let first = content.first().copied().unwrap_or("");
    let is_chronotary = first.starts_with("$ chronotary ");
    let Some(annotation_index) = annotation_index else {
        if is_chronotary && !inside_details {
            let source = source_for(label, origins, fence_index + 2);
            parsed.problems.push(format!(
                "{}: unannotated `$ chronotary` block outside <details>",
                source.at(source.line)
            ));
        }
        return;
    };
    let annotation_line = annotation_index + 1;
    let annotation_source = source_for(label, origins, annotation_line);
    let annotation = match parse_annotation_at(
        lines[annotation_index].trim(),
        &annotation_source.at(annotation_source.line),
    ) {
        Ok(annotation) => annotation,
        Err(problem) => {
            parsed.problems.push(problem);
            return;
        }
    };
    if !is_chronotary {
        parsed.problems.push(format!(
            "{}: dangling annotation (the block below does not start with `$ chronotary `)",
            annotation_source.at(annotation_source.line)
        ));
        return;
    }
    let command_line = fence_index + 2;
    let source = source_for(label, origins, command_line);
    let arguments = first.strip_prefix("$ chronotary ").unwrap_or("");
    match split_words(arguments) {
        Ok(args) => parsed.blocks.push(Block {
            source,
            args,
            output: content
                .iter()
                .skip(1)
                .map(|line| (*line).to_string())
                .collect(),
            annotation,
            inside_details,
        }),
        Err(problem) => parsed
            .problems
            .push(format!("{}: {problem}", source.at(source.line))),
    }
}

fn parse_document(text: &str, label: &str, origins: Option<&[LineOrigin]>) -> ParsedReadme {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let mut parsed = ParsedReadme::default();
    let mut details = 0usize;
    let mut index = 0usize;
    while index < lines.len() {
        if let Some(marker) = fence_marker(lines[index]) {
            let Some(end) = find_closing_fence(&lines, index, marker) else {
                let source = source_for(label, origins, index + 1);
                parsed
                    .problems
                    .push(format!("{}: unclosed fenced block", source.at(source.line)));
                break;
            };
            let annotation_index = index
                .checked_sub(1)
                .filter(|&previous| lines[previous].trim().starts_with("<!--run"));
            parse_block(
                &mut parsed,
                &lines,
                index,
                &lines[index + 1..end],
                annotation_index,
                details > 0,
                label,
                origins,
            );
            index = end + 1;
            continue;
        }
        details = update_details(details, lines[index]);
        if lines[index].trim().starts_with("<!--run") {
            let next_is_fence = lines
                .get(index + 1)
                .is_some_and(|line| fence_marker(line).is_some());
            if !next_is_fence {
                let source = source_for(label, origins, index + 1);
                parsed.problems.push(format!(
                    "{}: dangling annotation (not directly above a fenced block)",
                    source.at(source.line)
                ));
            }
        }
        index += 1;
    }
    parsed
}

fn parse_readme(text: &str) -> ParsedReadme {
    parse_document(text, "README.md", None)
}

fn normalized_output(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = text
        .lines()
        .map(|line| line.trim_end().to_string())
        .collect();
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines
}

fn normalized_expected(lines: &[String]) -> Vec<String> {
    let mut expected: Vec<String> = lines
        .iter()
        .map(|line| line.trim_end().to_string())
        .collect();
    while expected.last().is_some_and(String::is_empty) {
        expected.pop();
    }
    expected
}

fn compare_problem(block: &Block, expected: &[String], actual: &[String]) -> String {
    let mut message = format!(
        "{}: stdout differs from the documented block",
        block.source.at(block.source.line)
    );
    for (index, expected_line) in expected.iter().enumerate() {
        let actual_line = actual.get(index);
        if actual_line != Some(expected_line) {
            let _ = write!(
                message,
                "\n  {}: expected {:?}, got {:?}",
                block.source.at(block.source.line + 1 + index),
                expected_line,
                actual_line.map(String::as_str)
            );
            return message;
        }
    }
    if actual.len() > expected.len() {
        let _ = write!(
            message,
            "\n  {}: unexpected output line {:?}",
            block.source.at(block.source.line + 1 + expected.len()),
            actual[expected.len()]
        );
    }
    message
}

fn execute_blocks<F>(blocks: &[Block], mut run: F) -> Vec<String>
where
    F: FnMut(&[String]) -> std::result::Result<CommandOutput, String>,
{
    let mut problems = Vec::new();
    for block in blocks {
        let location = block.source.at(block.source.line);
        let output = match run(&block.args) {
            Ok(output) => output,
            Err(problem) => {
                problems.push(format!("{location}: {problem}"));
                continue;
            }
        };
        if output.exit_code != block.annotation.exit {
            let detail = if output.stderr.trim().is_empty() {
                String::new()
            } else {
                format!("\n  stderr: {}", output.stderr.trim())
            };
            problems.push(format!(
                "{location}: exit code {}, expected {}{detail}",
                output.exit_code, block.annotation.exit
            ));
        }
        if let Some(contains) = &block.annotation.contains
            && !output.stdout.contains(contains)
        {
            problems.push(format!("{location}: stdout does not contain {contains:?}"));
        }
        if !block.annotation.trimmed && !block.inside_details {
            let expected = normalized_expected(&block.output);
            let actual = normalized_output(&output.stdout);
            if expected != actual {
                problems.push(compare_problem(block, &expected, &actual));
            }
        }
    }
    problems
}

fn first_screen_block(text: &str) -> std::result::Result<FirstScreen, String> {
    let lines: Vec<&str> = text
        .lines()
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let badge = lines
        .iter()
        .position(|line| line.contains("<!--V:test_count-->"))
        .ok_or_else(|| "README.md: badge row with <!--V:test_count--> not found".to_string())?;
    let fence = (badge + 1..lines.len())
        .find(|&index| fence_marker(lines[index]).is_some())
        .ok_or_else(|| "README.md: no fenced block under the badge row".to_string())?;
    let marker = fence_marker(lines[fence]).unwrap_or("```");
    let end = find_closing_fence(&lines, fence, marker)
        .ok_or_else(|| format!("README.md:{}: unclosed first-screen block", fence + 1))?;
    Ok(FirstScreen {
        fence_line: fence + 1,
        lines: lines[fence + 1..end]
            .iter()
            .map(|line| (*line).to_string())
            .collect(),
    })
}

fn check_g1(block: &FirstScreen) -> Option<String> {
    let count = block.lines.len().max(G1_LINES.len());
    for index in 0..count {
        let expected = G1_LINES.get(index).copied();
        let actual = block.lines.get(index).map(String::as_str);
        if expected != actual {
            let line_number = block.fence_line + 1 + index;
            return Some(format!(
                "README.md:{line_number}: first-screen G-1 line {} differs\n  expected: {}\n  actual:   {}",
                index + 1,
                expected.map_or("<missing>", |line| line),
                actual.map_or("<missing>", |line| line)
            ));
        }
    }
    None
}

#[cfg(unix)]
fn run_g1_line(line: &str, root: &Path) -> std::result::Result<CommandOutput, String> {
    let output = Command::new("sh")
        .arg("-c")
        .arg(line)
        .current_dir(root)
        .output()
        .map_err(|error| format!("could not run `{line}`: {error}"))?;
    Ok(CommandOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

#[cfg(windows)]
fn run_g1_line(line: &str, root: &Path) -> std::result::Result<CommandOutput, String> {
    let command = line.split_once('#').map_or(line, |(before, _)| before);
    let words = split_words(command)?;
    let Some((program, arguments)) = words.split_first() else {
        return Err(format!("empty G-1 line `{line}`"));
    };
    let output = Command::new(program)
        .args(arguments)
        .current_dir(root)
        .output()
        .map_err(|error| format!("could not run `{line}`: {error}"))?;
    Ok(CommandOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn run_chronotary(args: &[String], root: &Path) -> std::result::Result<CommandOutput, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let output = Command::new(cargo)
        .args(["run", "--quiet", "--locked", "-p", "chronotary-cli", "--"])
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| format!("could not run cargo for chronotary: {error}"))?;
    Ok(CommandOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

fn fail(problems: &[String]) -> ExitCode {
    for problem in problems {
        println!("problem: {problem}");
    }
    println!("xtask readme-check: FAILED ({} problems)", problems.len());
    ExitCode::from(1)
}

fn run_first_screen(
    root: &Path,
    text: &str,
    dry_run: bool,
) -> std::result::Result<ExitCode, String> {
    let first = first_screen_block(text)?;
    if let Some(problem) = check_g1(&first) {
        return Err(problem);
    }
    if dry_run {
        println!("xtask readme-check: OK (first-screen G-1 block matches; dry run)");
        return Ok(ExitCode::SUCCESS);
    }
    for (index, line) in first.lines.iter().enumerate() {
        let line_number = first.fence_line + 1 + index;
        let output = run_g1_line(line, root)
            .map_err(|problem| format!("README.md:{line_number}: {problem}"))?;
        if output.exit_code != 0 {
            return Err(format!(
                "README.md:{line_number}: G-1 line {} failed with exit code {}",
                index + 1,
                output.exit_code
            ));
        }
        if index == 1 {
            let last = output.stdout.lines().last().unwrap_or("");
            if !last.starts_with("selftest: OK") {
                return Err(format!(
                    "README.md:{line_number}: G-1 selftest last line does not start with `selftest: OK`: {last:?}"
                ));
            }
        }
    }
    println!(
        "xtask readme-check: OK (first-screen G-1 block; {} commands passed)",
        first.lines.len()
    );
    Ok(ExitCode::SUCCESS)
}

/// Every `.md` under `book/src/` reachable from `SUMMARY.md`, expanded.
fn collect_book_documents(root: &Path) -> Result<Vec<(String, String, Vec<LineOrigin>)>> {
    let book_src = root.join("book/src");
    let summary_path = book_src.join("SUMMARY.md");
    let summary = std::fs::read_to_string(&summary_path)
        .with_context(|| format!("read {}", summary_path.display()))?;
    let mut targets = Vec::new();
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
                targets.push(book_src.join(path_part));
            }
            rest = &after[close + 1..];
        }
    }
    let mut seen = BTreeSet::new();
    let mut documents = Vec::new();
    let root_canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    for target in targets {
        let canonical = target
            .canonicalize()
            .with_context(|| format!("SUMMARY.md target not found: {}", target.display()))?;
        if !seen.insert(canonical.clone()) {
            continue;
        }
        let label = canonical
            .strip_prefix(&root_canonical)
            .unwrap_or(&canonical)
            .to_string_lossy()
            .replace('\\', "/");
        let (text, origins) = expand_includes_with_origins(&canonical)?;
        documents.push((label, text, origins));
    }
    Ok(documents)
}

/// Count the annotated command blocks in the expanded book.
pub(crate) fn book_annotated_count(root: &Path) -> Result<usize> {
    let mut count = 0usize;
    for (label, text, origins) in collect_book_documents(root)? {
        let parsed = parse_document(&text, &label, Some(&origins));
        if !parsed.problems.is_empty() {
            anyhow::bail!("{}", parsed.problems.join("\n"));
        }
        count = count.saturating_add(parsed.blocks.len());
    }
    Ok(count)
}

/// Run the README examples and return exit code 0 or 1.
pub(crate) fn run(args: &[String]) -> Result<ExitCode> {
    let options = match parse_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let root = repo_root();
    let path = root.join("README.md");
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    if options.first_screen {
        return match run_first_screen(&root, &text, options.dry_run) {
            Ok(code) => Ok(code),
            Err(problem) => Ok(fail(&[problem])),
        };
    }
    let parsed = parse_readme(&text);
    let mut problems = parsed.problems;
    let readme_blocks = parsed.blocks;
    let mut book_blocks = 0usize;
    let documents = collect_book_documents(&root)?;
    let mut book_parsed = Vec::new();
    for (label, document, origins) in &documents {
        let parsed_doc = parse_document(document, label, Some(origins));
        problems.extend(parsed_doc.problems.iter().cloned());
        book_blocks = book_blocks.saturating_add(parsed_doc.blocks.len());
        book_parsed.push(parsed_doc);
    }
    if !problems.is_empty() {
        return Ok(fail(&problems));
    }
    if options.dry_run {
        println!(
            "xtask readme-check: OK ({} README blocks + {book_blocks} book blocks; dry run)",
            readme_blocks.len()
        );
        return Ok(ExitCode::SUCCESS);
    }
    let mut problems = execute_blocks(&readme_blocks, |arguments| run_chronotary(arguments, &root));
    for parsed_doc in &book_parsed {
        problems.extend(execute_blocks(&parsed_doc.blocks, |arguments| {
            run_chronotary(arguments, &root)
        }));
    }
    if problems.is_empty() {
        println!(
            "xtask readme-check: OK ({} README blocks + {book_blocks} book blocks)",
            readme_blocks.len()
        );
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(fail(&problems))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CommandOutput, G1_LINES, check_g1, execute_blocks, first_screen_block, parse_annotation,
        parse_readme, split_words,
    };

    fn output(exit_code: i32, stdout: &str) -> CommandOutput {
        CommandOutput {
            exit_code,
            stdout: stdout.to_string(),
            stderr: String::new(),
        }
    }

    /// T-21-012 / EC-DOC-012: double quotes, spaces, literal stars, only \" escapes.
    #[test]
    fn t_21_012_splitter_matches_ec_doc_012() {
        let words = split_words(r#"next "0 9 * * 1-5" --now 2026-12-18T18:00:00Z"#).expect("split");
        assert_eq!(
            words,
            vec!["next", "0 9 * * 1-5", "--now", "2026-12-18T18:00:00Z"]
        );
        assert_eq!(words.len(), 4);
        assert_eq!(split_words(r#""a\"b""#).expect("split"), vec!["a\"b"]);
        assert_eq!(split_words("'a b' c").expect("split"), vec!["a b", "c"]);
        assert_eq!(
            split_words("* $HOME ~").expect("split"),
            vec!["*", "$HOME", "~"]
        );
        assert!(split_words(r#"next "0 9 * * 1-5"#).is_err());
        assert!(split_words("next 'unclosed").is_err());
    }

    /// T-21-012: an unclosed quote names the README line.
    #[test]
    fn t_21_012_unclosed_quote_names_the_readme_line() {
        let readme = "<!--run exit=0-->\n```text\n$ chronotary next \"0 9 * * 1-5 --now 2026-12-18T18:00:00Z\n```\n";
        let parsed = parse_readme(readme);
        assert!(
            parsed
                .problems
                .iter()
                .any(|problem| problem.contains("README.md:3") && problem.contains("unclosed")),
            "{:?}",
            parsed.problems
        );
    }

    /// The annotation grammar accepts all four fields and rejects bad tokens.
    #[test]
    fn t_21_012_annotation_grammar_is_checked() {
        let annotation = parse_annotation(
            r#"<!--run exit=1 evidence=exact contains="2027-11-07 01:00 EST" trimmed-->"#,
            7,
        )
        .expect("annotation");
        assert_eq!(annotation.exit, 1);
        assert_eq!(annotation.evidence.as_deref(), Some("exact"));
        assert_eq!(annotation.contains.as_deref(), Some("2027-11-07 01:00 EST"));
        assert!(annotation.trimmed);
        assert!(parse_annotation("<!--run-->", 1).is_err());
        assert!(parse_annotation("<!--run exit=x-->", 1).is_err());
        assert!(parse_annotation("<!--run exit=0 evidence=guess-->", 1).is_err());
        assert!(parse_annotation("<!--run exit=0 contains=plain-->", 1).is_err());
        assert!(parse_annotation("<!--run exit=0 unknown-->", 1).is_err());
    }

    /// T-21-001 / EC-DOC-001: exit code, whole stdout and contains= are asserted.
    #[test]
    fn t_21_001_annotated_blocks_check_exit_stdout_and_contains() {
        let readme = "<!--run exit=0 contains=\"needle\"-->\n```text\n$ chronotary version\nline one\nline two\n```\n";
        let parsed = parse_readme(readme);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        assert_eq!(parsed.blocks.len(), 1);
        let extra = execute_blocks(&parsed.blocks, |_| {
            Ok(output(0, "line one   \nline two\nneedle\n"))
        });
        assert!(
            extra
                .iter()
                .any(|problem| problem.contains("stdout differs")),
            "{extra:?}"
        );
        let wrong_exit = execute_blocks(&parsed.blocks, |_| Ok(output(1, "line one\nline two\n")));
        assert!(
            wrong_exit
                .iter()
                .any(|problem| problem.contains("exit code 1, expected 0")),
            "{wrong_exit:?}"
        );
        let missing_contains =
            execute_blocks(&parsed.blocks, |_| Ok(output(0, "line one\nline two\n")));
        assert!(
            missing_contains
                .iter()
                .any(|problem| problem.contains("does not contain")),
            "{missing_contains:?}"
        );
    }

    /// Trimmed and <details> blocks check contains= only; unannotated blocks outside fail.
    #[test]
    fn t_21_001_trimmed_and_details_blocks_use_contains_only() {
        let trimmed = "<!--run exit=1 trimmed contains=\"CP009\"-->\n```text\n$ chronotary scan .\nsummary\n```\n";
        let parsed = parse_readme(trimmed);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        let problems = execute_blocks(&parsed.blocks, |_| Ok(output(1, "prefix CP009 suffix\n")));
        assert!(problems.is_empty(), "{problems:?}");

        let details = "<details>\n<!--run exit=0 contains=\"needle\"-->\n```text\n$ chronotary version\nwhatever\n```\n</details>\n";
        let parsed = parse_readme(details);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        let problems = execute_blocks(&parsed.blocks, |_| Ok(output(0, "needle\n")));
        assert!(problems.is_empty(), "{problems:?}");

        let unannotated = "```text\n$ chronotary version\n1.0\n```\n";
        let parsed = parse_readme(unannotated);
        assert!(
            parsed
                .problems
                .iter()
                .any(|problem| problem.contains("README.md:2") && problem.contains("unannotated")),
            "{:?}",
            parsed.problems
        );

        let allowed = "<details>\n```text\n$ chronotary version\n1.0\n```\n</details>\n";
        assert!(parse_readme(allowed).problems.is_empty());
    }

    /// T-21-006 / T-21-007: dangling annotations and unannotated blocks are named by line.
    #[test]
    fn t_21_006_dangling_annotations_fail_with_the_readme_line() {
        let no_fence = "<!--run exit=0-->\n\ntext\n";
        let parsed = parse_readme(no_fence);
        assert!(
            parsed
                .problems
                .iter()
                .any(|problem| problem.contains("README.md:1") && problem.contains("dangling")),
            "{:?}",
            parsed.problems
        );
        let other_block = "<!--run exit=0-->\n```text\n$ echo hi\nhi\n```\n";
        let parsed = parse_readme(other_block);
        assert!(
            parsed
                .problems
                .iter()
                .any(|problem| problem.contains("README.md:1") && problem.contains("dangling")),
            "{:?}",
            parsed.problems
        );
    }

    /// The first-screen extractor finds the G-1 block and names a differing line.
    #[test]
    fn t_21_011_first_screen_matches_g1_and_names_a_difference() {
        let readme = format!(
            "<!--V:test_count-->1<!--/V--> tests\n\n```text\n{}\n{}\n{}\n```\n",
            G1_LINES[0], G1_LINES[1], G1_LINES[2]
        );
        let first = first_screen_block(&readme).expect("first screen");
        assert!(check_g1(&first).is_none());
        let changed = readme.replace(
            "cargo run --locked -p chronotary-cli -- demo",
            "cargo run --demo",
        );
        let first = first_screen_block(&changed).expect("first screen");
        let problem = check_g1(&first).expect("difference");
        assert!(
            problem.contains("README.md:6") && problem.contains("line 3 differs"),
            "{problem}"
        );
    }

    /// The checked-in README has no dangling or unannotated chronotary blocks and keeps G-1.
    #[test]
    fn t_21_001_current_readme_annotations_are_well_formed() {
        let root = super::repo_root();
        let text = std::fs::read_to_string(root.join("README.md")).expect("README");
        let parsed = parse_readme(&text);
        assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
        assert!(!parsed.blocks.is_empty());
        let first = first_screen_block(&text).expect("first screen");
        assert!(check_g1(&first).is_none(), "{:?}", check_g1(&first));
    }
}
