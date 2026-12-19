//! CP017: Quartz stops searching at the JVM load year plus 100.

use crate::cal::floor_div;
use crate::dialect::Runtime;
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule, YearSpec};
use crate::limits::Limits;
use crate::lint::{LintCtx, LintFinding, calendar, whole_span, year_of_day};
use crate::occur::{EvalCtx, next};

/// Check CP017 for one schedule.
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if schedule.runtime != Runtime::Quartz {
        return Ok(Vec::new());
    }
    let Some(calendar) = calendar(schedule) else {
        return Ok(Vec::new());
    };
    let now_year = year_of_day(floor_div(cx.now().as_second(), 86_400));
    let horizon = now_year.saturating_add(100);
    let message = match &calendar.years {
        YearSpec::Set(years) => {
            let beyond: Vec<String> = years
                .iter()
                .filter(|year| i32::from(**year) > horizon)
                .map(u16::to_string)
                .collect();
            if beyond.is_empty() {
                return Ok(Vec::new());
            }
            format!(
                "explicit year(s) {} are beyond the Quartz horizon {horizon} (load year + 100).",
                beyond.join(", ")
            )
        }
        YearSpec::Any => {
            let eval = EvalCtx::for_schedule(schedule, Some(cx.row()), None, Limits::default())?;
            let Some(occurrence) = next(schedule, cx.now(), &eval)? else {
                return Ok(Vec::new());
            };
            let year = year_of_day(floor_div(occurrence.instant.as_second(), 86_400));
            if year <= horizon {
                return Ok(Vec::new());
            }
            format!(
                "the next run is in {year}, beyond the Quartz horizon {horizon} (load year + 100)."
            )
        }
    };
    Ok(vec![LintFinding {
        rule: LintId::CP017,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::High,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: None,
    }])
}

#[cfg(test)]
mod tests {
    use super::super::super::test_support::{lint_once, rules_of, schedule};
    use crate::dialect::{Dialect, Runtime};

    /// T-14-017: explicit year 2150 fires CP017 (with the rare companion), while `*` is silent.
    #[test]
    fn t_14_017_cp017_fires_on_year_2150_and_is_silent_for_star_years() {
        let firing = schedule("0 0 0 1 1 ? 2150", Dialect::Quartz, Runtime::Quartz, None);
        assert_eq!(rules_of(&lint_once(&firing)), vec!["CP006", "CP017"]);
        let silent = schedule("0 0 0 1 1 ? *", Dialect::Quartz, Runtime::Quartz, None);
        assert!(lint_once(&silent).is_empty());
    }

    /// The horizon is exclusive: now+100 itself is still searched.
    #[test]
    fn cp017_year_at_the_horizon_is_silent() {
        let schedule = schedule("0 0 0 1 1 ? 2126", Dialect::Quartz, Runtime::Quartz, None);
        let found = lint_once(&schedule);
        assert!(
            found
                .iter()
                .all(|finding| finding.rule != crate::ir::LintId::CP017)
        );
    }
}
