//! OD-04.T1/T2: the Kani harness registry, its documentation and its CI matrix agree.
//!
//! WHY: a harness that no document or matrix group names would be silently unrun, so a
//! green CI job would say less than it appears to.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask always lives under the repository root")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn indentation(line: &str) -> usize {
    line.chars()
        .take_while(|character| *character == ' ')
        .count()
}

fn attributes_above<'a>(lines: &[&'a str], index: usize) -> Vec<&'a str> {
    let mut attributes = Vec::new();
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        let previous = lines[cursor].trim();
        if previous.starts_with("#[") || previous.starts_with("///") {
            attributes.push(previous);
        } else {
            break;
        }
    }
    attributes
}

fn has_proof(attributes: &[&str]) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.starts_with("#[kani::proof]"))
}

fn has_selfcheck(attributes: &[&str]) -> bool {
    attributes
        .iter()
        .any(|attribute| attribute.contains("cfg(kani_selfcheck)"))
}

fn fn_name(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let rest = trimmed
        .strip_prefix("pub fn ")
        .or_else(|| trimmed.strip_prefix("fn "))?;
    let name = rest.split('(').next()?.trim();
    name.starts_with("kani_").then_some(name)
}

/// Every `#[kani::proof]` harness name in `proofs.rs`, including macro-generated bitsets.
fn proof_names(source: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut names = BTreeSet::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(name) = fn_name(line) else {
            continue;
        };
        let attributes = attributes_above(&lines, index);
        if has_proof(&attributes) && !has_selfcheck(&attributes) {
            names.insert(name.to_string());
        }
    }
    for line in &lines {
        let trimmed = line.trim();
        let Some(inner) = trimmed
            .strip_prefix("kani_bits_ops!(")
            .and_then(|rest| rest.strip_suffix(");"))
        else {
            continue;
        };
        if let Some(name) = inner.split(',').next().map(str::trim)
            && name.starts_with("kani_")
        {
            names.insert(name.to_string());
        }
    }
    names
}

/// The deliberately wrong T5 harness, which must never enter the CI registry.
fn selfcheck_names(source: &str) -> BTreeSet<String> {
    let lines: Vec<&str> = source.lines().collect();
    let mut names = BTreeSet::new();
    for (index, line) in lines.iter().enumerate() {
        let Some(name) = fn_name(line) else {
            continue;
        };
        let attributes = attributes_above(&lines, index);
        if has_proof(&attributes) && has_selfcheck(&attributes) {
            names.insert(name.to_string());
        }
    }
    names
}

fn testing_section(text: &str) -> &str {
    let Some(start) = text.find("## Kani") else {
        panic!("docs/TESTING.md has no `## Kani` section");
    };
    let rest = &text[start..];
    let end = rest[2..]
        .find("\n## ")
        .map_or(rest.len(), |offset| offset + 2);
    &rest[..end]
}

/// The first harness name of each table row in the Kani section.
fn documented_names(section: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in section.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("| `") else {
            continue;
        };
        let Some(end) = rest.find('`') else {
            continue;
        };
        let name = &rest[..end];
        if name.starts_with("kani_") {
            names.insert(name.to_string());
        }
    }
    names
}

fn matrix_groups(workflow: &str) -> Vec<String> {
    let lines: Vec<&str> = workflow.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|line| line.trim_start().starts_with("group:"))
    else {
        return Vec::new();
    };
    let base = indentation(lines[start]);
    let mut groups = Vec::new();
    for line in &lines[start + 1..] {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if indentation(line) <= base {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix("- ") {
            groups.push(rest.trim().trim_matches('"').trim_matches('\'').to_string());
        }
    }
    groups
}

/// A matrix group injects one `--harness` and may carry more; every part is a filter.
fn filters(group: &str) -> Vec<&str> {
    group
        .split("--harness")
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect()
}

fn matching_groups(harness: &str, groups: &[String]) -> usize {
    groups
        .iter()
        .filter(|group| filters(group).iter().any(|filter| harness.contains(filter)))
        .count()
}

/// OD-04.T1: every proof is documented and matched by one matrix group, and every
/// documented or matrix-named harness exists; the T5 selfcheck stays outside both.
#[test]
fn t_20_060_kani_registry_names_every_harness_exactly_once() {
    let source = read("crates/chronotary-core/src/proofs.rs");
    let proofs = proof_names(&source);
    let selfchecks = selfcheck_names(&source);
    assert_eq!(
        proofs.len(),
        18,
        "expected 18 OD-04 harnesses in proofs.rs, found {proofs:?}"
    );
    assert_eq!(
        selfchecks.len(),
        1,
        "expected exactly one cfg(kani_selfcheck) harness, found {selfchecks:?}"
    );

    let testing = read("docs/TESTING.md");
    let documented = documented_names(testing_section(&testing));
    assert_eq!(
        documented, proofs,
        "docs/TESTING.md section Kani and proofs.rs must name the same harnesses"
    );

    let workflow = read(".github/workflows/kani.yml");
    let groups = matrix_groups(&workflow);
    assert!(!groups.is_empty(), "kani.yml has no matrix group list");
    for harness in &proofs {
        let matched = matching_groups(harness, &groups);
        assert_eq!(
            matched, 1,
            "harness {harness} must be matched by exactly one matrix group, found {matched}"
        );
    }
    for group in &groups {
        let used = proofs
            .iter()
            .any(|harness| filters(group).iter().any(|filter| harness.contains(filter)));
        assert!(used, "matrix group {group:?} matches no harness");
    }
    for harness in &selfchecks {
        assert!(
            !documented.contains(harness),
            "the T5 selfcheck {harness} must not be in the CI registry"
        );
        assert_eq!(
            matching_groups(harness, &groups),
            0,
            "the T5 selfcheck {harness} must never run in CI"
        );
    }
}

/// OD-04.T2: the workflow pins Kani 0.68.0 and runs from crates/chronotary-core.
#[test]
fn t_20_061_kani_workflow_pins_version_and_core_directory() {
    let workflow = read(".github/workflows/kani.yml");
    assert!(
        workflow.contains("kani-version: \"0.68.0\""),
        "kani.yml must pin kani-version 0.68.0"
    );
    assert!(
        workflow.contains("working-directory: \"crates/chronotary-core\""),
        "kani.yml must run from crates/chronotary-core"
    );
    assert!(
        workflow.contains("runs-on: ubuntu-latest"),
        "kani.yml must run on ubuntu-latest"
    );
    let action = workflow
        .lines()
        .find(|line| {
            line.trim_start()
                .contains("uses: model-checking/kani-github-action@")
        })
        .expect("kani.yml must use the Kani GitHub Action");
    let reference = action
        .split('@')
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("the Kani Action line must carry an @reference");
    assert_eq!(
        reference.len(),
        40,
        "the Kani Action must be pinned to a full commit SHA"
    );
    assert!(
        reference
            .chars()
            .all(|character| character.is_ascii_hexdigit()),
        "the Kani Action pin must be hexadecimal"
    );
    assert!(
        action.contains('#'),
        "the Kani Action pin needs its tag comment"
    );
    let decisions = read("docs/DECISIONS.md");
    assert!(
        decisions.contains("0.68.0"),
        "docs/DECISIONS.md must record the pinned Kani version"
    );
}
