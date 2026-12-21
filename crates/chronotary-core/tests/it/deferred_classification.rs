//! Enforces the classification of every deferred P0 edge-case id.
//!
//! Every id still listed under "Deferred fixture wiring" in
//! `docs/EDGE_CASES.md` must have exactly one entry in
//! `tests/deferred_classification.toml`. The entry carries a non-empty reason
//! and a `covered_by` reference that must resolve either to a test function
//! prefix (`T-mm-nnn`) or to an existing repository path. An id cannot be
//! classified while it is shipped, and an unclassified deferred id fails.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::common::repo_root;

const CATEGORIES: [&str; 11] = [
    "unit-test-only",
    "integration-test-only",
    "cli-only",
    "docs-check-only",
    "script-or-ci",
    "narrative-incident",
    "manual-or-boundary",
    "oracle-comparator-only",
    "oracle-unit-only",
    "scanner-integration-only",
    "unshipped-rule",
];

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "target" || name == ".git" {
            continue;
        }
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn test_function_names(root: &Path) -> BTreeSet<String> {
    let mut files = Vec::new();
    collect_rs(&root.join("crates"), &mut files);
    let mut names = BTreeSet::new();
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for line in text.lines() {
            let trimmed = line.trim_start();
            let rest = trimmed
                .strip_prefix("pub fn ")
                .or_else(|| trimmed.strip_prefix("fn "));
            let Some(rest) = rest else {
                continue;
            };
            let Some(name) = rest.split('(').next() else {
                continue;
            };
            if name.starts_with("t_") {
                names.insert(name.to_owned());
            }
        }
    }
    names
}

fn table_ids(markdown: &str, heading: &str, stop_at_planned: bool) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let mut active = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if stop_at_planned && trimmed.starts_with("## Planned, not shipped") {
            break;
        }
        if trimmed.starts_with(heading) {
            active = true;
            continue;
        }
        if !active || !trimmed.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() >= 3 && cells[0].starts_with("EC-") {
            ids.insert(cells[0].to_owned());
        }
    }
    ids
}

fn test_id_to_prefix(id: &str) -> Option<String> {
    let rest = id.strip_prefix("T-")?;
    let mut parts = rest.split('-');
    let module = parts.next()?;
    let number = parts.next()?;
    if module.len() != 2 || number.len() != 3 {
        return None;
    }
    Some(format!("t_{module}_{number}"))
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one complete pass validates every classification entry and reports all problems at once"
)]
fn check_classification(markdown: &str, toml_text: &str, root: &Path) -> Vec<String> {
    let deferred = table_ids(markdown, "## Deferred fixture wiring", false);
    let shipped = table_ids(markdown, "## Deferred fixture wiring", true);
    let mut problems = Vec::new();
    if deferred.is_empty() {
        problems.push("the deferred table must not be empty".to_owned());
    }
    if !deferred.is_disjoint(&shipped) {
        problems.push("an id cannot be both shipped and deferred".to_owned());
    }
    let value: toml::Value = match toml::from_str(toml_text) {
        Ok(value) => value,
        Err(error) => return vec![format!("classification TOML: {error}")],
    };
    let entries = value
        .get("entry")
        .and_then(toml::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let names = test_function_names(root);
    let mut seen = BTreeSet::new();
    for entry in entries {
        let Some(table) = entry.as_table() else {
            problems.push("classification entry is not a table".to_owned());
            continue;
        };
        let get = |name: &str| {
            table
                .get(name)
                .and_then(toml::Value::as_str)
                .map(str::to_owned)
        };
        let Some(id) = get("id") else {
            problems.push("classification entry has no id".to_owned());
            continue;
        };
        if !seen.insert(id.clone()) {
            problems.push(format!("duplicate classification for {id}"));
        }
        if !deferred.contains(&id) {
            problems.push(format!("classified id is not deferred: {id}"));
        }
        if shipped.contains(&id) {
            problems.push(format!("classified id is shipped: {id}"));
        }
        let area = get("area").unwrap_or_default();
        let expected_area = id.split('-').nth(1).unwrap_or("");
        if area != expected_area {
            problems.push(format!("{id}: area {area:?} != {expected_area:?}"));
        }
        let category = get("category").unwrap_or_default();
        if !CATEGORIES.contains(&category.as_str()) {
            problems.push(format!("{id}: unknown category {category:?}"));
        }
        let reason = get("reason").unwrap_or_default();
        if reason.trim().chars().count() < 30 {
            problems.push(format!("{id}: reason is too short"));
        }
        let Some(covered_by) = get("covered_by") else {
            problems.push(format!("{id}: missing covered_by"));
            continue;
        };
        if covered_by.starts_with("T-") {
            let Some(prefix) = test_id_to_prefix(&covered_by) else {
                problems.push(format!("{id}: malformed test id {covered_by}"));
                continue;
            };
            if !names.iter().any(|name| name.starts_with(&prefix)) {
                problems.push(format!(
                    "{id}: covered_by test {covered_by} has no t_ function prefix {prefix}"
                ));
            }
        } else if !root.join(&covered_by).exists() {
            problems.push(format!(
                "{id}: covered_by path {covered_by:?} does not exist"
            ));
        }
    }
    for id in &deferred {
        if !seen.contains(id) {
            problems.push(format!("deferred id has no classification: {id}"));
        }
    }
    problems
}

#[test]
fn t_18_149_every_deferred_id_has_an_enforced_classification() {
    let root = repo_root();
    let markdown = fs::read_to_string(root.join("docs/EDGE_CASES.md")).expect("EDGE_CASES.md");
    let text = fs::read_to_string(root.join("tests/deferred_classification.toml"))
        .expect("tests/deferred_classification.toml");
    let problems = check_classification(&markdown, &text, &root);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let deferred = table_ids(&markdown, "## Deferred fixture wiring", false);
    let value: toml::Value = toml::from_str(&text).expect("classification TOML");
    let entries = value
        .get("entry")
        .and_then(toml::Value::as_array)
        .map_or(0, Vec::len);
    println!(
        "deferred ids: {}, classifications: {entries}",
        deferred.len()
    );
}

#[test]
fn t_18_150_classification_rejects_a_missing_entry_and_a_bad_reference() {
    let root = repo_root();
    let markdown = "## Deferred fixture wiring (P0, not counted in this tree)\n\n| ID | Area | Planned test |\n|---|---|---|\n| EC-TST-999 | TST | T-18-999 |\n";
    let missing = check_classification(markdown, "", &root);
    assert!(
        missing
            .iter()
            .any(|problem| problem.contains("EC-TST-999") && problem.contains("no classification")),
        "{missing:?}"
    );
    let bad = "[[entry]]\nid = \"EC-TST-999\"\narea = \"TST\"\ncategory = \"unit-test-only\"\ncovered_by = \"T-18-999\"\nreason = \"this reason is long enough to pass the length check but the test does not exist\"\n";
    let problems = check_classification(markdown, bad, &root);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("has no t_ function prefix t_18_999")),
        "{problems:?}"
    );
    let bad_path = "[[entry]]\nid = \"EC-TST-999\"\narea = \"TST\"\ncategory = \"manual-or-boundary\"\ncovered_by = \"docs/does-not-exist.md\"\nreason = \"this reason is long enough to pass the length check but the path does not exist\"\n";
    let problems = check_classification(markdown, bad_path, &root);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("does not exist")),
        "{problems:?}"
    );
}
