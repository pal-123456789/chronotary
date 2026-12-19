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

/// A decision request: equality or never-fires in this build.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DecideReq {
    /// The operation name.
    pub(crate) op: String,
    /// The left-hand (or single) schedule.
    pub(crate) left: SchedReq,
    /// The right-hand schedule for `eq`.
    #[serde(default)]
    pub(crate) right: Option<SchedReq>,
    /// The caller's clock in milliseconds since the Unix epoch.
    pub(crate) now_ms: i64,
}
