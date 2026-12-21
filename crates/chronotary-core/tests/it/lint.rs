//! Lint fixtures, the cross-rule silence matrix and the registry checks.

use std::collections::BTreeSet;
use std::fs;

use chronotary_core::{
    Dialect, Limits, LineEnding, LintFinding, ParseOptions, Runtime, ScheduleRef, SourceKind,
    SourceMeta, ZoneSpec, fix_candidates, lint, parse, rules,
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
    if let Some(deadline) = value.get("k8s_deadline").and_then(toml::Value::as_integer) {
        meta.k8s_deadline = Some(deadline);
    }
    if let Some(policy) = value
        .get("k8s_concurrency_policy")
        .and_then(toml::Value::as_str)
    {
        meta.k8s_concurrency_policy = Some(policy.to_string());
    }
    if let Some(ending) = value.get("line_ending").and_then(toml::Value::as_str) {
        meta.line_ending = match ending {
            "lf" => LineEnding::Lf,
            "crlf" => LineEnding::Crlf,
            "mixed" => LineEnding::Mixed,
            "none" => LineEnding::None,
            other => panic!("unknown line ending {other}"),
        };
    }
    if let Some(final_newline) = value.get("final_newline").and_then(toml::Value::as_bool) {
        meta.final_newline = final_newline;
    }
    if let Some(name) = value.get("file_name").and_then(toml::Value::as_str) {
        meta.file_name = Some(name.to_string());
    }
    if let Some(command) = value.get("command").and_then(toml::Value::as_str) {
        meta.command = Some(command.to_string());
    }
    meta.timer_options = timer_options(value);
    if let Some(env) = value.get("crontab_env").and_then(toml::Value::as_array) {
        for item in env {
            if let Some(pair) = item.as_array()
                && let [name, value] = pair.as_slice()
                && let (Some(name), Some(value)) = (name.as_str(), value.as_str())
            {
                meta.crontab_env.push((name.to_string(), value.to_string()));
            }
            if let Some(table) = item.as_table()
                && let (Some(name), Some(value)) = (
                    table.get("name").and_then(toml::Value::as_str),
                    table.get("value").and_then(toml::Value::as_str),
                )
            {
                meta.crontab_env.push((name.to_string(), value.to_string()));
            }
        }
    }
    meta
}

fn timer_options(meta: &toml::Value) -> Vec<(String, String)> {
    let mut options = Vec::new();
    if let Some(items) = meta.get("timer_options").and_then(toml::Value::as_array) {
        for item in items {
            if let Some(text) = item.as_str()
                && let Some((key, value)) = text.split_once('=')
            {
                options.push((key.trim().to_string(), value.trim().to_string()));
            }
        }
    }
    options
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

fn parse_job(
    expr: &str,
    dialect: &str,
    runtime: &str,
    tz: Option<&str>,
) -> chronotary_core::Schedule {
    parse(
        expr,
        &ParseOptions {
            dialect: dialect_of(dialect),
            runtime: Some(runtime_of(runtime)),
            zone: tz.map(|name| ZoneSpec::Iana(name.to_string())),
            limits: Limits::default(),
        },
    )
    .expect("row expression parses")
}

fn now_of(row: &FixtureRow) -> Timestamp {
    row.value
        .get("now")
        .and_then(toml::Value::as_str)
        .unwrap_or(DEMO)
        .parse::<Timestamp>()
        .expect("row clock parses")
}

fn run_jobs(jobs: &[toml::Value], meta: &SourceMeta, now: Timestamp) -> Vec<LintFinding> {
    let specs: Vec<(chronotary_core::Schedule, Option<String>, Option<u32>)> = jobs
        .iter()
        .map(|job| {
            let expr = job
                .get("expr")
                .and_then(toml::Value::as_str)
                .expect("job expr");
            let dialect = job
                .get("dialect")
                .and_then(toml::Value::as_str)
                .expect("job dialect");
            let runtime = job
                .get("runtime")
                .and_then(toml::Value::as_str)
                .expect("job runtime");
            let tz = job.get("tz").and_then(toml::Value::as_str);
            let name = job
                .get("name")
                .and_then(toml::Value::as_str)
                .map(str::to_string);
            let line = job
                .get("line")
                .and_then(toml::Value::as_integer)
                .and_then(|value| u32::try_from(value).ok());
            (parse_job(expr, dialect, runtime, tz), name, line)
        })
        .collect();
    let mut findings = Vec::new();
    for (index, (schedule, _name, _line)) in specs.iter().enumerate() {
        let peers: Vec<ScheduleRef<'_>> = specs
            .iter()
            .take(index)
            .map(|(peer, name, line)| ScheduleRef {
                schedule: peer,
                name: name.as_deref(),
                line: *line,
                policy: None,
            })
            .collect();
        let mut ctx = chronotary_core::LintCtx::for_schedule(schedule, None, now, meta)
            .expect("lint context builds")
            .with_peers(&peers);
        findings.extend(lint(schedule, &mut ctx).expect("lint succeeds"));
    }
    findings
}

fn run_row(row: &FixtureRow) -> Vec<LintFinding> {
    let meta = meta_of(row);
    let now = now_of(row);
    let findings = if let Some(jobs) = row.value.get("jobs").and_then(toml::Value::as_array) {
        run_jobs(jobs, &meta, now)
    } else {
        let schedule = parse_job(
            row.value
                .get("expr")
                .and_then(toml::Value::as_str)
                .expect("expr"),
            row.value
                .get("dialect")
                .and_then(toml::Value::as_str)
                .expect("dialect"),
            row.value
                .get("runtime")
                .and_then(toml::Value::as_str)
                .expect("runtime"),
            row.value.get("tz").and_then(toml::Value::as_str),
        );
        let mut ctx = chronotary_core::LintCtx::for_schedule(&schedule, None, now, &meta)
            .expect("lint context builds");
        lint(&schedule, &mut ctx).expect("lint succeeds")
    };
    let disabled: BTreeSet<&str> = row
        .value
        .get("disable")
        .and_then(toml::Value::as_array)
        .map(|items| items.iter().filter_map(toml::Value::as_str).collect())
        .unwrap_or_default();
    findings
        .into_iter()
        .filter(|finding| !disabled.contains(finding.rule.to_string().as_str()))
        .collect()
}

fn own_rule(row: &FixtureRow) -> Option<String> {
    if row.id.starts_with("CP029-FIRE") || row.id.starts_with("CP029-SILENCE") {
        return Some("CP029".to_string());
    }
    let number = row.id.strip_prefix("EC-LINT-")?.parse::<u16>().ok()?;
    let offset = match number {
        1..=12 => number,
        101..=112 => number - 100,
        13 | 113 | 29 | 39 | 38 => 13,
        14 | 114 => 14,
        15 | 115 => 15,
        16 | 116 => 16,
        17 | 117 => 17,
        18 | 118 => 18,
        19 | 119 => 19,
        20 | 120 => 20,
        21 | 121 => 21,
        22 | 122 => 22,
        23 | 123 => 23,
        24 | 124 => 24,
        26 | 126 | 32 => 26,
        27 | 127 | 30 => 27,
        28 | 128 => 28,
        _ => return None,
    };
    Some(format!("CP{offset:03}"))
}

fn is_silence(row: &FixtureRow) -> bool {
    row.id.starts_with("EC-LINT-1")
        || row.id == "EC-LINT-038"
        || row.id.starts_with("CP029-SILENCE")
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
        if is_silence(&row) {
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
    assert_eq!(all.len(), 28);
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
    for present in ["CP014", "CP015", "CP019"] {
        assert!(ids.contains(present), "{present} must be registered");
    }
    assert!(!ids.contains("CP025"), "CP025 must not be registered");
    assert!(
        ids.contains("CP019"),
        "CP019 must be registered once ST-7 ships"
    );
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

/// OD-01.T13: candidates exist only for the six fixable rules and every
/// candidate parses in the schedule's own dialect and runtime.
#[test]
fn t_01_013_candidate_design_rule_over_the_lint_fixture_zoo() {
    let allowed = ["CP003", "CP004", "CP012", "CP016", "CP026", "CP028"];
    for row in load_lint_rows() {
        if row.value.get("jobs").is_some() {
            continue;
        }
        let Some(expr) = row.value.get("expr").and_then(toml::Value::as_str) else {
            continue;
        };
        let dialect = row
            .value
            .get("dialect")
            .and_then(toml::Value::as_str)
            .expect("dialect");
        let runtime = row
            .value
            .get("runtime")
            .and_then(toml::Value::as_str)
            .expect("runtime");
        let tz = row.value.get("tz").and_then(toml::Value::as_str);
        let schedule = parse_job(expr, dialect, runtime, tz);
        let findings = run_row(&row);
        for candidate in fix_candidates(&schedule, &findings) {
            let id = candidate.rule.to_string();
            assert!(allowed.contains(&id.as_str()), "case {}: {id}", row.id);
            parse(
                &candidate.text,
                &ParseOptions {
                    dialect: dialect_of(dialect),
                    runtime: Some(runtime_of(runtime)),
                    zone: tz.map(|name| ZoneSpec::Iana(name.to_string())),
                    limits: Limits::default(),
                },
            )
            .unwrap_or_else(|error| {
                panic!(
                    "case {}: candidate {:?} for {id} does not parse: {error:?}",
                    row.id, candidate.text
                )
            });
        }
    }
}
