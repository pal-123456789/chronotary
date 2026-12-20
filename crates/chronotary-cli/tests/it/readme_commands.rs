//! P2-3 executable README: every `<!--run ...-->` block in README.md is
//! executed with its documented arguments, exit code, output and evidence class.
//! T-21-005..008, EC-DOC-005..007.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

const EVIDENCE_CLASSES: [&str; 3] = ["exact", "checked", "runtime-dependent"];

#[derive(Debug, Clone, PartialEq, Eq)]
struct Annotation {
    exit: i32,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
}

#[derive(Debug, Clone)]
struct Block {
    command_line: usize,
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

#[derive(Debug, Clone)]
struct CommandOutput {
    exit_code: i32,
    stdout: String,
    stderr: String,
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn readme_text() -> String {
    std::fs::read_to_string(repo_root().join("README.md")).expect("README.md must be readable")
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

fn first_word(text: &str) -> (&str, &str) {
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    (&text[..end], text[end..].trim_start())
}

fn read_quoted(text: &str) -> Option<(String, &str)> {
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
struct RunFields {
    exit: Option<i32>,
    evidence: Option<String>,
    contains: Option<String>,
    trimmed: bool,
}

fn parse_run_field<'a>(
    rest: &'a str,
    fields: &mut RunFields,
    text: &str,
    line: usize,
) -> Result<&'a str, String> {
    if let Some(after) = rest.strip_prefix("exit=") {
        let (value, tail) = first_word(after);
        let parsed = value.parse::<i32>().map_err(|_| {
            format!("README.md:{line}: exit must be a number in annotation `{text}`")
        })?;
        if fields.exit.replace(parsed).is_some() {
            return Err(format!("README.md:{line}: duplicate exit in annotation"));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("evidence=") {
        let (value, tail) = first_word(after);
        if !EVIDENCE_CLASSES.contains(&value) {
            return Err(format!(
                "README.md:{line}: unknown evidence class `{value}` in annotation"
            ));
        }
        if fields.evidence.replace(value.to_string()).is_some() {
            return Err(format!(
                "README.md:{line}: duplicate evidence in annotation"
            ));
        }
        return Ok(tail);
    }
    if let Some(after) = rest.strip_prefix("contains=") {
        let (value, tail) = read_quoted(after)
            .ok_or_else(|| format!("README.md:{line}: contains= needs a quoted string"))?;
        if !tail.is_empty() && !tail.starts_with(char::is_whitespace) {
            return Err(format!(
                "README.md:{line}: unexpected text after contains= in annotation"
            ));
        }
        if fields.contains.replace(value).is_some() {
            return Err(format!(
                "README.md:{line}: duplicate contains in annotation"
            ));
        }
        return Ok(tail.trim_start());
    }
    if let Some(after) = rest.strip_prefix("trimmed")
        && (after.is_empty() || after.starts_with(char::is_whitespace))
    {
        fields.trimmed = true;
        return Ok(after.trim_start());
    }
    Err(format!(
        "README.md:{line}: unknown annotation token in `{text}`"
    ))
}

fn parse_run_annotation(text: &str, line: usize) -> Result<Annotation, String> {
    let body = text
        .strip_prefix("<!--run ")
        .and_then(|rest| rest.strip_suffix("-->"))
        .ok_or_else(|| format!("README.md:{line}: malformed annotation `{text}`"))?;
    let mut rest = body.trim();
    let mut fields = RunFields::default();
    while !rest.is_empty() {
        rest = parse_run_field(rest, &mut fields, text, line)?;
    }
    let exit = fields
        .exit
        .ok_or_else(|| format!("README.md:{line}: annotation lacks exit=N"))?;
    Ok(Annotation {
        exit,
        evidence: fields.evidence,
        contains: fields.contains,
        trimmed: fields.trimmed,
    })
}

fn split_shell_words(line: &str) -> Result<Vec<String>, String> {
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

fn parse_block(
    parsed: &mut ParsedReadme,
    lines: &[&str],
    fence_index: usize,
    content: &[&str],
    annotation_index: Option<usize>,
    inside_details: bool,
) {
    let first = content.first().copied().unwrap_or("");
    let is_chronotary = first.starts_with("$ chronotary ");
    let Some(annotation_index) = annotation_index else {
        if is_chronotary && !inside_details {
            parsed.problems.push(format!(
                "README.md:{}: unannotated `$ chronotary` block outside <details>",
                fence_index + 2
            ));
        }
        return;
    };
    let annotation_line = annotation_index + 1;
    let annotation = match parse_run_annotation(lines[annotation_index].trim(), annotation_line) {
        Ok(annotation) => annotation,
        Err(problem) => {
            parsed.problems.push(problem);
            return;
        }
    };
    if !is_chronotary {
        parsed.problems.push(format!(
            "README.md:{annotation_line}: dangling annotation (the block below does not start with `$ chronotary `)"
        ));
        return;
    }
    let command_line = fence_index + 2;
    let arguments = first.strip_prefix("$ chronotary ").unwrap_or("");
    match split_shell_words(arguments) {
        Ok(args) => parsed.blocks.push(Block {
            command_line,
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
            .push(format!("README.md:{command_line}: {problem}")),
    }
}

fn parse_readme(text: &str) -> ParsedReadme {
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
                parsed
                    .problems
                    .push(format!("README.md:{}: unclosed fenced block", index + 1));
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
                parsed.problems.push(format!(
                    "README.md:{}: dangling annotation (not directly above a fenced block)",
                    index + 1
                ));
            }
        }
        index += 1;
    }
    parsed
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
        "README.md:{}: stdout differs from the README block",
        block.command_line
    );
    for (index, expected_line) in expected.iter().enumerate() {
        let actual_line = actual.get(index);
        if actual_line != Some(expected_line) {
            let _ = write!(
                message,
                "\n  README.md:{}: expected {:?}, got {:?}",
                block.command_line + 1 + index,
                expected_line,
                actual_line.map(String::as_str)
            );
            return message;
        }
    }
    if actual.len() > expected.len() {
        let _ = write!(
            message,
            "\n  README.md:{}: unexpected output line {:?}",
            block.command_line + 1 + expected.len(),
            actual[expected.len()]
        );
    }
    message
}

fn evidence_class(stdout: &str) -> Option<&str> {
    stdout.lines().find_map(|line| {
        let rest = line.strip_prefix("evidence:")?;
        rest.split_whitespace().next()
    })
}

fn check_output(block: &Block, output: &CommandOutput) -> Vec<String> {
    let mut problems = Vec::new();
    if output.exit_code != block.annotation.exit {
        let detail = if output.stderr.trim().is_empty() {
            String::new()
        } else {
            format!("\n  stderr: {}", output.stderr.trim())
        };
        problems.push(format!(
            "README.md:{}: exit code {}, expected {}{detail}",
            block.command_line, output.exit_code, block.annotation.exit
        ));
    }
    if let Some(contains) = &block.annotation.contains
        && !output.stdout.contains(contains)
    {
        problems.push(format!(
            "README.md:{}: stdout does not contain {:?}",
            block.command_line, contains
        ));
    }
    if let Some(expected) = &block.annotation.evidence {
        match evidence_class(&output.stdout) {
            Some(actual) if actual == expected => {}
            Some(actual) => problems.push(format!(
                "README.md:{}: evidence class {actual:?}, expected {expected:?}",
                block.command_line
            )),
            None => problems.push(format!(
                "README.md:{}: stdout has no `evidence:` line for evidence={expected}",
                block.command_line
            )),
        }
    }
    if !block.annotation.trimmed && !block.inside_details {
        let expected = normalized_expected(&block.output);
        let actual = normalized_output(&output.stdout);
        if expected != actual {
            problems.push(compare_problem(block, &expected, &actual));
        }
    }
    problems
}

fn execute_blocks<F>(blocks: &[Block], mut run: F) -> Vec<String>
where
    F: FnMut(&[String]) -> Result<CommandOutput, String>,
{
    let mut problems = Vec::new();
    for block in blocks {
        match run(&block.args) {
            Ok(output) => problems.extend(check_output(block, &output)),
            Err(problem) => {
                problems.push(format!("README.md:{}: {problem}", block.command_line));
            }
        }
    }
    problems
}

fn run_chronotary(args: &[String], root: &Path) -> Result<CommandOutput, String> {
    let output = Command::new(env!("CARGO_BIN_EXE_chronotary"))
        .args(args)
        .current_dir(root)
        .env_remove("CHRONOTARY_NOW")
        .env_remove("NO_COLOR")
        .output()
        .map_err(|error| format!("could not run chronotary: {error}"))?;
    Ok(CommandOutput {
        exit_code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// EC-DOC-005: an annotated command whose actual exit code differs from the
/// declared one fails, naming the README line; every real README command passes.
#[test]
fn t_21_005_readme_commands_run() {
    let root = repo_root();
    let parsed = parse_readme(&readme_text());
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    assert!(
        !parsed.blocks.is_empty(),
        "README has no annotated command blocks"
    );
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    let snippet = "<!--run exit=1-->\n```text\n$ chronotary version\n1.0\n```\n";
    let parsed = parse_readme(snippet);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(
        problems.iter().any(|problem| {
            problem.contains("README.md:3") && problem.contains("exit code 0, expected 1")
        }),
        "{problems:?}"
    );
}

/// EC-DOC-006: an annotation not directly above a `$ chronotary` block fails
/// as a dangling annotation, naming the README line; real exit codes are checked.
#[test]
fn t_21_006_readme_exit_codes() {
    let root = repo_root();
    let no_fence = "<!--run exit=0-->\n\ntext\n";
    let parsed = parse_readme(no_fence);
    assert!(
        parsed
            .problems
            .iter()
            .any(|problem| problem.contains("README.md:1")
                && problem.contains("dangling annotation")),
        "{:?}",
        parsed.problems
    );

    let other_block = "<!--run exit=0-->\n```text\n$ echo hi\nhi\n```\n";
    let parsed = parse_readme(other_block);
    assert!(
        parsed
            .problems
            .iter()
            .any(|problem| problem.contains("README.md:1")
                && problem.contains("dangling annotation")),
        "{:?}",
        parsed.problems
    );

    let expected = "<!--run exit=3 trimmed-->\n```text\n$ chronotary never \"0 0 30 2 *\" --now 2026-12-18T18:00:00Z\n```\n";
    let parsed = parse_readme(expected);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(problems.is_empty(), "{problems:?}");

    let wrong = "<!--run exit=0 trimmed-->\n```text\n$ chronotary never \"0 0 30 2 *\" --now 2026-12-18T18:00:00Z\n```\n";
    let parsed = parse_readme(wrong);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("README.md:3")
                && problem.contains("exit code 3, expected 0")),
        "{problems:?}"
    );
}

/// EC-DOC-007: a `$ chronotary` block without an annotation is allowed only
/// inside `<details>`; outside it fails, and `contains=` is substring-only.
#[test]
fn t_21_007_readme_contains_blocks() {
    let root = repo_root();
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

    let inside_details = "<details>\n```text\n$ chronotary version\n1.0\n```\n</details>\n";
    let parsed = parse_readme(inside_details);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);

    let contains_only = "<!--run exit=0 trimmed contains=\"chronotary\"-->\n```text\n$ chronotary version\nsummary\n```\n";
    let parsed = parse_readme(contains_only);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(problems.is_empty(), "{problems:?}");

    let missing = "<!--run exit=0 trimmed contains=\"not-in-the-version-output\"-->\n```text\n$ chronotary version\nsummary\n```\n";
    let parsed = parse_readme(missing);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("does not contain")),
        "{problems:?}"
    );
}

/// T-21-008: every annotated README command runs twice with identical stdout
/// and exit code, and `evidence=` matches the `evidence:` line's class word.
#[test]
fn t_21_008_readme_annotations() {
    let root = repo_root();
    let parsed = parse_readme(&readme_text());
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    assert!(
        !parsed.blocks.is_empty(),
        "README has no annotated command blocks"
    );
    for block in &parsed.blocks {
        let first = run_chronotary(&block.args, &root).expect("first run");
        let second = run_chronotary(&block.args, &root).expect("second run");
        assert_eq!(
            first.stdout, second.stdout,
            "README.md:{}: stdout differs between two runs",
            block.command_line
        );
        assert_eq!(
            first.exit_code, second.exit_code,
            "README.md:{}: exit code differs between two runs",
            block.command_line
        );
        let problems = check_output(block, &first);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
    }

    let mismatch = "<!--run exit=0 evidence=checked trimmed-->\n```text\n$ chronotary eq \"0 9 * * 1-5\" \"0 9 * * MON-FRI\" --now 2026-12-18T18:00:00Z\n```\n";
    let parsed = parse_readme(mismatch);
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    let problems = execute_blocks(&parsed.blocks, |args| run_chronotary(args, &root));
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("README.md:3") && problem.contains("evidence class")),
        "{problems:?}"
    );
}
