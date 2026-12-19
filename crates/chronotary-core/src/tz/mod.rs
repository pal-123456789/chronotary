//! Time-zone types and the cited DST policy table.

pub mod classify;
pub mod engine_bugs;
pub mod policy;
pub mod resolve;
pub mod transitions;
pub mod zone;

pub use classify::{Classified, WallClass, classify};
pub use engine_bugs::{
    EngineBug, catchup_starts, catchup_transition_in, changeover_bug_in, changeover_bug_touching,
    changeover_warning, engine_bug, repeated_start_warning, transition_local_date,
    weekday_forward_bug,
};
pub use policy::{
    FoldPolicy, GapPolicy, PolicyRow, PolicySelection, ROWS, default_row, parse_policy,
    policy_table, row,
};
pub use resolve::{DstNote, Resolved, resolve};
pub use transitions::{Transition, TransitionCache};
pub use zone::{TZDATA, ZoneRef, ZoneSource, ZoneSpec, lookup};

/// The tzdata release this build was compiled with.
pub fn tzdata_version() -> &'static str {
    TZDATA
}
