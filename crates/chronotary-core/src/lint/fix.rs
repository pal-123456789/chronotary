//! Pure fix-candidate generation for `chronotary lint --fix` (OD-01).
//!
//! Nothing here decides whether a rewrite is safe: the engine's proof gate
//! (`chronotary_engine::fix::prove_fix`) proves every candidate before it is
//! shown or applied.

use crate::ir::{LintId, Schedule};
use crate::lint::LintFinding;
use crate::lint::rules::{
    cp003_dom_dow_or_trap, cp004_star_step_quirk, cp012_weekday_numbering_paste,
    cp016_robfig_quirk_accepted, cp026_hours_not_minutes, cp028_either_day_trap,
};

/// What a candidate is expected to prove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixKind {
    /// A portability rewrite: expected to be EQUAL and applied when proved.
    Portable,
    /// The rule's own suggestion: describes a different schedule, so it is
    /// never applied even when the proof finds it EQUAL.
    Suggestion,
}

/// One candidate rewrite, in the schedule's own dialect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixCandidate {
    /// The rule whose finding produced this candidate.
    pub rule: LintId,
    /// The full replacement expression.
    pub text: String,
    /// Whether the candidate is a portability rewrite or a suggestion.
    pub kind: FixKind,
}

/// Candidate texts in the schedule's own dialect, ordered by rule id, at most
/// one per finding. Decides nothing: the engine proves each candidate.
pub fn fix_candidates(s: &Schedule, findings: &[LintFinding]) -> Vec<FixCandidate> {
    let mut candidates = Vec::new();
    for finding in findings {
        let candidate = match finding.rule {
            LintId::CP003 => cp003_dom_dow_or_trap::suggestion(s, finding)
                .map(|text| (text, FixKind::Suggestion)),
            LintId::CP004 => {
                cp004_star_step_quirk::suggestion(s).map(|text| (text, FixKind::Portable))
            }
            LintId::CP012 => {
                cp012_weekday_numbering_paste::suggestion(s).map(|text| (text, FixKind::Suggestion))
            }
            LintId::CP016 => {
                cp016_robfig_quirk_accepted::suggestion(s).map(|text| (text, FixKind::Portable))
            }
            LintId::CP026 => {
                cp026_hours_not_minutes::suggestion(s).map(|text| (text, FixKind::Suggestion))
            }
            LintId::CP028 => {
                cp028_either_day_trap::suggestion(s).map(|text| (text, FixKind::Suggestion))
            }
            _ => None,
        };
        if let Some((text, kind)) = candidate {
            candidates.push(FixCandidate {
                rule: finding.rule,
                text,
                kind,
            });
        }
    }
    candidates
}

/// Replace one byte range of the schedule source while keeping every other
/// byte, or return `None` when the source or range is not byte-addressable.
pub(crate) fn replace_source(
    schedule: &Schedule,
    span: crate::span::Span,
    replacement: &str,
) -> Option<String> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    if start > end || end > schedule.source.len() {
        return None;
    }
    let mut text = String::with_capacity(schedule.source.len().saturating_add(replacement.len()));
    text.push_str(schedule.source.get(..start)?);
    text.push_str(replacement);
    text.push_str(schedule.source.get(end..)?);
    if text == schedule.source {
        None
    } else {
        Some(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{lint_once, schedule};
    use crate::tz::ZoneSpec;

    fn candidates(expr: &str, dialect: Dialect, runtime: Runtime) -> Vec<FixCandidate> {
        let s = schedule(expr, dialect, runtime, None);
        let findings = lint_once(&s);
        fix_candidates(&s, &findings)
    }

    #[test]
    fn cp003_candidate_is_the_and_form_with_the_other_side_starred() {
        let found = candidates("0 0 1-31 * 1", Dialect::Vixie, Runtime::Cronie);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP003,
                text: "0 0 * * 1".to_string(),
                kind: FixKind::Suggestion,
            }]
        );
    }

    #[test]
    fn cp004_candidate_substitutes_only_the_star_step_field() {
        let found = candidates("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP004,
                text: "0 0 1-31/2 * 1".to_string(),
                kind: FixKind::Portable,
            }]
        );
    }

    #[test]
    fn cp012_candidate_spells_the_vixie_reading_with_names() {
        let found = candidates("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP012,
                text: "0 0 9 ? * MON-FRI".to_string(),
                kind: FixKind::Suggestion,
            }]
        );
    }

    #[test]
    fn cp016_candidate_is_the_canonical_form_in_the_same_dialect() {
        let found = candidates("*-5 * * * *", Dialect::K8s, Runtime::K8s);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP016,
                text: "* * * * *".to_string(),
                kind: FixKind::Portable,
            }]
        );
        let two = candidates("1,,2 * * * *", Dialect::K8s, Runtime::K8s);
        assert_eq!(
            two,
            vec![FixCandidate {
                rule: LintId::CP016,
                text: "1,2 * * * *".to_string(),
                kind: FixKind::Portable,
            }]
        );
    }

    #[test]
    fn cp026_candidate_replaces_only_the_minute_field() {
        let found = candidates("* 3 * * *", Dialect::Vixie, Runtime::Cronie);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP026,
                text: "0 3 * * *".to_string(),
                kind: FixKind::Suggestion,
            }]
        );
    }

    #[test]
    fn cp028_candidate_is_the_cronie_and_line_and_none_for_k8s() {
        let found = candidates("0 9 1-7 * 1", Dialect::Vixie, Runtime::Cronie);
        assert_eq!(
            found,
            vec![FixCandidate {
                rule: LintId::CP028,
                text: "0 9 */31,2-7 * 1".to_string(),
                kind: FixKind::Suggestion,
            }]
        );
        let zone = Some(ZoneSpec::Iana("Etc/UTC".to_string()));
        let k8s = schedule("0 9 1-7 * 1", Dialect::K8s, Runtime::K8s, zone);
        assert!(fix_candidates(&k8s, &lint_once(&k8s)).is_empty());
    }

    #[test]
    fn only_the_six_rules_yield_candidates() {
        let allowed = [
            LintId::CP003,
            LintId::CP004,
            LintId::CP012,
            LintId::CP016,
            LintId::CP026,
            LintId::CP028,
        ];
        let cases = [
            ("0 0 1-31 * 1", Dialect::Vixie, Runtime::Cronie),
            ("0 0 */2 * 1", Dialect::Vixie, Runtime::Cronie),
            ("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz),
            ("*-5 * * * *", Dialect::K8s, Runtime::K8s),
            ("* 3 * * *", Dialect::Vixie, Runtime::Cronie),
            ("0 9 1-7 * 1", Dialect::Vixie, Runtime::Cronie),
            ("*/3 * * * *", Dialect::Gha, Runtime::Gha),
            ("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie),
            ("0 0 31 * *", Dialect::Vixie, Runtime::Cronie),
            ("0 0 * * *", Dialect::Vixie, Runtime::Cronie),
        ];
        for (expr, dialect, runtime) in cases {
            let s = schedule(expr, dialect, runtime, None);
            for candidate in fix_candidates(&s, &lint_once(&s)) {
                assert!(
                    allowed.contains(&candidate.rule),
                    "{expr}: {}",
                    candidate.rule
                );
            }
        }
    }
}
