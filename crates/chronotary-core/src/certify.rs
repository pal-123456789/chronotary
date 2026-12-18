//! The oracle certification hook implemented by `chronotary-engine`.

use crate::ir::Schedule;
use crate::tz::ZoneSpec;

/// Re-evaluates schedule firings through an independent implementation.
pub trait Certifier {
    /// Re-checks whether `s` fires at `instant` under policy row `row_id`.
    fn fires_at(
        &self,
        s: &Schedule,
        zone: &ZoneSpec,
        row_id: &str,
        instant: i64,
    ) -> Result<bool, CertifyError>;

    /// Returns the certifier's trace at `instant`, printed beside core's trace on a mismatch.
    fn explain_at(&self, s: &Schedule, zone: &ZoneSpec, row_id: &str, instant: i64) -> String;

    /// The implementation name shown in certified answers.
    fn name(&self) -> &'static str;
}

/// Why the certifier could not answer for an instant.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CertifyError {
    /// The schedule uses a construct the certifier does not model.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The named zone could not be loaded by the certifier.
    #[error("zone: {0}")]
    Zone(String),
    /// The policy row leaves this instant's answer to the runtime.
    #[error("runtime-dependent policy row: {row}")]
    RuntimeDependent {
        /// The policy row id whose cell is uncited.
        row: &'static str,
    },
}
