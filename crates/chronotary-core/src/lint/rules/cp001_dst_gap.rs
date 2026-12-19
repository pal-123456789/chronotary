//! CP001: a matching wall time falls inside a DST gap.

use crate::decide::Evidence;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::lint::{
    LintCtx, LintFinding, calendar, first_hit, runtime_text, time_set, wall_date, wall_time,
    whole_span,
};
use crate::tz::{DstNote, Resolved, resolve};

/// Check CP001 for one schedule.
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let times = time_set(calendar);
    let months = calendar.months;
    let dayset = cx.dayset(&calendar.day, months);
    let Some(hit) = first_hit(cx, calendar, &dayset, &times, true)? else {
        return Ok(Vec::new());
    };
    let now = cx.now();
    let zone = cx.zone().clone();
    let row = cx.row();
    let class = schedule.flags.dst_class();
    let resolved = resolve(hit.wall, &zone, row, class, cx.transitions());
    let Some(effect) = effect_text(&resolved) else {
        return Ok(Vec::new());
    };
    let message = format!(
        "{} does not exist on {} in {}: clocks jump {} -> {}; under {} (row {}) this run {}.",
        wall_time(hit.wall),
        wall_date(hit.wall),
        zone.name(),
        wall_time(hit.transition.wall_before()),
        wall_time(hit.transition.wall_after()),
        runtime_text(schedule.runtime),
        row.id,
        effect
    );
    Ok(vec![LintFinding {
        rule: LintId::CP001,
        severity: crate::error::Severity::Warning,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(Evidence::ExactPeriodProof {
            tzdata: crate::tz::TZDATA,
            from: now,
        }),
    }])
}

fn effect_text(resolved: &Resolved) -> Option<&'static str> {
    match resolved {
        Resolved::None => Some("is skipped"),
        Resolved::Two(_, _) => Some("runs twice"),
        Resolved::RuntimeDependent(_) => None,
        Resolved::One(_, note) => Some(match note {
            Some(DstNote::AtTransition { .. }) => "runs at the transition",
            Some(DstNote::ShiftedFromGap { .. }) => "is shifted forward",
            Some(DstNote::FoldFirst { .. } | DstNote::FoldSecond { .. }) => {
                "runs at one occurrence"
            }
            None => "is shifted back",
            Some(DstNote::RuntimeDependent { .. }) => return None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};
    use crate::ir::LintId;
    use crate::tz::ZoneSpec;

    /// T-14-001: cronie's New York 02:30 gap fires CP001, and 03:30 is silent.
    #[test]
    fn t_14_001_cp001_fires_on_the_new_york_gap_and_is_silent_at_0330() {
        let zone = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let firing = schedule("30 2 * * *", Dialect::Vixie, Runtime::Cronie, zone.clone());
        let found = lint_once(&firing);
        assert_eq!(rules_of(&found), vec!["CP001"]);
        assert!(
            found[0]
                .message
                .contains("02:30 does not exist on 2027-03-14")
        );
        assert!(
            found[0]
                .message
                .contains("cronie (row cronie.sys) this run runs at the transition")
        );
        let silent = schedule("30 3 * * *", Dialect::Vixie, Runtime::Cronie, zone);
        assert!(lint_once(&silent).is_empty());
    }

    /// CP001 is decided, so its evidence names the period proof and the demo clock.
    #[test]
    fn cp001_evidence_is_the_period_proof() {
        let zone = Some(ZoneSpec::Iana("America/New_York".to_string()));
        let firing = schedule("30 2 * * *", Dialect::Vixie, Runtime::Cronie, zone);
        let found = lint_once(&firing);
        assert_eq!(found[0].rule, LintId::CP001);
        let evidence = found[0].evidence.as_ref().expect("evidence");
        assert_eq!(
            evidence.text(),
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
    }
}
