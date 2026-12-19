//! CP012: weekday numbers pasted from another dialect's numbering.

use crate::dialect::Dialect;
use crate::error::{Diagnostics, Severity};
use crate::ir::{LintId, Schedule};

use super::super::{Confidence, LintCtx, LintFinding, field_text};

/// Report the CP012 weekday-numbering paste warning.
#[expect(
    clippy::unnecessary_wraps,
    reason = "INVARIANT: the RuleSpec check signature returns Result for rules that can spend a search budget"
)]
pub(crate) fn check(
    schedule: &Schedule,
    _cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let mut findings = Vec::new();
    let mut seen = Vec::new();
    let dialect = schedule.dialect;
    let quartz_family = matches!(dialect, Dialect::Quartz | Dialect::Aws);
    let text = field_text(schedule, &schedule.flags.dow);
    if quartz_family
        && is_paste_pattern(text)
        && let Some((quartz, vixie)) = crate::english::weekday_text_meanings(dialect, text)
    {
        findings.push(make_finding(
            dialect,
            text,
            &quartz,
            &vixie,
            schedule.flags.dow.text,
        ));
        seen.push((schedule.flags.dow.text.start, schedule.flags.dow.text.end));
    }
    for note in &schedule.flags.notes {
        if note.lint != LintId::CP012 {
            continue;
        }
        if seen
            .iter()
            .any(|(start, end)| *start == note.span.start && *end == note.span.end)
        {
            continue;
        }
        let note_text = note_text(schedule, note.span, text);
        let message = match crate::english::weekday_text_meanings(dialect, note_text) {
            Some((quartz, vixie)) if is_paste_pattern(note_text) => {
                message(dialect, note_text, &quartz, &vixie)
            }
            _ => format!(
                "{} numbers weekdays SUN=1: \"{}\"; {}.",
                dialect_name(dialect),
                crate::escape::escape_for_display(note_text),
                note.fact
            ),
        };
        findings.push(LintFinding {
            rule: LintId::CP012,
            severity: Severity::Warning,
            confidence: Confidence::Medium,
            span: Some(note.span),
            message,
            help: None,
            evidence: None,
        });
    }
    Ok(findings)
}

fn note_text<'a>(schedule: &'a Schedule, span: crate::span::Span, fallback: &'a str) -> &'a str {
    let start = usize::try_from(span.start).unwrap_or(usize::MAX);
    let end = usize::try_from(span.end).unwrap_or(usize::MAX);
    schedule.source.get(start..end).unwrap_or(fallback)
}

fn make_finding(
    dialect: Dialect,
    text: &str,
    quartz: &str,
    vixie: &str,
    span: crate::span::Span,
) -> LintFinding {
    LintFinding {
        rule: LintId::CP012,
        severity: Severity::Warning,
        confidence: Confidence::Medium,
        span: Some(span),
        message: message(dialect, text, quartz, vixie),
        help: None,
        evidence: None,
    }
}

fn message(dialect: Dialect, text: &str, quartz: &str, vixie: &str) -> String {
    format!(
        "{} numbers weekdays SUN=1: \"{}\" is {quartz}, not {vixie}.",
        dialect_name(dialect),
        crate::escape::escape_for_display(text)
    )
}

fn dialect_name(dialect: Dialect) -> &'static str {
    match dialect {
        Dialect::Quartz => "Quartz",
        Dialect::Aws => "AWS",
        Dialect::Vixie
        | Dialect::Posix
        | Dialect::Gha
        | Dialect::K8s
        | Dialect::Spring
        | Dialect::Systemd => "Cron",
    }
}

fn is_paste_pattern(text: &str) -> bool {
    matches!(text, "1-5" | "2-6" | "0-4" | "1-7" | "5L" | "6L")
        || text.split_once('#').is_some_and(|(day, nth)| {
            matches!(day, "5" | "6") && matches!(nth, "1" | "2" | "3" | "4" | "5")
        })
}

// Test ids covered here: T-13-003 T-14-012.
#[cfg(test)]
mod tests {
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{lint_once, schedule};

    /// EC-EXP-003: Quartz `1-5` is Sunday to Thursday, not Monday to Friday.
    #[test]
    fn t_13_003_quartz_one_to_five_names_both_readings() {
        let s = schedule("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz, None);
        let findings = lint_once(&s);
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP012)
            .expect("CP012 finding");
        assert!(
            finding
                .message
                .contains("Quartz numbers weekdays SUN=1: \"1-5\" is Sunday to Thursday, not Monday to Friday."),
            "{}",
            finding.message
        );
        assert_eq!(finding.severity, crate::error::Severity::Warning);
        assert_eq!(finding.confidence, crate::lint::Confidence::Medium);
    }

    /// EC-LINT-012 silence: weekday names carry no numbering ambiguity.
    #[test]
    fn t_14_012_named_weekdays_keep_cp012_silent() {
        let s = schedule("0 0 9 ? * MON-FRI", Dialect::Quartz, Runtime::Quartz, None);
        assert!(
            !lint_once(&s)
                .iter()
                .any(|finding| finding.rule == crate::ir::LintId::CP012)
        );
    }

    /// A Quartz nth-weekday number pasted from Vixie is reported with both names.
    #[test]
    fn quartz_six_hash_three_names_friday_and_saturday() {
        let s = schedule("0 0 0 ? * 6#3", Dialect::Quartz, Runtime::Quartz, None);
        let findings = lint_once(&s);
        let finding = findings
            .iter()
            .find(|finding| finding.rule == crate::ir::LintId::CP012)
            .expect("CP012 finding");
        assert!(
            finding
                .message
                .contains("\"6#3\" is the third Friday, not the third Saturday"),
            "{}",
            finding.message
        );
    }
}
