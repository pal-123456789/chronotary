//! Time-zone types and the cited DST policy table.

pub mod zone;

pub use zone::{TZDATA, ZoneRef, ZoneSource, ZoneSpec, lookup};

/// The tzdata release this build was compiled with.
pub fn tzdata_version() -> &'static str {
    TZDATA
}
