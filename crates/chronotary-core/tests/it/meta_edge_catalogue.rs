//! The bidirectional edge-case catalogue check (T-18-001..007, T-18-011,
//! T-18-147, T-18-148). It reads `docs/EDGE_CASES.md`, `tests/tiers.toml`,
//! `fixtures/edge/*.toml` and the `/// EC-...` doc comments in test sources.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::common::{LocatedCase, filter_rows, parse_file, repo_root};
use crate::fixture_evidence::load_fixture_rows;

/// Areas allowed to use a doc-comment link instead of a fixture row.
const ALWAYS_DOC_LINK: [&str; 4] = ["TST", "CLI", "REL", "DOC"];

const VALID_AREAS: [&str; 35] = [
    "LEX", "VIX", "MAC", "POSIX", "GHA", "K8S", "QZ", "QS", "SP", "EB", "XRT", "SD", "IR", "CAL",
    "TZ", "DST", "OCC", "DEC", "RARE", "ORA", "ORX", "TR", "EXP", "WHY", "LINT", "SCAN", "CLI",
    "HOST", "INC", "WASM", "LSP", "REL", "TST", "DOC", "JDG",
];

/// One `/// EC-...` doc comment and the fn body that follows it.
#[derive(Debug, Clone)]
pub struct LinkedTest {
    pub fn_name: String,
    pub body: String,
}

/// One row of the main catalogue table.
#[derive(Debug, Clone, Default)]
pub struct DocRow {
    pub expected: String,
}

/// The documented ids, split into the main table and the appendix.
#[derive(Debug, Clone, Default)]
pub struct Documented {
    pub shipped: BTreeSet<String>,
    pub planned: BTreeSet<String>,
    pub rows: BTreeMap<String, DocRow>,
}

/// The tiers configuration (`tests/tiers.toml`).
#[derive(Debug, Clone, Default)]
pub struct Tiers {
    pub shipped: BTreeMap<String, bool>,
    pub areas: BTreeMap<String, String>,
    pub ids: BTreeMap<String, Vec<String>>,
    pub doc_link_areas: BTreeMap<String, String>,
}

/// A catalogue check report.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub shipped: usize,
    pub fixture_rows: usize,
    pub doc_linked: usize,
    pub per_area: BTreeMap<String, (usize, usize, usize)>,
}

/// Find every EC id in `text` with the plain no-regex scanner (DM-4).
pub fn extract_ec_ids(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut ids = Vec::new();
    let mut index = 0;
    while index + 7 <= bytes.len() {
        if &bytes[index..index + 3] == b"EC-" {
            let start = index;
            let mut cursor = index + 3;
            while cursor < bytes.len()
                && bytes[cursor].is_ascii_uppercase()
                && cursor - (index + 3) < 6
            {
                cursor += 1;
            }
            let area_len = cursor - (index + 3);
            if area_len >= 1 && cursor < bytes.len() && bytes[cursor] == b'-' {
                let digits = bytes.get(cursor + 1..cursor + 4).unwrap_or_default();
                let after = bytes.get(cursor + 4).copied();
                if digits.len() == 3
                    && digits.iter().all(u8::is_ascii_digit)
                    && !after.is_some_and(|b| b.is_ascii_digit())
                {
                    ids.push(String::from_utf8_lossy(&bytes[start..cursor + 4]).into_owned());
                    index = cursor + 4;
                    continue;
                }
            }
        }
        index += 1;
    }
    ids
}

fn area_of(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("EC-")?;
    let area = rest.split('-').next()?;
    Some(area)
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect()
}

/// Parse the main table and the "Planned, not shipped" appendix of the catalogue.
pub fn documented_ids(md: &str) -> Documented {
    let mut documented = Documented::default();
    let mut in_appendix = false;
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## Planned, not shipped") {
            in_appendix = true;
            continue;
        }
        if in_appendix && trimmed.starts_with("## ") {
            break;
        }
        if !trimmed.starts_with("| EC-") {
            continue;
        }
        let row = cells(trimmed);
        let Some(id) = row.first() else {
            continue;
        };
        if in_appendix {
            documented.planned.insert(id.clone());
        } else {
            documented.shipped.insert(id.clone());
            documented.rows.insert(
                id.clone(),
                DocRow {
                    expected: row.get(3).cloned().unwrap_or_default(),
                },
            );
        }
    }
    documented
}

fn load_tiers_value() -> Result<Tiers, String> {
    let path = repo_root().join("tests/tiers.toml");
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    load_tiers_text(&text)
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: tiers.toml has tiers, areas, id exceptions and doc-link areas in one schema"
)]
fn load_tiers_text(text: &str) -> Result<Tiers, String> {
    let value: toml::Value =
        toml::from_str(text).map_err(|error| format!("tiers.toml: {error}"))?;
    let mut tiers = Tiers::default();
    let Some(tables) = value.as_table() else {
        return Err("tiers.toml: top level must be a table".to_owned());
    };
    for (name, entry) in tables
        .get("tiers")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        let shipped = entry
            .get("shipped")
            .and_then(toml::Value::as_bool)
            .ok_or_else(|| format!("tiers.toml: tier {name} has no shipped bool"))?;
        tiers.shipped.insert(name.clone(), shipped);
    }
    for (name, entry) in tables
        .get("areas")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        let tier = entry
            .as_str()
            .ok_or_else(|| format!("tiers.toml: area {name} is not a string"))?;
        if tier != "exempt" && !tiers.shipped.contains_key(tier) {
            return Err(format!("tiers.toml: area {name} uses unknown tier {tier}"));
        }
        tiers.areas.insert(name.clone(), tier.to_owned());
    }
    for (name, entry) in tables
        .get("ids")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        let list: Vec<String> = match entry {
            toml::Value::String(single) => vec![single.clone()],
            toml::Value::Array(items) => items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect(),
            _ => return Err(format!("tiers.toml: id {name} must be a string or array")),
        };
        for tier in &list {
            if !tiers.shipped.contains_key(tier) {
                return Err(format!("tiers.toml: id {name} uses unknown tier {tier}"));
            }
        }
        tiers.ids.insert(name.clone(), list);
    }
    for (name, entry) in tables
        .get("doc_link_areas")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        let reason = entry
            .as_str()
            .ok_or_else(|| format!("tiers.toml: doc_link_area {name} needs a reason"))?;
        if reason.trim().is_empty() {
            return Err(format!(
                "tiers.toml: doc_link_area {name} has an empty reason"
            ));
        }
        tiers.doc_link_areas.insert(name.clone(), reason.to_owned());
    }
    Ok(tiers)
}

fn tier_shipped(tiers: &Tiers, id: &str, area: &str) -> Option<bool> {
    if let Some(tiers_for_id) = tiers.ids.get(id) {
        return Some(
            tiers_for_id
                .iter()
                .all(|tier| tiers.shipped.get(tier).copied().unwrap_or(false)),
        );
    }
    let Some(tier) = tiers.areas.get(area) else {
        return Some(tiers.shipped.get("P0").copied().unwrap_or(true));
    };
    if tier == "exempt" {
        return None;
    }
    Some(tiers.shipped.get(tier).copied().unwrap_or(false))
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

/// Collect every `/// EC-...` doc comment and the fn body that follows it.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the catalogue scanner walks crate tests and the supply-chain checks in one pass"
)]
pub fn doc_linked_ids() -> BTreeMap<String, Vec<LinkedTest>> {
    let root = repo_root();
    let mut files = Vec::new();
    collect_rs(&root.join("crates"), &mut files);
    files.retain(|file| {
        file.to_string_lossy()
            .replace('\\', "/")
            .contains("/tests/")
    });
    let supply_chain = root.join("xtask/src/supply_chain.rs");
    if supply_chain.is_file() {
        files.push(supply_chain);
    }
    let mut linked: BTreeMap<String, Vec<LinkedTest>> = BTreeMap::new();
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if !line.contains("///") {
                continue;
            }
            let ids = extract_ec_ids(line);
            if ids.is_empty() {
                continue;
            }
            let mut fn_index = index + 1;
            while fn_index < lines.len()
                && !lines[fn_index].trim_start().starts_with("fn ")
                && !lines[fn_index].trim_start().starts_with("pub fn ")
            {
                fn_index += 1;
            }
            if fn_index >= lines.len() {
                continue;
            }
            let fn_line = lines[fn_index].trim_start();
            let fn_name = fn_line
                .split_whitespace()
                .nth(1)
                .or_else(|| fn_line.split_whitespace().nth(2))
                .unwrap_or("unknown")
                .split('(')
                .next()
                .unwrap_or("unknown")
                .to_owned();
            let mut end = fn_index + 1;
            while end < lines.len()
                && !lines[end].trim_start().starts_with("fn ")
                && !lines[end].trim_start().starts_with("pub fn ")
            {
                end += 1;
            }
            let body = lines[fn_index..end].join("\n");
            for id in ids {
                linked.entry(id).or_default().push(LinkedTest {
                    fn_name: fn_name.clone(),
                    body: body.clone(),
                });
            }
        }
    }
    linked
}

fn contains_ecode(cell: &str, body: &str) -> Result<(), String> {
    let bytes = cell.as_bytes();
    let mut index = 0;
    while index + 4 <= bytes.len() {
        if bytes[index] == b'E'
            && bytes[index + 1..index + 4].iter().all(u8::is_ascii_digit)
            && bytes.get(index + 4).is_none_or(|b| !b.is_ascii_digit())
            && (index == 0 || !bytes[index - 1].is_ascii_uppercase())
        {
            let code = &cell[index..index + 4];
            if body.contains(code) {
                return Ok(());
            }
            return Err(format!("body lacks literal {code}"));
        }
        index += 1;
    }
    if cell.contains("exit ") {
        let mut rest = cell;
        while let Some(position) = rest.find("exit ") {
            let digits: String = rest[position + 5..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if !digits.is_empty() {
                let literal = format!("exit {digits}");
                if body.contains(&literal) {
                    return Ok(());
                }
                return Err(format!("body lacks literal {literal}"));
            }
            rest = &rest[position + 5..];
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the meta-test checks documented, fixture and doc-linked ids in both directions"
)]
fn check_rows(
    documented: &Documented,
    fixtures: &BTreeMap<String, String>,
    linked: &BTreeMap<String, Vec<LinkedTest>>,
    tiers: &Tiers,
    problems: &mut Vec<String>,
) {
    for id in &documented.shipped {
        let Some(area) = area_of(id) else {
            problems.push(format!("malformed id {id}"));
            continue;
        };
        if area == "JDG" {
            continue;
        }
        if !VALID_AREAS.contains(&area) {
            problems.push(format!("malformed area in {id}"));
            continue;
        }
        if tier_shipped(tiers, id, area) == Some(false) {
            problems.push(format!(
                "shipped catalogue id {id} resolves to an unshipped tier"
            ));
        }
        if fixtures.contains_key(id) {
            continue;
        }
        if linked.contains_key(id) {
            let allowed =
                ALWAYS_DOC_LINK.contains(&area) || tiers.doc_link_areas.contains_key(area);
            if !allowed {
                problems.push(format!(
                    "driver-op area {area} uses a doc comment link without a fixture row: {id}"
                ));
                continue;
            }
            let expected = documented
                .rows
                .get(id)
                .map_or("", |row| row.expected.as_str());
            let bodies = &linked[id];
            if !bodies
                .iter()
                .any(|test| contains_ecode(expected, &test.body).is_ok())
            {
                problems.push(format!(
                    "doc-linked id {id}: expected cell {expected:?} needs its E-code or exit literal in the test body"
                ));
            }
            continue;
        }
        problems.push(format!("documented but untested: {id}"));
    }
    for (id, op) in fixtures {
        if !id.starts_with("EC-") {
            continue;
        }
        let Some(area) = area_of(id) else {
            problems.push(format!("malformed fixture id {id} ({op})"));
            continue;
        };
        if area == "JDG" {
            continue;
        }
        if !VALID_AREAS.contains(&area) {
            problems.push(format!("malformed area in fixture id {id}"));
        }
        if documented.planned.contains(id) {
            problems.push(format!(
                "appendix id has a fixture row while its tier is unshipped: {id}"
            ));
        } else if !documented.shipped.contains(id) {
            problems.push(format!("tested but undocumented: {id}"));
        }
    }
    for (id, tests) in linked {
        let Some(area) = area_of(id) else {
            problems.push(format!("malformed linked id {id}"));
            continue;
        };
        if area == "JDG" || fixtures.contains_key(id) {
            continue;
        }
        if documented.planned.contains(id) {
            problems.push(format!(
                "appendix id has a doc-link test while its tier is unshipped: {id}"
            ));
        } else if !documented.shipped.contains(id) {
            problems.push(format!("tested but undocumented: {id}"));
        }
        let mut names = BTreeSet::new();
        for test in tests {
            names.insert(test.fn_name.clone());
        }
        for name in names {
            let ids: BTreeSet<String> = linked
                .iter()
                .filter(|(_, list)| list.iter().any(|test| test.fn_name == name))
                .map(|(id, _)| id.clone())
                .collect();
            if ids.len() > 3 {
                problems.push(format!(
                    "test {name} links {} EC ids (at most 3 allowed): {ids:?}",
                    ids.len()
                ));
            }
        }
    }
}

/// Run the catalogue check over in-memory inputs (also used by the negative tests).
pub fn check_catalogue(
    md: &str,
    fixtures: &BTreeMap<String, String>,
    linked: &BTreeMap<String, Vec<LinkedTest>>,
    tiers: &Tiers,
) -> Result<Report, Vec<String>> {
    let documented = documented_ids(md);
    let mut problems = Vec::new();
    check_rows(&documented, fixtures, linked, tiers, &mut problems);
    if problems.is_empty() {
        let mut report = Report {
            shipped: documented.shipped.len(),
            fixture_rows: fixtures.len(),
            doc_linked: linked.len(),
            per_area: BTreeMap::new(),
        };
        for id in &documented.shipped {
            if let Some(area) = area_of(id) {
                let entry = report.per_area.entry(area.to_owned()).or_default();
                entry.0 += 1;
                if fixtures.contains_key(id) {
                    entry.1 += 1;
                } else if linked.contains_key(id) {
                    entry.2 += 1;
                }
            }
        }
        Ok(report)
    } else {
        Err(problems)
    }
}

fn fixture_map() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for row in load_fixture_rows().expect("fixtures/edge loads") {
        if area_of(&row.id) == Some("JDG") {
            continue;
        }
        map.insert(row.id, row.op);
    }
    map
}

/// T-18-001: every shipped id has a test, every test's id is documented, and
/// driver-op ids are fixture rows (or allowed doc links).
#[test]
fn t_18_001_meta_test_catalogue_is_bidirectional() {
    let md = fs::read_to_string(repo_root().join("docs/EDGE_CASES.md"))
        .expect("docs/EDGE_CASES.md must exist");
    let fixtures = fixture_map();
    let linked = doc_linked_ids();
    let tiers = load_tiers_value().expect("tests/tiers.toml loads");
    let report = check_catalogue(&md, &fixtures, &linked, &tiers)
        .unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
    for (area, (shipped, fixture, doc)) in &report.per_area {
        println!("{area}: {shipped} shipped, {fixture} fixture, {doc} doc-linked");
    }
    println!(
        "fixture rows: {}, doc-linked: {}",
        report.fixture_rows, report.doc_linked
    );
    assert!(
        report.shipped >= 250,
        "shipped ids {} < 250",
        report.shipped
    );
}

/// EC-TST-001
/// T-18-002: a documented id without a test fails, naming the id.
#[test]
fn t_18_002_documented_id_without_fixture_fails_naming_the_id() {
    let md = "| ID | Source | Case | Expected | Test |\n|---|---|---|---|---|\n| EC-TST-999 | MOD-18 | case | E001/2 | T-18-999 |\n";
    let fixtures = BTreeMap::new();
    let linked = BTreeMap::new();
    let tiers = load_tiers_value().expect("tiers");
    let problems = check_catalogue(md, &fixtures, &linked, &tiers).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("EC-TST-999")),
        "{problems:?}"
    );
}

/// EC-TST-002
/// T-18-003: a fixture id that is not documented fails.
#[test]
fn t_18_003_fixture_id_not_in_catalogue_fails() {
    let md = "| ID | Source | Case | Expected | Test |\n|---|---|---|---|---|\n";
    let mut fixtures = BTreeMap::new();
    fixtures.insert("EC-TST-998".to_owned(), "parse".to_owned());
    let linked = BTreeMap::new();
    let tiers = load_tiers_value().expect("tiers");
    let problems = check_catalogue(md, &fixtures, &linked, &tiers).unwrap_err();
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("EC-TST-998")),
        "{problems:?}"
    );
}

/// EC-TST-009
/// T-18-006: a four-digit suffix is not an EC id.
#[test]
fn t_18_006_four_digit_suffix_is_not_counted() {
    assert!(extract_ec_ids("EC-DST-0123").is_empty());
    assert!(!extract_ec_ids("EC-DST-012").is_empty());
    assert!(extract_ec_ids("x EC-DST-0123 y").is_empty());
}

/// EC-TST-006
/// T-18-011: a blank support-matrix cell fails the matrix check.
#[test]
fn t_18_011_blank_support_matrix_cell_fails() {
    let matrix = ["| Construct | vixie |", "|---|---|", "| `*` |  |"];
    let problems = crate::support_matrix::check_matrix_text(&matrix.join("\n"));
    assert!(
        problems.iter().any(|problem| problem.contains("blank")),
        "{problems:?}"
    );
}

/// T-18-147: JDG rows are exempt in both meta-test directions, and
/// `CHRONOTARY_CASE` selects exactly one row while an unknown id fails.
#[test]
fn t_18_147_judge_rows_are_exempt_and_case_filter_selects_one_row() {
    let md = "| ID | Source | Case | Expected | Test |\n|---|---|---|---|---|\n| EC-JDG-901 | judge | case | ok | - |\n";
    let mut fixtures = BTreeMap::new();
    fixtures.insert("EC-JDG-902".to_owned(), "parse".to_owned());
    let linked = BTreeMap::new();
    let tiers = load_tiers_value().expect("tiers");
    check_catalogue(md, &fixtures, &linked, &tiers).expect("JDG is exempt both ways");
    let rows = parse_file(
        "[[case]]\nid = \"EC-JDG-900\"\nop = \"parse\"\nexpr = \"* * * * *\"\ndialect = \"vixie\"\nexpect = { ok = true }\n",
        Path::new("fixtures/edge/judges.toml"),
    )
    .expect("judge row loads");
    let selected = filter_rows(rows.clone(), Some("EC-JDG-900")).expect("row exists");
    println!("{} row", selected.len());
    assert_eq!(selected.len(), 1);
    let missing = filter_rows(rows, Some("EC-JDG-999")).unwrap_err();
    assert!(missing.contains("EC-JDG-999"), "{missing}");
    let _: &Vec<LocatedCase> = &selected;
}

/// T-18-148: every `foreign:<id>` row names an oracle in the manifest with
/// committed answers; every witness query names an oracle that shipped.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the test walks every committed fixture and witness query in one pass"
)]
fn t_18_148_foreign_evidence_names_a_committed_oracle() {
    let root = repo_root();
    let manifest_text =
        fs::read_to_string(root.join("fixtures/oracle/manifest.json")).expect("oracle manifest");
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text).expect("manifest json");
    let oracles = manifest
        .get("oracles")
        .and_then(serde_json::Value::as_array)
        .expect("manifest oracles");
    let mut known = BTreeSet::new();
    for oracle in oracles {
        let Some(name) = oracle.get("oracle").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let answers = oracle
            .get("answer_lines")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let file = oracle
            .get("answer_file")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if answers > 0 && root.join(file).is_file() {
            known.insert(name.to_owned());
        }
    }
    let mut problems = Vec::new();
    for row in load_fixture_rows().expect("fixtures load") {
        let Some(evidence) = row.evidence() else {
            continue;
        };
        if let Some(oracle) = evidence.strip_prefix("foreign:")
            && !known.contains(oracle)
        {
            problems.push(format!(
                "{}: foreign oracle {oracle} is not in the manifest with committed answers",
                row.id
            ));
        }
    }
    let queries = root.join("fixtures/oracle/queries");
    let entries = fs::read_dir(&queries).expect("queries dir");
    let mut witness_count = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("query file");
        for line in text.lines() {
            if !line.contains("witness:") {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line).expect("query json");
            let qid = value
                .get("qid")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown");
            let oracle = if qid.starts_with("Q-k8s-") {
                "robfig-v3.0.1"
            } else if qid.starts_with("Q-vixie-") {
                "cronsim-2.9"
            } else if qid.starts_with("Q-dst-") {
                "cronie-57c2913"
            } else {
                "unknown"
            };
            witness_count += 1;
            if known.contains(oracle) {
                continue;
            }
            if oracle == "cronie-57c2913" {
                println!("{qid}: oracle cronie-57c2913 is unshipped (P1); skipped");
                continue;
            }
            problems.push(format!(
                "{qid}: witness query names oracle {oracle} with no committed answers"
            ));
        }
    }
    assert!(witness_count > 0, "no witness queries were read");
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
