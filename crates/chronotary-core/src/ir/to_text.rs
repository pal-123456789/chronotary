//! Write the schedule IR back as text in a target dialect.

use std::fmt::Write as _;

use super::bits::{Bits7, Bits12, Bits24, Bits31, Bits60};
use super::day::{DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase, Weekday};
use super::{CalendarSpec, Schedule, Trigger, YearSpec, weekday_to_dialect};
use crate::dialect::Dialect;

/// Why a schedule cannot be written in the target dialect.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RenderError {
    /// The target has no syntax for a construct.
    Unsupported {
        /// The construct name, such as `L`, `W`, `#`, `seconds` or `years`.
        construct: &'static str,
    },
    /// The target cannot express the IR's day-combine rule exactly.
    Inexpressible {
        /// A short stable reason.
        reason: &'static str,
    },
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported { construct } => write!(f, "unsupported construct: {construct}"),
            Self::Inexpressible { reason } => write!(f, "inexpressible: {reason}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// The day-rule family of a five-field target.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FiveKind {
    /// Vixie and GitHub Actions: any field starting with `*` sets the star flag.
    StarPrefix,
    /// Strict POSIX: no step syntax, so restricted star forms are impossible.
    Posix,
    /// robfig/Kubernetes: only an exact `*` or `?` sets the star bit.
    Robfig,
}

/// Write `schedule` as text in `to`, choosing syntax whose flags reproduce the IR.
pub fn to_dialect_text(schedule: &Schedule, to: Dialect) -> Result<String, RenderError> {
    let calendar = match &schedule.trigger {
        Trigger::Calendar(calendar) => calendar,
        Trigger::Reboot => {
            return Err(RenderError::Unsupported {
                construct: "reboot",
            });
        }
        Trigger::Anchored { .. } => {
            return Err(RenderError::Unsupported {
                construct: "@every",
            });
        }
        Trigger::Once { .. } => return Err(RenderError::Unsupported { construct: "at" }),
    };
    if calendar.nondeterministic {
        return Err(RenderError::Unsupported {
            construct: "nondeterministic",
        });
    }
    match to {
        Dialect::Vixie | Dialect::Gha => {
            render_five_field(schedule, calendar, to, FiveKind::StarPrefix)
        }
        Dialect::Posix => render_five_field(schedule, calendar, to, FiveKind::Posix),
        Dialect::K8s => render_five_field(schedule, calendar, to, FiveKind::Robfig),
        Dialect::Quartz => render_quartz(calendar),
        Dialect::Systemd => render_systemd(schedule, calendar),
        Dialect::Spring => render_spring(calendar),
        Dialect::Aws => Err(RenderError::Unsupported {
            construct: "dialect",
        }),
    }
}

struct SystemdDay {
    weekdays: Option<String>,
    day: String,
    end_of_month: bool,
}

fn render_systemd(schedule: &Schedule, calendar: &CalendarSpec) -> Result<String, RenderError> {
    let day = render_systemd_day(&calendar.day)?;
    let year = render_systemd_years(&calendar.years)?;
    let month = render_systemd_field(&values12(calendar.months), 2, 1, 12, false)?;
    let hour = render_systemd_field(&values24(calendar.hours), 2, 0, 23, true)?;
    let minute = render_systemd_field(&values60(calendar.minutes), 2, 0, 59, true)?;
    let second = render_systemd_field(&values60(calendar.seconds), 2, 0, 59, true)?;
    let mut text = String::new();
    if let Some(weekdays) = day.weekdays {
        text.push_str(&weekdays);
        text.push(' ');
    }
    let separator = if day.end_of_month { '~' } else { '-' };
    let _ = write!(
        text,
        "{year}-{month}{separator}{} {hour}:{minute}:{second}",
        day.day
    );
    match &schedule.zone {
        None => {}
        Some(crate::tz::ZoneSpec::Utc | crate::tz::ZoneSpec::Fixed { offset_seconds: 0 }) => {
            text.push_str(" UTC");
        }
        Some(crate::tz::ZoneSpec::Iana(name)) if name == "UTC" => text.push_str(" UTC"),
        Some(crate::tz::ZoneSpec::Iana(name)) => {
            text.push(' ');
            text.push_str(name);
        }
        Some(crate::tz::ZoneSpec::Fixed { .. }) => {
            return Err(RenderError::Inexpressible {
                reason: "systemd has no numeric zone offset",
            });
        }
    }
    Ok(text)
}

fn render_systemd_years(years: &YearSpec) -> Result<String, RenderError> {
    match years {
        YearSpec::Any => Ok("*".to_string()),
        YearSpec::Set(years) => {
            let mut sorted = years.clone();
            sorted.sort_unstable();
            sorted.dedup();
            if sorted.is_empty() {
                return Err(RenderError::Inexpressible {
                    reason: "empty year set",
                });
            }
            render_systemd_field(&sorted, 4, 1970, 2199, false)
        }
    }
}

fn render_systemd_day(day: &DayRule) -> Result<SystemdDay, RenderError> {
    if day.combine == DayCombine::Or {
        return Err(RenderError::Inexpressible {
            reason: "systemd combines weekday and date with AND",
        });
    }
    let weekdays = render_systemd_weekdays(&day.dow)?;
    let (day_text, end_of_month) = render_systemd_dom(&day.dom)?;
    Ok(SystemdDay {
        weekdays,
        day: day_text,
        end_of_month,
    })
}

fn systemd_weekday_name(iso: u8) -> &'static str {
    match iso {
        1 => "Mon",
        2 => "Tue",
        3 => "Wed",
        4 => "Thu",
        5 => "Fri",
        6 => "Sat",
        _ => "Sun",
    }
}

fn render_systemd_weekdays(items: &[DowItem]) -> Result<Option<String>, RenderError> {
    let mut bits = Bits7::empty();
    for item in items {
        match item {
            DowItem::Days(set) => bits = bits.union(*set),
            DowItem::Last(_) | DowItem::Nth(_, _) => {
                return Err(RenderError::Unsupported {
                    construct: "nth weekday",
                });
            }
        }
    }
    if bits == Bits7::full() || bits.is_empty() {
        return Ok(None);
    }
    let mut parts: Vec<String> = Vec::new();
    let mut current = 1u8;
    while current <= 7 {
        if !bits.contains(current) {
            current = current.saturating_add(1);
            continue;
        }
        let start = current;
        let mut end = current;
        while end < 7 && bits.contains(end.saturating_add(1)) {
            end = end.saturating_add(1);
        }
        if end.saturating_sub(start) >= 2 {
            parts.push(format!(
                "{}..{}",
                systemd_weekday_name(start),
                systemd_weekday_name(end)
            ));
        } else {
            let mut day = start;
            while day <= end {
                parts.push(systemd_weekday_name(day).to_string());
                day = day.saturating_add(1);
            }
        }
        current = end.saturating_add(1);
    }
    Ok(Some(parts.join(",")))
}

fn render_systemd_dom(items: &[DomItem]) -> Result<(String, bool), RenderError> {
    let mut bits = Bits31::empty();
    let mut has_days = false;
    let mut offsets: Vec<u8> = Vec::new();
    for item in items {
        match item {
            DomItem::Days(set) => {
                bits = bits.union(*set);
                has_days = true;
            }
            DomItem::Last { offset } => offsets.push(*offset),
            DomItem::NearestWeekday(_) => {
                return Err(RenderError::Unsupported { construct: "W" });
            }
        }
    }
    if !offsets.is_empty() {
        if has_days {
            return Err(RenderError::Inexpressible {
                reason: "systemd keeps the end-of-month flag over the whole day field",
            });
        }
        let mut values: Vec<u16> = Vec::new();
        for offset in offsets {
            values.push(u16::from(offset).saturating_add(1));
        }
        values.sort_unstable();
        values.dedup();
        if values.iter().any(|value| *value > 28) {
            return Err(RenderError::Inexpressible {
                reason: "end-of-month offset above 28",
            });
        }
        let text = render_systemd_field(&values, 2, 1, 28, false)?;
        return Ok((text, true));
    }
    if !has_days || bits == Bits31::full() {
        return Ok(("*".to_string(), false));
    }
    let values: Vec<u16> = bits.iter().map(u16::from).collect();
    Ok((render_systemd_field(&values, 2, 1, 31, false)?, false))
}

fn pad_value(value: u16, width: u8) -> String {
    format!("{value:0width$}", width = usize::from(width))
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one renderer covers star, single, range, step and list forms; the shorthand and range normal-form tests pin it"
)]
fn render_systemd_field(
    values: &[u16],
    width: u8,
    lo: u16,
    hi: u16,
    allow_step: bool,
) -> Result<String, RenderError> {
    let Some(first) = values.first().copied() else {
        return Err(RenderError::Inexpressible {
            reason: "empty field",
        });
    };
    let span = hi.saturating_sub(lo).saturating_add(1);
    if values.len() == usize::from(span) && first == lo {
        return Ok("*".to_string());
    }
    if values.len() == 1 {
        return Ok(pad_value(first, width));
    }
    let consecutive = values.iter().enumerate().all(|(index, value)| {
        u16::try_from(index)
            .ok()
            .and_then(|step| first.checked_add(step))
            .is_some_and(|expected| expected == *value)
    });
    if consecutive {
        let Some(last) = values.last().copied() else {
            return Ok(pad_value(first, width));
        };
        return Ok(format!(
            "{}..{}",
            pad_value(first, width),
            pad_value(last, width)
        ));
    }
    if allow_step
        && values.len() >= 2
        && let Some(second) = values.get(1).copied()
    {
        let step = second.saturating_sub(first);
        if step >= 2
            && values.iter().enumerate().all(|(index, value)| {
                u16::try_from(index)
                    .ok()
                    .and_then(|count| count.checked_mul(step))
                    .and_then(|delta| first.checked_add(delta))
                    .is_some_and(|expected| expected == *value)
            })
        {
            let Some(last) = values.last().copied() else {
                return Ok(pad_value(first, width));
            };
            if last.saturating_add(step) > hi {
                return Ok(format!("{}/{step}", pad_value(first, width)));
            }
            return Ok(format!(
                "{}..{}/{step}",
                pad_value(first, width),
                pad_value(last, width)
            ));
        }
    }
    let mut parts: Vec<String> = Vec::new();
    let mut start = first;
    let mut end = first;
    for value in values.iter().copied().skip(1) {
        if end.checked_add(1) == Some(value) {
            end = value;
        } else {
            push_systemd_run(&mut parts, start, end, width);
            start = value;
            end = value;
        }
    }
    push_systemd_run(&mut parts, start, end, width);
    Ok(parts.join(","))
}

fn push_systemd_run(parts: &mut Vec<String>, start: u16, end: u16, width: u8) {
    if end > start {
        parts.push(format!(
            "{}..{}",
            pad_value(start, width),
            pad_value(end, width)
        ));
    } else {
        parts.push(pad_value(start, width));
    }
}

fn values12(bits: Bits12) -> Vec<u16> {
    bits.iter().map(u16::from).collect()
}

fn render_five_field(
    schedule: &Schedule,
    calendar: &CalendarSpec,
    to: Dialect,
    kind: FiveKind,
) -> Result<String, RenderError> {
    if !(calendar.seconds.count() == 1 && calendar.seconds.contains(0)) {
        return Err(RenderError::Unsupported {
            construct: "seconds",
        });
    }
    if matches!(calendar.years, YearSpec::Set(_)) {
        return Err(RenderError::Unsupported { construct: "years" });
    }
    let allow_step = !matches!(kind, FiveKind::Posix);
    let (minute, hour) = render_minute_hour(schedule, calendar, allow_step)?;
    let month = render_bits12(calendar.months, true, allow_step)?;
    let (dom, dow) = render_day_five(&calendar.day, to, kind, allow_step)?;
    Ok(format!("{minute} {hour} {dom} {month} {dow}"))
}

fn render_quartz(calendar: &CalendarSpec) -> Result<String, RenderError> {
    let seconds = render_bits60(calendar.seconds)?;
    let minutes = render_bits60(calendar.minutes)?;
    let hours = render_bits24(calendar.hours)?;
    let months = render_bits12(calendar.months, true, true)?;
    let (dom, dow) = render_day_quartz(&calendar.day)?;
    let head = format!("{seconds} {minutes} {hours} {dom} {months} {dow}");
    match &calendar.years {
        YearSpec::Any => Ok(head),
        YearSpec::Set(years) => {
            let mut sorted = years.clone();
            sorted.sort_unstable();
            sorted.dedup();
            if sorted.is_empty() {
                return Err(RenderError::Inexpressible {
                    reason: "empty year set",
                });
            }
            let year = render_plain(&sorted, 1970, 2199, false, true)?;
            Ok(format!("{head} {year}"))
        }
    }
}

fn render_spring(calendar: &CalendarSpec) -> Result<String, RenderError> {
    if matches!(calendar.years, YearSpec::Set(_)) {
        return Err(RenderError::Unsupported { construct: "years" });
    }
    let seconds = render_bits60(calendar.seconds)?;
    let minutes = render_bits60(calendar.minutes)?;
    let hours = render_bits24(calendar.hours)?;
    let months = render_bits12(calendar.months, true, true)?;
    let (dom, dow) = render_day_spring(&calendar.day)?;
    Ok(format!("{seconds} {minutes} {hours} {dom} {months} {dow}"))
}

fn render_day_spring(day: &DayRule) -> Result<(String, String), RenderError> {
    let month_day_complete = dom_is_full(&day.dom);
    let weekday_complete = dow_is_full(&day.dow);
    match day.combine {
        DayCombine::And => {
            let dom = if month_day_complete {
                "*".to_string()
            } else {
                render_dom_items_spring(&day.dom)?
            };
            let dow = if weekday_complete {
                "*".to_string()
            } else {
                render_dow_items_spring(&day.dow)?
            };
            Ok((dom, dow))
        }
        DayCombine::DomOnly => Ok((render_dom_items_spring(&day.dom)?, "?".to_string())),
        DayCombine::DowOnly => Ok(("?".to_string(), render_dow_items_spring(&day.dow)?)),
        DayCombine::Or => {
            // WHY: Spring ANDs the day fields, so a restricted OR cannot be expressed;
            // an OR with a full side is every day, which `* *` does express.
            if month_day_complete || weekday_complete {
                Ok(("*".to_string(), "*".to_string()))
            } else {
                Err(RenderError::Inexpressible {
                    reason: "spring has no OR between day-of-month and day-of-week",
                })
            }
        }
    }
}

fn render_dom_items_spring(items: &[DomItem]) -> Result<String, RenderError> {
    let mut bits = Bits31::empty();
    let mut atoms: Vec<String> = Vec::new();
    for item in items {
        match item {
            DomItem::Days(set) => bits = bits.union(*set),
            DomItem::Last { offset } => atoms.push(render_last(*offset)?),
            DomItem::NearestWeekday(base) => atoms.push(render_nearest_spring(*base)?),
        }
    }
    if bits == Bits31::full() {
        return Ok("*".to_string());
    }
    if !bits.is_empty() {
        let values = values31(bits);
        atoms.push(render_plain(&values, 1, 31, true, true)?);
    }
    if atoms.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty day-of-month side",
        });
    }
    atoms.sort_unstable();
    Ok(atoms.join(","))
}

fn render_nearest_spring(base: NearestWeekdayBase) -> Result<String, RenderError> {
    match base {
        NearestWeekdayBase::Day(day) | NearestWeekdayBase::DayNoGuard(day) => {
            if (1..=31).contains(&day) {
                Ok(format!("{day}W"))
            } else {
                Err(RenderError::Inexpressible {
                    reason: "nearest-weekday day out of range",
                })
            }
        }
        NearestWeekdayBase::LastMinus(0) => Ok("LW".to_string()),
        NearestWeekdayBase::LastMinus(_) => Err(RenderError::Inexpressible {
            reason: "spring has no L-nW",
        }),
    }
}

fn render_dow_items_spring(items: &[DowItem]) -> Result<String, RenderError> {
    let mut bits = Bits7::empty();
    let mut atoms: Vec<String> = Vec::new();
    for item in items {
        match item {
            DowItem::Days(set) => bits = bits.union(*set),
            DowItem::Last(weekday) => {
                let number = weekday_to_dialect(Dialect::Spring, *weekday).ok_or(
                    RenderError::Unsupported {
                        construct: "dialect",
                    },
                )?;
                atoms.push(format!("{number}L"));
            }
            DowItem::Nth(weekday, k) => {
                if !(1..=5).contains(k) {
                    return Err(RenderError::Inexpressible {
                        reason: "nth weekday out of range",
                    });
                }
                let number = weekday_to_dialect(Dialect::Spring, *weekday).ok_or(
                    RenderError::Unsupported {
                        construct: "dialect",
                    },
                )?;
                atoms.push(format!("{number}#{k}"));
            }
        }
    }
    if bits == Bits7::full() {
        return Ok("*".to_string());
    }
    if !bits.is_empty() {
        let values = dow_values(bits, Dialect::Spring)?;
        atoms.push(render_plain(&values, 0, 6, true, true)?);
    }
    if atoms.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty day-of-week side",
        });
    }
    atoms.sort_unstable();
    Ok(atoms.join(","))
}

fn render_minute_hour(
    schedule: &Schedule,
    calendar: &CalendarSpec,
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    let minute_values = values60(calendar.minutes);
    let hour_values = values24(calendar.hours);
    if minute_values.is_empty() || hour_values.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty time field",
        });
    }
    let min_star = schedule.flags.min.first_char_star;
    let hour_star = schedule.flags.hour.first_char_star;
    let mut minute = render_time_field(&minute_values, 0, 59, min_star, allow_step)?;
    let mut hour = render_time_field(&hour_values, 0, 23, hour_star, allow_step)?;
    let output_wildcard = minute.starts_with('*') || hour.starts_with('*');
    if (min_star || hour_star) && !output_wildcard {
        // WHY: cronie's DST class depends on the minute or hour starting with `*`.
        if minute_values.contains(&0) {
            minute = render_star(&minute_values, 0, 59, allow_step).ok_or(
                RenderError::Inexpressible {
                    reason: "cannot preserve the wildcard DST class",
                },
            )?;
        } else if hour_values.contains(&0) {
            hour =
                render_star(&hour_values, 0, 23, allow_step).ok_or(RenderError::Inexpressible {
                    reason: "cannot preserve the wildcard DST class",
                })?;
        } else {
            return Err(RenderError::Inexpressible {
                reason: "cannot preserve the wildcard DST class",
            });
        }
    }
    Ok((minute, hour))
}

fn render_time_field(
    values: &[u16],
    lo: u16,
    hi: u16,
    wants_star: bool,
    allow_step: bool,
) -> Result<String, RenderError> {
    if wants_star && let Some(text) = render_star(values, lo, hi, allow_step) {
        return Ok(text);
    }
    render_plain(values, lo, hi, false, allow_step)
}

fn render_day_five(
    day: &DayRule,
    to: Dialect,
    kind: FiveKind,
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    let (month_day_bits, month_day_special) = dom_days(&day.dom);
    let (week_day_bits, week_day_special) = dow_days(&day.dow);
    if let Some(construct) = month_day_special {
        return Err(RenderError::Unsupported { construct });
    }
    if let Some(construct) = week_day_special {
        return Err(RenderError::Unsupported { construct });
    }
    let month_day_values = values31(month_day_bits);
    let week_day_values = dow_values(week_day_bits, to)?;
    match day.combine {
        DayCombine::Or => render_day_or(&month_day_values, &week_day_values, allow_step),
        DayCombine::And => match kind {
            FiveKind::Robfig => render_day_and_robfig(
                &month_day_values,
                &week_day_values,
                month_day_bits,
                week_day_bits,
                allow_step,
            ),
            FiveKind::StarPrefix | FiveKind::Posix => render_day_and_star_prefix(
                &month_day_values,
                &week_day_values,
                month_day_bits,
                week_day_bits,
                allow_step,
            ),
        },
        DayCombine::DomOnly => render_day_dom_only(&month_day_values, allow_step),
        DayCombine::DowOnly => render_day_dow_only(&week_day_values, allow_step),
    }
}

fn render_day_or(
    month_day_values: &[u16],
    week_day_values: &[u16],
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    // Or must keep both fields non-star, or the target would silently turn it into And.
    let dom = render_plain(month_day_values, 1, 31, false, allow_step)?;
    let dow = render_plain(week_day_values, 0, 6, false, allow_step)?;
    Ok((dom, dow))
}

fn render_day_and_robfig(
    month_day_values: &[u16],
    week_day_values: &[u16],
    month_day_bits: Bits31,
    week_day_bits: Bits7,
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    let month_day_full = month_day_bits == Bits31::full();
    let week_day_full = week_day_bits == Bits7::full();
    if month_day_full && week_day_full {
        Ok(("*".to_string(), "*".to_string()))
    } else if month_day_full {
        let dow = render_plain(week_day_values, 0, 6, false, allow_step)?;
        Ok(("*".to_string(), dow))
    } else if week_day_full {
        let dom = render_plain(month_day_values, 1, 31, false, allow_step)?;
        Ok((dom, "*".to_string()))
    } else {
        Err(RenderError::Inexpressible {
            reason: "robfig ANDs only when a day field is exactly star",
        })
    }
}

fn render_day_and_star_prefix(
    month_day_values: &[u16],
    week_day_values: &[u16],
    month_day_bits: Bits31,
    week_day_bits: Bits7,
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    // WHY: to_dialect_text must pick text whose star flags reproduce the IR combine;
    // "*/2" and "1-31/2" are the same set but different rules.
    let month_day_full = month_day_bits == Bits31::full();
    let week_day_full = week_day_bits == Bits7::full();
    if month_day_full && week_day_full {
        Ok(("*".to_string(), "*".to_string()))
    } else if month_day_full {
        let dow = render_plain(week_day_values, 0, 6, false, allow_step)?;
        Ok(("*".to_string(), dow))
    } else if week_day_full {
        let dom = render_plain(month_day_values, 1, 31, false, allow_step)?;
        Ok((dom, "*".to_string()))
    } else if month_day_bits.contains(1) {
        let dom =
            render_star(month_day_values, 1, 31, allow_step).ok_or(RenderError::Inexpressible {
                reason: "cannot set a star flag on the restricted day-of-month field",
            })?;
        let dow = render_plain(week_day_values, 0, 6, false, allow_step)?;
        Ok((dom, dow))
    } else if week_day_bits.contains(7) {
        let dom = render_plain(month_day_values, 1, 31, false, allow_step)?;
        let dow =
            render_star(week_day_values, 0, 6, allow_step).ok_or(RenderError::Inexpressible {
                reason: "cannot set a star flag on the restricted day-of-week field",
            })?;
        Ok((dom, dow))
    } else {
        Err(RenderError::Inexpressible {
            reason: "neither restricted day field can start with a star",
        })
    }
}

fn render_day_dom_only(
    month_day_values: &[u16],
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    let dom = render_plain(month_day_values, 1, 31, true, allow_step)?;
    Ok((dom, "*".to_string()))
}

fn render_day_dow_only(
    week_day_values: &[u16],
    allow_step: bool,
) -> Result<(String, String), RenderError> {
    let dow = render_plain(week_day_values, 0, 6, true, allow_step)?;
    Ok(("*".to_string(), dow))
}

fn render_day_quartz(day: &DayRule) -> Result<(String, String), RenderError> {
    match day.combine {
        DayCombine::Or => Err(RenderError::Inexpressible {
            reason: "quartz has no OR between day-of-month and day-of-week",
        }),
        DayCombine::DomOnly => Ok((render_dom_items(&day.dom)?, "?".to_string())),
        DayCombine::DowOnly => Ok(("?".to_string(), render_dow_items(&day.dow)?)),
        DayCombine::And => {
            let month_day_full = dom_is_full(&day.dom);
            let week_day_full = dow_is_full(&day.dow);
            if month_day_full && week_day_full {
                Ok(("*".to_string(), "?".to_string()))
            } else if month_day_full {
                Ok(("?".to_string(), render_dow_items(&day.dow)?))
            } else if week_day_full {
                Ok((render_dom_items(&day.dom)?, "?".to_string()))
            } else {
                Err(RenderError::Inexpressible {
                    reason: "quartz has no AND between day-of-month and day-of-week",
                })
            }
        }
    }
}

fn render_dom_items(items: &[DomItem]) -> Result<String, RenderError> {
    let mut bits = Bits31::empty();
    let mut atoms: Vec<String> = Vec::new();
    for item in items {
        match item {
            DomItem::Days(set) => bits = bits.union(*set),
            DomItem::Last { offset } => atoms.push(render_last(*offset)?),
            DomItem::NearestWeekday(base) => atoms.push(render_nearest(*base)?),
        }
    }
    if bits == Bits31::full() {
        return Ok("*".to_string());
    }
    if !bits.is_empty() {
        let values = values31(bits);
        atoms.push(render_plain(&values, 1, 31, true, true)?);
    }
    if atoms.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty day-of-month side",
        });
    }
    atoms.sort_unstable();
    Ok(atoms.join(","))
}

fn render_dow_items(items: &[DowItem]) -> Result<String, RenderError> {
    let mut bits = Bits7::empty();
    let mut special: Option<String> = None;
    for item in items {
        match item {
            DowItem::Days(set) => bits = bits.union(*set),
            DowItem::Last(weekday) => {
                let number = weekday_to_dialect(Dialect::Quartz, *weekday).ok_or(
                    RenderError::Unsupported {
                        construct: "dialect",
                    },
                )?;
                special = Some(format!("{number}L"));
            }
            DowItem::Nth(weekday, k) => {
                if !(1..=5).contains(k) {
                    return Err(RenderError::Inexpressible {
                        reason: "nth weekday out of range",
                    });
                }
                let number = weekday_to_dialect(Dialect::Quartz, *weekday).ok_or(
                    RenderError::Unsupported {
                        construct: "dialect",
                    },
                )?;
                special = Some(format!("{number}#{k}"));
            }
        }
    }
    if let Some(special) = special {
        if items.len() > 1 || !bits.is_empty() {
            return Err(RenderError::Inexpressible {
                reason: "special weekday must be the only day-of-week item",
            });
        }
        return Ok(special);
    }
    if bits == Bits7::full() {
        return Ok("*".to_string());
    }
    if bits.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty day-of-week side",
        });
    }
    let values = dow_values(bits, Dialect::Quartz)?;
    render_plain(&values, 1, 7, true, true)
}

fn render_last(offset: u8) -> Result<String, RenderError> {
    if offset > 30 {
        return Err(RenderError::Inexpressible {
            reason: "last-day offset out of range",
        });
    }
    if offset == 0 {
        Ok("L".to_string())
    } else {
        Ok(format!("L-{offset}"))
    }
}

fn render_nearest(base: NearestWeekdayBase) -> Result<String, RenderError> {
    match base {
        NearestWeekdayBase::Day(day) => {
            if (1..=31).contains(&day) {
                Ok(format!("{day}W"))
            } else {
                Err(RenderError::Inexpressible {
                    reason: "nearest-weekday day out of range",
                })
            }
        }
        NearestWeekdayBase::LastMinus(offset) => {
            if offset > 30 {
                return Err(RenderError::Inexpressible {
                    reason: "last-day offset out of range",
                });
            }
            if offset == 0 {
                Ok("LW".to_string())
            } else {
                Ok(format!("L-{offset}W"))
            }
        }
        NearestWeekdayBase::DayNoGuard(_) => Err(RenderError::Inexpressible {
            reason: "Quartz backs up a month-end Sunday; Spring moves it into the next month",
        }),
    }
}

fn dom_days(items: &[DomItem]) -> (Bits31, Option<&'static str>) {
    let mut bits = Bits31::empty();
    let mut special = None;
    for item in items {
        match item {
            DomItem::Days(set) => bits = bits.union(*set),
            DomItem::Last { .. } => {
                if special.is_none() {
                    special = Some("L");
                }
            }
            DomItem::NearestWeekday(_) => {
                if special.is_none() {
                    special = Some("W");
                }
            }
        }
    }
    (bits, special)
}

fn dow_days(items: &[DowItem]) -> (Bits7, Option<&'static str>) {
    let mut bits = Bits7::empty();
    let mut special = None;
    for item in items {
        match item {
            DowItem::Days(set) => bits = bits.union(*set),
            DowItem::Last(_) => {
                if special.is_none() {
                    special = Some("L");
                }
            }
            DowItem::Nth(_, _) => {
                if special.is_none() {
                    special = Some("#");
                }
            }
        }
    }
    (bits, special)
}

fn dom_is_full(items: &[DomItem]) -> bool {
    let mut bits = Bits31::empty();
    for item in items {
        if let DomItem::Days(set) = item {
            bits = bits.union(*set);
        }
    }
    bits == Bits31::full()
}

fn dow_is_full(items: &[DowItem]) -> bool {
    let mut bits = Bits7::empty();
    for item in items {
        if let DowItem::Days(set) = item {
            bits = bits.union(*set);
        }
    }
    bits == Bits7::full()
}

fn dow_values(bits: Bits7, to: Dialect) -> Result<Vec<u16>, RenderError> {
    let mut values = Vec::new();
    for iso in bits.iter() {
        let weekday = Weekday::from_iso(iso).ok_or(RenderError::Inexpressible {
            reason: "invalid weekday",
        })?;
        let number = weekday_to_dialect(to, weekday).ok_or(RenderError::Unsupported {
            construct: "dialect",
        })?;
        values.push(u16::from(number));
    }
    values.sort_unstable();
    Ok(values)
}

fn values60(bits: Bits60) -> Vec<u16> {
    bits.iter().map(u16::from).collect()
}

fn values24(bits: Bits24) -> Vec<u16> {
    bits.iter().map(u16::from).collect()
}

fn values31(bits: Bits31) -> Vec<u16> {
    bits.iter().map(u16::from).collect()
}

fn render_bits60(bits: Bits60) -> Result<String, RenderError> {
    let values = values60(bits);
    render_plain(&values, 0, 59, true, true)
}

fn render_bits24(bits: Bits24) -> Result<String, RenderError> {
    let values = values24(bits);
    render_plain(&values, 0, 23, true, true)
}

fn render_bits12(
    bits: Bits12,
    star_allowed: bool,
    allow_step: bool,
) -> Result<String, RenderError> {
    let values: Vec<u16> = bits.iter().map(u16::from).collect();
    render_plain(&values, 1, 12, star_allowed, allow_step)
}

fn render_star(values: &[u16], lo: u16, hi: u16, allow_step: bool) -> Option<String> {
    let first = values.first()?;
    if *first != lo {
        return None;
    }
    let span = hi.saturating_sub(lo).saturating_add(1);
    if values.len() == usize::from(span) {
        return Some("*".to_string());
    }
    if !allow_step {
        return None;
    }
    for step in 2..=span {
        if matches_progression(values, lo, hi, step) {
            return Some(format!("*/{step}"));
        }
    }
    let (_, rest) = values.split_first()?;
    if rest.is_empty() {
        return Some(format!("*/{span}"));
    }
    let rendered = render_plain(rest, lo, hi, false, true).ok()?;
    Some(format!("*/{span},{rendered}"))
}

fn render_plain(
    values: &[u16],
    lo: u16,
    hi: u16,
    star_allowed: bool,
    allow_step: bool,
) -> Result<String, RenderError> {
    if values.is_empty() {
        return Err(RenderError::Inexpressible {
            reason: "empty field",
        });
    }
    let max_step = hi.saturating_sub(lo);
    let span = max_step.saturating_add(1);
    if values.len() == usize::from(span) {
        if star_allowed {
            return Ok("*".to_string());
        }
        return Ok(format!("{lo}-{hi}"));
    }
    if star_allowed && allow_step {
        for step in 2..=max_step {
            if matches_progression(values, lo, hi, step) {
                return Ok(format!("*/{step}"));
            }
        }
    }
    if allow_step && let Some(text) = render_step_range(values, hi) {
        return Ok(text);
    }
    render_runs(values)
}

fn matches_progression(values: &[u16], lo: u16, hi: u16, step: u16) -> bool {
    let mut expected = lo;
    for value in values {
        if *value != expected {
            return false;
        }
        let Some(next) = expected.checked_add(step) else {
            return true;
        };
        expected = next;
    }
    expected > hi
}

fn render_step_range(values: &[u16], hi: u16) -> Option<String> {
    if values.len() < 3 {
        return None;
    }
    let mut iter = values.iter().copied();
    let first = iter.next()?;
    let second = iter.next()?;
    let step = second.checked_sub(first)?;
    if step < 2 {
        return None;
    }
    let mut previous = second;
    for value in iter {
        if value.checked_sub(previous) != Some(step) {
            return None;
        }
        previous = value;
    }
    if previous.saturating_add(step) <= hi {
        return None;
    }
    Some(format!("{first}-{previous}/{step}"))
}

fn render_runs(values: &[u16]) -> Result<String, RenderError> {
    let Some(first) = values.first().copied() else {
        return Err(RenderError::Inexpressible {
            reason: "empty field",
        });
    };
    let mut parts: Vec<String> = Vec::new();
    let mut start = first;
    let mut end = first;
    for value in values.iter().copied().skip(1) {
        if end.checked_add(1) == Some(value) {
            end = value;
        } else {
            push_run(&mut parts, start, end);
            start = value;
            end = value;
        }
    }
    push_run(&mut parts, start, end);
    Ok(parts.join(","))
}

fn push_run(parts: &mut Vec<String>, start: u16, end: u16) {
    if end.saturating_sub(start) >= 2 {
        parts.push(format!("{start}-{end}"));
    } else if start == end {
        parts.push(format!("{start}"));
    } else {
        parts.push(format!("{start}"));
        parts.push(format!("{end}"));
    }
}

// Test ids covered here: T-02-009 T-02-010 T-02-011 T-02-012 T-02-013 T-02-014
// T-02-030 T-02-037 T-02-038 T-02-039 T-02-040 T-02-042.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::Runtime;
    use crate::ir::origin::{FieldOrigin, SyntaxFlags};
    use crate::span::Span;
    use proptest::prelude::*;

    fn field(star: bool) -> FieldOrigin {
        FieldOrigin {
            first_char_star: star,
            is_exact_star_or_q: star,
            had_step_gt1: false,
            robfig_star_bit: star,
            text: Span { start: 0, end: 1 },
        }
    }

    fn flags(min_star: bool, hour_star: bool) -> SyntaxFlags {
        SyntaxFlags {
            sec: field(false),
            min: field(min_star),
            hour: field(hour_star),
            dom: field(false),
            month: field(false),
            dow: field(false),
            macro_name: None,
            tz_prefix: false,
            notes: Vec::new(),
        }
    }

    fn bits60(values: &[u8]) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits24(values: &[u8]) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits31(values: &[u8]) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits7(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits12(values: &[u8]) -> Bits12 {
        let mut bits = Bits12::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn full_day() -> DayRule {
        DayRule {
            combine: DayCombine::And,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Days(Bits7::full())],
        }
    }

    fn schedule(
        minutes: Bits60,
        hours: Bits24,
        day: DayRule,
        min_star: bool,
        hour_star: bool,
    ) -> Schedule {
        Schedule {
            dialect: Dialect::Vixie,
            runtime: Runtime::Cronie,
            trigger: Trigger::Calendar(CalendarSpec {
                seconds: bits60(&[0]),
                minutes,
                hours,
                day,
                months: Bits12::full(),
                years: YearSpec::Any,
                nondeterministic: false,
            }),
            flags: flags(min_star, hour_star),
            zone: None,
            source: String::new(),
            warnings: Vec::new(),
        }
    }

    fn quartz_schedule(seconds: Bits60, day: DayRule) -> Schedule {
        Schedule {
            dialect: Dialect::Quartz,
            runtime: Runtime::Quartz,
            trigger: Trigger::Calendar(CalendarSpec {
                seconds,
                minutes: bits60(&[0]),
                hours: bits24(&[9]),
                day,
                months: Bits12::full(),
                years: YearSpec::Any,
                nondeterministic: false,
            }),
            flags: flags(false, false),
            zone: None,
            source: String::new(),
            warnings: Vec::new(),
        }
    }

    fn odd_days() -> Bits31 {
        bits31(&[1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31])
    }

    fn even_days() -> Bits31 {
        bits31(&[2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30])
    }

    fn day_rule(combine: DayCombine, dom: Bits31, dow: Bits7) -> DayRule {
        DayRule {
            combine,
            dom: vec![DomItem::Days(dom)],
            dow: vec![DowItem::Days(dow)],
        }
    }

    /// A star step on a full hour is the most natural way to render a wildcard job.
    #[test]
    fn t_02_009_render_progressing_minutes_with_star_step() {
        let s = schedule(
            bits60(&[0, 15, 30, 45]),
            Bits24::full(),
            full_day(),
            true,
            true,
        );
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("*/15 * * * *".to_string())
        );
    }

    /// A progression that starts after the field minimum cannot use the star form.
    #[test]
    fn t_02_010_render_shifted_progression_as_range_step() {
        let s = schedule(
            bits60(&[5, 20, 35, 50]),
            Bits24::full(),
            full_day(),
            false,
            true,
        );
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("5-50/15 * * * *".to_string())
        );
    }

    /// Short runs are ranges only when they have at least three values.
    #[test]
    fn t_02_011_render_sorted_values_as_short_ranges_and_lists() {
        let s = schedule(
            bits60(&[1, 2, 3, 7]),
            Bits24::full(),
            full_day(),
            false,
            true,
        );
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("1-3,7 * * * *".to_string())
        );
    }

    /// Quartz cannot express the OR of two restricted day fields.
    #[test]
    fn t_02_012_reject_or_for_quartz() {
        let day = day_rule(DayCombine::Or, bits31(&[1, 15]), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert!(matches!(
            to_dialect_text(&s, Dialect::Quartz),
            Err(RenderError::Inexpressible { .. })
        ));
    }

    /// A day-of-week-only rule needs a star on the day-of-month side.
    #[test]
    fn t_02_013_render_dow_only_with_star_dom() {
        let day = DayRule {
            combine: DayCombine::DowOnly,
            dom: Vec::new(),
            dow: vec![DowItem::Days(bits7(&[1]))],
        };
        let s = quartz_schedule(bits60(&[0]), day);
        for target in [Dialect::Vixie, Dialect::K8s, Dialect::Gha] {
            assert_eq!(to_dialect_text(&s, target), Ok("0 9 * * 1".to_string()));
        }
    }

    /// A Quartz last-day rule has no vixie spelling.
    #[test]
    fn t_02_014_reject_quartz_last_for_vixie() {
        let day = DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::Last { offset: 0 }],
            dow: Vec::new(),
        };
        let s = quartz_schedule(bits60(&[0]), day);
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Err(RenderError::Unsupported { construct: "L" })
        );
    }

    /// When either day field starts with `*`, vixie combines the two sides with AND.
    #[test]
    fn t_02_037_render_or_with_odd_days_and_monday() {
        let day = day_rule(DayCombine::Or, odd_days(), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("0 0 1-31/2 * 1".to_string())
        );
    }

    /// Vixie can express AND on restricted fields only through a star-form side.
    #[test]
    fn t_02_038_render_and_with_odd_days_and_monday() {
        let day = day_rule(DayCombine::And, odd_days(), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("0 0 */2 * 1".to_string())
        );
    }

    /// robfig cannot AND two restricted day fields because its star bit needs a full field.
    #[test]
    fn t_02_039_reject_and_for_k8s() {
        let day = day_rule(DayCombine::And, odd_days(), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert!(matches!(
            to_dialect_text(&s, Dialect::K8s),
            Err(RenderError::Inexpressible { .. })
        ));
    }

    /// Vixie cannot star-form even days or a Monday-only week, so AND is refused.
    #[test]
    fn t_02_040_reject_and_with_even_days_and_monday() {
        let day = day_rule(DayCombine::And, even_days(), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert!(matches!(
            to_dialect_text(&s, Dialect::Vixie),
            Err(RenderError::Inexpressible { .. })
        ));
    }

    /// Day 1 plus day 15 uses the star form `*/31` for day 1, then lists day 15.
    #[test]
    fn t_02_042_render_and_with_day_one_and_day_fifteen() {
        let day = day_rule(DayCombine::And, bits31(&[1, 15]), bits7(&[1]));
        let s = schedule(bits60(&[0]), bits24(&[0]), day, false, false);
        assert_eq!(
            to_dialect_text(&s, Dialect::Vixie),
            Ok("0 0 */31,15 * 1".to_string())
        );
    }

    /// Quartz puts `?` on the full day side and renumbers weekdays with SUN=1.
    #[test]
    fn quartz_render_of_and_uses_question_mark() {
        let day = day_rule(DayCombine::And, Bits31::full(), bits7(&[1, 2, 3, 4, 5]));
        let s = schedule(bits60(&[0]), bits24(&[9]), day, false, false);
        assert_eq!(
            to_dialect_text(&s, Dialect::Quartz),
            Ok("0 0 9 ? * 2-6".to_string())
        );
    }

    proptest! {
        #[test]
        fn t_02_030_render_then_parse_preserves_the_key(
            minutes in prop::collection::vec(0u8..=59, 1..8),
            hours in prop::collection::vec(0u8..=23, 1..8),
            dom in prop::collection::vec(1u8..=31, 1..8),
            months in prop::collection::vec(1u8..=12, 1..8),
            dow in prop::collection::vec(1u8..=7, 1..8),
            min_star in any::<bool>(),
            hour_star in any::<bool>(),
            use_and in any::<bool>(),
        ) {
            let day = day_rule(
                if use_and { DayCombine::And } else { DayCombine::Or },
                bits31(&dom),
                bits7(&dow),
            );
            let schedule = Schedule {
                dialect: Dialect::Vixie,
                runtime: Runtime::Cronie,
                trigger: Trigger::Calendar(CalendarSpec {
                    seconds: bits60(&[0]),
                    minutes: bits60(&minutes),
                    hours: bits24(&hours),
                    day,
                    months: bits12(&months),
                    years: YearSpec::Any,
                    nondeterministic: false,
                }),
                flags: flags(min_star, hour_star),
                zone: None,
                source: String::new(),
                warnings: Vec::new(),
            };
            prop_assert!(schedule.validate().is_ok());
            if let Ok(text) = to_dialect_text(&schedule, Dialect::Vixie) {
                let parsed = crate::parse(
                    &text,
                    &crate::ParseOptions {
                        dialect: Dialect::Vixie,
                        runtime: Some(Runtime::Cronie),
                        ..crate::ParseOptions::default()
                    },
                )
                .expect("rendered text must parse");
                prop_assert_eq!(parsed.canonical(), schedule.canonical());
            }
        }
    }
}
