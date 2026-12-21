//! OD-02 corpus tests: the committed rows, the validator, extraction, stats.

#![allow(dead_code)]

#[path = "../src/corpus/mod.rs"]
mod corpus;

use corpus::collect::{CorpusKind, file_to_rows};
use corpus::privacy::{self, Row};
use corpus::stats;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask has a parent")
        .to_path_buf()
}

fn sha() -> String {
    "0123456789abcdef0123456789abcdef01234567".to_string()
}

fn row(id: &str, kind: &str, expr: &str, repo: &str, line: u32) -> Row {
    Row {
        id: id.to_string(),
        kind: kind.to_string(),
        expr: expr.to_string(),
        zone: None,
        zone_source: "assumed".to_string(),
        source: format!(
            "https://github.com/{repo}/blob/{}/workflow.yml#L{line}",
            sha()
        ),
        blob_sha: sha(),
        copies: 1,
        license: "MIT".to_string(),
        collected: "2026-12-20".to_string(),
    }
}

fn temp_root(name: &str) -> PathBuf {
    let path =
        std::env::temp_dir().join(format!("chronotary-corpus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(path.join("fixtures/corpus")).expect("create temp root");
    path
}

fn write_manifest(root: &Path) {
    let manifest = serde_json::json!({
        "schema": "chronotary/corpus-manifest/v1",
        "collected": "2026-12-20",
        "gh_version": "gh version test",
        "queries": [],
        "counters": {
            "search_hits": 12,
            "candidates": 12,
            "fetched": 12,
            "dropped_unlicensed": 0,
            "truncated": 0,
            "binary": 0,
            "non_utf8": 0,
            "templated": 0,
            "yaml_errors": 0,
            "gha_yaml_errors": 0,
            "rejected_by_validator": 0,
            "invalid_zones": 0,
            "rate_limit_waits": 0,
            "stored_rows": 12
        },
        "targets": {},
        "rows": 12
    });
    std::fs::write(
        root.join("fixtures/corpus/manifest.json"),
        serde_json::to_string_pretty(&manifest).expect("manifest"),
    )
    .expect("write manifest");
}

/// T1: every committed row passes the validator and the ids are unique and
/// ascending, so a hand edit cannot introduce a duplicate or private field.
#[test]
fn t1_committed_rows_are_valid_and_ids_are_unique_and_ascending() {
    let root = repo_root();
    let total = privacy::verify_dir(&root.join("fixtures/corpus")).expect("committed rows verify");
    let manifest =
        std::fs::read_to_string(root.join("fixtures/corpus/manifest.json")).expect("manifest");
    let value: serde_json::Value = serde_json::from_str(&manifest).expect("manifest json");
    assert_eq!(
        value.get("rows").and_then(serde_json::Value::as_u64),
        Some(u64::try_from(total).expect("row count")),
        "manifest rows must equal the committed row count"
    );
}

/// T2: the validator rejects the nine bad rows and accepts the four good ones.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the nine bad and four good rows are spelled out"
)]
fn t2_privacy_validator_rejects_nine_bad_rows_and_accepts_four_good_rows() {
    let base = row(
        "CORP-GHA-000001",
        "gha-workflow",
        "30 2 * * *",
        "acme/app",
        7,
    );
    let good = |expr: &str, kind: &str, zone: Option<&str>, zone_source: &str| {
        let mut candidate = base.clone();
        candidate.id = if kind == "crontab" {
            "CORP-CRON-000001".to_string()
        } else {
            "CORP-GHA-000001".to_string()
        };
        candidate.kind = kind.to_string();
        candidate.expr = expr.to_string();
        candidate.zone = zone.map(str::to_string);
        candidate.zone_source = zone_source.to_string();
        candidate
    };
    let mut bad = Vec::new();
    let mut extra = serde_json::to_string(&base).expect("base");
    extra.pop();
    extra.push_str(",\"extra\":1}");
    bad.push(extra);
    bad.push(
        serde_json::to_string(&good("bob@x 0 * * *", "gha-workflow", None, "assumed")).expect("1"),
    );
    bad.push(
        serde_json::to_string(&good(
            "0 5 * * * https://x",
            "gha-workflow",
            None,
            "assumed",
        ))
        .expect("2"),
    );
    let mut bad_url = base.clone();
    bad_url.source =
        "https://github.com/acme/app/blob/main/.github/workflows/nightly.yml#L7".to_string();
    bad.push(serde_json::to_string(&bad_url).expect("3"));
    bad.push(
        serde_json::to_string(&good(
            "30 2 * * *",
            "gha-workflow",
            Some("Europe/Berlin x"),
            "timezone",
        ))
        .expect("4"),
    );
    let long = format!("0 {}", "1".repeat(255));
    bad.push(serde_json::to_string(&good(&long, "gha-workflow", None, "assumed")).expect("5"));
    bad.push(
        serde_json::to_string(&good("30 2 * * *", "systemd-timer", None, "assumed")).expect("6"),
    );
    bad.push(
        serde_json::to_string(&good("30 2 * * * café", "gha-workflow", None, "assumed"))
            .expect("7"),
    );
    bad.push(serde_json::to_string(&good("@foo", "gha-workflow", None, "assumed")).expect("8"));
    for (index, line) in bad.iter().enumerate() {
        assert!(
            privacy::validate_row(line).is_err(),
            "bad row {index} was accepted: {line}"
        );
    }
    let good_rows = [
        good("@daily", "gha-workflow", None, "assumed"),
        good("@every 1h30m", "gha-workflow", None, "assumed"),
        good("+5 * * * *", "gha-workflow", None, "assumed"),
        good(
            "CRON_TZ=Europe/Berlin 0 2 * * *",
            "crontab",
            Some("Europe/Berlin"),
            "CRON_TZ",
        ),
    ];
    for (index, row) in good_rows.iter().enumerate() {
        let line = serde_json::to_string(row).expect("good row");
        assert!(
            privacy::validate_row(&line).is_ok(),
            "good row {index} was rejected: {line}"
        );
    }
}

/// T3: no committed corpus file contains the extractor fixtures' sentinels, so
/// a command, address or password can never reach the repository.
#[test]
fn t3_no_committed_corpus_file_contains_a_sentinel() {
    let directory = repo_root().join("fixtures/corpus");
    let mut files = Vec::new();
    for entry in std::fs::read_dir(&directory).expect("read corpus dir") {
        let path = entry.expect("entry").path();
        if path.is_file() {
            files.push(path);
        }
    }
    assert!(!files.is_empty());
    let sentinels = ["s3cret", "ops@example.org", "/usr/local/bin", "curl -u"];
    for path in files {
        let text = std::fs::read_to_string(&path).expect("read corpus file");
        for sentinel in sentinels {
            assert!(
                !text.contains(sentinel),
                "{} contains the sentinel {sentinel}",
                path.display()
            );
        }
    }
}

/// T4: the file-to-rows function produces exactly the E1-E5 and E11 rows.
#[test]
fn t4_file_to_rows_matches_the_six_edge_case_files() {
    let e1 = file_to_rows(
        CorpusKind::Gha,
        ".github/workflows/bad.yml",
        b"name: bad\non:\n  schedule:\n    - cron: * * * * *\n",
    );
    assert_eq!(e1.rows.len(), 0);
    assert_eq!(e1.yaml_errors, 1);
    assert_eq!(e1.gha_yaml_errors, 1);

    let e2 = file_to_rows(
        CorpusKind::Gha,
        ".github/workflows/quartz.yml",
        b"on:\n  schedule:\n    - cron: '0 0 12 * * ?'\n",
    );
    assert_eq!(e2.rows.len(), 1);
    assert_eq!(e2.rows[0].expr, "0 0 12 * * ?");
    assert_eq!(e2.rows[0].kind, "gha-workflow");

    let e3 = file_to_rows(
        CorpusKind::K8s,
        "templated.yaml",
        b"apiVersion: batch/v1\nkind: CronJob\nspec:\n  schedule: {{ .Values.schedule }}\n  timeZone: UTC\n",
    );
    assert_eq!(e3.rows.len(), 0);
    assert_eq!(e3.templated, 1);

    let e4 = file_to_rows(
        CorpusKind::Crontab,
        "crontab",
        b"0 5 * * * curl -u bob:s3cret https://x.example/\n",
    );
    assert_eq!(e4.rows.len(), 1);
    assert_eq!(e4.rows[0].expr, "0 5 * * *");
    assert!(
        !serde_json::to_string(&e4.rows[0])
            .expect("row json")
            .contains("s3cret")
    );

    let e5 = file_to_rows(
        CorpusKind::Crontab,
        "crontab",
        b"MAILTO=ops@example.org\nCRON_TZ=Europe/Berlin\n30 2 * * * /b\n",
    );
    assert_eq!(e5.rows.len(), 1);
    assert_eq!(e5.rows[0].zone.as_deref(), Some("Europe/Berlin"));
    assert_eq!(e5.rows[0].zone_source, "CRON_TZ");
    assert!(
        !serde_json::to_string(&e5.rows[0])
            .expect("row json")
            .contains('@')
    );

    let e11 = file_to_rows(
        CorpusKind::K8s,
        "local.yaml",
        b"apiVersion: batch/v1\nkind: CronJob\nmetadata:\n  name: x\nspec:\n  schedule: \"0 2 * * *\"\n  timeZone: Local\n",
    );
    assert_eq!(e11.rows.len(), 1);
    assert_eq!(e11.rows[0].zone.as_deref(), Some("Local"));
    assert_eq!(e11.rows[0].zone_source, "timeZone");
    assert!(e11.invalid_zones >= 1);
}

/// T5: stats on a 12-row hand-written mini corpus, plus the E13 rounding.
///
/// Derivation: the 12 GitHub rows are two expressions in two repositories each:
/// repo A and repo B contain `0 9 * * *` (five rows each), repo C and repo D
/// contain `15 9 * * *` (one row each). After deduplication there are four
/// (repository, expression) pairs; CP008 (minute 0) hits the two `0 9` pairs, so
/// the share is 1000*2/4 = 500 per mille. Both expressions occur in two
/// repositories, so the `repos >= 3` rule leaves `top_expressions` empty (E15).
/// E13's half-up rule is checked directly: 1/3 -> 333 and 2/3 -> 667.
#[test]
#[expect(
    clippy::too_many_lines,
    reason = "the twelve hand-written rows are spelled out"
)]
fn t_02_005_stats_on_twelve_rows_match_hand_count() {
    let root = temp_root("stats");
    write_manifest(&root);
    let mut rows = Vec::new();
    let sources = ["a/one", "b/two", "c/three", "d/four"];
    for index in 0..5 {
        rows.push(row(
            &format!("CORP-GHA-{:06}", rows.len() + 1),
            "gha-workflow",
            "0 9 * * *",
            sources[0],
            index + 1,
        ));
    }
    for index in 0..5 {
        rows.push(row(
            &format!("CORP-GHA-{:06}", rows.len() + 1),
            "gha-workflow",
            "0 9 * * *",
            sources[1],
            index + 1,
        ));
    }
    rows.push(row(
        "CORP-GHA-000011",
        "gha-workflow",
        "15 9 * * *",
        sources[2],
        1,
    ));
    rows.push(row(
        "CORP-GHA-000012",
        "gha-workflow",
        "15 9 * * *",
        sources[3],
        1,
    ));
    let mut text = String::new();
    for row in &rows {
        text.push_str(&serde_json::to_string(row).expect("row"));
        text.push('\n');
    }
    std::fs::write(root.join("fixtures/corpus/gha.jsonl"), text).expect("write gha");
    let value = stats::compute(&root, stats::DEFAULT_NOW).expect("compute");
    assert_eq!(
        value.get("rows").and_then(serde_json::Value::as_u64),
        Some(12)
    );
    assert_eq!(
        value
            .pointer("/by_kind/gha_workflow")
            .and_then(serde_json::Value::as_u64),
        Some(12)
    );
    assert_eq!(
        value
            .pointer("/lints/CP008/n")
            .and_then(serde_json::Value::as_u64),
        Some(2)
    );
    assert_eq!(
        value
            .pointer("/lints/CP008/per_mille")
            .and_then(serde_json::Value::as_u64),
        Some(500)
    );
    assert_eq!(
        value
            .get("top_expressions")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(0)
    );
    assert_eq!(stats::per_mille(1, 3), 333);
    assert_eq!(stats::per_mille(2, 3), 667);
    let _ = std::fs::remove_dir_all(&root);
}

/// T6: E14 determinism; two in-process runs serialize to identical bytes.
#[test]
fn t6_stats_is_byte_identical_on_a_second_run() {
    let root = temp_root("determinism");
    write_manifest(&root);
    let line = serde_json::to_string(&row(
        "CORP-GHA-000001",
        "gha-workflow",
        "0 9 * * *",
        "a/one",
        1,
    ))
    .expect("row");
    std::fs::write(root.join("fixtures/corpus/gha.jsonl"), format!("{line}\n")).expect("write");
    let first = stats::compute(&root, stats::DEFAULT_NOW).expect("first");
    let second = stats::compute(&root, stats::DEFAULT_NOW).expect("second");
    assert_eq!(
        serde_json::to_string_pretty(&first).expect("first json"),
        serde_json::to_string_pretty(&second).expect("second json")
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// T7: recorded `gh` headers drive the wait decision and a full shard splits.
#[test]
fn t7_recorded_gh_responses_drive_wait_and_shard_logic() {
    let primary = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gh_search_429_retry_after.http"),
    )
    .expect("primary fixture");
    let response = corpus::gh::parse_response(&primary).expect("parse 429");
    assert_eq!(response.status, 429);
    assert_eq!(response.headers.wait_seconds(1_000), Some(60));

    let secondary = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gh_search_200_reset.http"),
    )
    .expect("secondary fixture");
    let response = corpus::gh::parse_response(&secondary).expect("parse 200");
    assert_eq!(response.status, 200);
    assert_eq!(response.headers.wait_seconds(40), Some(60));

    assert_eq!(corpus::gh::split_shard(0, 9, 1_000), Some([(0, 4), (5, 9)]));
    assert_eq!(corpus::gh::split_shard(0, 9, 999), None);
    assert_eq!(corpus::gh::split_shard(7, 7, 4_000), None);
}

/// T8: every corpus marker equals the value in `corpus.json`, and the page
/// contains no URL.
#[test]
fn t_02_008_docs_corpus_markers_match_corpus_json() {
    let root = repo_root();
    let values = stats::marker_values(&root).expect("marker values");
    let page = std::fs::read_to_string(root.join("docs/CORPUS.md")).expect("docs/CORPUS.md");
    assert!(
        !page.contains("github.com/"),
        "the study must contain no URL"
    );
    let markers = markers_in(&page);
    for (name, value) in &markers {
        if let Some(name) = name.strip_prefix("corpus_") {
            let expected = values
                .get(&format!("corpus_{name}"))
                .unwrap_or_else(|| panic!("no value for marker {name}"));
            assert_eq!(value, expected, "marker {name} is stale");
        }
    }
    assert!(markers.contains_key("corpus_rows"));
    assert!(markers.contains_key("corpus_lints_table"));
}

fn markers_in(text: &str) -> BTreeMap<String, String> {
    let mut markers = BTreeMap::new();
    let mut rest = text;
    while let Some(open) = rest.find("<!--V:") {
        let after = &rest[open + 6..];
        let Some(name_end) = after.find("-->") else {
            break;
        };
        let name = &after[..name_end];
        let value_part = &after[name_end + 3..];
        let Some(close) = value_part.find("<!--/V-->") else {
            break;
        };
        markers.insert(name.to_string(), value_part[..close].to_string());
        rest = &value_part[close + 9..];
    }
    markers
}

use std::collections::BTreeMap;
