//! Text rendering for `--audit` and the selftest audit group.

use std::io::Write;

use chronotary_core::dialect::{Dialect, Runtime};
use chronotary_engine::ask::{AuditReport, PairQuestion, Question, SideReq, decide};
use jiff::Timestamp;

/// The result of the selftest audit group.
pub(crate) struct AuditGroup {
    /// Number of fixed pairs run.
    pub(crate) pairs: usize,
    /// Number of pairs whose audit was applicable and agreed.
    pub(crate) agreed: usize,
    /// Failure lines; empty when every pair agreed.
    pub(crate) mismatches: Vec<String>,
}

/// Write the audit lines of one decision in text mode.
pub(crate) fn write_audit(report: Option<&AuditReport>, out: &mut dyn Write) {
    let Some(AuditReport::Cycle(cycle)) = report else {
        return;
    };
    let _ = writeln!(
        out,
        "audited: 146097 days, {} differences",
        cycle.differing_days
    );
    if let Some(day) = cycle.first_differing_day {
        let _ = writeln!(out, "audit: first differing day {}", audit_day_text(day));
    }
}

/// Format a cycle day as `YYYY-MM-DD`.
pub(crate) fn audit_day_text(day: u32) -> String {
    let (year, month, date) = chronotary_oracle::civil::civil(i64::from(day));
    format!("{year:04}-{month:02}-{date:02}")
}

fn side(expr: &str) -> SideReq {
    SideReq {
        expr: expr.to_string(),
        dialect: Dialect::Vixie,
        runtime: Some(Runtime::Cronie),
        tz: None,
        policy: None,
    }
}

fn pair(op: Question, left: &str, right: &str) -> PairQuestion {
    PairQuestion {
        op,
        left: side(left),
        right: Some(side(right)),
        anchor: None,
        audit: true,
        strict: false,
    }
}

fn single(op: Question, expr: &str) -> PairQuestion {
    PairQuestion {
        op,
        left: side(expr),
        right: None,
        anchor: None,
        audit: true,
        strict: false,
    }
}

fn fixed_pairs() -> Vec<PairQuestion> {
    vec![
        pair(Question::Eq, "0 9 * * 1-5", "0 9 * * MON-FRI"),
        pair(Question::Eq, "*/15 * * * *", "0,15,30,45 * * * *"),
        pair(Question::Eq, "0 0 1,15 * 5", "0 0 1,15 * *"),
        pair(Question::Eq, "0 9 * * 1-5", "0 9 * * 1-6"),
        pair(Question::Eq, "0 0 30 2 *", "0 0 31 4 *"),
        pair(Question::Eq, "@daily", "0 0 * * *"),
        pair(Question::Eq, "0 0 * * 1", "0 0 * * MON"),
        pair(Question::Eq, "0 0 1 * *", "0 0 * * 1"),
        pair(Question::Subset, "0 9 * * 1", "0 9 * * 1-5"),
        pair(Question::Subset, "0 9 * * 1-5", "0 9 * * 1"),
        pair(Question::Subset, "0 0 30 2 *", "0 0 * * *"),
        pair(Question::Overlap, "0 9 * * 1", "0 9 * * 1-5"),
        pair(Question::Overlap, "0 9 * * 1", "0 10 * * 1-5"),
        pair(Question::Overlap, "0 9 * * 1", "0 9 * * 2"),
        single(Question::Never, "0 0 30 2 *"),
        single(Question::Never, "0 0 30 2 1"),
        single(Question::Never, "0 0 31 2 *"),
        single(Question::Rare, "0 0 29 2 *"),
        single(Question::Rare, "0 0 13 * 5"),
        single(Question::Rare, "0 0 29 2 1"),
    ]
}

/// Run the 20 fixed audit pairs through the engine on the fixed demo clock.
pub(crate) fn run_audit_group(now: Timestamp) -> AuditGroup {
    let questions = fixed_pairs();
    let pairs = questions.len();
    let mut agreed = 0;
    let mut mismatches = Vec::new();
    for (index, question) in questions.iter().enumerate() {
        match decide(question, now, false) {
            Ok(outcome) => {
                if matches!(outcome.audit, Some(AuditReport::Cycle(_))) {
                    agreed += 1;
                } else {
                    mismatches.push(format!("audit {}: not applicable", index + 1));
                }
            }
            Err(diagnostics) => {
                mismatches.push(format!("audit {}: {diagnostics}", index + 1));
            }
        }
    }
    AuditGroup {
        pairs,
        agreed,
        mismatches,
    }
}
