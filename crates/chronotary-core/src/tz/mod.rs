//! Time-zone types and the cited DST policy table.

pub mod classify;
pub mod policy;
pub mod resolve;
pub mod transitions;
pub mod zone;

pub use classify::{Classified, WallClass, classify};
pub use policy::{FoldPolicy, GapPolicy, PolicyRow, ROWS, default_row, policy_table, row};
pub use resolve::{DstNote, Resolved, resolve};
pub use transitions::{Transition, TransitionCache};
pub use zone::{TZDATA, ZoneRef, ZoneSource, ZoneSpec, lookup};

/// The tzdata release this build was compiled with.
pub fn tzdata_version() -> &'static str {
    TZDATA
}
