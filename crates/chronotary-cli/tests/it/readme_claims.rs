//! The README claims ledger: `tests/claims.toml` binds every `[C-nn]` marker
//! to 1-5 exact test fn names that run in the default `cargo test`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

struct Claim {
    id: String,
    tier: String,
    shipped: bool,
    tests: Vec<String>,
}

fn load_claims() -> Vec<Claim> {
    let path = repo_root().join("tests/claims.toml");
    let text = fs::read_to_string(&path).expect("tests/claims.toml must be readable");
    let value: toml::Value = toml::from_str(&text).expect("tests/claims.toml must parse");
    let rows = value
        .get("claim")
        .and_then(toml::Value::as_array)
        .expect("tests/claims.toml must have [[claim]] rows");
    let mut claims = Vec::new();
    for row in rows {
        let id = row
            .get("id")
            .and_then(toml::Value::as_str)
            .expect("claim id")
            .to_owned();
        let tier = row
            .get("tier")
            .and_then(toml::Value::as_str)
            .expect("claim tier")
            .to_owned();
        let shipped = row
            .get("shipped")
            .and_then(toml::Value::as_bool)
            .expect("claim shipped bool");
        let tests = row
            .get("tests")
            .and_then(toml::Value::as_array)
            .expect("claim tests array")
            .iter()
            .map(|item| item.as_str().expect("test fn string").to_owned())
            .collect();
        claims.push(Claim {
            id,
            tier,
            shipped,
            tests,
        });
    }
    claims
}

fn is_test_fn_name(name: &str) -> bool {
    if !name.starts_with("t_") {
        return false;
    }
    let mut parts = name.split('_');
    let _prefix = parts.next();
    let module = parts.next().unwrap_or("");
    let number = parts.next().unwrap_or("");
    if module.len() != 2 || number.len() != 3 {
        return false;
    }
    if !module.bytes().all(|b| b.is_ascii_digit()) || !number.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let suffix: Vec<&str> = parts.collect();
    if suffix.is_empty() {
        return false;
    }
    suffix.iter().all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

fn validate_claim(claim: &Claim) -> Result<(), String> {
    if claim.tests.is_empty() || claim.tests.len() > 5 {
        return Err(format!(
            "claim {}: names {} tests, must be 1 to 5",
            claim.id,
            claim.tests.len()
        ));
    }
    if claim.tier.is_empty() {
        return Err(format!("claim {}: tier is empty", claim.id));
    }
    for name in &claim.tests {
        if name.contains('*') || name.contains("..") || name.contains(' ') || name.contains('(') {
            return Err(format!(
                "claim {}: {:?} is a range, wildcard or prose, not an exact fn name",
                claim.id, name
            ));
        }
        if !is_test_fn_name(name) {
            return Err(format!(
                "claim {}: {:?} is not a t_<mm>_<nnn>_<slug> fn name",
                claim.id, name
            ));
        }
    }
    Ok(())
}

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

fn test_functions() -> BTreeMap<String, bool> {
    let root = repo_root();
    let mut files = Vec::new();
    collect_rs(&root.join("crates"), &mut files);
    collect_rs(&root.join("xtask/src"), &mut files);
    collect_rs(&root.join("xtask/tests"), &mut files);
    let mut found = BTreeMap::new();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            let trimmed = line.trim_start();
            let rest = if let Some(rest) = trimmed.strip_prefix("pub fn ") {
                rest
            } else if let Some(rest) = trimmed.strip_prefix("fn ") {
                rest
            } else if let Some(rest) = trimmed.strip_prefix("pub(crate) fn ") {
                rest
            } else {
                continue;
            };
            let Some(name) = rest.split('(').next() else {
                continue;
            };
            if !name.starts_with("t_") {
                continue;
            }
            let mut ignored = false;
            let mut cursor = index;
            while cursor > 0 {
                cursor -= 1;
                let previous = lines[cursor].trim();
                if previous.starts_with("#[ignore") {
                    ignored = true;
                    break;
                }
                if !previous.starts_with("#[") {
                    break;
                }
            }
            found.insert(name.to_owned(), ignored);
        }
    }
    found
}

fn readme_text() -> String {
    fs::read_to_string(repo_root().join("README.md")).expect("README.md must be readable")
}

fn claim_markers(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut markers = Vec::new();
    let mut index = 0;
    while index + 5 <= bytes.len() {
        if bytes[index] == b'[' && bytes[index + 1] == b'C' && bytes[index + 2] == b'-' {
            let digits = [
                bytes.get(index + 3).copied().unwrap_or(0),
                bytes.get(index + 4).copied().unwrap_or(0),
            ];
            if digits.iter().all(u8::is_ascii_digit) && bytes.get(index + 5) == Some(&b']') {
                let digits = String::from_utf8_lossy(&digits).into_owned();
                markers.push(format!("C-{digits}"));
                index += 6;
                continue;
            }
        }
        index += 1;
    }
    markers
}

fn anti_overclaim_problem(text: &str) -> Option<String> {
    let forbidden = [
        "guarantee",
        "guaranteed",
        "first ever",
        "world's first",
        "never misses",
        "bulletproof",
        "100% correct",
        "formally verified",
        "all cron implementations",
        "every cron",
    ];
    let mut in_code = false;
    for (number, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || line.contains("<!--allow-claim-->") {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        for phrase in forbidden {
            if lower.contains(phrase) {
                return Some(format!(
                    "line {}: anti-overclaim phrase {:?}",
                    number + 1,
                    phrase
                ));
            }
        }
        if lower.contains("100%") && !(line.contains("<!--V:") && line.contains("<!--/V-->")) {
            return Some(format!(
                "line {}: 100% outside a generated marker",
                number + 1
            ));
        }
    }
    None
}

fn doc_files() -> Vec<PathBuf> {
    let mut files = vec![repo_root().join("README.md")];
    let docs = repo_root().join("docs");
    if let Ok(entries) = fs::read_dir(docs) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn check_ledger(
    claims: &[Claim],
    fns: &BTreeMap<String, bool>,
    readme: &str,
) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for claim in claims {
        if !seen.insert(claim.id.clone()) {
            problems.push(format!("duplicate claim id {}", claim.id));
        }
        if let Err(error) = validate_claim(claim) {
            problems.push(error);
            continue;
        }
        if claim.shipped {
            for name in &claim.tests {
                match fns.get(name) {
                    None => {
                        problems.push(format!("claim {}: fn {} does not exist", claim.id, name));
                    }
                    Some(true) => {
                        problems.push(format!("claim {}: fn {} carries #[ignore]", claim.id, name));
                    }
                    Some(false) => {}
                }
            }
        }
    }
    let markers = claim_markers(readme);
    let shipped: BTreeSet<&str> = claims
        .iter()
        .filter(|claim| claim.shipped)
        .map(|claim| claim.id.as_str())
        .collect();
    let known: BTreeSet<&str> = claims.iter().map(|claim| claim.id.as_str()).collect();
    for marker in &markers {
        if !known.contains(marker.as_str()) {
            problems.push(format!(
                "README marker [{marker}] is not in tests/claims.toml"
            ));
        } else if !shipped.contains(marker.as_str()) {
            problems.push(format!("README marker [{marker}] names an unshipped claim"));
        }
    }
    for claim in claims {
        if claim.shipped && !markers.iter().any(|marker| marker == &claim.id) {
            problems.push(format!(
                "README has no [{}] marker for the shipped claim",
                claim.id
            ));
        }
    }
    if claims.len() != 52 {
        problems.push(format!(
            "tests/claims.toml has {} claims, expected C-01..C-52",
            claims.len()
        ));
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// T-18-200: the ledger is complete, every shipped claim names live tests, and
/// every README marker maps to a shipped claim.
#[test]
fn t_18_200_claims_ledger_matches_readme_markers_and_existing_tests() {
    let claims = load_claims();
    let fns = test_functions();
    let readme = readme_text();
    if let Err(problems) = check_ledger(&claims, &fns, &readme) {
        panic!("{}", problems.join("\n"));
    }
}

fn sample_claim(tests: Vec<&str>) -> Claim {
    Claim {
        id: "C-99".to_owned(),
        tier: "P0".to_owned(),
        shipped: true,
        tests: tests.into_iter().map(str::to_owned).collect(),
    }
}

/// EC-TST-003
/// T-18-201: a claim whose named fn does not exist is rejected.
#[test]
fn t_18_201_a_claim_without_an_existing_test_fails() {
    let claim = sample_claim(vec!["t_99_999_this_function_does_not_exist"]);
    let fns = test_functions();
    let mut claims = load_claims();
    claims.push(claim);
    let problems = check_ledger(&claims, &fns, &readme_text()).expect_err("must fail");
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("does not exist")),
        "{problems:?}"
    );
    let bad_range = sample_claim(vec!["t_10_001..t_10_002"]);
    assert!(validate_claim(&bad_range).is_err());
    let too_many = sample_claim(vec![
        "t_01_001_a",
        "t_01_002_b",
        "t_01_003_c",
        "t_01_004_d",
        "t_01_005_e",
        "t_01_006_f",
    ]);
    assert!(validate_claim(&too_many).is_err());
}

/// EC-DOC-003, EC-TST-004
/// T-18-202: every doc page is free of the anti-overclaim phrases.
#[test]
fn t_18_202_docs_contain_no_anti_overclaim_phrase() {
    let mut problems = Vec::new();
    for path in doc_files() {
        let text = fs::read_to_string(&path).expect("doc readable");
        if let Some(problem) = anti_overclaim_problem(&text) {
            problems.push(format!("{}: {problem}", path.display()));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// EC-TST-011
/// T-18-203: the "never misses a run" line is rejected by the same check.
#[test]
fn t_18_203_never_misses_line_is_rejected() {
    let bad = "Chronotary never misses a run.\n";
    assert!(anti_overclaim_problem(bad).is_some());
    let allowed = "Inside a fence:\n```text\nnever misses\n```\n";
    assert!(anti_overclaim_problem(allowed).is_none());
    let marker = "Rate <!--V:rate-->100%<!--/V-->\n";
    assert!(anti_overclaim_problem(marker).is_none());
}

/// T-18-204: if `full_run()` exists, the README discloses debug sampling.
#[test]
fn t_18_204_readme_discloses_debug_sampling() {
    let sampling = repo_root().join("crates/chronotary-core/tests/common/sampling.rs");
    if sampling.is_file() {
        let text = fs::read_to_string(&sampling).expect("sampling helper readable");
        if text.contains("fn full_run") {
            let readme = readme_text();
            assert!(
                readme.contains(
                    "Debug builds run 10 % of the differential lines and 1 in 16 small-scope strings"
                ),
                "README lacks the sampling disclosure sentence"
            );
        }
    }
    assert!(repo_root().join("README.md").is_file());
}

/// EC-DOC-009, EC-DOC-011
/// T-21-010: README has no private e-mail, local path or placeholder and no absent toolchain file.
#[test]
fn t_21_010_readme_has_no_placeholders_or_private_paths() {
    let readme = readme_text();
    for placeholder in ["<owner>", "<user>", "<video link>"] {
        assert!(
            !readme.contains(placeholder),
            "README contains placeholder {placeholder}"
        );
    }
    assert!(
        !readme.contains("C:\\Users"),
        "README contains a local user path"
    );
    let mut in_code = false;
    for line in readme.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        for token in line.split_whitespace() {
            let Some((local, rest)) = token.split_once('@') else {
                continue;
            };
            if local.is_empty() {
                continue;
            }
            let email =
                rest.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-');
            if let Some((domain, tld)) = email.rsplit_once('.')
                && !domain.is_empty()
                && tld.len() >= 2
                && tld.chars().all(|c| c.is_ascii_alphabetic())
            {
                panic!("README token looks like an e-mail: {token}");
            }
        }
    }
    if !repo_root().join("rust-toolchain.toml").is_file() {
        assert!(
            !readme.contains("rust-toolchain.toml"),
            "README mentions rust-toolchain.toml while the file does not exist"
        );
    }
}

/// T-21-013: the README lists the playground timeline and heatmap as shipped, not absent.
#[test]
fn t_21_013_readme_lists_the_playground_timeline_as_shipped() {
    let readme = readme_text();
    assert!(
        readme.contains("30-day firing timeline"),
        "README does not list the playground timeline as shipped"
    );
    assert!(
        readme.contains("24x7 heatmap"),
        "README does not list the playground heatmap as shipped"
    );
    let not_shipped = readme
        .split("## Not shipped")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or("");
    assert!(
        !not_shipped.contains("30-day timeline"),
        "README still lists the playground timeline under Not shipped"
    );
    assert!(
        !not_shipped.contains("playground heatmap"),
        "README still lists the playground heatmap under Not shipped"
    );
}

/// T-21-014: the README lists the playground 2D tape as shipped, not absent.
#[test]
fn t_21_014_readme_lists_the_playground_tape_as_shipped() {
    let readme = readme_text();
    let shipped = readme
        .lines()
        .find(|line| line.starts_with("- **Wasm, playground and checks:**"))
        .expect("README has the shipped playground line");
    assert!(
        shipped.contains("2D 24-hour tape"),
        "README does not list the playground 2D tape as shipped"
    );
    let status = readme
        .lines()
        .find(|line| line.starts_with("- Status:"))
        .expect("README has the status line");
    assert!(
        status.contains("P2-0 2D tape"),
        "README status does not list P2-0 as included"
    );
    assert!(
        !status.contains("P2-0/"),
        "README status still lists P2-0 among the absent items"
    );
    let not_shipped = readme
        .split("## Not shipped")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .unwrap_or("");
    assert!(
        not_shipped.contains("playground 2D tape and timeline/heatmap ship"),
        "README Not shipped wording does not name the 2D tape as shipped"
    );
}
