//! The comparator's accepted-or-refused and UTC-membership half.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use chronotary_core::occur::{next, prev};
use chronotary_core::{
    DomItem, EvalCtx, ExitClass, Limits, ParseOptions, Schedule, Trigger, ZoneRef, parse,
    tz::lookup,
};
use serde::Deserialize;
use serde_json::Value;

use crate::oracle_fixtures::{
    CORE_TZDATA, MatchKey, OracleEntry, OracleManifest, Profile, QueryRow, Ruling, hex_sha256,
    is_deny_zone, is_utc_zone, load_manifest, load_queries, load_rulings, oracle_query_bytes,
    parse_answer_manifest, profile_for, repo_root,
};
use crate::oracle_membership::Membership;

/// One answer record; the Python harness omits `kind` on answer lines.
#[derive(Debug, Deserialize)]
struct AnswerRecord {
    qid: String,
    #[serde(default)]
    profile: Option<String>,
    status: String,
    #[serde(default)]
    result: Value,
}

/// The core side of one comparison.
struct CoreResult {
    schedule: Option<Schedule>,
    zone: Option<ZoneRef>,
    exit: ExitClass,
    code: Option<String>,
}

/// The result of comparing one answer line.
#[derive(Debug, Clone)]
enum RowKind {
    Agree,
    Ruled(String),
    Mismatch { class: &'static str, detail: String },
    NotComputable { class: &'static str, detail: String },
}

/// A classification plus whether a list comparison is deferred to the list half.
struct RowResult {
    kind: RowKind,
    deferred: bool,
}

/// One printed mismatch.
#[derive(Debug, Clone)]
struct MismatchLine {
    oracle: String,
    profile: String,
    set: String,
    qid: String,
    class: &'static str,
    detail: String,
    core_code: Option<String>,
}

/// One not-computable row, kept for the audit trail.
#[derive(Debug, Clone)]
struct NotComputableLine {
    oracle: String,
    profile: String,
    set: String,
    qid: String,
    class: &'static str,
    detail: String,
}

/// Counts for one oracle/profile/set row of the summary table.
#[derive(Debug, Default)]
struct Bucket {
    rows: usize,
    agree: usize,
    ruled: BTreeMap<String, usize>,
    mismatch: BTreeMap<String, usize>,
    not_computable: BTreeMap<String, usize>,
    deferred: usize,
    exits: BTreeMap<String, usize>,
}

/// The complete comparator report.
#[derive(Debug, Default)]
pub(crate) struct Report {
    table: BTreeMap<(String, String, String), Bucket>,
    mismatches: Vec<MismatchLine>,
    not_computable_rows: Vec<NotComputableLine>,
    ruled: BTreeMap<String, usize>,
    not_computable: BTreeMap<String, usize>,
    answered_rows: BTreeMap<String, usize>,
}

impl Report {
    fn bucket(&mut self, oracle: &str, profile: &str, set: &str) -> &mut Bucket {
        self.table
            .entry((oracle.to_string(), profile.to_string(), set.to_string()))
            .or_default()
    }

    pub(crate) fn used_rulings(&self) -> &BTreeMap<String, usize> {
        &self.ruled
    }

    pub(crate) fn has_double_excuse(&self) -> bool {
        self.mismatches
            .iter()
            .any(|line| line.class == "double_excuse")
    }
}

/// One parsed answer file ready for streaming.
struct AnswerFile {
    lines: std::vec::IntoIter<String>,
}

static REPORT: OnceLock<Report> = OnceLock::new();

/// The comparator report shared by the P-015 test and the INN-06 rule checks.
pub(crate) fn shared_report() -> &'static Report {
    REPORT.get_or_init(compute_report)
}

fn compute_report() -> Report {
    let root = repo_root();
    let manifest = load_manifest(&root).expect("manifest.json loads");
    let queries = load_queries(&root, &manifest).expect("queries load and are fresh");
    let rulings = load_rulings(&root).expect("divergences.toml loads");
    validate_rulings(&rulings).expect("divergences.toml is well formed");
    let mut report = Report::default();
    for entry in &manifest.oracles {
        compare_oracle(
            &root,
            &manifest,
            entry,
            &queries,
            &rulings.ruling,
            &mut report,
        )
        .expect("answer file compares");
    }
    report
}

fn validate_rulings(rulings: &crate::oracle_fixtures::Divergences) -> Result<(), String> {
    let kinds = [
        "oracle-differs-by-design",
        "chronotary-bug-fixed",
        "oracle-bug",
        "runtime-dependent",
        "tzdata-version",
        "unsupported-in-oracle",
    ];
    let mut seen = BTreeSet::new();
    for ruling in &rulings.ruling {
        if !kinds.contains(&ruling.kind.as_str()) {
            return Err(format!(
                "ruling {}: unknown kind {:?}",
                ruling.id, ruling.kind
            ));
        }
        if ruling.citation.trim().is_empty() {
            return Err(format!("ruling {}: citation is empty", ruling.id));
        }
        if ruling.kind == "chronotary-bug-fixed"
            && ruling
                .links
                .as_ref()
                .is_none_or(|links| links.ec.is_empty())
        {
            return Err(format!(
                "ruling {}: chronotary-bug-fixed requires a non-empty links.ec",
                ruling.id
            ));
        }
        if ruling.kind == "runtime-dependent"
            && ruling
                .links
                .as_ref()
                .and_then(|links| links.policy_row.as_ref())
                .is_none()
        {
            return Err(format!(
                "ruling {}: runtime-dependent requires links.policy_row",
                ruling.id
            ));
        }
        if !seen.insert(ruling.id.clone()) {
            return Err(format!("ruling {} is defined twice", ruling.id));
        }
    }
    Ok(())
}

fn compare_oracle(
    root: &Path,
    manifest: &OracleManifest,
    entry: &OracleEntry,
    queries: &BTreeMap<String, QueryRow>,
    rulings: &[Ruling],
    report: &mut Report,
) -> Result<(), String> {
    let (mut answer_file, _) = open_answer_file(root, manifest, entry)?;
    let mut seen: BTreeSet<(String, String)> = BTreeSet::new();
    let mut count = 0usize;
    for line in answer_file.lines.by_ref() {
        if line.trim().is_empty() {
            continue;
        }
        let answer: AnswerRecord = serde_json::from_str(&line)
            .map_err(|error| format!("{}: {error}", entry.answer_file))?;
        count += 1;
        let row = queries.get(&answer.qid).ok_or_else(|| {
            format!(
                "{}: answer for unknown qid {}",
                entry.answer_file, answer.qid
            )
        })?;
        let profile = profile_for(&entry.oracle, answer.profile.as_deref())?;
        if !entry.profiles.is_empty()
            && !entry
                .profiles
                .iter()
                .any(|wanted| answer.profile.as_deref() == Some(wanted.as_str()))
        {
            return Err(format!(
                "{}: answer {} names undeclared profile {:?}",
                entry.answer_file, answer.qid, answer.profile
            ));
        }
        let key = (answer.qid.clone(), profile.label().to_string());
        if !seen.insert(key) {
            return Err(format!(
                "{}: duplicate answer for {} {}",
                entry.answer_file,
                answer.qid,
                profile.label()
            ));
        }
        process_answer(entry, row, &answer, profile, rulings, report);
    }
    if count != entry.answer_lines {
        return Err(format!(
            "{}: {} answer lines, manifest says {}",
            entry.answer_file, count, entry.answer_lines
        ));
    }
    report.answered_rows.insert(entry.oracle.clone(), count);
    Ok(())
}

fn open_answer_file(
    root: &Path,
    manifest: &OracleManifest,
    entry: &OracleEntry,
) -> Result<(AnswerFile, String), String> {
    let path = root.join(&entry.answer_file);
    let bytes = fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    if hex_sha256(&bytes) != entry.answers_sha256 {
        return Err(format!(
            "{}: answers_sha256 does not match the aggregate manifest",
            entry.answer_file
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|error| format!("{} is not UTF-8: {error}", entry.answer_file))?;
    let mut lines = text.lines();
    let first = lines
        .next()
        .ok_or_else(|| format!("{} is empty", entry.answer_file))?;
    let header = parse_answer_manifest(first, &entry.answer_file)?;
    if header.oracle != entry.oracle {
        return Err(format!(
            "{}: manifest names {} but the file is listed for {}",
            entry.answer_file, header.oracle, entry.oracle
        ));
    }
    if header.version != entry.version {
        return Err(format!(
            "pin mismatch: {} answer manifest version {} != manifest {}",
            entry.answer_file, header.version, entry.version
        ));
    }
    if header.oracle_tzdata != entry.oracle_tzdata {
        return Err(format!(
            "{}: oracle_tzdata {} != manifest {}",
            entry.answer_file, header.oracle_tzdata, entry.oracle_tzdata
        ));
    }
    if header.runtime != entry.runtime
        || header.script != entry.script
        || header.script_sha256 != entry.script_sha256
    {
        return Err(format!(
            "{}: answer manifest runtime/script pins differ from the aggregate manifest",
            entry.answer_file
        ));
    }
    let expected_queries = hex_sha256(&oracle_query_bytes(root, manifest, &entry.sets)?);
    if header.queries_sha256 != entry.queries_sha256 {
        return Err(format!(
            "{}: answer manifest queries_sha256 {} != aggregate manifest {}",
            entry.answer_file, header.queries_sha256, entry.queries_sha256
        ));
    }
    if header.queries_sha256 != expected_queries {
        return Err(format!(
            "stale fixtures for {}: answer manifest queries_sha256 {} != {}; regenerate with `cargo xtask gen-queries`",
            entry.answer_file, header.queries_sha256, expected_queries
        ));
    }
    let answer_file = AnswerFile {
        lines: lines.map(str::to_string).collect::<Vec<_>>().into_iter(),
    };
    Ok((answer_file, expected_queries))
}

fn process_answer(
    entry: &OracleEntry,
    row: &QueryRow,
    answer: &AnswerRecord,
    profile: Profile,
    rulings: &[Ruling],
    report: &mut Report,
) {
    let core = evaluate_core(row, profile);
    let mut result = classify_row(row, answer, profile, &core, &entry.oracle_tzdata);
    if let RowKind::Mismatch { class, detail } = &result.kind {
        result.kind = apply_ruling(entry, row, profile, &core, class, detail, rulings);
    }
    let bucket = report.bucket(&entry.oracle, profile.label(), &row.set);
    bucket.rows += 1;
    let exit_name = format!("{:?}", core.exit);
    *bucket.exits.entry(exit_name).or_default() += 1;
    if result.deferred {
        bucket.deferred += 1;
    }
    match &result.kind {
        RowKind::Agree => bucket.agree += 1,
        RowKind::Ruled(id) => {
            *bucket.ruled.entry(id.clone()).or_default() += 1;
            *report.ruled.entry(id.clone()).or_default() += 1;
        }
        RowKind::Mismatch { class, detail } => {
            *bucket.mismatch.entry((*class).to_string()).or_default() += 1;
            report.mismatches.push(MismatchLine {
                oracle: entry.oracle.clone(),
                profile: profile.label().to_string(),
                set: row.set.clone(),
                qid: answer.qid.clone(),
                class,
                detail: detail.clone(),
                core_code: core.code.clone(),
            });
        }
        RowKind::NotComputable { class, detail } => {
            *bucket
                .not_computable
                .entry((*class).to_string())
                .or_default() += 1;
            *report
                .not_computable
                .entry((*class).to_string())
                .or_default() += 1;
            report.not_computable_rows.push(NotComputableLine {
                oracle: entry.oracle.clone(),
                profile: profile.label().to_string(),
                set: row.set.clone(),
                qid: answer.qid.clone(),
                class,
                detail: detail.clone(),
            });
        }
    }
}

fn evaluate_core(row: &QueryRow, profile: Profile) -> CoreResult {
    let zone = match lookup(&row.query.zone) {
        Ok((zone, _)) => zone,
        Err(diagnostic) => {
            return CoreResult {
                schedule: None,
                zone: None,
                exit: diagnostic.code.exit_class(),
                code: Some(diagnostic.code.as_str().to_string()),
            };
        }
    };
    let options = ParseOptions {
        dialect: profile.dialect(),
        runtime: Some(profile.runtime()),
        zone: Some(zone.spec().clone()),
        limits: Limits::default(),
    };
    match parse(&row.query.expr, &options) {
        Ok(schedule) => {
            if let Err(diagnostics) = schedule.validate() {
                return CoreResult {
                    schedule: None,
                    zone: Some(zone),
                    exit: diagnostics.exit_class(),
                    code: diagnostics
                        .0
                        .first()
                        .map(|diagnostic| diagnostic.code.as_str().to_string()),
                };
            }
            CoreResult {
                schedule: Some(schedule),
                zone: Some(zone),
                exit: ExitClass::Ok,
                code: None,
            }
        }
        Err(diagnostics) => CoreResult {
            schedule: None,
            zone: Some(zone),
            exit: diagnostics.exit_class(),
            code: diagnostics
                .0
                .first()
                .map(|diagnostic| diagnostic.code.as_str().to_string()),
        },
    }
}

fn agree(deferred: bool) -> RowResult {
    RowResult {
        kind: RowKind::Agree,
        deferred,
    }
}

fn skipped_tzdata(row: &QueryRow, oracle_tzdata: &str) -> Option<RowResult> {
    (oracle_tzdata != CORE_TZDATA && is_deny_zone(&row.query.zone)).then(|| RowResult {
        kind: RowKind::NotComputable {
            class: "skipped_tzdata",
            detail: format!(
                "oracle tzdata {oracle_tzdata} differs from core {CORE_TZDATA} on DENY zone {}",
                row.query.zone
            ),
        },
        deferred: false,
    })
}

fn crashed_row(answer: &AnswerRecord, profile: Profile) -> Option<RowResult> {
    if answer.status != "crashed" {
        return None;
    }
    let kind = if matches!(profile, Profile::Robfig | Profile::Quartz) {
        RowKind::Mismatch {
            class: "crashed",
            detail: "authoritative oracle crashed".to_string(),
        }
    } else {
        RowKind::NotComputable {
            class: "crashed",
            detail: "non-authoritative oracle crashed".to_string(),
        }
    };
    Some(RowResult {
        kind,
        deferred: false,
    })
}

fn out_of_scope(row: &QueryRow, profile: Profile) -> Option<RowResult> {
    (profile.is_utc_only() && !is_utc_zone(&row.query.zone)).then(|| RowResult {
        kind: RowKind::NotComputable {
            class: "out_of_scope",
            detail: "croniter profile compares the UTC subset only".to_string(),
        },
        deferred: false,
    })
}

fn status_agrees(answer: &AnswerRecord, core: &CoreResult) -> Option<bool> {
    match answer.status.as_str() {
        "parse_error" => Some(core.schedule.is_none()),
        "ok" | "no_result" => Some(core.schedule.is_some()),
        _ => None,
    }
}

fn status_mismatch(answer: &AnswerRecord, core: &CoreResult) -> RowResult {
    let class = match answer.status.as_str() {
        "parse_error" => "parse_error_vs_ok",
        "ok" => "ok_vs_error",
        "no_result" => "no_result_vs_error",
        _ => "status_mismatch",
    };
    RowResult {
        kind: RowKind::Mismatch {
            class,
            detail: format!(
                "oracle status {} vs core {}",
                answer.status,
                if core.schedule.is_some() {
                    "accepted"
                } else {
                    "refused"
                }
            ),
        },
        deferred: false,
    }
}

fn classify_row(
    row: &QueryRow,
    answer: &AnswerRecord,
    profile: Profile,
    core: &CoreResult,
    oracle_tzdata: &str,
) -> RowResult {
    if let Some(result) = skipped_tzdata(row, oracle_tzdata) {
        return result;
    }
    if let Some(result) = crashed_row(answer, profile) {
        return result;
    }
    if let Some(result) = out_of_scope(row, profile) {
        return result;
    }
    let Some(agrees) = status_agrees(answer, core) else {
        return RowResult {
            kind: RowKind::NotComputable {
                class: "unknown_status",
                detail: answer.status.clone(),
            },
            deferred: false,
        };
    };
    if !agrees {
        return status_mismatch(answer, core);
    }
    match answer.status.as_str() {
        "no_result" => agree(true),
        "ok" => classify_ok(row, profile, answer, core),
        _ => agree(false),
    }
}

fn classify_ok(
    row: &QueryRow,
    profile: Profile,
    answer: &AnswerRecord,
    core: &CoreResult,
) -> RowResult {
    let Some(schedule) = &core.schedule else {
        return RowResult {
            kind: RowKind::Mismatch {
                class: "ok_vs_error",
                detail: "oracle ok but core refused".to_string(),
            },
            deferred: false,
        };
    };
    if row.query.op == "parse" {
        return RowResult {
            kind: RowKind::Agree,
            deferred: false,
        };
    }
    let Some(zone) = &core.zone else {
        return RowResult {
            kind: RowKind::NotComputable {
                class: "no_zone",
                detail: "core accepted without a resolved zone".to_string(),
            },
            deferred: false,
        };
    };
    let Some(policy) = chronotary_core::row(profile.policy_row()) else {
        return RowResult {
            kind: RowKind::NotComputable {
                class: "no_policy_row",
                detail: format!("policy row {} is not compiled in", profile.policy_row()),
            },
            deferred: false,
        };
    };
    let Some(mut membership) = Membership::from_schedule(schedule, zone.clone(), policy) else {
        return RowResult {
            kind: RowKind::NotComputable {
                class: "non_calendar",
                detail: "trigger is not a calendar schedule".to_string(),
            },
            deferred: false,
        };
    };
    match row.query.op.as_str() {
        "next" | "prev" => check_instant_list(row, profile, core, &answer.result, &mut membership),
        "match" => check_match(&row.query.probes, &answer.result, &mut membership),
        other => RowResult {
            kind: RowKind::NotComputable {
                class: "unsupported_op",
                detail: other.to_string(),
            },
            deferred: false,
        },
    }
}

fn check_instant_list(
    row: &QueryRow,
    profile: Profile,
    core: &CoreResult,
    result: &Value,
    membership: &mut Membership,
) -> RowResult {
    let actual = match check_answer_instants(result, membership) {
        Ok(actual) => actual,
        Err(result) => return result,
    };
    let expected = match expected_instant_list(row, profile, core) {
        Ok(expected) => expected,
        Err(result) => return result,
    };
    if expected != actual {
        return RowResult {
            kind: RowKind::Mismatch {
                class: "list_mismatch",
                detail: format!("core {expected:?} vs oracle {actual:?}"),
            },
            deferred: false,
        };
    }
    RowResult {
        kind: RowKind::Agree,
        deferred: false,
    }
}

fn list_meta(detail: impl Into<String>) -> RowResult {
    RowResult {
        kind: RowKind::NotComputable {
            class: "list_meta",
            detail: detail.into(),
        },
        deferred: false,
    }
}

fn check_answer_instants(
    result: &Value,
    membership: &mut Membership,
) -> Result<Vec<i64>, RowResult> {
    let Some(array) = result.as_array() else {
        return Err(shape_mismatch("result is not an array"));
    };
    let mut actual = Vec::with_capacity(array.len());
    for (index, item) in array.iter().enumerate() {
        let Some(text) = item.as_str() else {
            return Err(shape_mismatch("result item is not an instant string"));
        };
        let Some(instant) = parse_instant(text) else {
            return Err(shape_mismatch("result item is not a UTC instant"));
        };
        if !membership.fires_at(instant) {
            return Err(RowResult {
                kind: RowKind::Mismatch {
                    class: "membership_fail",
                    detail: format!("result[{index}] = {text} is not in DaySet x TimeSet"),
                },
                deferred: false,
            });
        }
        actual.push(instant);
    }
    Ok(actual)
}

fn list_bounds(row: &QueryRow) -> Result<(i64, usize), RowResult> {
    let Some(from_text) = row.query.from.as_deref() else {
        return Err(list_meta("next/prev query has no from"));
    };
    let Some(from) = parse_instant(from_text) else {
        return Err(list_meta(format!(
            "from {from_text:?} is not a UTC instant"
        )));
    };
    let Some(count) = row.query.n else {
        return Err(list_meta("next/prev query has no n"));
    };
    Ok((from, count))
}

fn list_context(
    profile: Profile,
    core: &CoreResult,
) -> Result<(EvalCtx<'static>, &Schedule), RowResult> {
    let Some(schedule) = core.schedule.as_ref() else {
        return Err(list_meta("core has no schedule for the list"));
    };
    let Some(policy) = chronotary_core::row(profile.policy_row()) else {
        return Err(RowResult {
            kind: RowKind::NotComputable {
                class: "no_policy_row",
                detail: format!("policy row {} is not compiled in", profile.policy_row()),
            },
            deferred: false,
        });
    };
    let Ok(ctx) = EvalCtx::for_schedule(schedule, Some(policy), None, Limits::default()) else {
        return Err(list_meta("the occurrence context could not be built"));
    };
    Ok((ctx, schedule))
}

fn expected_instant_list(
    row: &QueryRow,
    profile: Profile,
    core: &CoreResult,
) -> Result<Vec<i64>, RowResult> {
    let (from, count) = list_bounds(row)?;
    let (ctx, schedule) = list_context(profile, core)?;
    let Ok(mut cursor) = jiff::Timestamp::from_second(from) else {
        return Err(list_meta("from is outside the timestamp range"));
    };
    let mut expected = Vec::new();
    for _ in 0..count {
        let found = if row.query.op == "next" {
            next(schedule, cursor, &ctx)
        } else {
            prev(schedule, cursor, &ctx)
        };
        match found {
            Ok(Some(occurrence)) => {
                expected.push(occurrence.instant.as_second());
                cursor = occurrence.instant;
            }
            Ok(None) => break,
            Err(_) => return Err(list_meta("the occurrence engine refused the list")),
        }
    }
    Ok(expected)
}

fn check_match(probes: &[String], result: &Value, membership: &mut Membership) -> RowResult {
    let Some(array) = result.as_array() else {
        return shape_mismatch("match result is not an array");
    };
    if array.len() != probes.len() {
        return shape_mismatch("match result length differs from probes");
    }
    for (index, (probe, value)) in probes.iter().zip(array).enumerate() {
        let Some(fires) = value.as_bool() else {
            return shape_mismatch("match result item is not a boolean");
        };
        if !fires {
            continue;
        }
        let Some(instant) = parse_instant(probe) else {
            return shape_mismatch("probe is not a UTC instant");
        };
        if !membership.fires_at(instant) {
            return RowResult {
                kind: RowKind::Mismatch {
                    class: "membership_fail",
                    detail: format!("probe[{index}] = {probe} is true but not in DaySet x TimeSet"),
                },
                deferred: false,
            };
        }
    }
    RowResult {
        kind: RowKind::Agree,
        deferred: true,
    }
}

fn shape_mismatch(detail: &str) -> RowResult {
    RowResult {
        kind: RowKind::Mismatch {
            class: "result_shape",
            detail: detail.to_string(),
        },
        deferred: false,
    }
}

fn parse_instant(text: &str) -> Option<i64> {
    text.parse::<jiff::Timestamp>()
        .ok()
        .map(jiff::Timestamp::as_second)
}

fn apply_ruling(
    entry: &OracleEntry,
    row: &QueryRow,
    profile: Profile,
    core: &CoreResult,
    class: &'static str,
    detail: &str,
    rulings: &[Ruling],
) -> RowKind {
    let key = MatchKey {
        oracle: &entry.oracle,
        profile: profile.label(),
        set: &row.set,
        outcome: class,
        op: &row.query.op,
        tags: &row.query.tags,
        expr: &row.query.expr,
        zone: &row.query.zone,
        code: core.code.as_deref(),
    };
    let ids = crate::oracle_rulings::matching_ruling_ids(rulings, &key);
    match crate::oracle_rulings::single_excuse(&ids) {
        Ok(Some(id)) => RowKind::Ruled(id.to_owned()),
        Ok(None) => {
            if entry.oracle_tzdata != CORE_TZDATA && is_deny_zone(&row.query.zone) {
                RowKind::NotComputable {
                    class: "skipped_tzdata",
                    detail: format!(
                        "{} uses tzdata {}, core uses {} on DENY zone {}",
                        entry.oracle, entry.oracle_tzdata, CORE_TZDATA, row.query.zone
                    ),
                }
            } else {
                RowKind::Mismatch {
                    class,
                    detail: detail.to_string(),
                }
            }
        }
        Err(detail) => RowKind::Mismatch {
            class: "double_excuse",
            detail,
        },
    }
}

fn print_report(report: &Report) {
    print_table(report);
    print_breakdown("ruled", &report.ruled);
    print_breakdown("not-computable", &report.not_computable);
    print_summaries(report);
    print_agreement_cells(report);
    print_exits(report);
    println!("answer rows (manifest): {:?}", report.answered_rows);
    print_not_computable_samples(report);
    print_mismatches(report);
}

/// Machine-readable per-cell counts consumed by `cargo xtask agreement`.
fn print_agreement_cells(report: &Report) {
    for ((oracle, profile, set), bucket) in &report.table {
        let unruled = bucket.mismatch.values().sum::<usize>();
        let skipped = bucket.not_computable.values().sum::<usize>();
        println!(
            "agreement cell oracle={oracle} profile={profile} set={set} rows={} agree={} unruled={unruled} skipped={skipped}",
            bucket.rows, bucket.agree
        );
        for (id, count) in &bucket.ruled {
            println!(
                "agreement excused oracle={oracle} profile={profile} set={set} id={id} count={count}"
            );
        }
    }
}

fn print_table(report: &Report) {
    println!(
        "{:<22} {:<24} {:<7} {:>6} {:>6} {:>6} {:>8} {:>14} {:>8}",
        "oracle",
        "profile",
        "set",
        "rows",
        "agree",
        "ruled",
        "mismatch",
        "not-computable",
        "deferred"
    );
    for ((oracle, profile, set), bucket) in &report.table {
        println!(
            "{:<22} {:<24} {:<7} {:>6} {:>6} {:>6} {:>8} {:>14} {:>8}",
            oracle,
            profile,
            set,
            bucket.rows,
            bucket.agree,
            bucket.ruled.values().sum::<usize>(),
            bucket.mismatch.values().sum::<usize>(),
            bucket.not_computable.values().sum::<usize>(),
            bucket.deferred
        );
    }
}

fn print_summaries(report: &Report) {
    for ((oracle, profile, set), bucket) in &report.table {
        let ruled = bucket.ruled.values().sum::<usize>();
        let mismatch = bucket.mismatch.values().sum::<usize>();
        let not_computable = bucket.not_computable.values().sum::<usize>();
        let decided = bucket.agree + ruled;
        println!(
            "summary {oracle} {profile} {set}: agree={} ruled={} mismatch={} not-computable={} deferred={} agree+ruled={decided}/{}={:.2}%",
            bucket.agree,
            ruled,
            mismatch,
            not_computable,
            bucket.deferred,
            bucket.rows,
            percent(decided, bucket.rows)
        );
    }
}

fn print_exits(report: &Report) {
    let mut all: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_oracle: BTreeMap<String, BTreeMap<String, usize>> = BTreeMap::new();
    for ((oracle, _, _), bucket) in &report.table {
        for (exit, count) in &bucket.exits {
            *all.entry(exit.clone()).or_default() += count;
            *by_oracle
                .entry(oracle.clone())
                .or_default()
                .entry(exit.clone())
                .or_default() += count;
        }
    }
    println!("exit classes (core): {all:?}");
    for (oracle, exits) in by_oracle {
        println!("exit classes {oracle}: {exits:?}");
    }
}

fn print_mismatches(report: &Report) {
    for line in &report.mismatches {
        println!(
            "MISMATCH {} {} {} {} [{}] {} (core code {:?})",
            line.oracle, line.profile, line.set, line.qid, line.class, line.detail, line.core_code
        );
    }
}

fn percent(part: usize, whole: usize) -> f64 {
    if whole == 0 {
        return 0.0;
    }
    let part = u32::try_from(part).unwrap_or(u32::MAX);
    let whole = u32::try_from(whole).unwrap_or(u32::MAX);
    100.0 * f64::from(part) / f64::from(whole)
}

fn print_not_computable_samples(report: &Report) {
    let mut samples: BTreeMap<&str, Vec<&NotComputableLine>> = BTreeMap::new();
    for line in &report.not_computable_rows {
        let sample = samples.entry(line.class).or_default();
        if sample.len() < 5 {
            sample.push(line);
        }
    }
    for (class, rows) in samples {
        for row in rows {
            println!(
                "NOT-COMPUTABLE {} {} {} {} [{}] {}",
                row.oracle, row.profile, row.set, row.qid, class, row.detail
            );
        }
    }
}

fn print_breakdown(label: &str, counts: &BTreeMap<String, usize>) {
    let items: Vec<String> = counts
        .iter()
        .map(|(name, count)| format!("{name}={count}"))
        .collect();
    println!("{label}: {}", items.join(", "));
}

fn ck_17_2(report: &Report) -> Option<(usize, usize, usize, usize)> {
    let bucket = report.table.get(&(
        "robfig-v3.0.1".to_string(),
        "robfig".to_string(),
        "k8s".to_string(),
    ))?;
    let ruled: usize = bucket.ruled.values().sum();
    let decided = bucket.agree + ruled;
    Some((decided, bucket.agree, ruled, bucket.rows))
}

/// The foreign answers must agree with core on acceptance and UTC membership, or be ruled.
#[test]
fn oracle_differential_parse_accepts_and_membership_agree_or_are_ruled() {
    let report = shared_report();
    print_report(report);
    assert!(
        report.mismatches.is_empty(),
        "{} unruled mismatches; see the MISMATCH lines above",
        report.mismatches.len()
    );
    let (decided, agree, ruled, rows) = ck_17_2(report).expect("robfig k8s row exists");
    println!(
        "CK-17-2 robfig-v3.0.1 k8s: agree={agree} ruled={ruled} decided={decided}/{rows} = {:.2}% (parse acceptance + UTC membership; next lists compared in CK-17-3)",
        percent(decided, rows)
    );
    assert_eq!(decided, rows, "CK-17-2 requires agree + ruled = 100%");
}

/// CK-17-3: the next/prev lists and the DST set agree with core or are ruled.
#[test]
fn oracle_differential_next_lists_and_dst_agree_or_are_ruled() {
    let report = shared_report();
    assert!(
        report.mismatches.is_empty(),
        "CK-17-3: {} unruled next-list/DST mismatches; see the MISMATCH lines above",
        report.mismatches.len()
    );
}

/// The divergence file must stay well formed and every ruling must name a known kind.
#[test]
fn oracle_rulings_are_well_formed() {
    let root = repo_root();
    let rulings = load_rulings(&root).expect("divergences.toml loads");
    validate_rulings(&rulings).expect("divergences.toml is well formed");
}

fn answer_value(
    root: &Path,
    manifest: &OracleManifest,
    oracle: &str,
    qid: &str,
) -> Result<Value, String> {
    let entry = manifest
        .oracles
        .iter()
        .find(|entry| entry.oracle == oracle)
        .ok_or_else(|| format!("no manifest entry for {oracle}"))?;
    let path = root.join(&entry.answer_file);
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    for line in text.lines().skip(1) {
        let value: Value =
            serde_json::from_str(line).map_err(|error| format!("{}: {error}", path.display()))?;
        if value.get("qid").and_then(Value::as_str) == Some(qid) {
            return Ok(value);
        }
    }
    Err(format!("{}: no answer for {qid}", entry.answer_file))
}

/// The Quartz 2.5.2 jar loses 2027-05-31 for EC-QZ-079, the DIV-QZ-32 list loss.
#[test]
fn quartz_ec_qz_079_loses_may_31_per_div_qz_32() {
    let root = repo_root();
    let manifest = load_manifest(&root).expect("manifest.json loads");
    let queries = load_queries(&root, &manifest).expect("queries load and are fresh");
    let row = queries
        .get("Q-quartz-000004")
        .expect("EC-QZ-079 query exists");
    assert!(row.query.tags.iter().any(|tag| tag == "ec:EC-QZ-079"));
    let answer = answer_value(&root, &manifest, "quartz-2.5.2", "Q-quartz-000004")
        .expect("EC-QZ-079 answer exists");
    assert_eq!(answer["status"].as_str(), Some("ok"));
    let result: Vec<&str> = answer["result"]
        .as_array()
        .expect("result is an array")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(result.len(), 24);
    assert!(!result.contains(&"2027-05-31T09:00:00Z"));
    assert!(result.contains(&"2028-01-14T09:00:00Z"));
    let core = evaluate_core(row, Profile::Quartz);
    let schedule = core
        .schedule
        .expect("core accepts the EC-QZ-079 expression");
    let nearest = match &schedule.trigger {
        Trigger::Calendar(calendar) => calendar
            .day
            .dom
            .iter()
            .filter(|item| matches!(item, DomItem::NearestWeekday(_)))
            .count(),
        Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => 0,
    };
    assert!(nearest >= 2, "EC-QZ-079 has the two-W shape of DIV-QZ-32");
    let zone = core.zone.expect("the zone resolves");
    let policy = chronotary_core::row("quartz").expect("quartz row exists");
    let mut membership =
        Membership::from_schedule(&schedule, zone, policy).expect("calendar schedule");
    let lost = parse_instant("2027-05-31T09:00:00Z").expect("instant parses");
    assert!(
        membership.fires_at(lost),
        "the jar loses a firing core accepts"
    );
}
