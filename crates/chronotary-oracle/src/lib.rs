//! Independent oracle for Chronotary: a naive plain-data model, its own civil
//! arithmetic and a direct per-date matcher.
//!
//! The oracle shares no code and no time-zone library with the core.

// WHY: this crate must not share code or tz libraries with core; a shared bug would certify itself.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod civil;
pub mod matcher;
pub mod model;

pub use model::{OCombine, ODom, ODow, OZone, OracleError, OracleSchedule};

/// The tz database release the oracle is built and tested against.
pub const TZDATA_VERSION: &str = "2026f";

#[cfg(test)]
mod tests {
    use super::TZDATA_VERSION;

    /// The version guard keeps the oracle's bundled tz data on the same release as core.
    /// EC-ORA-001
    #[test]
    fn t_11_001_tzdata_version_is_the_pinned_2026f_release() {
        assert_eq!(TZDATA_VERSION, "2026f");
        assert_eq!(tzdb_data::VERSION, TZDATA_VERSION);
    }
}
