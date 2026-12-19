//! Request shapes at the JSON boundary.

use chronotary_core::{Dialect, Runtime};
use serde::Deserialize;

/// One schedule inside a request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SchedReq {
    /// The schedule expression.
    pub(crate) expr: String,
    /// The dialect name, deserialized through core's kebab-case enum.
    pub(crate) dialect: Dialect,
    /// The optional runtime override.
    #[serde(default)]
    pub(crate) runtime: Option<Runtime>,
    /// The optional zone name; absent or empty means UTC.
    #[serde(default)]
    pub(crate) tz: Option<String>,
}

/// A decision request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DecideReq {
    /// The operation name: `eq`, `overlap`, `subset`, `never` or `rare`.
    pub(crate) op: String,
    /// The left-hand (or single) schedule.
    pub(crate) left: SchedReq,
    /// The right-hand schedule for the pair questions.
    #[serde(default)]
    pub(crate) right: Option<SchedReq>,
    /// The caller's clock in milliseconds since the Unix epoch.
    pub(crate) now_ms: i64,
}

/// An explain request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ExplainReq {
    /// The schedule expression.
    pub(crate) expr: String,
    /// The dialect name.
    pub(crate) dialect: Dialect,
    /// The optional runtime override.
    #[serde(default)]
    pub(crate) runtime: Option<Runtime>,
    /// The optional zone name; absent or empty means UTC.
    #[serde(default)]
    pub(crate) tz: Option<String>,
    /// The caller's clock in milliseconds since the Unix epoch.
    pub(crate) now_ms: i64,
    /// The requested next-firing count; capped by the library limit.
    #[serde(default)]
    pub(crate) count: Option<u64>,
}

/// A lint request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LintReq {
    /// The schedule expression.
    pub(crate) expr: String,
    /// The dialect name.
    pub(crate) dialect: Dialect,
    /// The optional runtime override.
    #[serde(default)]
    pub(crate) runtime: Option<Runtime>,
    /// The optional zone name; absent or empty means UTC.
    #[serde(default)]
    pub(crate) tz: Option<String>,
    /// The caller's clock in milliseconds since the Unix epoch.
    pub(crate) now_ms: i64,
}

/// A translate request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TranslateReq {
    /// The source expression.
    pub(crate) expr: String,
    /// The source dialect.
    pub(crate) from: Dialect,
    /// The target dialect.
    pub(crate) to: Dialect,
    /// The optional source runtime override.
    #[serde(default)]
    pub(crate) from_runtime: Option<Runtime>,
    /// The optional target runtime override.
    #[serde(default)]
    pub(crate) to_runtime: Option<Runtime>,
    /// The optional source zone name.
    #[serde(default)]
    pub(crate) tz: Option<String>,
    /// The optional target zone name.
    #[serde(default)]
    pub(crate) to_tz: Option<String>,
    /// The caller's clock in milliseconds since the Unix epoch.
    pub(crate) now_ms: i64,
}

/// An occurrences request.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct OccurrencesReq {
    /// The single schedule.
    pub(crate) left: SchedReq,
    /// The inclusive window start in milliseconds since the Unix epoch.
    pub(crate) from_ms: i64,
    /// The exclusive window end in milliseconds since the Unix epoch.
    pub(crate) to_ms: i64,
    /// The maximum number of firings to return; at most 2,000.
    #[serde(default)]
    pub(crate) max: Option<u64>,
}
