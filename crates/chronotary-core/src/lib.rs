//! Core contracts for Chronotary: dialects, runtimes and zone specifications.

#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::missing_errors_doc
    )
)]

/// The build version: `CHRONOTARY_VERSION` at compile time, else the package version.
pub const VERSION: &str = match option_env!("CHRONOTARY_VERSION") {
    Some(value) => value,
    None => env!("CARGO_PKG_VERSION"),
};

mod dialect_aws;
mod dialect_gha;
mod dialect_k8s;
mod dialect_quartz;
mod dialect_spring;
mod dialect_systemd;
mod dialect_vixie;
mod english;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        unused_imports,
        reason = "INVARIANT: calendar math is the shared implementation that occurrence, decide and lint consume"
    )
)]
pub(crate) mod cal;

pub mod certify;
pub mod decide;
pub mod dialect;
pub mod diff;
pub mod error;
pub mod escape;
mod explain;
pub(crate) mod hint;
pub mod ir;
#[cfg(feature = "serde")]
pub mod json;
pub mod limits;
pub mod lint;
pub mod occur;
pub mod precheck;
pub mod replay;
pub mod span;
pub(crate) mod synth;
pub mod translate;
pub mod tz;
mod why;

pub(crate) mod cursor;
pub(crate) mod field;

/// Kani bounded proofs; compiled only by Kani and never by an ordinary build.
#[cfg(kani)]
mod proofs;

pub use certify::{Certifier, CertifyError};
pub use decide::{
    Certification, DecideCtx, EqVerdict, Evidence, NeverVerdict, OverlapVerdict, Pair, RareVerdict,
    SubsetVerdict, Witness, decide_eq, decide_never, decide_overlap, decide_rare, decide_subset,
};
pub use dialect::{Dialect, ParseOptions, Runtime, parse};
pub use diff::{DiffPiece, DiffVerdict, Synthesis, diff};
pub use error::{
    Code, CodeInfo, Diagnostic, Diagnostics, ErrorCode, ExitClass, Severity, Side, WarningCode,
};
pub use escape::escape_for_display;
pub use explain::{Explanation, explain, rare_narrative};
pub use ir::{
    Bits7, Bits12, Bits24, Bits31, Bits60, CalendarSpec, CanonicalKey, DayCombine, DayRule,
    DomItem, DowItem, DstClass, FieldOrigin, LintId, NearestWeekdayBase, ParseNote, RenderError,
    Resolution, Schedule, SyntaxFlags, Trigger, Weekday, YearSpec, to_dialect_text,
};
pub use limits::Limits;
pub use lint::fix::{FixCandidate, FixKind, fix_candidates};
pub use lint::{
    Confidence, LineEnding, LintCtx, LintFinding, RuleKind, RuleMeta, ScheduleRef, SourceKind,
    SourceMeta, lint, rules,
};
pub use occur::{
    EvalCtx, NoNextReason, Occurrence, OccurrenceIter, SodSet, TimeSet, contains, count, iter,
    next, next_with_reason, prev,
};
pub use precheck::precheck;
pub use replay::{ReplayAround, ReplayCell, ReplayRow, ReplayVerdict, replay};
pub use span::{Span, char_col, utf16_col};
pub use synth::{Blocked, NoLine, NoLinePart};
pub use translate::{RefusalReason, TranslateOutcome, translate};
pub use tz::{
    Classified, DstNote, EngineBug, FoldPolicy, GapPolicy, PolicyRow, PolicySelection, ROWS,
    Resolved, Transition, TransitionCache, WallClass, ZoneRef, ZoneSource, ZoneSpec,
    catchup_starts, catchup_transition_in, changeover_bug_in, changeover_bug_touching,
    changeover_warning, classify, default_row, engine_bug, lookup, parse_policy, policy_table,
    repeated_start_warning, resolve, row, transition_local_date, tzdata_version,
    weekday_forward_bug,
};
pub use why::{Field, WhyStep, WhyTrace, steps_text, why};
