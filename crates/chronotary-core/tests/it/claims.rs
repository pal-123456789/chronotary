//! Extra claim-bound tests: the lint fixture matrix, the Vixie DOM/DOW
//! differential, the robfig-vs-cronsim disagreement and the printed witnesses.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use chronotary_core::{Dialect, EvalCtx, Limits, ParseOptions, Runtime, next, parse, rules};
use jiff::Timestamp;

use crate::common::repo_root;

fn parse_expr(expr: &str, dialect: Dialect, runtime: Runtime) -> chronotary_core::Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone: None,
            limits: Limits::default(),
        },
    )
    .expect("expression parses")
}

fn first_next(expr: &str, dialect: Dialect, runtime: Runtime) -> String {
    let schedule = parse_expr(expr, dialect, runtime);
    let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default()).expect("ctx");
    next(
        &schedule,
        "2026-12-18T18:00:00Z".parse::<Timestamp>().expect("now"),
        &ctx,
    )
    .expect("next")
    .expect("an occurrence")
    .instant
    .to_string()
}

/// T-14-030: every registered rule has a firing fixture and a silence fixture.
#[test]
fn t_14_030_every_registered_rule_has_a_firing_fixture_and_silence_matrix() {
    let text = fs::read_to_string(repo_root().join("fixtures/edge/lint.toml")).expect("lint.toml");
    let value: toml::Value = toml::from_str(&text).expect("lint.toml parses");
    let cases = value
        .get("case")
        .and_then(toml::Value::as_array)
        .expect("lint rows");
    let mut firing: BTreeMap<String, usize> = BTreeMap::new();
    let mut silent: BTreeMap<String, usize> = BTreeMap::new();
    let mut row_sets: Vec<BTreeSet<String>> = Vec::new();
    for case in cases {
        let set: BTreeSet<String> = case
            .get("expect")
            .and_then(|e| e.get("rules"))
            .and_then(toml::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        for rule in &set {
            *firing.entry(rule.clone()).or_default() += 1;
        }
        row_sets.push(set);
    }
    for meta in rules() {
        let id = meta.id.to_owned();
        assert!(
            firing.get(&id).copied().unwrap_or(0) > 0,
            "rule {id} has no firing fixture"
        );
        let silent_rows = row_sets.iter().filter(|set| !set.contains(&id)).count();
        assert!(silent_rows > 0, "rule {id} has no silence fixture");
        *silent.entry(id).or_default() += silent_rows;
    }
}

fn answer_first(path: &str, qid: &str) -> Option<String> {
    let text = fs::read_to_string(repo_root().join(path)).expect("answer file");
    for line in text.lines() {
        if !line.contains(&format!("\"qid\":\"{qid}\"")) {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(line).expect("answer json");
        let result = value.get("result").and_then(serde_json::Value::as_array)?;
        return result
            .first()
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
    }
    None
}

fn answer_record(path: &str, qid: &str) -> serde_json::Value {
    let text = fs::read_to_string(repo_root().join(path)).expect("answer file");
    for line in text.lines().skip(1) {
        let value: serde_json::Value = serde_json::from_str(line).expect("answer json");
        if value.get("qid").and_then(serde_json::Value::as_str) == Some(qid) {
            return value;
        }
    }
    panic!("no answer for {qid} in {path}");
}

fn parse_code(expr: &str, dialect: Dialect, runtime: Runtime) -> String {
    let diagnostics = parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone: None,
            limits: Limits::default(),
        },
    )
    .expect_err("expression must be refused");
    diagnostics
        .0
        .first()
        .expect("a diagnostic")
        .code
        .as_str()
        .to_string()
}

/// T-03-062: the Vixie DOM/DOW meaning matches the committed cronsim/robfig answers.
#[test]
fn t_03_062_vixie_dom_dow_matches_cronsim_and_croniter() {
    let vixie = first_next("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie);
    let k8s = first_next("0 0 */2 * 1", Dialect::K8s, Runtime::K8s);
    assert_eq!(vixie, "2026-12-21T00:00:00Z");
    assert_eq!(k8s, "2026-12-19T00:00:00Z");
    assert_eq!(
        answer_first(
            "fixtures/oracle/answers/cronsim-2.9.jsonl",
            "Q-vixie-002999"
        )
        .as_deref(),
        Some("2026-12-21T00:00:00Z")
    );
    assert_eq!(
        answer_first(
            "fixtures/oracle/answers/robfig-v3.0.1.jsonl",
            "Q-k8s-002000"
        )
        .as_deref(),
        Some("2026-12-19T00:00:00Z")
    );
    assert!(
        parse_expr("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie)
            .source
            .contains("*/2")
    );
}

/// EC-ORX-001
/// T-17-001: robfig and cronsim disagree on `0 0 */2 * 1`; core matches each.
#[test]
fn t_17_001_robfig_and_cronsim_disagree_on_star_step_monday() {
    let robfig = answer_first(
        "fixtures/oracle/answers/robfig-v3.0.1.jsonl",
        "Q-k8s-002000",
    )
    .expect("robfig witness");
    let cronsim = answer_first(
        "fixtures/oracle/answers/cronsim-2.9.jsonl",
        "Q-vixie-002999",
    )
    .expect("cronsim witness");
    assert_ne!(robfig, cronsim);
    assert_eq!(
        first_next("0 0 */2 * 1", Dialect::K8s, Runtime::K8s),
        robfig
    );
    assert_eq!(
        first_next("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie),
        cronsim
    );
}

fn witness_queries() -> Vec<(String, Vec<String>)> {
    let root = repo_root();
    let mut out = Vec::new();
    for name in ["k8s", "vixie", "dst"] {
        let path = root.join(format!("fixtures/oracle/queries/{name}.jsonl"));
        let text = fs::read_to_string(&path).expect("query file");
        for line in text.lines() {
            if !line.contains("witness:") {
                continue;
            }
            let value: serde_json::Value = serde_json::from_str(line).expect("query json");
            let qid = value
                .get("qid")
                .and_then(serde_json::Value::as_str)
                .expect("qid")
                .to_owned();
            let tags: Vec<String> = value
                .get("tags")
                .and_then(serde_json::Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(serde_json::Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            out.push((qid, tags));
        }
    }
    out
}

/// T-17-037: the printed witnesses equal the committed foreign answers.
#[test]
fn t_17_037_printed_witnesses_equal_committed_foreign_answers() {
    let queries = witness_queries();
    assert_eq!(queries.len(), 7, "the seven witness queries of MOD-17 3.1");
    let mut checked = 0usize;
    for (qid, tags) in &queries {
        if qid.starts_with("Q-dst-") {
            println!("{qid}: cronie-sim is unshipped (P1); witness rows skipped");
            continue;
        }
        let (path, expected) = if qid.starts_with("Q-k8s-") {
            (
                "fixtures/oracle/answers/robfig-v3.0.1.jsonl",
                "2026-12-19T00:00:00Z",
            )
        } else if tags.iter().any(|tag| tag == "witness:vixie-first-monday") {
            (
                "fixtures/oracle/answers/cronsim-2.9.jsonl",
                "2027-01-04T09:00:00Z",
            )
        } else {
            (
                "fixtures/oracle/answers/cronsim-2.9.jsonl",
                "2026-12-21T00:00:00Z",
            )
        };
        let answer = answer_first(path, qid).unwrap_or_else(|| panic!("{qid} answer"));
        assert_eq!(answer, expected, "{qid}");
        checked += 1;
    }
    assert_eq!(checked, 3, "three P0 witness queries must be checked");
    assert_eq!(
        first_next("0 0 */2 * 1", Dialect::K8s, Runtime::K8s),
        "2026-12-19T00:00:00Z"
    );
    assert_eq!(
        first_next("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie),
        "2026-12-21T00:00:00Z"
    );
}

const CRON_PARSER_ANSWERS: &str = "fixtures/oracle/answers/cron-parser-5.10.7.jsonl";
const CRONER_ANSWERS: &str = "fixtures/oracle/answers/croner-11.0.1.jsonl";

/// DIV-NODE-01: Node libraries accept DOW 7 and star-step forms that strict POSIX refuses.
#[test]
fn node_oracles_accept_vixie_syntax_beyond_posix() {
    for file in [CRON_PARSER_ANSWERS, CRONER_ANSWERS] {
        let answer = answer_record(file, "Q-vixie-000002");
        assert_eq!(answer["status"].as_str(), Some("ok"), "{file} DOW 7");
    }
    assert_eq!(
        parse_code("0 0 * * 7", Dialect::Posix, Runtime::Posix),
        "E021"
    );
    let parser = answer_record(CRON_PARSER_ANSWERS, "Q-vixie-000004");
    assert_eq!(
        parser["status"].as_str(),
        Some("ok"),
        "cron-parser accepts N/step"
    );
    let croner = answer_record(CRONER_ANSWERS, "Q-vixie-000004");
    assert_eq!(
        croner["status"].as_str(),
        Some("parse_error"),
        "croner refuses numeric-prefix steps by default (EC-STEP-03)"
    );
    assert_eq!(
        parse_code("5/15 * * * *", Dialect::Posix, Runtime::Posix),
        "E021"
    );
}

/// DIV-CRONPARSER-01: cron-parser refuses duplicate list values while POSIX accepts them.
#[test]
fn cron_parser_refuses_duplicate_values_while_posix_accepts() {
    let expr = "11-38 5 17-18,17 * *";
    let parser = answer_record(CRON_PARSER_ANSWERS, "Q-accept-000137");
    assert_eq!(parser["status"].as_str(), Some("parse_error"));
    assert!(
        parser["err"]
            .as_str()
            .is_some_and(|err| err.contains("duplicate values")),
        "{}",
        parser["err"]
    );
    parse_expr(expr, Dialect::Posix, Runtime::Posix);
    let croner = answer_record(CRONER_ANSWERS, "Q-accept-000137");
    assert_eq!(croner["status"].as_str(), Some("ok"));
}

/// DIV-CRONPARSER-02: cron-parser refuses an impossible day-of-month at parse time.
#[test]
fn cron_parser_refuses_impossible_day_of_month_at_parse_time() {
    let parser = answer_record(CRON_PARSER_ANSWERS, "Q-rare-000003");
    assert_eq!(parser["status"].as_str(), Some("parse_error"));
    assert!(
        parser["err"]
            .as_str()
            .is_some_and(|err| err.contains("Invalid explicit day of month")),
        "{}",
        parser["err"]
    );
    parse_expr("0 0 31 2 *", Dialect::Posix, Runtime::Posix);
    let croner = answer_record(CRONER_ANSWERS, "Q-rare-000003");
    assert_eq!(croner["status"].as_str(), Some("no_result"));
}

/// DIV-NODE-02: both Node libraries accept NBSP where core POSIX refuses E004.
#[test]
fn node_oracles_accept_nbsp_where_posix_refuses_e004() {
    let expr = "0\u{00a0}0 * * *";
    for (oracle, file) in [
        ("cron-parser-5.10.7", CRON_PARSER_ANSWERS),
        ("croner-11.0.1", CRONER_ANSWERS),
    ] {
        let answer = answer_record(file, "Q-accept-000015");
        assert_eq!(answer["oracle"].as_str(), Some(oracle));
        assert_eq!(answer["status"].as_str(), Some("ok"), "{oracle}");
    }
    assert_eq!(parse_code(expr, Dialect::Posix, Runtime::Posix), "E004");
}

/// DIV-DOMDOW-02: croner's exact-star DOW text is OR while core POSIX is AND.
#[test]
fn croner_exact_star_dow_text_is_or_while_posix_is_and() {
    let croner = answer_record(CRONER_ANSWERS, "Q-vixie-000006");
    assert_eq!(croner["status"].as_str(), Some("ok"));
    let result = croner["result"].as_array().expect("result");
    assert_eq!(
        result.first().and_then(serde_json::Value::as_str),
        Some("2026-12-19T00:00:00Z")
    );
    let parser = answer_record(CRON_PARSER_ANSWERS, "Q-vixie-000006");
    assert_eq!(parser["status"].as_str(), Some("parse_error"));
    assert_eq!(
        first_next("0 0 1 * *,1", Dialect::Posix, Runtime::Posix),
        "2027-01-01T00:00:00Z"
    );
}

/// DIV-DST-01 and DIV-DST-02: committed Node answers record the two gap models.
#[test]
fn node_gap_answers_record_div_dst_01_and_div_dst_02() {
    let first = |file: &str| -> Vec<String> {
        let answer = answer_record(file, "Q-dst-004105");
        answer["result"]
            .as_array()
            .expect("result")
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        first(CRON_PARSER_ANSWERS),
        vec![
            "2027-03-13T07:30:00Z",
            "2027-03-14T07:30:00Z",
            "2027-03-15T06:30:00Z"
        ]
    );
    assert_eq!(
        first(CRONER_ANSWERS),
        vec![
            "2027-03-13T07:30:00Z",
            "2027-03-14T07:00:00Z",
            "2027-03-15T06:30:00Z"
        ]
    );
}

/// T-06-050 / EC-XRT-001 / EC-DEC-025: AWS Scheduler fires the second fall-back
/// instance while systemd fires the first, so the two schedules are not equal.
#[test]
fn t_06_050_aws_and_systemd_disagree_at_fall_back() {
    let zone = chronotary_core::ZoneSpec::Iana("America/New_York".to_string());
    let aws = parse(
        "cron(30 1 * * ? *)",
        &ParseOptions {
            dialect: Dialect::Aws,
            runtime: Some(Runtime::EventbridgeScheduler),
            zone: Some(zone.clone()),
            limits: Limits::default(),
        },
    )
    .expect("AWS schedule");
    let systemd = parse(
        "*-*-* 01:30",
        &ParseOptions {
            dialect: Dialect::Systemd,
            runtime: Some(Runtime::Systemd),
            zone: Some(zone),
            limits: Limits::default(),
        },
    )
    .expect("systemd schedule");
    let ctx = chronotary_core::DecideCtx {
        from: "2026-12-18T18:00:00Z".parse::<Timestamp>().expect("now"),
        certifier: Some(&crate::common::CERTIFIER),
        limits: Limits::default(),
        policies: chronotary_core::Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let verdict = chronotary_core::decide_eq(&aws, &systemd, &ctx).expect("eq");
    assert!(!verdict.equal);
    let witness = verdict.witness.expect("certified witness");
    assert_eq!(witness.instant.to_string(), "2027-11-07T05:30:00Z");
}
