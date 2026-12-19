//! Time-zone types and the cited DST policy table.

pub mod transitions;
pub mod zone;

pub use transitions::{Transition, TransitionCache};
pub use zone::{TZDATA, ZoneRef, ZoneSource, ZoneSpec, lookup};

/// The tzdata release this build was compiled with.
pub fn tzdata_version() -> &'static str {
    TZDATA
}
