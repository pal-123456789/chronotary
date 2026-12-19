//! Lint fixtures, the cross-rule silence matrix and the registry checks.

use std::collections::BTreeSet;
use std::fs;

use chronotary_core::{
    Dialect, Limits, LintFinding, ParseOptions, Runtime, SourceKind, SourceMeta, ZoneSpec, lint,
    parse, rules,
};
use jiff::Timestamp;
use proptest::prelude::*;

use crate::fixture_evidence::{FixtureRow, parse_rows};

const FILE: &str = "fixtures/edge/lint.toml";
const DEMO: &str = "2026-12-18T18:00:00Z";

fn load_lint_rows() -> Vec<FixtureRow> {
    let path = crate::oracle_fixtures::repo_root().join(FILE);
    let text = fs::read_to_string(&path).expect("lint.toml reads");
    parse_rows(FILE, &text).expect("lint.toml parses")
}

fn dialect_of(text: &str) -> Dialect {
    match text {
        "vixie" => Dialect::Vixie,
        "posix" => Dialect::Posix,
        "gha" => Dialect::Gha,
        "k8s" => Dialect::K8s,
        "quartz" => Dialect::Quartz,
        "aws" => Dialect::Aws,
        "spring" => Dialect::Spring,
        "systemd" => Dialect::Systemd,
        other => panic!("unknown dialect {other}"),
    }
}

fn runtime_of(text: &str) -> Runtime {
    match text {
        "cronie" => Runtime::Cronie,
        "debian" => Runtime::Debian,
        "vixie4" => Runtime::Vixie4,
        "posix" => Runtime::Posix,
        "gha" => Runtime::Gha,
        "robfig" => Runtime::Robfig,
        "k8s" => Runtime::K8s,
        "quartz" => Runtime::Quartz,
        "eventbridge-rule" => Runtime::EventbridgeRule,
        "eventbridge-scheduler" => Runtime::EventbridgeScheduler,
        "spring" => Runtime::Spring,
        "systemd" => Runtime::Systemd,
        other => panic!("unknown runtime {other}"),
    }
}

fn kind_of(text: &str) -> SourceKind {
    match text {
        "expression" => SourceKind::Expression,
        "crontab" => SourceKind::Crontab,
        "cron-d" => SourceKind::CronD,
        "gha-workflow" => SourceKind::GhaWorkflow,
        "k8s-cron-job" => SourceKind::K8sCronJob,
        "terraform" => SourceKind::Terraform,
        "sam" => SourceKind::Sam,
        "serverless" => SourceKind::Serverless,
        "timer" => SourceKind::Timer,
        other => panic!("unknown source kind {other}"),
    }
}

fn meta_of(row: &FixtureRow) -> SourceMeta {
    let mut meta = SourceMeta::default();
    let Some(value) = row.value.get("meta") else {
        return meta;
    };
    if let Some(kind) = value.get("kind").and_then(toml::Value::as_str) {
        meta.kind = kind_of(kind);
    }
    if let Some(zone) = value.get("k8s_time_zone").and_then(toml::Value::as_str) {
        meta.k8s_time_zone = Some(zone.to_string());
    }
    meta
}

fn string_list(row: &FixtureRow, key: &str) -> Vec<String> {
    row.value
        .get("expect")
        .and_then(|expect| expect.get(key))
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn run_row(row: &FixtureRow) -> Vec<LintFinding> {
    let expr = row
        .value
        .get("expr")
        .and_then(toml::Value::as_str)
        .expect("expr");
    let dialect = dialect_of(
        row.value
            .get("dialect")
            .and_then(toml::Value::as_str)
            .expect("dialect"),
    );
    let runtime = runtime_of(
        row.value
            .get("runtime")
            .and_then(toml::Value::as_str)
            .expect("runtime"),
    );
    let zone = row
        .value
        .get("tz")
        .and_then(toml::Value::as_str)
        .map(|name| ZoneSpec::Iana(name.to_string()));
    let schedule = parse(
        expr,
        &ParseOptions {
            dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .expect("row expression parses");
    let meta = meta_of(row);
    let now = row
        .value
        .get("now")
        .and_then(toml::Value::as_str)
        .unwrap_or(DEMO)
        .parse::<Timestamp>()
        .expect("row clock parses");
    let mut ctx = chronotary_core::LintCtx::for_schedule(&schedule, None, now, &meta)
        .expect("lint context builds");
    lint(&schedule, &mut ctx).expect("lint succeeds")
}

fn own_rule(row: &FixtureRow) -> Option<String> {
    let number = row.id.strip_prefix("EC-LINT-")?.parse::<u16>().ok()?;
    let offset = match number {
        1..=12 => number,
        101..=112 => number - 100,
        16 => 16,
        116 => 16,
        21 => 21,
        121 => 21,
        28 => 28,
        128 => 28,
        _ => return None,
    };
    Some(format!("CP{offset:03}"))
}

/// T-14-030: every F fixture fires its own rule plus only its allowed companions;
/// every S fixture is silent for its own rule.
#[test]
fn silence_matrix() {
    for row in load_lint_rows() {
        let Some(own) = own_rule(&row) else {
            continue;
        };
        let actual: BTreeSet<String> = run_row(&row)
            .iter()
            .map(|finding| finding.rule.to_string())
            .collect();
        let expected: BTreeSet<String> = string_list(&row, "rules").into_iter().collect();
        let companions: BTreeSet<String> = string_list(&row, "companions").into_iter().collect();
        assert_eq!(
            actual,
            expected,
            "case {}: {}",
            row.id,
            row.derivation().unwrap_or("")
        );
        let is_silence = row.id.starts_with("EC-LINT-1");
        if is_silence {
            assert!(
                !actual.contains(&own),
                "case {} must be silent for {own}",
                row.id
            );
        } else {
            assert!(actual.contains(&own), "case {} must fire {own}", row.id);
        }
        for rule in actual.difference(&BTreeSet::from([own])) {
            assert!(
                companions.contains(rule),
                "case {} has unlisted companion {rule}",
                row.id
            );
        }
    }
}

/// T-14-031: every registered rule has metadata, ids are unique and in id order.
#[test]
fn t_14_031_registry_has_unique_ids_and_metadata() {
    let all = rules();
    assert_eq!(all.len(), 15);
    let mut previous = "";
    for rule in all {
        assert!(rule.id > previous, "{} is not after {previous}", rule.id);
        previous = rule.id;
        assert!(!rule.name.is_empty());
        assert!(!rule.short.is_empty());
        assert!(!rule.full.is_empty());
        assert!(!rule.help.is_empty());
        assert!(!rule.area.is_empty());
    }
    let ids: BTreeSet<&str> = all.iter().map(|rule| rule.id).collect();
    for absent in ["CP014", "CP015", "CP019"] {
        assert!(!ids.contains(absent), "{absent} must not be registered");
    }
    let cp009 = all
        .iter()
        .find(|rule| rule.id == "CP009")
        .expect("CP009 metadata");
    assert!(cp009.help.contains("Kubernetes 1.25+"));
    assert!(cp009.help.contains("GA in 1.27"));
    assert!(cp009.help.contains("convert it to UTC"));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// T-14-033: lint never panics on a valid schedule across dialects and zones.
    #[test]
    fn t_14_033_lint_never_panics_on_random_valid_ir(
        expression in prop::sample::select(EXPRESSIONS.to_vec()),
        zone in prop::sample::select(zones()),
        dialect in prop::sample::select(vec![Dialect::Vixie, Dialect::Gha, Dialect::K8s]),
    ) {
        if let Ok(schedule) = parse(
            expression,
            &ParseOptions {
                dialect,
                runtime: None,
                zone,
                limits: Limits::default(),
            },
        ) {
            let meta = SourceMeta::default();
            let now = DEMO.parse::<Timestamp>().expect("clock");
            if let Ok(mut ctx) =
                chronotary_core::LintCtx::for_schedule(&schedule, None, now, &meta)
            {
                let _ = lint(&schedule, &mut ctx).expect("lint result");
            }
        }
    }
}

const EXPRESSIONS: [&str; 8] = [
    "* * * * *",
    "0 0 * * *",
    "*/7 * * * *",
    "0 0 29 2 *",
    "0 0 31 * *",
    "30 2 * * *",
    "0 9 1-7 * 1",
    "0 0 */2 * 1",
];

fn zones() -> Vec<Option<ZoneSpec>> {
    vec![
        None,
        Some(ZoneSpec::Iana("America/New_York".to_string())),
        Some(ZoneSpec::Iana("Europe/London".to_string())),
        Some(ZoneSpec::Utc),
    ]
}

/// Every fixture row's finding set matches its written expectation.
#[test]
fn lint_fixture_rows_match_their_expectations() {
    for row in load_lint_rows() {
        let actual: BTreeSet<String> = run_row(&row)
            .iter()
            .map(|finding| finding.rule.to_string())
            .collect();
        let expected: BTreeSet<String> = string_list(&row, "rules").into_iter().collect();
        assert_eq!(
            actual,
            expected,
            "case {}: {}",
            row.id,
            row.derivation().unwrap_or("")
        );
    }
}
