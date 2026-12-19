//! INN-06: dead-ruling, double-excuse and link checks over the oracle fixes,
//! divergence rulings, edge fixtures and the divergence documentation.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use crate::fixture_evidence::{FixtureRow, load_fixture_rows, parse_rows};
use crate::oracle_fixtures::{
    Divergences, Links, MatchKey, Ruling, Selector, load_rulings, repo_root,
};

/// Ruling ids whose selectors match one comparator mismatch.
pub(crate) fn matching_ruling_ids(rulings: &[Ruling], key: &MatchKey<'_>) -> Vec<String> {
    rulings
        .iter()
        .filter(|ruling| ruling.matches(key))
        .map(|ruling| ruling.id.clone())
        .collect()
}

/// Accept none or one excuse for a mismatch; two or more is a double excuse.
pub(crate) fn single_excuse(ids: &[String]) -> Result<Option<&str>, String> {
    match ids {
        [] => Ok(None),
        [one] => Ok(Some(one.as_str())),
        many => Err(format!(
            "double excuse: one mismatch excused by {}",
            many.join(" and ")
        )),
    }
}

/// Rulings that excuse no mismatch in the committed answer set.
pub(crate) fn dead_ruling_errors(
    rulings: &Divergences,
    used: &BTreeMap<String, usize>,
) -> Vec<String> {
    rulings
        .ruling
        .iter()
        .filter(|ruling| used.get(&ruling.id).copied().unwrap_or(0) == 0)
        .map(|ruling| format!("dead ruling {}: excuses no mismatch", ruling.id))
        .collect()
}

fn policy_row_is_runtime_dependent(id: &str) -> bool {
    if id == "utc" {
        return false;
    }
    let Some(row) = chronotary_core::row(id) else {
        return false;
    };
    row.gap_small.is_none() || row.gap_large.is_none() || row.fold.is_none()
}

/// Check every `links.ec`, `links.policy_row` and the RD policy requirement.
pub(crate) fn validate_ruling_links(
    rulings: &Divergences,
    fixture_ids: &BTreeSet<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for ruling in &rulings.ruling {
        let links = ruling.links.as_ref();
        if let Some(links) = links {
            for ec in &links.ec {
                if !fixture_ids.contains(ec) {
                    errors.push(format!(
                        "ruling {}: broken link {ec}: no edge fixture row has that id",
                        ruling.id
                    ));
                }
            }
        }
        match ruling.kind.as_str() {
            "chronotary-bug-fixed" => {
                if links.is_none_or(|links| links.ec.is_empty()) {
                    errors.push(format!(
                        "ruling {}: chronotary-bug-fixed requires a non-empty links.ec",
                        ruling.id
                    ));
                }
            }
            "runtime-dependent" => match links.and_then(|links| links.policy_row.as_deref()) {
                None => errors.push(format!(
                    "ruling {}: runtime-dependent requires links.policy_row",
                    ruling.id
                )),
                Some(row) if !policy_row_is_runtime_dependent(row) => errors.push(format!(
                    "ruling {}: policy row {row} does not print runtime-dependent (RD)",
                    ruling.id
                )),
                Some(_) => {}
            },
            _ => {}
        }
    }
    errors
}

/// Every linked test id and EC id in the divergence docs must exist, and every
/// ruling in the machine file must be documented.
pub(crate) fn validate_docs_links(
    docs_text: &str,
    source_text: &str,
    ruling_ids: &[String],
    known_ec: &BTreeSet<String>,
) -> Vec<String> {
    let mut errors = Vec::new();
    for id in find_t_ids(docs_text) {
        if !contains_test_fn(source_text, &id) {
            errors.push(format!("docs link {id} has no test function under crates/"));
        }
    }
    for id in find_ec_ids(docs_text) {
        if !known_ec.contains(&id) {
            errors.push(format!(
                "docs link {id} has no edge fixture row or oracle query"
            ));
        }
    }
    for id in ruling_ids {
        if !docs_text.contains(id) {
            errors.push(format!(
                "ruling {id} is not documented in docs/DIVERGENCES.md"
            ));
        }
    }
    errors
}

/// An EC id may not be expected accepted in one row and refused in another.
pub(crate) fn conflicting_ec_rows(rows: &[FixtureRow]) -> Vec<String> {
    let mut accepted: BTreeMap<&str, BTreeSet<bool>> = BTreeMap::new();
    for row in rows {
        let Some(flag) = row.accepted() else {
            continue;
        };
        accepted.entry(row.id.as_str()).or_default().insert(flag);
    }
    accepted
        .into_iter()
        .filter(|(_, flags)| flags.len() > 1)
        .map(|(id, _)| format!("EC row {id} is both accepted and refused across fixture rows"))
        .collect()
}

fn find_t_ids(text: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (start, _) in text.match_indices("T-") {
        let rest = &text[start + 2..];
        let bytes = rest.as_bytes();
        if bytes.len() >= 6
            && bytes[0].is_ascii_digit()
            && bytes[1].is_ascii_digit()
            && bytes[2] == b'-'
            && bytes[3..6].iter().all(u8::is_ascii_digit)
        {
            ids.insert(format!("T-{}-{}", &rest[..2], &rest[3..6]));
        }
    }
    ids
}

fn find_ec_ids(text: &str) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for (start, _) in text.match_indices("EC-") {
        let rest = &text[start + 3..];
        let area_len = rest
            .bytes()
            .take_while(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
            .count();
        if !(1..=6).contains(&area_len) || rest.as_bytes().get(area_len) != Some(&b'-') {
            continue;
        }
        let tail = &rest[area_len + 1..];
        let bytes = tail.as_bytes();
        if bytes.len() >= 3
            && bytes[..3].iter().all(u8::is_ascii_digit)
            && bytes.get(3).is_none_or(|byte| !byte.is_ascii_digit())
        {
            ids.insert(format!("EC-{}-{}", &rest[..area_len], &tail[..3]));
        }
    }
    ids
}

fn contains_test_fn(source: &str, id: &str) -> bool {
    let Some(rest) = id.strip_prefix("T-") else {
        return false;
    };
    let Some((module, number)) = rest.split_once('-') else {
        return false;
    };
    let prefix = format!("fn t_{module}_{number}");
    source.match_indices(&prefix).any(|(start, _)| {
        matches!(
            source.as_bytes().get(start + prefix.len()).copied(),
            Some(b'_' | b'(')
        )
    })
}

fn collect_test_sources(dir: &Path, out: &mut String) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_test_sources(&path, out)?;
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            out.push_str(&text);
            out.push('\n');
        }
    }
    Ok(())
}

fn read_test_sources(root: &Path) -> Result<String, String> {
    let mut out = String::new();
    collect_test_sources(&root.join("crates"), &mut out)?;
    Ok(out)
}

fn known_ec_ids(root: &Path, rows: &[FixtureRow]) -> Result<BTreeSet<String>, String> {
    let mut known: BTreeSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    let queries = root.join("fixtures/oracle/queries");
    let entries =
        fs::read_dir(&queries).map_err(|error| format!("{}: {error}", queries.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", queries.display()))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
            let text = fs::read_to_string(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            known.extend(find_ec_ids(&text));
        }
    }
    Ok(known)
}

fn fixture_ids(rows: &[FixtureRow]) -> BTreeSet<String> {
    rows.iter().map(|row| row.id.clone()).collect()
}

fn sample_ruling(id: &str, kind: &str, links: Option<Links>) -> Ruling {
    Ruling {
        id: id.to_owned(),
        kind: kind.to_owned(),
        selector: Selector::default(),
        citation: "R-05 2.1: synthetic test ruling".to_owned(),
        links,
    }
}

fn dummy_key<'a>() -> MatchKey<'a> {
    MatchKey {
        oracle: "croniter-7.0.0",
        profile: "croniter:cron_bug=0",
        set: "accept",
        outcome: "ok_vs_error",
        op: "parse",
        tags: &[],
        expr: "* * * * *",
        zone: "UTC",
        code: Some("E021"),
    }
}

/// T-17-024 / EC-ORX-015: a ruling that excuses no mismatch is reported as a dead ruling.
#[test]
fn t_17_024_dead_ruling_fails_the_comparator() {
    let rulings = Divergences {
        ruling: vec![
            sample_ruling("DIV-A", "oracle-bug", None),
            sample_ruling("DIV-B", "oracle-bug", None),
        ],
    };
    let mut used = BTreeMap::new();
    used.insert("DIV-A".to_owned(), 1);
    let errors = dead_ruling_errors(&rulings, &used);
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].contains("dead ruling DIV-B"),
        "error was {}",
        errors[0]
    );

    let root = repo_root();
    let real_rulings = load_rulings(&root).expect("divergences.toml loads");
    let report = crate::oracle_differential_parse::shared_report();
    let real_errors = dead_ruling_errors(&real_rulings, report.used_rulings());
    assert!(real_errors.is_empty(), "{}", real_errors.join("\n"));
}

/// T-17-025 / EC-ORX-016: one mismatch excused by two rulings fails naming both.
#[test]
fn t_17_025_one_mismatch_is_excused_by_exactly_one_ruling() {
    let rulings = Divergences {
        ruling: vec![
            sample_ruling("DIV-A", "oracle-bug", None),
            sample_ruling("DIV-B", "oracle-bug", None),
        ],
    };
    let key = dummy_key();
    let ids = matching_ruling_ids(&rulings.ruling, &key);
    assert_eq!(ids, vec!["DIV-A".to_owned(), "DIV-B".to_owned()]);
    let error = single_excuse(&ids).expect_err("two rulings must be a double excuse");
    assert!(error.contains("double excuse"), "error was {error}");
    assert!(
        error.contains("DIV-A") && error.contains("DIV-B"),
        "error was {error}"
    );

    assert!(
        !crate::oracle_differential_parse::shared_report().has_double_excuse(),
        "the committed comparator run must have no double-excuse mismatch"
    );
}

/// T-17-026 / EC-ORX-017: a broken EC link or a missing linked test fails the link check.
#[test]
fn t_17_026_broken_link_fails_the_link_check() {
    let known_ids: BTreeSet<String> = ["EC-ABC-001".to_owned()].into_iter().collect();
    let rulings = Divergences {
        ruling: vec![sample_ruling(
            "DIV-BROKEN",
            "oracle-bug",
            Some(Links {
                ec: vec!["EC-ABC-999".to_owned()],
                policy_row: None,
            }),
        )],
    };
    let errors = validate_ruling_links(&rulings, &known_ids);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("broken link") && error.contains("EC-ABC-999")),
        "errors were {errors:?}"
    );

    let docs_errors = validate_docs_links("**Test:** T-99-999\n", "", &[], &BTreeSet::new());
    assert!(
        docs_errors
            .iter()
            .any(|error| error.contains("T-99-999") && error.contains("no test function")),
        "errors were {docs_errors:?}"
    );

    let root = repo_root();
    let rows = load_fixture_rows().expect("fixtures/edge loads");
    let known = known_ec_ids(&root, &rows).expect("query tags load");
    let rulings = load_rulings(&root).expect("divergences.toml loads");
    let ids: Vec<String> = rulings
        .ruling
        .iter()
        .map(|ruling| ruling.id.clone())
        .collect();
    let docs = fs::read_to_string(root.join("docs/DIVERGENCES.md")).expect("DIVERGENCES.md");
    let source = read_test_sources(&root).expect("test sources load");
    let errors = validate_docs_links(&docs, &source, &ids, &known);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    let link_errors = validate_ruling_links(&rulings, &fixture_ids(&rows));
    assert!(link_errors.is_empty(), "{}", link_errors.join("\n"));
}

/// T-17-027 / EC-ORX-018: a runtime-dependent ruling needs a policy row that prints RD.
#[test]
fn t_17_027_runtime_dependent_ruling_requires_rd_policy_row() {
    let fixture_ids = BTreeSet::new();
    let rd_row = Divergences {
        ruling: vec![sample_ruling(
            "DIV-RD-OK",
            "runtime-dependent",
            Some(Links {
                ec: Vec::new(),
                policy_row: Some("gha-tz".to_owned()),
            }),
        )],
    };
    assert!(
        validate_ruling_links(&rd_row, &fixture_ids).is_empty(),
        "gha-tz has an uncited fold cell and prints RD"
    );

    let non_rd_row = Divergences {
        ruling: vec![sample_ruling(
            "DIV-RD-BAD",
            "runtime-dependent",
            Some(Links {
                ec: Vec::new(),
                policy_row: Some("cronie.sys".to_owned()),
            }),
        )],
    };
    let errors = validate_ruling_links(&non_rd_row, &fixture_ids);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("cronie.sys") && error.contains("RD")),
        "errors were {errors:?}"
    );

    let missing_row = Divergences {
        ruling: vec![sample_ruling("DIV-RD-MISSING", "runtime-dependent", None)],
    };
    let errors = validate_ruling_links(&missing_row, &fixture_ids);
    assert!(
        errors
            .iter()
            .any(|error| error.contains("requires links.policy_row")),
        "errors were {errors:?}"
    );
}

/// No EC id may be expected accepted in one fixture row and refused in another.
#[test]
fn ec_rows_are_not_both_accepted_and_refused() {
    let text = r#"
[[case]]
id = "EC-TST-921"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = true }
derivation = "R-01 2.4: five stars are accepted."
source = "hand"
evidence = "hand"

[[case]]
id = "EC-TST-921"
op = "parse"
expr = "* * * * *"
dialect = "vixie"
expect = { ok = false, code = "E010" }
derivation = "R-01 2.4: this synthetic row refuses the same input."
source = "hand"
evidence = "hand"
"#;
    let rows = parse_rows("temp.toml", text).expect("synthetic TOML parses");
    let errors = conflicting_ec_rows(&rows);
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0].contains("EC-TST-921") && errors[0].contains("both accepted and refused"),
        "error was {}",
        errors[0]
    );

    let real_rows = load_fixture_rows().expect("fixtures/edge loads");
    let real_errors = conflicting_ec_rows(&real_rows);
    assert!(real_errors.is_empty(), "{}", real_errors.join("\n"));
}
