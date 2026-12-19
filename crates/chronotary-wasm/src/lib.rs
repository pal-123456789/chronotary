//! JSON-in/JSON-out WebAssembly exports over the certified decider.

#![deny(unsafe_code)]
#![warn(missing_docs)]

mod req;

use chronotary_core::json::{EqOut, ErrorDocument, NeverOut, VersionOut};
use chronotary_core::{
    DecideCtx, Diagnostic, Diagnostics, ErrorCode, Limits, Pair, ParseOptions, Schedule, Side,
    decide_eq, decide_never, escape_for_display, parse, tz::lookup,
};
use chronotary_engine::OracleCertifier;
use jiff::Timestamp;
use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::wasm_bindgen;

use req::{DecideReq, SchedReq};

/// The hard cap for one request string.
const MAX_REQ: usize = 16 * 1024;
/// The pinned jiff version reported by `version`.
const JIFF_VERSION: &str = "1.1.0";
/// The pinned tz-rs version reported by `version`.
const TZ_RS_VERSION: &str = "0.7.3";
/// The fallback when even the error document cannot be encoded.
const FALLBACK_ERROR: &str = "{\"error\":{\"code\":\"E901\",\"name\":\"INTERNAL_INVARIANT\",\"severity\":\"error\",\"message\":\"internal invariant: the error document could not be encoded\"}}";

/// The `chronotary/version/v1` document as a JSON string.
#[wasm_bindgen]
pub fn version() -> String {
    let document = VersionOut::new(
        env!("CARGO_PKG_VERSION"),
        JIFF_VERSION,
        TZ_RS_VERSION,
        chronotary_core::tzdata_version(),
        build_commit(),
    );
    serde_json::to_string(&document).unwrap_or_else(|_| error_json(&internal_error()))
}

/// Runs `eq` or `never` from a JSON request and returns a JSON response.
#[wasm_bindgen]
pub fn decide(req: &str) -> String {
    run(req, |request: DecideReq| decide_request(&request))
}

/// The shared response wrapper: each variant serializes as its own document.
#[derive(Serialize)]
#[serde(untagged)]
enum DecideOutput {
    /// An equality document.
    Eq(EqOut),
    /// A never-fires document.
    Never(NeverOut),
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

fn decide_request(request: &DecideReq) -> Result<DecideOutput, Diagnostics> {
    // WHY: now comes from JavaScript; the core never reads a clock.
    let from = timestamp_from_ms(request.now_ms)?;
    let certifier = OracleCertifier;
    match request.op.as_str() {
        "eq" => {
            let Some(right) = request.right.as_ref() else {
                return Err(bad_request());
            };
            let left = parse_schedule(&request.left, Some(Side::Left))?;
            let right = parse_schedule(right, Some(Side::Right))?;
            let ctx = DecideCtx {
                from,
                certifier: Some(&certifier),
                limits: Limits::default(),
                policies: Pair {
                    left: None,
                    right: None,
                },
                anchor: None,
            };
            let verdict = decide_eq(&left, &right, &ctx)?;
            Ok(DecideOutput::Eq(EqOut::from_verdict(
                &left,
                &right,
                &verdict,
                env!("CARGO_PKG_VERSION"),
            )))
        }
        "never" => {
            let subject = parse_schedule(&request.left, None)?;
            let ctx = DecideCtx {
                from,
                certifier: Some(&certifier),
                limits: Limits::default(),
                policies: Pair {
                    left: None,
                    right: None,
                },
                anchor: None,
            };
            let verdict = decide_never(&subject, &ctx)?;
            Ok(DecideOutput::Never(NeverOut::from_verdict(
                &subject,
                &verdict,
                env!("CARGO_PKG_VERSION"),
            )))
        }
        _ => Err(bad_request()),
    }
}

fn parse_schedule(request: &SchedReq, side: Option<Side>) -> Result<Schedule, Diagnostics> {
    let runtime = request
        .runtime
        .unwrap_or_else(|| request.dialect.default_runtime());
    let zone = match request.tz.as_deref() {
        None | Some("") => None,
        Some(text) => Some(parse_zone(text)?),
    };
    parse(
        &request.expr,
        &ParseOptions {
            dialect: request.dialect,
            runtime: Some(runtime),
            zone,
            limits: Limits::default(),
        },
    )
    .map_err(|diagnostics| tag_diagnostics(diagnostics, side, &request.expr))
}

fn parse_zone(text: &str) -> Result<chronotary_core::ZoneSpec, Diagnostics> {
    lookup(text)
        .map(|(zone, _warnings)| zone.spec().clone())
        .map_err(Diagnostics::one)
}

fn tag_diagnostics(mut diagnostics: Diagnostics, side: Option<Side>, expr: &str) -> Diagnostics {
    for diagnostic in &mut diagnostics.0 {
        if let Some(side) = side {
            diagnostic.side = Some(side);
        }
        if diagnostic.echo.is_none() {
            diagnostic.echo = Some(escape_for_display(expr).into_owned());
        }
    }
    diagnostics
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

    const PARITY_REQ: &str = r#"{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000}"#;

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

    /// The version export must carry the pinned versions and tzdata release.
    #[test]
    fn version_json_reports_the_pinned_metadata() {
        let value = parsed(&version());
        assert_eq!(value["schema"], "chronotary/version/v1");
        assert_eq!(value["chronotary"], env!("CARGO_PKG_VERSION"));
        assert_eq!(value["tzdata"], "2026f");
        assert_eq!(value["jiff"], "1.1.0");
        assert_eq!(value["tz_rs"], "0.7.3");
        assert_eq!(value["tzdb_data"], "2026f");
        assert!(!value["commit"].as_str().unwrap_or("").is_empty());
    }
}
