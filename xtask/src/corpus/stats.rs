//! `cargo xtask corpus stats`: parse, lint and summarise the committed rows.
//!
//! The run is offline and deterministic: `now` is an argument, every share is
//! integer per mille, and the JSON file is written with sorted keys.

use crate::corpus::privacy::{self, Row};
use anyhow::{Context, Result, anyhow};
use chronotary_core::{
    Dialect, Limits, LintCtx, ParseOptions, Runtime, SourceKind, SourceMeta, lint, parse,
    tz::{ZoneSpec, lookup, tzdata_version},
};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The fixed instant the acceptance command passes; the default keeps a plain
/// `cargo xtask corpus stats` reproducible too.
pub const DEFAULT_NOW: &str = "2026-12-18T18:00:00Z";

/// The five rules whose inputs the corpus never stores.
const NOT_MEASURED: [&str; 5] = ["CP013", "CP022", "CP023", "CP024", "CP029"];

/// The shipped rules, in id order (CP025 and CP030 are absent).
const RULES: [&str; 28] = [
    "CP001", "CP002", "CP003", "CP004", "CP005", "CP006", "CP007", "CP008", "CP009", "CP010",
    "CP011", "CP012", "CP013", "CP014", "CP015", "CP016", "CP017", "CP018", "CP019", "CP020",
    "CP021", "CP022", "CP023", "CP024", "CP026", "CP027", "CP028", "CP029",
];

fn target_dir(root: &Path) -> PathBuf {
    match std::env::var_os("CARGO_TARGET_DIR") {
        Some(value) if !value.is_empty() => {
            let path = PathBuf::from(value);
            if path.is_absolute() {
                path
            } else {
                root.join(path)
            }
        }
        _ => root.join("target"),
    }
}

/// The result file path, `target/chronotary/corpus.json`.
pub fn result_path(root: &Path) -> PathBuf {
    target_dir(root).join("chronotary/corpus.json")
}

#[derive(Debug, Default)]
struct RowEval {
    kind: String,
    repo: String,
    expr: String,
    findings: BTreeSet<String>,
    parse_codes: BTreeSet<String>,
    parse_ok: bool,
    zoned: bool,
    invalid_zone: bool,
    hypothetical: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct PairEval {
    kinds: BTreeSet<String>,
    findings: BTreeSet<String>,
    invalid_zone: bool,
}

#[derive(Debug, Default)]
struct Totals {
    rows: usize,
    by_kind: BTreeMap<String, usize>,
    parse_ok: usize,
    parse_errors: BTreeMap<String, usize>,
    lints: BTreeMap<String, usize>,
    zoned: usize,
    zoned_hit: usize,
    hypothetical: BTreeMap<String, usize>,
    quartz_six_seven: usize,
    quartz_qmark: usize,
    quartz_lwh: usize,
    quartz_numbering: usize,
    gha_parse_errors: usize,
    gha_rows: usize,
    top: BTreeMap<String, (usize, BTreeSet<String>)>,
}

/// Compute the `chronotary/corpus/v1` value from the committed rows.
#[expect(
    clippy::too_many_lines,
    reason = "one study aggregation in a fixed order"
)]
pub fn compute(root: &Path, now_text: &str) -> Result<Value, String> {
    let now = now_text
        .parse::<Timestamp>()
        .map_err(|error| format!("--now: {error}"))?;
    let directory = root.join("fixtures/corpus");
    let mut rows = Vec::new();
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "jsonl")
        })
        .collect();
    paths.sort();
    for path in paths {
        rows.extend(privacy::read_rows(&path)?);
    }
    let manifest = read_manifest(&directory)?;
    let mut totals = Totals::default();
    let mut pairs: BTreeMap<(String, String), PairEval> = BTreeMap::new();
    for row in &rows {
        totals.rows += 1;
        *totals.by_kind.entry(row.kind.clone()).or_default() += 1;
        if row.kind == "gha-workflow" {
            totals.gha_rows += 1;
        }
        let evaluate = evaluate_row(row, now);
        if evaluate.parse_ok {
            totals.parse_ok += 1;
        } else if row.kind == "gha-workflow" {
            totals.gha_parse_errors += 1;
        }
        for code in &evaluate.parse_codes {
            *totals.parse_errors.entry(code.clone()).or_default() += 1;
        }
        for finding in &evaluate.findings {
            *totals.lints.entry(finding.clone()).or_default() += 1;
        }
        if evaluate.zoned {
            totals.zoned += 1;
            if has_dst(&evaluate.findings) {
                totals.zoned_hit += 1;
            }
        }
        for zone in &evaluate.hypothetical {
            *totals.hypothetical.entry(zone.clone()).or_default() += 1;
        }
        if evaluate.parse_codes.contains("E005") && expr_fields(&row.expr) >= 6 {
            totals.quartz_six_seven += 1;
        }
        if row.expr.contains('?')
            && (evaluate.parse_codes.contains("E020") || evaluate.findings.contains("CP016"))
        {
            totals.quartz_qmark += 1;
        }
        if (row.expr.contains('L') || row.expr.contains('W') || row.expr.contains('#'))
            && (evaluate.parse_codes.contains("E020") || evaluate.findings.contains("CP016"))
        {
            totals.quartz_lwh += 1;
        }
        if evaluate.findings.contains("CP012") {
            totals.quartz_numbering += 1;
        }
        let pair = pairs
            .entry((evaluate.repo.clone(), evaluate.expr.clone()))
            .or_default();
        pair.kinds.insert(evaluate.kind.clone());
        pair.findings.extend(evaluate.findings.iter().cloned());
        pair.invalid_zone |= evaluate.invalid_zone;
        let entry = totals
            .top
            .entry(evaluate.expr.clone())
            .or_insert_with(|| (0, BTreeSet::new()));
        entry.0 += 1;
        if !evaluate.repo.is_empty() {
            entry.1.insert(evaluate.repo.clone());
        }
    }
    let lints = lint_values(&totals, &pairs);
    let top = top_values(&totals);
    let by_kind = json!({
        "gha_workflow": totals.by_kind.get("gha-workflow").copied().unwrap_or(0),
        "k8s_cron_job": totals.by_kind.get("k8s-cron-job").copied().unwrap_or(0),
        "crontab": totals.by_kind.get("crontab").copied().unwrap_or(0),
        "cron_d": totals.by_kind.get("cron-d").copied().unwrap_or(0),
    });
    let yaml_errors = manifest.gha_yaml_errors;
    let gha_never_runs = totals.gha_parse_errors + yaml_errors;
    Ok(json!({
        "schema": "chronotary/corpus/v1",
        "chronotary": chronotary_core::VERSION,
        "tzdata": tzdata_version(),
        "now": now.to_string(),
        "rows": totals.rows,
        "by_kind": by_kind,
        "parse": {
            "ok": totals.parse_ok,
            "errors": totals.parse_errors,
        },
        "yaml_errors": yaml_errors,
        "lints": lints,
        "dst": {
            "zoned": totals.zoned,
            "zoned_hit": totals.zoned_hit,
            "hypothetical": {
                "America/New_York": totals.hypothetical.get("America/New_York").copied().unwrap_or(0),
                "Europe/Berlin": totals.hypothetical.get("Europe/Berlin").copied().unwrap_or(0),
            },
        },
        "quartz": {
            "six_or_seven_fields": totals.quartz_six_seven,
            "question_mark": totals.quartz_qmark,
            "l_w_hash": totals.quartz_lwh,
            "numbering_suspect": totals.quartz_numbering,
        },
        "gha_never_runs": gha_never_runs,
        "top_expressions": top,
    }))
}

fn has_dst(findings: &BTreeSet<String>) -> bool {
    findings.contains("CP001") || findings.contains("CP002") || findings.contains("CP021")
}

fn expr_fields(expr: &str) -> usize {
    expr.split_whitespace().count()
}

#[expect(
    clippy::too_many_lines,
    reason = "one row's parse, lint and DST evaluation"
)]
fn evaluate_row(row: &Row, now: Timestamp) -> RowEval {
    let mut eval = RowEval {
        kind: row.kind.clone(),
        repo: repo_of(&row.source).unwrap_or_default(),
        expr: row.expr.clone(),
        zoned: row.zone.is_some(),
        ..RowEval::default()
    };
    if let Some(zone) = &row.zone
        && lookup(zone).is_err()
    {
        eval.invalid_zone = true;
        eval.findings.insert("SC010".to_string());
        return eval;
    }
    let (dialect, runtime, source_kind) = match row.kind.as_str() {
        "gha-workflow" => (Dialect::Gha, Runtime::Gha, SourceKind::GhaWorkflow),
        "k8s-cron-job" => (Dialect::K8s, Runtime::K8s, SourceKind::K8sCronJob),
        "crontab" => (Dialect::Vixie, Runtime::Cronie, SourceKind::Crontab),
        _ => (Dialect::Vixie, Runtime::Cronie, SourceKind::CronD),
    };
    let zone = row.zone.as_ref().map(|name| ZoneSpec::Iana(name.clone()));
    let options = ParseOptions {
        dialect,
        runtime: Some(runtime),
        zone: zone.clone(),
        limits: Limits::default(),
    };
    match parse(&row.expr, &options) {
        Err(diagnostics) => {
            for diagnostic in &diagnostics.0 {
                eval.parse_codes
                    .insert(diagnostic.code.as_str().to_string());
            }
        }
        Ok(schedule) => {
            eval.parse_ok = true;
            let mut meta = SourceMeta {
                kind: source_kind,
                ..SourceMeta::default()
            };
            if row.kind == "k8s-cron-job" {
                meta.k8s_time_zone.clone_from(&row.zone);
            }
            if matches!(row.kind.as_str(), "crontab" | "cron-d")
                && row.zone_source == "CRON_TZ"
                && let Some(zone) = &row.zone
            {
                meta.crontab_env = vec![("CRON_TZ".to_string(), zone.clone())];
            }
            if let Ok(mut context) = LintCtx::for_schedule(&schedule, None, now, &meta)
                && let Ok(findings) = lint(&schedule, &mut context)
            {
                for finding in findings {
                    eval.findings.insert(finding.rule.to_string());
                }
            }
            if row.zone.is_none() && matches!(row.kind.as_str(), "crontab" | "cron-d") {
                for zone_name in ["America/New_York", "Europe/Berlin"] {
                    if hypothetical_hit(row, zone_name, now) {
                        eval.hypothetical.insert(zone_name.to_string());
                    }
                }
            }
        }
    }
    eval
}

fn hypothetical_hit(row: &Row, zone: &str, now: Timestamp) -> bool {
    let options = ParseOptions {
        dialect: Dialect::Vixie,
        runtime: Some(Runtime::Cronie),
        zone: Some(ZoneSpec::Iana(zone.to_string())),
        limits: Limits::default(),
    };
    let Ok(schedule) = parse(&row.expr, &options) else {
        return false;
    };
    let meta = SourceMeta {
        kind: SourceKind::Crontab,
        ..SourceMeta::default()
    };
    let Ok(mut context) = LintCtx::for_schedule(&schedule, None, now, &meta) else {
        return false;
    };
    lint(&schedule, &mut context).is_ok_and(|findings| {
        findings.iter().any(|finding| {
            matches!(
                finding.rule.to_string().as_str(),
                "CP001" | "CP002" | "CP021"
            )
        })
    })
}

fn repo_of(source: &str) -> Option<String> {
    let rest = source.strip_prefix("https://github.com/")?;
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    Some(format!("{owner}/{repo}"))
}

fn rule_kinds(rule: &str) -> Option<&'static [&'static str]> {
    match rule {
        "CP007" | "CP008" => Some(&["gha-workflow"]),
        "CP009" | "CP010" | "CP016" | "CP024" | "CP029" => Some(&["k8s-cron-job"]),
        "CP015" | "CP018" | "CP022" | "CP023" => Some(&["crontab", "cron-d"]),
        _ => None,
    }
}

fn lint_values(totals: &Totals, pairs: &BTreeMap<(String, String), PairEval>) -> Value {
    let mut values = serde_json::Map::new();
    for rule in RULES {
        if NOT_MEASURED.contains(&rule) {
            values.insert(rule.to_string(), Value::String("not_measured".to_string()));
            continue;
        }
        let kinds = rule_kinds(rule);
        let mut denominator = 0usize;
        let mut hits = 0usize;
        for pair in pairs.values() {
            let applies = kinds
                .is_none_or(|kinds| pair.kinds.iter().any(|kind| kinds.contains(&kind.as_str())));
            if !applies {
                continue;
            }
            denominator += 1;
            if pair.findings.contains(rule) {
                hits += 1;
            }
        }
        let per_mille = per_mille(hits, denominator);
        values.insert(rule.to_string(), json!({"n": hits, "per_mille": per_mille}));
    }
    let invalid = pairs.values().filter(|pair| pair.invalid_zone).count();
    values.insert(
        "SC010".to_string(),
        json!({"n": invalid, "per_mille": per_mille(invalid, pairs.len())}),
    );
    let _ = totals;
    Value::Object(values)
}

fn top_values(totals: &Totals) -> Value {
    let mut entries: Vec<(&String, &(usize, BTreeSet<String>))> = totals
        .top
        .iter()
        .filter(|(_, (_, repos))| repos.len() >= 3)
        .collect();
    entries.sort_by(|left, right| right.1.0.cmp(&left.1.0).then_with(|| left.0.cmp(right.0)));
    entries.truncate(20);
    Value::Array(
        entries
            .into_iter()
            .map(|(expr, (count, repos))| json!({"expr": expr, "n": count, "repos": repos.len()}))
            .collect(),
    )
}

/// Integer per mille, half up, with no floats.
pub fn per_mille(n: usize, d: usize) -> u64 {
    if d == 0 {
        return 0;
    }
    let n = n as u64;
    let d = d as u64;
    (1_000 * n + d / 2) / d
}

#[derive(Debug, Default)]
struct ManifestFacts {
    collected: String,
    gha_yaml_errors: usize,
}

fn read_manifest(directory: &Path) -> Result<ManifestFacts, String> {
    let path = directory.join("manifest.json");
    let text =
        std::fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?;
    if value.get("schema").and_then(Value::as_str) != Some("chronotary/corpus-manifest/v1") {
        return Err(format!(
            "{}: schema is not chronotary/corpus-manifest/v1",
            path.display()
        ));
    }
    let collected = value
        .get("collected")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: missing collected", path.display()))?
        .to_string();
    let gha_yaml_errors = usize::try_from(
        value
            .pointer("/counters/gha_yaml_errors")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    )
    .unwrap_or(usize::MAX);
    Ok(ManifestFacts {
        collected,
        gha_yaml_errors,
    })
}

/// Write `target/chronotary/corpus.json` and print the one-line summary.
pub fn run(root: &Path, args: &[String]) -> Result<ExitCode> {
    let mut now = DEFAULT_NOW.to_string();
    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "--now" => {
                now.clone_from(
                    args.get(index + 1)
                        .ok_or_else(|| anyhow!("--now needs a timestamp"))?,
                );
                index += 2;
            }
            other => bail_usage(&format!("unknown corpus stats argument `{other}`"))?,
        }
    }
    let value = compute(root, &now).map_err(|error| anyhow!("{error}"))?;
    let path = result_path(root);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&value)?;
    text.push('\n');
    std::fs::write(&path, text).with_context(|| format!("write {}", path.display()))?;
    let rows = value.get("rows").and_then(Value::as_u64).unwrap_or(0);
    println!(
        "xtask corpus stats: OK ({} rows; {}; wrote {})",
        rows,
        kind_summary(&value),
        path.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn bail_usage(message: &str) -> Result<()> {
    Err(anyhow!("{message}"))
}

fn kind_summary(value: &Value) -> String {
    let by_kind = value.get("by_kind").and_then(Value::as_object);
    let number = |key: &str| {
        by_kind
            .and_then(|map| map.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    format!(
        "gha {}, k8s {}, crontab {}, cron.d {}",
        number("gha_workflow"),
        number("k8s_cron_job"),
        number("crontab"),
        number("cron_d")
    )
}

/// The marker values `docs-check` writes into `docs/CORPUS.md` and the README.
#[expect(
    clippy::too_many_lines,
    reason = "one marker table built in a fixed order"
)]
pub fn marker_values(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let path = result_path(root);
    let value = if path.is_file() {
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        serde_json::from_str::<Value>(&text)
            .map_err(|error| format!("{}: invalid JSON: {error}", path.display()))?
    } else {
        compute(root, DEFAULT_NOW)
            .map_err(|error| format!("{error}; run `cargo xtask corpus stats`"))?
    };
    if value.get("schema").and_then(Value::as_str) != Some("chronotary/corpus/v1") {
        return Err(format!(
            "{}: schema is not chronotary/corpus/v1",
            path.display()
        ));
    }
    let manifest = read_manifest(&root.join("fixtures/corpus"))?;
    let number =
        |pointer: &str| -> u64 { value.pointer(pointer).and_then(Value::as_u64).unwrap_or(0) };
    let mut values = BTreeMap::new();
    values.insert("corpus_rows".to_string(), number("/rows").to_string());
    values.insert("corpus_date".to_string(), manifest.collected);
    values.insert(
        "corpus_gha_rows".to_string(),
        kind_rows(number("/by_kind/gha_workflow")),
    );
    values.insert(
        "corpus_k8s_rows".to_string(),
        kind_rows(number("/by_kind/k8s_cron_job")),
    );
    values.insert(
        "corpus_crontab_rows".to_string(),
        kind_rows(number("/by_kind/crontab")),
    );
    values.insert(
        "corpus_crond_rows".to_string(),
        kind_rows(number("/by_kind/cron_d")),
    );
    values.insert(
        "corpus_parse_ok".to_string(),
        number("/parse/ok").to_string(),
    );
    values.insert(
        "corpus_yaml_errors".to_string(),
        number("/yaml_errors").to_string(),
    );
    values.insert(
        "corpus_gha_parse_errors".to_string(),
        number("/gha_never_runs")
            .saturating_sub(number("/yaml_errors"))
            .to_string(),
    );
    values.insert(
        "corpus_gha_minute0".to_string(),
        percent_marker(cp008(&value)),
    );
    values.insert(
        "corpus_gha_never_runs".to_string(),
        never_runs_marker(&value),
    );
    values.insert(
        "corpus_gha_never_runs_n".to_string(),
        number("/gha_never_runs").to_string(),
    );
    values.insert(
        "corpus_dst_zoned".to_string(),
        number("/dst/zoned").to_string(),
    );
    values.insert(
        "corpus_dst_zoned_hit".to_string(),
        number("/dst/zoned_hit").to_string(),
    );
    values.insert(
        "corpus_dst_hypothetical_ny".to_string(),
        number("/dst/hypothetical/America~1New_York").to_string(),
    );
    values.insert(
        "corpus_dst_hypothetical_berlin".to_string(),
        number("/dst/hypothetical/Europe~1Berlin").to_string(),
    );
    values.insert(
        "corpus_quartz_six_seven".to_string(),
        number("/quartz/six_or_seven_fields").to_string(),
    );
    values.insert(
        "corpus_quartz_qmark".to_string(),
        number("/quartz/question_mark").to_string(),
    );
    values.insert(
        "corpus_quartz_lwh".to_string(),
        number("/quartz/l_w_hash").to_string(),
    );
    values.insert(
        "corpus_quartz_numbering".to_string(),
        number("/quartz/numbering_suspect").to_string(),
    );
    values.insert("corpus_lints_table".to_string(), lints_table(&value));
    values.insert("corpus_top_table".to_string(), top_table(&value));
    values.insert("corpus_not_measured".to_string(), NOT_MEASURED.join(", "));
    Ok(values)
}

fn kind_rows(rows: u64) -> String {
    if rows < 100 {
        format!("{rows} (too few rows to report)")
    } else {
        rows.to_string()
    }
}

fn cp008(value: &Value) -> u64 {
    value
        .pointer("/lints/CP008/per_mille")
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

fn percent_marker(per_mille: u64) -> String {
    format!("{}.{}%", per_mille / 10, per_mille % 10)
}

fn never_runs_marker(value: &Value) -> String {
    let gha_rows = value
        .pointer("/by_kind/gha_workflow")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let yaml = value
        .get("yaml_errors")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let never = value
        .get("gha_never_runs")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let denominator = gha_rows + yaml;
    if denominator == 0 {
        return "no GitHub rows".to_string();
    }
    percent_marker(per_mille(
        usize::try_from(never).unwrap_or(usize::MAX),
        usize::try_from(denominator).unwrap_or(usize::MAX),
    ))
}

fn lints_table(value: &Value) -> String {
    let mut table = String::from("| Rule | Rows | Share |\n|---|---:|---:|\n");
    let Some(lints) = value.get("lints").and_then(Value::as_object) else {
        return table;
    };
    for (rule, entry) in lints {
        if let Some(number) = entry.get("n").and_then(Value::as_u64) {
            let per_mille = entry.get("per_mille").and_then(Value::as_u64).unwrap_or(0);
            let _ = writeln!(
                table,
                "| {rule} | {number} | {} |",
                percent_marker(per_mille)
            );
        } else {
            let _ = writeln!(table, "| {rule} | not measured | not measured |");
        }
    }
    table
}

fn top_table(value: &Value) -> String {
    let mut table = String::from("| Expression | Rows | Repositories |\n|---|---:|---:|\n");
    let Some(entries) = value.get("top_expressions").and_then(Value::as_array) else {
        return table;
    };
    if entries.is_empty() {
        return "No expression occurs in at least three repositories.".to_string();
    }
    for entry in entries {
        let expr = entry.get("expr").and_then(Value::as_str).unwrap_or("");
        let n = entry.get("n").and_then(Value::as_u64).unwrap_or(0);
        let repos = entry.get("repos").and_then(Value::as_u64).unwrap_or(0);
        let _ = writeln!(table, "| `{expr}` | {n} | {repos} |");
    }
    table
}

/// The `corpus verify` command.
pub fn verify(root: &Path) -> ExitCode {
    match privacy::verify_dir(&root.join("fixtures/corpus")) {
        Ok(total) => {
            println!("xtask corpus verify: OK ({total} rows)");
            ExitCode::SUCCESS
        }
        Err(problems) => {
            for problem in &problems {
                eprintln!("problem: {problem}");
            }
            eprintln!("xtask corpus verify: FAILED ({} problems)", problems.len());
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::per_mille;

    #[test]
    fn half_up_per_mille() {
        assert_eq!(per_mille(1, 3), 333);
        assert_eq!(per_mille(2, 3), 667);
        assert_eq!(per_mille(1, 8), 125);
        assert_eq!(per_mille(0, 0), 0);
    }
}
