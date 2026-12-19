//! The one sampling switch for slow suites.
//!
//! Every sampling branch (differential lines, small-scope strings, the
//! exhaustive Hinnant range) calls `full_run()`, so a new branch cannot appear
//! without the README disclosure test T-18-204 seeing it.

/// True when every line must run: release builds, or `CHRONOTARY_SLOW_TESTS=1`
/// in debug.
pub fn full_run() -> bool {
    !cfg!(debug_assertions)
        || std::env::var("CHRONOTARY_SLOW_TESTS").is_ok_and(|value| value == "1")
}
