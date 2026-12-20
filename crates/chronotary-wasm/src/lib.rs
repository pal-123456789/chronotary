//! JSON-in/JSON-out WebAssembly exports over the certified engine and core.

#![deny(unsafe_code)]
#![warn(missing_docs)]

mod req;

use chronotary_core::json::{
    DecisionOut, ErrorDocument, ExplainOut, LintOut, OccurrencesOut, TranslateOut, VersionOut,
    dialect_label, runtime_label,
};
use chronotary_core::{
    DecideCtx, Diagnostic, Diagnostics, Dialect, ErrorCode, EvalCtx, Limits, LintCtx, Pair,
    ParseOptions, Runtime, Schedule, SourceMeta, ZoneSpec, parse, tz::lookup,
};
use chronotary_engine::OracleCertifier;
use chronotary_engine::ask::{PairQuestion, Question, SideReq};
use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::wasm_bindgen;

use req::{DecideReq, ExplainReq, LintReq, OccurrencesReq, SchedReq, TranslateReq};

/// The hard cap for one request string.
const MAX_REQ: usize = 16 * 1024;
/// The pinned jiff version reported by `version`.
const JIFF_VERSION: &str = "1.1.0";
/// The pinned tz-rs version reported by `version`.
const TZ_RS_VERSION: &str = "0.7.3";
/// The default next-firing count of `explain`.
const DEFAULT_EXPLAIN_COUNT: u64 = 5;
/// The hard cap for one `occurrences` response.
const MAX_OCCURRENCES: u64 = 2000;
/// The fallback when even the error document cannot be encoded.
const FALLBACK_ERROR: &str = "{\"error\":{\"code\":\"E901\",\"name\":\"INTERNAL_INVARIANT\",\"severity\":\"error\",\"message\":\"internal invariant: the error document could not be encoded\"}}";

/// The `chronotary/version/v1` document as a JSON string.
#[wasm_bindgen]
pub fn version() -> String {
    let document = VersionOut::new(
        chronotary_core::VERSION,
        JIFF_VERSION,
        TZ_RS_VERSION,
        chronotary_core::tzdata_version(),
        build_commit(),
    );
    serde_json::to_string(&document).unwrap_or_else(|_| error_json(&internal_error()))
}

/// Runs `eq`, `overlap`, `subset`, `never` or `rare` from a JSON request.
#[wasm_bindgen]
pub fn decide(req: &str) -> String {
    run(req, |request: DecideReq| decide_request(&request))
}

/// Explains one schedule from a JSON request and returns a JSON response.
#[wasm_bindgen]
pub fn explain(req: &str) -> String {
    run(req, |request: ExplainReq| explain_request(&request))
}

/// Lints one schedule from a JSON request and returns a JSON response.
#[wasm_bindgen]
pub fn lint(req: &str) -> String {
    run(req, |request: LintReq| lint_request(&request))
}

/// Translates one schedule from a JSON request and returns a JSON response.
#[wasm_bindgen]
pub fn translate(req: &str) -> String {
    run(req, |request: TranslateReq| translate_request(&request))
}

/// Lists at most 2,000 firings in a window from a JSON request.
#[wasm_bindgen]
pub fn occurrences(req: &str) -> String {
    run(req, |request: OccurrencesReq| occurrences_request(&request))
}

// WHY: JSON strings in and out, so the browser and the CLI share one serde layer and one set of schemas.
fn run<Req, Resp>(req: &str, f: impl FnOnce(Req) -> Result<Resp, Diagnostics>) -> String
where
    Req: DeserializeOwned,
    Resp: Serialize,
{
    if req.len() > MAX_REQ {
        let diagnostics = Diagnostics::one(
            Diagnostic::new(ErrorCode::InputTooLong)
                .arg("len", req.len().to_string())
                .arg("limit", MAX_REQ.to_string()),
        );
        return error_json(&diagnostics);
    }
    match serde_json::from_str::<Req>(req) {
        Err(_) => error_json(&bad_request()),
        Ok(request) => match f(request) {
            Ok(value) => {
                serde_json::to_string(&value).unwrap_or_else(|_| error_json(&internal_error()))
            }
            Err(diagnostics) => error_json(&diagnostics),
        },
    }
}

fn decide_request(request: &DecideReq) -> Result<DecisionOut, Diagnostics> {
    let question = question_for(request)?;
    // WHY: now comes from JavaScript; the core never reads a clock.
    let now = timestamp_from_ms(request.now_ms)?;
    let outcome = chronotary_engine::ask::decide(&question, now, true)?;
    outcome.document(chronotary_core::VERSION)
}

fn question_for(request: &DecideReq) -> Result<PairQuestion, Diagnostics> {
    let op = match request.op.as_str() {
        "eq" => Question::Eq,
        "overlap" => Question::Overlap,
        "subset" => Question::Subset,
        "never" => Question::Never,
        "rare" => Question::Rare,
        _ => return Err(bad_request()),
    };
    let is_pair = matches!(op, Question::Eq | Question::Overlap | Question::Subset);
    if is_pair != request.right.is_some() {
        return Err(bad_request());
    }
    Ok(PairQuestion {
        op,
        left: side_from_sched(&request.left),
        right: request.right.as_ref().map(side_from_sched),
        anchor: None,
        audit: false,
        strict: false,
    })
}

fn explain_request(request: &ExplainReq) -> Result<ExplainOut, Diagnostics> {
    let side = side_req(
        &request.expr,
        request.dialect,
        request.runtime,
        request.tz.as_deref(),
    );
    let now = timestamp_from_ms(request.now_ms)?;
    let count = explain_count(request.count.unwrap_or(DEFAULT_EXPLAIN_COUNT));
    chronotary_engine::ask::explain(&side, now, count)
}

fn explain_count(count: u64) -> usize {
    let cap = Limits::default().max_count;
    usize::try_from(count.min(cap)).unwrap_or(usize::MAX)
}

fn lint_request(request: &LintReq) -> Result<LintOut, Diagnostics> {
    let now = timestamp_from_ms(request.now_ms)?;
    let schedule = parse_single(
        &request.expr,
        request.dialect,
        request.runtime,
        request.tz.as_deref(),
    )?;
    let meta = SourceMeta::default();
    let mut ctx = LintCtx::for_schedule(&schedule, None, now, &meta)?;
    let findings = chronotary_core::lint::lint(&schedule, &mut ctx)?;
    Ok(LintOut::from_findings(
        &findings,
        &request.expr,
        chronotary_core::VERSION,
    ))
}

fn translate_request(request: &TranslateReq) -> Result<TranslateOut, Diagnostics> {
    let now = timestamp_from_ms(request.now_ms)?;
    let from_runtime = request
        .from_runtime
        .unwrap_or_else(|| request.from.default_runtime());
    let to_runtime = request
        .to_runtime
        .unwrap_or_else(|| request.to.default_runtime());
    let from_zone = zone_from(request.tz.as_deref())?;
    let to_zone = zone_from(request.to_tz.as_deref())?;
    let source = parse(
        &request.expr,
        &ParseOptions {
            dialect: request.from,
            runtime: Some(from_runtime),
            zone: from_zone,
            limits: Limits::default(),
        },
    )?;
    let certifier = OracleCertifier;
    let ctx = DecideCtx {
        from: now,
        certifier: Some(&certifier),
        limits: Limits::default(),
        policies: Pair {
            left: None,
            right: None,
        },
        anchor: None,
    };
    let outcome = chronotary_core::translate::translate(
        &source,
        request.to,
        Some(to_runtime),
        to_zone.as_ref(),
        &ctx,
    )?;
    Ok(TranslateOut::from_outcome(
        &outcome,
        request.from,
        request.to,
        &source.source,
        chronotary_core::VERSION,
    ))
}

fn occurrences_request(request: &OccurrencesReq) -> Result<OccurrencesOut, Diagnostics> {
    let max = request.max.unwrap_or(MAX_OCCURRENCES);
    if max == 0 || max > MAX_OCCURRENCES {
        return Err(occurrences_limit(max));
    }
    let from = timestamp_from_ms(request.from_ms)?;
    let to = timestamp_from_ms(request.to_ms)?;
    let schedule = side_schedule(&request.left)?;
    let ctx = EvalCtx::for_schedule(&schedule, None, None, occurrence_limits())?;
    let _ = chronotary_core::count(&schedule, from, to, &ctx)?;
    let wanted = usize::try_from(max).unwrap_or(usize::MAX);
    let mut occurrences = Vec::new();
    let mut truncated = false;
    for occurrence in chronotary_core::iter(&schedule, from, &ctx)? {
        if occurrence.instant >= to {
            break;
        }
        if occurrences.len() >= wanted {
            truncated = true;
            break;
        }
        occurrences.push(occurrence);
    }
    Ok(OccurrencesOut::new(
        dialect_label(schedule.dialect),
        runtime_label(schedule.runtime),
        ctx.zone().name(),
        ctx.row().id,
        &occurrences,
        truncated,
        chronotary_core::VERSION,
    ))
}

fn occurrence_limits() -> Limits {
    Limits {
        max_count: chronotary_core::limits::HARD_MAX_COUNT,
        max_window_years: 100,
        ..Limits::default()
    }
}

fn occurrences_limit(max: u64) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::SearchBudget);
    diagnostic.message = format!("max {max} is outside the supported range 1-{MAX_OCCURRENCES}");
    diagnostic.hint = Some(format!("max must be between 1 and {MAX_OCCURRENCES}"));
    Diagnostics::one(diagnostic)
}

fn side_from_sched(schedule: &SchedReq) -> SideReq {
    side_req(
        &schedule.expr,
        schedule.dialect,
        schedule.runtime,
        schedule.tz.as_deref(),
    )
}

fn side_req(expr: &str, dialect: Dialect, runtime: Option<Runtime>, tz: Option<&str>) -> SideReq {
    SideReq {
        expr: expr.to_string(),
        dialect,
        runtime,
        tz: normalize_zone(tz),
        policy: None,
    }
}

fn normalize_zone(tz: Option<&str>) -> Option<String> {
    match tz {
        None | Some("") => None,
        Some(text) => Some(text.to_string()),
    }
}

fn zone_from(tz: Option<&str>) -> Result<Option<ZoneSpec>, Diagnostics> {
    match tz {
        None | Some("") => Ok(None),
        Some(text) => lookup(text)
            .map(|(zone, _warnings)| Some(zone.spec().clone()))
            .map_err(Diagnostics::one),
    }
}

fn side_schedule(schedule: &SchedReq) -> Result<Schedule, Diagnostics> {
    parse_single(
        &schedule.expr,
        schedule.dialect,
        schedule.runtime,
        schedule.tz.as_deref(),
    )
}

fn parse_single(
    expr: &str,
    dialect: Dialect,
    runtime: Option<Runtime>,
    tz: Option<&str>,
) -> Result<Schedule, Diagnostics> {
    let zone = zone_from(tz)?;
    parse(
        expr,
        &ParseOptions {
            dialect,
            runtime,
            zone,
            limits: Limits::default(),
        },
    )
}

fn timestamp_from_ms(now_ms: i64) -> Result<Timestamp, Diagnostics> {
    if now_ms < 0 {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::InstantOutOfRange,
        )));
    }
    Timestamp::from_millisecond(now_ms)
        .map_err(|_| Diagnostics::one(Diagnostic::new(ErrorCode::InstantOutOfRange)))
}

fn bad_request() -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::BadRequestJson))
}

fn internal_error() -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::InternalInvariant)
            .arg("why", "the response document could not be encoded"),
    )
}

fn error_json(diagnostics: &Diagnostics) -> String {
    match ErrorDocument::from_diagnostics(diagnostics) {
        Some(document) => match serde_json::to_string(&document) {
            Ok(text) => text,
            Err(_) => FALLBACK_ERROR.to_string(),
        },
        None => FALLBACK_ERROR.to_string(),
    }
}

fn build_commit() -> &'static str {
    let commit = match option_env!("CHRONOTARY_COMMIT") {
        Some(value) if !value.is_empty() => value,
        _ => return "dev",
    };
    let mut end = commit.len().min(12);
    while end > 0 && !commit.is_char_boundary(end) {
        end = end.saturating_sub(1);
    }
    match commit.get(..end) {
        Some(prefix) => prefix,
        None => commit,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    const DEMO_NOW_MS: i64 = 1_797_616_800_000;
    const PARITY_REQ: &str = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#;
    const DEMO_NOW: &str = "2026-12-18T18:00:00Z";

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).expect("the response must be valid JSON")
    }

    /// A malformed JSON request must become an E302 document, never a panic.
    /// EC-WASM-003
    #[test]
    fn t_19_003_decide_rejects_malformed_json_with_e302() {
        let value = parsed(&decide("{not json"));
        assert_eq!(value["error"]["code"], "E302");
        assert_eq!(value["error"]["name"], "BAD_REQUEST_JSON");
    }

    /// A request over the 16 KiB boundary must be refused before parsing.
    /// EC-WASM-004
    #[test]
    fn t_19_004_request_over_the_limit_returns_e002() {
        let huge = "x".repeat(17 * 1024);
        let value = parsed(&decide(&huge));
        assert_eq!(value["error"]["code"], "E002");
        assert_eq!(value["error"]["name"], "INPUT_TOO_LONG");
    }

    /// The unknown key `nowms` must be refused, not silently ignored.
    /// EC-WASM-015
    #[test]
    fn t_19_010_unknown_request_key_returns_e302() {
        let request = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000,"nowms":1}"#;
        let value = parsed(&decide(request));
        assert_eq!(value["error"]["code"], "E302");
    }

    /// A negative `now_ms` must be refused with E111 rather than printing a pre-1970 instant.
    /// EC-WASM-018
    #[test]
    fn t_19_011_negative_now_ms_returns_e111() {
        let request = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":-1}"#;
        let value = parsed(&decide(request));
        assert_eq!(value["error"]["code"], "E111");
    }

    /// A bidi override in an expression must come back escaped in the error echo.
    /// EC-WASM-006
    #[test]
    fn t_19_006_bidi_override_echo_is_escaped() {
        let request = r#"{"op":"eq","left":{"expr":"0 * * * *\u202e","dialect":"vixie"},"right":{"expr":"0 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#;
        let value = parsed(&decide(request));
        assert_eq!(value["error"]["code"], "E004");
        assert_eq!(value["error"]["echo"], "0 * * * *\\u{202e}");
    }

    /// The parity request must produce the decide/v1 equality document.
    #[test]
    fn parity_request_is_an_exact_period_proof() {
        let value = parsed(&decide(PARITY_REQ));
        assert_eq!(value["schema"], "chronotary/decide/v1");
        assert_eq!(value["question"], "eq");
        assert_eq!(value["result"], true);
        assert_eq!(value["left"]["runtime"], "cronie");
        assert_eq!(value["left"]["zone"], "UTC");
        assert_eq!(value["evidence"]["kind"], "exact-period-proof");
        assert_eq!(
            value["evidence"]["text"],
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
        assert!(value["witness"].is_null());
    }

    /// Every decision question must map to its own decide/v1 document.
    #[test]
    fn every_decision_question_returns_its_document_shape() {
        let overlap = parsed(&decide(
            r#"{"op":"overlap","left":{"expr":"0 0 * * *","dialect":"vixie"},"right":{"expr":"0 12 * * *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(overlap["question"], "overlap");
        assert_eq!(overlap["result"], false);
        let subset = parsed(&decide(
            r#"{"op":"subset","left":{"expr":"0 0 * * *","dialect":"vixie"},"right":{"expr":"0 0-23 * * *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(subset["question"], "subset");
        assert_eq!(subset["result"], true);
        let rare = parsed(&decide(
            r#"{"op":"rare","left":{"expr":"0 0 29 2 *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(rare["question"], "rare");
        assert_eq!(rare["firings_per_400y"], 97);
        assert_eq!(rare["longest_gap_days"], 2921);
    }

    /// A pair question without a right side, and a single question with one, are E302.
    #[test]
    fn decision_request_shape_mismatches_are_e302() {
        let missing = parsed(&decide(
            r#"{"op":"eq","left":{"expr":"0 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(missing["error"]["code"], "E302");
        let extra = parsed(&decide(
            r#"{"op":"never","left":{"expr":"0 * * * *","dialect":"vixie"},"right":{"expr":"0 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(extra["error"]["code"], "E302");
        let unknown = parsed(&decide(
            r#"{"op":"same","left":{"expr":"0 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#,
        ));
        assert_eq!(unknown["error"]["code"], "E302");
    }

    /// A never request must use the decide/v1 single-subject shape.
    #[test]
    fn never_request_returns_the_single_subject_document() {
        let request = r#"{"op":"never","left":{"expr":"0 0 30 2 *","dialect":"vixie"},"now_ms":1797616800000}"#;
        let value = parsed(&decide(request));
        assert_eq!(value["schema"], "chronotary/decide/v1");
        assert_eq!(value["question"], "never");
        assert_eq!(value["result"], true);
        assert_eq!(value["subject"]["expr"], "0 0 30 2 *");
        assert!(value["first"].is_null());
    }

    /// Explain must return the explain/v1 document with next firings.
    #[test]
    fn explain_returns_the_explain_document() {
        let request =
            r#"{"expr":"0 9 * * MON-FRI/2","dialect":"k8s","now_ms":1797616800000,"count":3}"#;
        let value = parsed(&explain(request));
        assert_eq!(value["schema"], "chronotary/explain/v1");
        assert_eq!(
            value["text"],
            "at 09:00 on Monday, Wednesday and Friday in UTC"
        );
        assert_eq!(value["next"].as_array().map(Vec::len), Some(3));
        assert_eq!(value["next"][0]["utc"], "2026-12-21T09:00:00Z");
    }

    /// A huge explain count must be capped at the library maximum.
    /// EC-WASM-019
    #[test]
    fn t_19_012_explain_count_is_capped_at_the_library_max() {
        let request =
            r#"{"expr":"* * * * *","dialect":"vixie","now_ms":1797616800000,"count":100000}"#;
        let value = parsed(&explain(request));
        assert_eq!(value["schema"], "chronotary/explain/v1");
        assert_eq!(value["next"].as_array().map(Vec::len), Some(1000));
    }

    /// Lint must return the lint/v1 document and the CP028 finding.
    #[test]
    fn lint_returns_the_either_day_finding() {
        let request = r#"{"expr":"0 9 1-7 * 1","dialect":"vixie","now_ms":1797616800000}"#;
        let value = parsed(&lint(request));
        assert_eq!(value["schema"], "chronotary/lint/v1");
        let findings = value["findings"].as_array().expect("findings array");
        let cp028 = findings
            .iter()
            .find(|finding| finding["rule"] == "CP028")
            .expect("CP028 finding");
        assert_eq!(cp028["slug"], "either-day-trap");
        assert_eq!(cp028["severity"], "warning");
        assert!(
            cp028["message"]
                .as_str()
                .is_some_and(|message| message.contains("124 days in 2027"))
        );
        assert!(!cp028["evidence"].is_null());
    }

    /// Translate must return the proved line and the refusal proof.
    #[test]
    fn translate_returns_the_proved_line_and_the_refusal() {
        let proved = parsed(&translate(
            r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"vixie","now_ms":1797616800000}"#,
        ));
        assert_eq!(proved["schema"], "chronotary/translate/v1");
        assert_eq!(proved["outcome"], "translated");
        assert_eq!(proved["output"], "0 9 */31,2-7 * 1");
        let refused = parsed(&translate(
            r#"{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"k8s","now_ms":1797616800000}"#,
        ));
        assert_eq!(refused["outcome"], "refused");
        assert_eq!(refused["refusal"]["reason"], "no_line");
        let no_line = &refused["refusal"]["no_line"];
        assert_eq!(no_line["kind"], "days");
        assert_eq!(no_line["parts"][0]["runs_on"], "2027-01-04");
    }

    /// Occurrences must cap the list at 2,000 and mark the response truncated.
    /// EC-WASM-020
    #[test]
    fn t_19_013_occurrences_are_capped_and_truncated() {
        let request = format!(
            r#"{{"left":{{"expr":"* * * * *","dialect":"vixie"}},"from_ms":{DEMO_NOW_MS},"to_ms":{},"max":2000}}"#,
            DEMO_NOW_MS + 30 * 86_400_000
        );
        let value = parsed(&occurrences(&request));
        assert_eq!(value["schema"], "chronotary/occurrences/v1");
        assert_eq!(value["occurrences"].as_array().map(Vec::len), Some(2000));
        assert_eq!(value["truncated"], true);
        assert_eq!(value["occurrences"][0]["utc"], "2026-12-18T18:00:00Z");
    }

    /// The 30-day timeline data must expose the runtime difference at its witness instant.
    /// T-19-014
    #[test]
    fn t_19_014_occurrences_feed_the_thirty_day_timeline() {
        let from = DEMO_NOW_MS;
        let to = from + 30 * 86_400_000;
        let left = parsed(&occurrences(&format!(
            r#"{{"left":{{"expr":"0 0 */2 * 1","dialect":"vixie"}},"from_ms":{from},"to_ms":{to},"max":2000}}"#
        )));
        let right = parsed(&occurrences(&format!(
            r#"{{"left":{{"expr":"0 0 */2 * 1","dialect":"k8s"}},"from_ms":{from},"to_ms":{to},"max":2000}}"#
        )));
        assert_eq!(left["schema"], "chronotary/occurrences/v1");
        assert_eq!(right["schema"], "chronotary/occurrences/v1");
        let witness = "2026-12-19T00:00:00Z";
        let has = |document: &Value, utc: &str| {
            document["occurrences"]
                .as_array()
                .is_some_and(|list| list.iter().any(|item| item["utc"] == utc))
        };
        assert!(!has(&left, witness), "cronie must not fire at the witness");
        assert!(has(&right, witness), "Kubernetes must fire at the witness");
        assert_eq!(left["truncated"], false);
        assert_eq!(right["truncated"], false);
    }

    /// An occurrences cap above 2,000 must be refused, not silently clamped.
    #[test]
    fn occurrences_reject_a_cap_above_two_thousand() {
        let request = format!(
            r#"{{"left":{{"expr":"* * * * *","dialect":"vixie"}},"from_ms":{DEMO_NOW_MS},"to_ms":{},"max":2001}}"#,
            DEMO_NOW_MS + 86_400_000
        );
        let value = parsed(&occurrences(&request));
        assert_eq!(value["error"]["code"], "E120");
    }

    /// The version export must carry the pinned versions and tzdata release.
    #[test]
    fn version_json_reports_the_pinned_metadata() {
        let value = parsed(&version());
        assert_eq!(value["schema"], "chronotary/version/v1");
        assert_eq!(value["chronotary"], chronotary_core::VERSION);
        assert_eq!(value["tzdata"], "2026f");
        assert_eq!(value["jiff"], "1.1.0");
        assert_eq!(value["tz_rs"], "0.7.3");
        assert_eq!(value["tzdb_data"], "2026f");
        assert!(!value["commit"].as_str().unwrap_or("").is_empty());
    }

    /// The demo clock used by the playground must be the documented instant.
    #[test]
    fn demo_clock_is_the_documented_instant() {
        let now = timestamp_from_ms(DEMO_NOW_MS).expect("demo clock is in range");
        assert_eq!(now.to_string(), DEMO_NOW);
    }
}
