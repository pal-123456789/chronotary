//! `cargo xtask check-fixture-flips`: a changed `expect` needs a written `revised` reason.

use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const FIXTURE_DIR: &str = "fixtures/edge";
const USAGE: &str = "usage: cargo xtask check-fixture-flips [--base REV]";

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

#[derive(Debug, Clone)]
struct Row {
    expect: Option<toml::Value>,
    revised: Option<String>,
}

fn parse_rows(text: &str) -> Result<BTreeMap<String, Row>> {
    let value: toml::Value = toml::from_str(text).context("parse fixture TOML")?;
    let mut rows = BTreeMap::new();
    let Some(cases) = value.get("case").and_then(toml::Value::as_array) else {
        return Ok(rows);
    };
    for case in cases {
        let Some(id) = case.get("id").and_then(toml::Value::as_str) else {
            continue;
        };
        rows.insert(
            id.to_string(),
            Row {
                expect: case.get("expect").cloned(),
                revised: case
                    .get("revised")
                    .and_then(toml::Value::as_str)
                    .map(str::to_string),
            },
        );
    }
    Ok(rows)
}

fn render(value: Option<&toml::Value>) -> String {
    value.map_or_else(|| "<absent>".to_string(), |value| format!("{value:?}"))
}

fn compare_rows(
    base: &BTreeMap<String, Row>,
    head: &BTreeMap<String, Row>,
    label: &str,
) -> Vec<String> {
    let mut problems = Vec::new();
    for (id, head_row) in head {
        let Some(base_row) = base.get(id) else {
            continue;
        };
        if base_row.expect == head_row.expect {
            continue;
        }
        if base_row.revised != head_row.revised {
            continue;
        }
        let old = render(base_row.expect.as_ref());
        let new = render(head_row.expect.as_ref());
        problems.push(format!(
            "{id}: expect changed from {old} to {new} without revised = \"<reason>\" ({label})"
        ));
    }
    problems
}

fn git(root: &Path, args: &[&str]) -> Result<std::process::Output> {
    Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .context("run git")
}

fn git_ok(root: &Path, args: &[&str]) -> bool {
    git(root, args).is_ok_and(|output| output.status.success())
}

fn parse_base_arg(args: &[String]) -> std::result::Result<Option<String>, String> {
    let mut explicit = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--base" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(USAGE.to_string());
                };
                explicit = Some(value.clone());
                index += 2;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(explicit)
}

fn resolve_base(
    root: &Path,
    explicit: Option<&str>,
) -> std::result::Result<Option<String>, String> {
    if let Some(rev) = explicit {
        return if git_ok(
            root,
            &["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
        ) {
            Ok(Some(rev.to_string()))
        } else {
            Err(format!("base revision `{rev}` was not found"))
        };
    }
    if let Ok(branch) = std::env::var("GITHUB_BASE_REF")
        && !branch.is_empty()
    {
        let remote = format!("origin/{branch}");
        if let Ok(output) = git(root, &["merge-base", "HEAD", &remote])
            && output.status.success()
        {
            let merged = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !merged.is_empty() {
                return Ok(Some(merged));
            }
        }
    }
    if git_ok(root, &["rev-parse", "--verify", "HEAD~1^{commit}"]) {
        return Ok(Some("HEAD~1".to_string()));
    }
    Ok(None)
}

fn fixture_files(root: &Path) -> Result<Vec<String>> {
    let directory = root.join(FIXTURE_DIR);
    let mut names = Vec::new();
    for entry in
        std::fs::read_dir(&directory).with_context(|| format!("read {}", directory.display()))?
    {
        let path = entry.context("read fixtures/edge entry")?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "toml")
            && let Some(name) = path.file_name()
        {
            names.push(name.to_string_lossy().into_owned());
        }
    }
    names.sort();
    Ok(names)
}

fn show_at(root: &Path, base: &str, file: &str) -> Option<String> {
    let spec = format!("{base}:{FIXTURE_DIR}/{file}");
    let output = Command::new("git")
        .args(["show", &spec])
        .current_dir(root)
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

/// Checks every fixture row against the base commit and returns exit code 0 or 1.
pub fn run(args: &[String]) -> Result<ExitCode> {
    let root = repo_root();
    let explicit = match parse_base_arg(args) {
        Ok(value) => value,
        Err(message) => {
            eprintln!("{message}");
            return Ok(ExitCode::from(64));
        }
    };
    let base = match resolve_base(&root, explicit.as_deref()) {
        Ok(base) => base,
        Err(message) => {
            println!("problem: {message}");
            println!("xtask check-fixture-flips: FAILED (1 problems)");
            return Ok(ExitCode::from(1));
        }
    };
    let Some(base) = base else {
        println!("xtask check-fixture-flips: OK (no base commit)");
        return Ok(ExitCode::SUCCESS);
    };
    let mut problems = Vec::new();
    for file in fixture_files(&root)? {
        let path = root.join(FIXTURE_DIR).join(&file);
        let head_text =
            std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let head = parse_rows(&head_text).with_context(|| format!("parse {file}"))?;
        let Some(base_text) = show_at(&root, &base, &file) else {
            continue;
        };
        let base_rows =
            parse_rows(&base_text).with_context(|| format!("parse {file} at {base}"))?;
        problems.extend(compare_rows(
            &base_rows,
            &head,
            &format!("{file} against {base}"),
        ));
    }
    for problem in &problems {
        println!("problem: {problem}");
    }
    if problems.is_empty() {
        println!("xtask check-fixture-flips: OK");
        Ok(ExitCode::SUCCESS)
    } else {
        println!(
            "xtask check-fixture-flips: FAILED ({} problems)",
            problems.len()
        );
        Ok(ExitCode::from(1))
    }
}

#[cfg(test)]
mod tests {
    use super::{compare_rows, parse_rows};

    const BASE: &str = "[[case]]\nid = \"EC-X-001\"\nexpect = { exit = 0, verdict = \"equal\" }\n";
    const FLIPPED: &str =
        "[[case]]\nid = \"EC-X-001\"\nexpect = { exit = 1, verdict = \"not_equal\" }\n";
    const REVISED: &str = "[[case]]\nid = \"EC-X-001\"\nexpect = { exit = 1, verdict = \"not_equal\" }\nrevised = \"human review: witness added\"\n";

    fn problems(base: &str, head: &str) -> Vec<String> {
        compare_rows(
            &parse_rows(base).unwrap(),
            &parse_rows(head).unwrap(),
            "fixtures/edge/x.toml",
        )
    }

    /// A silently changed expected value must fail, naming the row and both values.
    #[test]
    fn changed_expect_without_revised_fails_the_check() {
        let problems = problems(BASE, FLIPPED);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("EC-X-001"));
        assert!(problems[0].contains("without revised"));
    }

    /// A changed expected value with a new revised reason is the only allowed flip.
    #[test]
    fn changed_expect_with_added_revised_reason_passes() {
        assert!(problems(BASE, REVISED).is_empty());
    }

    /// Rewording an existing revised reason also records the human's new decision.
    #[test]
    fn changed_expect_with_changed_revised_reason_passes() {
        let head = REVISED.replace("witness added", "witness corrected");
        assert!(problems(REVISED, &head).is_empty());
    }

    /// Adding revised to an unchanged row is not a flip and must not be reported.
    #[test]
    fn unchanged_expect_with_a_revised_field_is_not_a_flip() {
        let head = format!("{BASE}revised = \"note\"\n");
        assert!(problems(BASE, &head).is_empty());
    }

    /// New rows and new fixture files have no base row to compare against.
    #[test]
    fn new_rows_and_files_have_nothing_to_compare() {
        let head = format!("{BASE}\n[[case]]\nid = \"EC-X-002\"\nexpect = {{ never = true }}\n");
        assert!(problems(BASE, &head).is_empty());
    }
}
