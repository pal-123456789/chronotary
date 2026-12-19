//! The lint rule registry: one row of data plus one check function per rule.

use crate::error::{Diagnostics, Severity};
use crate::ir::{LintId, Schedule};

use super::rules::{
    cp003_dom_dow_or_trap, cp004_star_step_quirk, cp011_month_end_skip,
    cp012_weekday_numbering_paste,
};
use super::{Confidence, LintCtx, LintFinding};

/// How a rule reaches its verdict.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// Uses the decider, occurrence engine or `DaySet`.
    Decided,
    /// A documented runtime fact.
    Cited,
    /// A heuristic about likely intent.
    Heuristic,
}

/// One registered rule: its metadata and its check function.
pub(crate) struct RuleSpec {
    pub id: LintId,
    pub severity: Severity,
    pub confidence: Confidence,
    pub help: &'static str,
    pub check: fn(&Schedule, &mut LintCtx<'_>) -> Result<Vec<LintFinding>, Diagnostics>,
}

/// The rules owned by this lane, in id order; P-030 extends this table.
pub(crate) const RULES: &[RuleSpec] = &[
    RuleSpec {
        id: LintId::CP003,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        help: "Restrict only one day field, or check `chronotary explain`.",
        check: cp003_dom_dow_or_trap::check,
    },
    RuleSpec {
        id: LintId::CP004,
        severity: Severity::Warning,
        confidence: Confidence::Certain,
        help: "Write `1-31/2` for OR everywhere, or drop one day field.",
        check: cp004_star_step_quirk::check,
    },
    RuleSpec {
        id: LintId::CP011,
        severity: Severity::Note,
        confidence: Confidence::Certain,
        help: "Use `L` (Quartz) or a different day if a run every month is needed.",
        check: cp011_month_end_skip::check,
    },
    RuleSpec {
        id: LintId::CP012,
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        help: "Use names (`MON-FRI`).",
        check: cp012_weekday_numbering_paste::check,
    },
];
