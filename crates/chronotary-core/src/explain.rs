//! `explain`: sentence, traps, next firings and notes.

use jiff::Timestamp;

use crate::dialect::{Dialect, Runtime};
use crate::english::sentence;
use crate::error::Diagnostics;
use crate::ir::{Bits7, Bits31, DayCombine, DomItem, DowItem, LintId, Schedule, Trigger, Weekday};
use crate::lint::{LintCtx, LintFinding, SourceMeta, lint};
use crate::occur::{EvalCtx, NoNextReason, Occurrence, next_with_reason};
use crate::tz::FoldPolicy;

/// Five years in seconds, the robfig/Kubernetes scheduling horizon.
const FIVE_YEARS_SECONDS: i64 = 5 * 366 * 86_400;

/// The result of `explain`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Explanation {
    /// The deterministic English sentence.
    pub sentence: String,
    /// The first lints the explainer prints.
    pub traps: Vec<LintFinding>,
    /// The next N firings strictly after `now`.
    pub next: Vec<Occurrence>,
    /// Extra notes about DST class, horizons and never-firing schedules.
    pub notes: Vec<String>,
}

/// Explain one schedule in English, with its first traps and next N firings.
pub fn explain(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    now: Timestamp,
    n: usize,
) -> Result<Explanation, Diagnostics> {
    let text = sentence(schedule);
    let traps = traps(schedule, ctx, now)?;
    let (next, reason) = collect_next(schedule, ctx, now, n)?;
    let mut notes = Vec::new();
    if let Some(note) = wildcard_dst_note(schedule, ctx) {
        notes.push(note);
    }
    if let Some(note) = horizon_note(schedule, now) {
        notes.push(note);
    }
    if let Some(suggestion) = cp003_suggestion(schedule, &traps) {
        notes.push(suggestion);
    }
    if next.is_empty() && n > 0 && reason.is_some() {
        notes.push("never fires (exact)".to_string());
    }
    Ok(Explanation {
        sentence: text,
        traps,
        next,
        notes,
    })
}

/// The rarity narrative: per-400-year density, next firing, longest gap and
/// the Quartz or robfig/Kubernetes horizon notes.
pub fn rare_narrative(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    now: Timestamp,
) -> Result<Vec<String>, Diagnostics> {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return Ok(Vec::new());
    };
    let times = crate::occur::TimeSet {
        hours: calendar.hours,
        minutes: calendar.minutes,
        seconds: calendar.seconds,
    };
    let days = crate::cal::DaySet::build(&calendar.day, calendar.months);
    let firings = u64::from(days.count()).saturating_mul(u64::from(times.count_per_day()));
    let gap = days
        .longest_gap()
        .map_or(0, |(_, length)| length.saturating_add(1));
    let next = crate::occur::next(schedule, now, ctx)?.map(|occurrence| occurrence.instant);
    let next_text = next.map_or_else(|| "none".to_string(), |instant| instant.to_string());
    let mut lines = vec![format!(
        "firings: {firings} per 400 years; next {next_text}; longest gap {gap} days"
    )];
    let load_year = load_year_of(now);
    if schedule.dialect == Dialect::Quartz
        && let Some(warning) = crate::dialect_quartz::year_horizon_warning(schedule, load_year)
    {
        lines.push(format!(
            "W003: {} (horizon {})",
            warning.message,
            load_year.saturating_add(100)
        ));
    }
    if matches!(schedule.runtime, Runtime::K8s | Runtime::Robfig)
        && let Some(instant) = next
        && instant.as_second().saturating_sub(now.as_second()) > FIVE_YEARS_SECONDS
    {
        lines.push("robfig/Kubernetes would give up (next run > 5 years away)".to_string());
    }
    Ok(lines)
}

fn load_year_of(now: Timestamp) -> u16 {
    let day = crate::cal::floor_div(now.as_second(), 86_400);
    let (year, _, _) = crate::cal::civil_from_days(day);
    u16::try_from(year).unwrap_or(0)
}

fn traps(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    now: Timestamp,
) -> Result<Vec<LintFinding>, Diagnostics> {
    let meta = SourceMeta::default();
    let mut lint_ctx = LintCtx::for_schedule(schedule, Some(ctx.row()), now, &meta)?;
    let mut findings = lint(schedule, &mut lint_ctx)?;
    findings.retain(|finding| {
        matches!(
            finding.rule,
            LintId::CP003 | LintId::CP004 | LintId::CP011 | LintId::CP012
        )
    });
    for finding in &mut findings {
        if let Some(help) = finding.help.clone()
            && let Some(stripped) = finding.message.strip_suffix(&help)
        {
            finding.message = stripped.trim_end().to_string();
        }
    }
    for finding in &mut findings {
        match finding.rule {
            LintId::CP011 => {
                if let Some(wording) = explain_cp011(&finding.message) {
                    finding.message = wording;
                }
            }
            LintId::CP012 => {
                if let Some(first) = finding.message.chars().next() {
                    let mut rest = finding.message.chars();
                    let _ = rest.next();
                    finding.message = format!(
                        "{}{}",
                        first.to_uppercase().collect::<String>(),
                        rest.as_str()
                    );
                }
            }
            _ => {}
        }
    }
    Ok(findings)
}

/// Rewrite the MOD-14 lint wording into the MOD-13 explain sentence for CP011.
fn explain_cp011(message: &str) -> Option<String> {
    let rest = message.strip_prefix("skips ")?;
    let (months, tail) = rest.split_once(": day ")?;
    let day = tail.strip_suffix(" does not exist there.")?;
    Some(format!(
        "skips months with fewer than {day} days ({months})"
    ))
}

fn collect_next(
    schedule: &Schedule,
    ctx: &EvalCtx<'_>,
    now: Timestamp,
    n: usize,
) -> Result<(Vec<Occurrence>, Option<NoNextReason>), Diagnostics> {
    let mut occurrences = Vec::new();
    let mut cursor = now;
    let mut reason = None;
    for _ in 0..n {
        match next_with_reason(schedule, cursor, ctx)? {
            Ok(occurrence) => {
                cursor = occurrence.instant;
                occurrences.push(occurrence);
            }
            Err(end) => {
                reason = Some(end);
                break;
            }
        }
    }
    Ok((occurrences, reason))
}

fn wildcard_dst_note(schedule: &Schedule, ctx: &EvalCtx<'_>) -> Option<String> {
    if !matches!(schedule.trigger, Trigger::Calendar(_))
        || ctx.zone().is_fixed()
        || schedule.flags.dst_class() != crate::ir::DstClass::Wildcard
    {
        return None;
    }
    match ctx.row().fold {
        Some(FoldPolicy::FirstFixedBothWildcard | FoldPolicy::Both) => {
            Some("wildcard job for DST (both passes at fall-back)".to_string())
        }
        Some(FoldPolicy::First | FoldPolicy::Second | FoldPolicy::None) | None => None,
    }
}

fn horizon_note(schedule: &Schedule, now: Timestamp) -> Option<String> {
    if schedule.dialect != Dialect::Quartz {
        return None;
    }
    let load_year = load_year_of(now);
    let warning = crate::dialect_quartz::year_horizon_warning(schedule, load_year)?;
    Some(format!(
        "{} (horizon {})",
        warning.message,
        load_year.saturating_add(100)
    ))
}

fn cp003_suggestion(schedule: &Schedule, traps: &[LintFinding]) -> Option<String> {
    let finding = traps.iter().find(|finding| finding.rule == LintId::CP003)?;
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return None;
    };
    if calendar.day.combine != DayCombine::Or {
        return None;
    }
    let dom_full = calendar.day.dom.iter().any(|item| match item {
        DomItem::Days(bits) => *bits == Bits31::full(),
        DomItem::Last { .. } | DomItem::NearestWeekday(_) => false,
    });
    let star_dow = !dom_full && finding.message.contains("day-of-week part");
    let (span, hint) = if star_dow {
        (schedule.flags.dow.text, None)
    } else {
        (schedule.flags.dom.text, weekday_hint(&calendar.day.dow))
    };
    let expression = star_field(&schedule.source, span)?;
    match hint {
        Some(hint) => Some(format!("did you mean `{expression}` ({hint})?")),
        None => Some(format!("did you mean `{expression}`?")),
    }
}

fn star_field(source: &str, span: crate::span::Span) -> Option<String> {
    let start = usize::try_from(span.start).ok()?;
    let end = usize::try_from(span.end).ok()?;
    let prefix = source.get(..start)?;
    let suffix = source.get(end..)?;
    Some(format!("{prefix}*{suffix}"))
}

fn weekday_hint(dow: &[DowItem]) -> Option<String> {
    let mut bits = Bits7::empty();
    for item in dow {
        match item {
            DowItem::Days(days) => bits = bits.union(*days),
            DowItem::Last(_) | DowItem::Nth(_, _) => return None,
        }
    }
    if bits.count() != 1 {
        return None;
    }
    let day = Weekday::from_iso(bits.iter().next()?)?;
    let name = match day {
        Weekday::Mon => "Mondays",
        Weekday::Tue => "Tuesdays",
        Weekday::Wed => "Wednesdays",
        Weekday::Thu => "Thursdays",
        Weekday::Fri => "Fridays",
        Weekday::Sat => "Saturdays",
        Weekday::Sun => "Sundays",
    };
    Some(name.to_string())
}

// Test ids covered here: T-13-002 T-13-006 T-13-007 T-13-008 T-13-009
// T-13-030.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
    use crate::limits::Limits;
    use crate::tz::ZoneSpec;

    fn schedule(expr: &str, dialect: Dialect, runtime: Runtime, tz: Option<&str>) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: tz.map(|name| ZoneSpec::Iana(name.to_string())),
                limits: Limits::default(),
            },
        )
        .expect("test expression parses")
    }

    fn explanation(schedule: &Schedule, now: &str, n: usize) -> Explanation {
        let now = now.parse::<Timestamp>().expect("test clock parses");
        let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("ctx");
        explain(schedule, &ctx, now, n).expect("explain succeeds")
    }

    /// EC-EXP-002: the OR trap is printed and the suggested Mondays line is present.
    #[test]
    fn t_13_002_explain_prints_cp003_and_suggests_mondays() {
        let s = schedule("0 0 1-31 * 1", Dialect::Vixie, Runtime::Cronie, None);
        let result = explanation(&s, "2026-12-18T18:00:00Z", 5);
        assert!(
            result
                .traps
                .iter()
                .any(|finding| finding.rule == LintId::CP003),
            "{result:?}"
        );
        let text = format!("{}\n{}", result.sentence, result.notes.join("\n"));
        assert!(text.contains("0 0 * * 1"), "{text}");
        assert!(text.contains("Mondays"), "{text}");
    }

    /// EC-EXP-006: CP011 is a note in the traps list with the five short months.
    #[test]
    fn t_13_006_explain_prints_cp011_note() {
        let s = schedule("0 0 31 * *", Dialect::Vixie, Runtime::Cronie, None);
        let result = explanation(&s, "2026-12-18T18:00:00Z", 5);
        let trap = result
            .traps
            .iter()
            .find(|finding| finding.rule == LintId::CP011)
            .expect("CP011 trap");
        assert!(
            trap.message
                .contains("skips months with fewer than 31 days (Feb, Apr, Jun, Sep, Nov)"),
            "{}",
            trap.message
        );
    }

    /// EC-EXP-007: a wildcard zoned job notes both fall-back passes.
    #[test]
    fn t_13_007_hourly_cronie_new_york_notes_wildcard_dst_behaviour() {
        let s = schedule(
            "@hourly",
            Dialect::Vixie,
            Runtime::Cronie,
            Some("America/New_York"),
        );
        let result = explanation(&s, "2026-12-18T18:00:00Z", 5);
        assert!(
            result.sentence.contains("every hour at :00"),
            "{}",
            result.sentence
        );
        assert!(
            result
                .notes
                .iter()
                .any(|note| note.contains("wildcard job for DST (both passes at fall-back)")),
            "{:?}",
            result.notes
        );
    }

    /// T-13-008: next N is ascending, strictly after now, and respects N.
    #[test]
    fn t_13_008_explain_next_firings_are_ordered_and_bounded() {
        let s = schedule("0 12 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let result = explanation(&s, "2026-12-18T18:00:00Z", 3);
        assert_eq!(result.next.len(), 3);
        assert!(
            result
                .next
                .windows(2)
                .all(|pair| pair[0].instant < pair[1].instant)
        );
        assert!(result.next.iter().all(|item| {
            item.instant
                > "2026-12-18T18:00:00Z"
                    .parse::<Timestamp>()
                    .expect("instant")
        }));
    }

    /// T-13-009: a Quartz last-day schedule explains the last day of the month.
    #[test]
    fn t_13_009_quartz_last_day_sentence_names_last_day_of_month() {
        let s = schedule("0 0 0 L * ?", Dialect::Quartz, Runtime::Quartz, None);
        let result = explanation(&s, "2026-12-18T18:00:00Z", 2);
        assert!(
            result.sentence.contains("on the last day of the month"),
            "{}",
            result.sentence
        );
    }

    /// A never-firing schedule returns no next runs and says so exactly.
    #[test]
    fn never_firing_explain_reports_an_exact_note() {
        let s = schedule("0 0 30 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let result = explanation(&s, "2026-12-18T18:00:00Z", 5);
        assert!(result.next.is_empty());
        assert!(
            result
                .notes
                .iter()
                .any(|note| note == "never fires (exact)"),
            "{:?}",
            result.notes
        );
    }

    fn rare_lines(schedule: &Schedule, now: &str) -> Vec<String> {
        let now = now.parse::<Timestamp>().expect("test clock parses");
        let ctx = EvalCtx::for_schedule(schedule, None, None, Limits::default()).expect("ctx");
        rare_narrative(schedule, &ctx, now).expect("narrative succeeds")
    }

    /// T-13-020 / EC-RARE-001: leap-day density, next leap day and longest gap.
    #[test]
    fn t_13_020_leap_day_narrative_has_density_next_and_gap() {
        let s = schedule("0 0 29 2 *", Dialect::Vixie, Runtime::Cronie, None);
        let lines = rare_lines(&s, "2026-12-18T18:00:00Z");
        let text = lines.join("\n");
        assert!(text.contains("97 per 400 years"), "{text}");
        assert!(text.contains("next 2028-02-29"), "{text}");
        assert!(text.contains("longest gap 2921 days"), "{text}");
    }

    /// T-13-021 / EC-RARE-002: Quartz prints its W003 horizon note, never the robfig note.
    #[test]
    fn t_13_021_quartz_rare_note_is_w003_not_robfig() {
        let s = schedule("0 0 0 29 2 ? *", Dialect::Quartz, Runtime::Quartz, None);
        let lines = rare_lines(&s, "2097-01-01T00:00:00Z");
        let text = lines.join("\n");
        assert!(text.contains("next 2104-02-29"), "{text}");
        assert!(text.contains("W003"), "{text}");
        assert!(text.contains("load year + 100"), "{text}");
        assert!(!text.contains("robfig/Kubernetes would give up"), "{text}");
    }

    /// A robfig/Kubernetes schedule with a far next run gets the robfig note.
    #[test]
    fn robfig_horizon_note_is_printed_for_k8s() {
        let s = schedule("0 0 29 2 *", Dialect::K8s, Runtime::K8s, None);
        let lines = rare_lines(&s, "2097-01-01T00:00:00Z");
        let text = lines.join("\n");
        assert!(
            text.contains("robfig/Kubernetes would give up (next run > 5 years away)"),
            "{text}"
        );
        assert!(!text.contains("W003"), "{text}");
    }
}
