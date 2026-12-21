//! `cargo xtask facts --site <dir>`: write `facts.json` from the docs-check collectors.

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::check_deps::{display_path, repo_root};
use crate::cov_gate::{self, CoverageFact};
use crate::docs_check::{self, OracleFact};

const USAGE: &str = "usage: cargo xtask facts --site <dir>";
const SCHEMA: &str = "chronotary/facts/v1";
const MARKER_OPEN: &str = "<!--V:";
const MARKER_CLOSE: &str = "<!--/V-->";

#[derive(Debug, Deserialize)]
struct BuildJson {
    schema: String,
    commit: String,
    run_url: String,
    tzdata: String,
    wasm_sha256: String,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct MutationFact {
    score: Option<String>,
    as_of: Option<String>,
}

#[derive(Debug, Serialize)]
struct FactsJson {
    schema: &'static str,
    commit: String,
    run_url: String,
    tzdata: String,
    tests: usize,
    edge_cases: usize,
    evidence_profile: String,
    meta_test: String,
    oracles: Vec<OracleFact>,
    unruled: usize,
    small_scope: String,
    audit_selftest: String,
    mutation: MutationFact,
    wasm_sha256: String,
    coverage: CoverageFact,
}

/// Writes `facts.json` into the site directory and returns 0, 1 or 64.
pub fn run(args: &[String]) -> ExitCode {
    let site = match parse_args(args) {
        Ok(site) => site,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(64);
        }
    };
    let root = repo_root();
    let site_dir = if site.is_absolute() {
        site
    } else {
        root.join(site)
    };
    match write_facts(&root, &site_dir) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xtask facts: FAILED: {error:#}");
            ExitCode::from(1)
        }
    }
}

fn parse_args(args: &[String]) -> Result<PathBuf, String> {
    let mut site = PathBuf::from("out/site");
    let mut positional = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--site" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(format!("missing value for --site\n{USAGE}"));
                };
                site = PathBuf::from(value);
                index += 2;
            }
            other if !other.starts_with('-') && !positional => {
                site = PathBuf::from(other);
                positional = true;
                index += 1;
            }
            other => return Err(format!("unknown argument `{other}`\n{USAGE}")),
        }
    }
    Ok(site)
}

fn write_facts(root: &Path, site: &Path) -> Result<()> {
    let build_path = site.join("build.json");
    let text = fs::read_to_string(&build_path)
        .with_context(|| format!("read {}", display_path(root, &build_path)))?;
    let build: BuildJson = serde_json::from_str(&text).context("parse build.json")?;
    if build.schema != "chronotary/build/v1" {
        bail!(
            "build.json schema is {:?}, expected chronotary/build/v1",
            build.schema
        );
    }
    let collected =
        docs_check::collect_all(root).map_err(|problems| anyhow!("{}", problems.join("\n")))?;
    let coverage = cov_gate::coverage_fact(root).map_err(|message| anyhow!(message))?;
    let facts = build_facts(&build, &collected, &coverage)?;
    let readme = fs::read_to_string(root.join("README.md")).context("read README.md")?;
    check_markers(&readme, &facts)?;
    let output = serde_json::to_string(&facts).context("encode facts.json")?;
    fs::write(site.join("facts.json"), format!("{output}\n")).context("write facts.json")?;
    println!(
        "xtask facts: OK (tests {}, edge cases {}, {} oracles, unruled {}; {})",
        facts.tests,
        facts.edge_cases,
        facts.oracles.len(),
        facts.unruled,
        display_path(root, site)
    );
    Ok(())
}

fn build_facts(
    build: &BuildJson,
    collected: &docs_check::Collected,
    coverage: &CoverageFact,
) -> Result<FactsJson> {
    Ok(FactsJson {
        schema: SCHEMA,
        commit: build.commit.clone(),
        run_url: build.run_url.clone(),
        tzdata: build.tzdata.clone(),
        tests: parse_count(&collected.values, "test_count")?,
        edge_cases: parse_count(&collected.values, "ec_count")?,
        evidence_profile: collected
            .values
            .get("evidence_profile")
            .cloned()
            .context("docs-check produced no evidence_profile")?,
        meta_test: "unavailable".to_string(),
        oracles: collected.oracles.clone(),
        unruled: collected.unruled,
        small_scope: "unavailable".to_string(),
        audit_selftest: "unavailable".to_string(),
        mutation: MutationFact {
            score: None,
            as_of: None,
        },
        wasm_sha256: build.wasm_sha256.clone(),
        coverage: coverage.clone(),
    })
}

fn parse_count(values: &BTreeMap<String, String>, name: &str) -> Result<usize> {
    let value = values
        .get(name)
        .with_context(|| format!("docs-check produced no {name}"))?;
    value
        .parse::<usize>()
        .with_context(|| format!("{name} is not a count: {value:?}"))
}

fn read_markers(text: &str) -> BTreeMap<String, String> {
    let mut markers = BTreeMap::new();
    let mut rest = text;
    while let Some(open) = rest.find(MARKER_OPEN) {
        let after = &rest[open + MARKER_OPEN.len()..];
        let Some(name_end) = after.find("-->") else {
            break;
        };
        let name = &after[..name_end];
        let value_part = &after[name_end + 3..];
        let Some(close) = value_part.find(MARKER_CLOSE) else {
            break;
        };
        markers.insert(name.to_string(), value_part[..close].to_string());
        rest = &value_part[close + MARKER_CLOSE.len()..];
    }
    markers
}

fn check_markers(text: &str, facts: &FactsJson) -> Result<()> {
    let markers = read_markers(text);
    let oracle_agree: usize = facts.oracles.iter().map(|oracle| oracle.agree).sum();
    let oracle_lines: usize = facts.oracles.iter().map(|oracle| oracle.queries).sum();
    let expected = [
        ("test_count", facts.tests.to_string()),
        ("ec_count", facts.edge_cases.to_string()),
        ("evidence_profile", facts.evidence_profile.clone()),
        ("oracle_count", facts.oracles.len().to_string()),
        ("oracle_agree", oracle_agree.to_string()),
        ("oracle_lines", oracle_lines.to_string()),
        ("agree_unruled", facts.unruled.to_string()),
    ];
    for (name, value) in expected {
        match markers.get(name) {
            Some(actual) if *actual == value => {}
            Some(actual) => bail!("README marker {name} is {actual}, facts.json says {value}"),
            None => bail!("README lacks marker {name}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        BuildJson, FactsJson, MutationFact, build_facts, check_markers, parse_args, read_markers,
    };
    use crate::cov_gate::CoverageFact;
    use crate::docs_check::{Collected, OracleFact};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn sample_facts() -> FactsJson {
        FactsJson {
            schema: "chronotary/facts/v1",
            commit: "0123456789abcdef".to_string(),
            run_url: String::new(),
            tzdata: "2026f".to_string(),
            tests: 7,
            edge_cases: 3,
            evidence_profile: "hand=3, oracle=0, foreign=0, iana=0, spec=0, property=0".to_string(),
            meta_test: "unavailable".to_string(),
            oracles: vec![OracleFact {
                name: "robfig/cron v3.0.1".to_string(),
                version: "v3.0.1".to_string(),
                queries: 2,
                agree: 2,
                ruled: 0,
            }],
            unruled: 0,
            small_scope: "unavailable".to_string(),
            audit_selftest: "unavailable".to_string(),
            mutation: MutationFact {
                score: None,
                as_of: None,
            },
            wasm_sha256: "abcdef".to_string(),
            coverage: CoverageFact {
                core_bp: 9_400,
                oracle_bp: 9_200,
                commit: "0123456789abcdef".to_string(),
                exclusions: 0,
            },
        }
    }

    fn sample_markers() -> String {
        "<!--V:test_count-->7<!--/V--> <!--V:ec_count-->3<!--/V--> \
         <!--V:evidence_profile-->hand=3, oracle=0, foreign=0, iana=0, spec=0, property=0<!--/V--> \
         <!--V:oracle_count-->1<!--/V--> <!--V:oracle_agree-->2<!--/V--> \
         <!--V:oracle_lines-->2<!--/V--> <!--V:agree_unruled-->0<!--/V-->"
            .to_string()
    }

    /// EC-DOC-010: a facts number must equal the README marker in the same tree.
    #[test]
    fn t_20_016_facts_values_equal_readme_markers() {
        let facts = sample_facts();
        assert!(check_markers(&sample_markers(), &facts).is_ok());
        let stale = sample_markers().replace(
            "<!--V:test_count-->7<!--/V-->",
            "<!--V:test_count-->8<!--/V-->",
        );
        let error = check_markers(&stale, &facts).expect_err("a stale marker must fail");
        assert!(error.to_string().contains("test_count"));
        let missing = sample_markers().replace("<!--V:ec_count-->3<!--/V-->", "");
        let error = check_markers(&missing, &facts).expect_err("a missing marker must fail");
        assert!(error.to_string().contains("ec_count"));
    }

    /// The facts document keeps the v1 schema and the field order of the contract.
    #[test]
    fn facts_json_keeps_the_v1_schema_and_field_order() {
        let facts = sample_facts();
        let text = serde_json::to_string(&facts).expect("facts serialize");
        let schema = text
            .find("\"schema\":\"chronotary/facts/v1\"")
            .expect("schema");
        let commit = text.find("\"commit\"").expect("commit");
        let wasm = text.find("\"wasm_sha256\"").expect("wasm_sha256");
        let coverage = text.find("\"coverage\"").expect("coverage");
        assert!(schema < commit);
        assert!(commit < wasm);
        assert!(
            wasm < coverage,
            "coverage must be appended after wasm_sha256"
        );
        assert!(text.contains("\"mutation\":{\"score\":null,\"as_of\":null}"));
        assert!(text.contains("\"meta_test\":\"unavailable\""));
        assert!(text.contains(
            "\"coverage\":{\"core_bp\":9400,\"oracle_bp\":9200,\"commit\":\"0123456789abcdef\"}"
        ));
    }

    /// Facts are built from the measured collectors, not from typed numbers.
    #[test]
    fn facts_are_built_from_the_collected_values() {
        let build = BuildJson {
            schema: "chronotary/build/v1".to_string(),
            commit: "cafe".to_string(),
            run_url: "https://example.invalid/run".to_string(),
            tzdata: "2026f".to_string(),
            wasm_sha256: "1234".to_string(),
        };
        let collected = Collected {
            values: BTreeMap::from([
                ("test_count".to_string(), "11".to_string()),
                ("ec_count".to_string(), "5".to_string()),
                (
                    "evidence_profile".to_string(),
                    "hand=5, oracle=0, foreign=0, iana=0, spec=0, property=0".to_string(),
                ),
            ]),
            oracles: vec![OracleFact {
                name: "Quartz 2.5.2".to_string(),
                version: "2.5.2".to_string(),
                queries: 4,
                agree: 3,
                ruled: 1,
            }],
            unruled: 0,
        };
        let coverage = CoverageFact {
            core_bp: 9_300,
            oracle_bp: 9_100,
            commit: "cafe".to_string(),
            exclusions: 1,
        };
        let facts = build_facts(&build, &collected, &coverage).expect("facts build");
        assert_eq!(facts.tests, 11);
        assert_eq!(facts.edge_cases, 5);
        assert_eq!(facts.commit, "cafe");
        assert_eq!(facts.oracles[0].queries, 4);
        assert_eq!(facts.unruled, 0);
    }

    /// The facts command accepts `--site DIR` and a positional site directory.
    #[test]
    fn facts_arguments_accept_site_flag_and_positional_directory() {
        assert_eq!(
            parse_args(&["--site".to_string(), "out/site".to_string()]),
            Ok(PathBuf::from("out/site"))
        );
        assert_eq!(
            parse_args(&["out/site".to_string()]),
            Ok(PathBuf::from("out/site"))
        );
        assert!(parse_args(&[]).is_ok());
        assert!(parse_args(&["--site".to_string()]).is_err());
        assert!(parse_args(&["--nope".to_string()]).is_err());
    }

    /// Markers are read only between the opening and closing tags.
    #[test]
    fn marker_reader_keeps_the_inner_value() {
        let markers = read_markers("a <!--V:test_count-->9<!--/V--> b");
        assert_eq!(markers.get("test_count").map(String::as_str), Some("9"));
    }
}
