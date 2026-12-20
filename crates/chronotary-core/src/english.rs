//! Deterministic English sentences for every IR construct.
//!
//! WHY: the English is exhaustive over IR enums, so a new construct cannot ship
//! without a sentence.

use crate::dialect::{Dialect, Runtime};
use crate::ir::{
    Bits7, Bits12, Bits24, Bits31, Bits60, DayCombine, DayRule, DomItem, DowItem,
    NearestWeekdayBase, Schedule, Trigger, Weekday, YearSpec,
};
use crate::occur::TimeSet;
use crate::tz::{ZoneRef, ZoneSpec, default_row};

/// The unit named in a compressed value list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
}

impl Unit {
    fn plural(self) -> &'static str {
        match self {
            Self::Second => "seconds",
            Self::Minute => "minutes",
            Self::Hour => "hours",
        }
    }
}

/// The text of one field's source span, or an empty string when it is synthetic.
pub(crate) fn field_text<'a>(schedule: &'a Schedule, origin: &crate::ir::FieldOrigin) -> &'a str {
    let start = usize::try_from(origin.text.start).unwrap_or(usize::MAX);
    let end = usize::try_from(origin.text.end).unwrap_or(usize::MAX);
    schedule.source.get(start..end).unwrap_or("")
}

/// Compress a value list: runs of three or more become `a-b`, more than eight
/// values become `at N different <unit>s: x, y, ... z`.
pub(crate) fn list_phrase(vals: &[u8], unit: Unit) -> String {
    if vals.is_empty() {
        return String::new();
    }
    if vals.len() > 8 {
        let first = vals.first().copied().unwrap_or(0);
        let second = vals.get(1).copied().unwrap_or(first);
        let last = vals.last().copied().unwrap_or(first);
        return format!(
            "at {} different {}: {}, {}, ... {}",
            vals.len(),
            unit.plural(),
            first,
            second,
            last
        );
    }
    let pieces = compressed_pieces(vals);
    join_and(&pieces)
}

fn compressed_pieces(vals: &[u8]) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut start = vals.first().copied().unwrap_or(0);
    let mut end = start;
    for value in vals.iter().skip(1).copied() {
        if value == end.saturating_add(1) {
            end = value;
        } else {
            push_run(&mut pieces, start, end);
            start = value;
            end = value;
        }
    }
    push_run(&mut pieces, start, end);
    pieces
}

fn push_run(pieces: &mut Vec<String>, start: u8, end: u8) {
    let run = end.saturating_sub(start).saturating_add(1);
    if run >= 3 {
        pieces.push(format!("{start}-{end}"));
    } else {
        for value in start..=end {
            pieces.push(value.to_string());
        }
    }
}

fn join_and(parts: &[String]) -> String {
    let Some((last, rest)) = parts.split_last() else {
        return String::new();
    };
    if rest.is_empty() {
        return last.clone();
    }
    let mut text = rest.join(", ");
    text.push_str(" and ");
    text.push_str(last);
    text
}

/// The sentence for one schedule.
pub(crate) fn sentence(s: &Schedule) -> String {
    let mut parts = Vec::new();
    match &s.trigger {
        Trigger::Calendar(calendar) => {
            let times = TimeSet {
                hours: calendar.hours,
                minutes: calendar.minutes,
                seconds: calendar.seconds,
            };
            parts.push(time_phrase(&times));
            let day = day_phrase(&calendar.day, calendar.months, s.dialect);
            if !day.is_empty() {
                parts.push(day);
            }
            let months = months_phrase(calendar.months);
            if !months.is_empty() {
                parts.push(months);
            }
            let years = years_phrase(&calendar.years);
            if !years.is_empty() {
                parts.push(years);
            }
        }
        Trigger::Reboot => return "on reboot".to_string(),
        Trigger::Anchored { period_seconds } => {
            return format!("every {period_seconds} seconds from the anchor");
        }
        Trigger::Once { local } => return format!("once at {local}"),
    }
    parts.push(zone_phrase(s));
    let base = parts.join(" ");
    match numbering_note(s) {
        Some(note) => format!("{base}; {note}"),
        None => base,
    }
}

/// The English time-of-day phrase.
pub(crate) fn time_phrase(t: &TimeSet) -> String {
    let base = minute_hour_phrase(t);
    if t.seconds == Bits60::full() {
        if t.minutes == Bits60::full() && t.hours == Bits24::full() {
            return "every second".to_string();
        }
        return format!("every second of {base}");
    }
    let seconds: Vec<u8> = t.seconds.iter().collect();
    if seconds.len() == 1 && seconds.first() == Some(&0) {
        return base;
    }
    if seconds.len() > 8 {
        return format!("{} of {base}", list_phrase(&seconds, Unit::Second));
    }
    format!(
        "at second {} of {base}",
        join_and(&compressed_pieces(&seconds))
    )
}

fn minute_hour_phrase(t: &TimeSet) -> String {
    let minutes: Vec<u8> = t.minutes.iter().collect();
    let hours: Vec<u8> = t.hours.iter().collect();
    let min_full = t.minutes == Bits60::full();
    let hour_full = t.hours == Bits24::full();
    if min_full && hour_full {
        return "every minute".to_string();
    }
    if let Some(phrase) = progression_phrase(&minutes, &hours, hour_full) {
        return phrase;
    }
    minute_hour_remainder(&minutes, &hours, hour_full)
}

fn progression_phrase(minutes: &[u8], hours: &[u8], hour_full: bool) -> Option<String> {
    if let Some(step) = full_progression(minutes, 60) {
        if hour_full && step >= 2 {
            return Some(every_minutes_phrase(minutes, step));
        }
        if hours.len() > 1 && hours_contiguous(hours) && step >= 2 {
            return Some(every_minutes_range(minutes, step, hours));
        }
        if step >= 2 {
            if hours.len() == 1 {
                let hour = hours.first().copied().unwrap_or(0);
                return Some(format!("{} of hour {hour:02}", minutes_clause(minutes)));
            }
            return Some(format!(
                "{} of hours {}",
                minutes_clause(minutes),
                list_phrase(hours, Unit::Hour)
            ));
        }
    }
    if let Some(step) = full_progression(hours, 24)
        && minutes.len() == 1
        && minutes.first() == Some(&0)
    {
        if step >= 2 {
            return Some(format!("every {step} hours at :00"));
        }
        return Some("every hour at :00".to_string());
    }
    None
}

fn minute_hour_remainder(minutes: &[u8], hours: &[u8], hour_full: bool) -> String {
    if minutes.len() == 1 && minutes.first() == Some(&0) && hours.len() > 1 {
        return hour_list_phrase(hours);
    }
    if minutes.len() == 1 && hours.len() == 1 {
        let hour = hours.first().copied().unwrap_or(0);
        let minute = minutes.first().copied().unwrap_or(0);
        return format!("at {hour:02}:{minute:02}");
    }
    if minutes.len() == 1 && hours.len() > 1 {
        let minute = minutes.first().copied().unwrap_or(0);
        if hours_contiguous(hours) {
            let first = hours.first().copied().unwrap_or(0);
            let last = hours.last().copied().unwrap_or(first);
            return format!("at minute {minute:02} of every hour from {first:02} to {last:02}");
        }
        return format!(
            "at minute {minute:02} of hours {}",
            list_phrase(hours, Unit::Hour)
        );
    }
    if hour_full {
        return format!("{} of every hour", minutes_clause(minutes));
    }
    if hours_contiguous(hours) {
        let first = hours.first().copied().unwrap_or(0);
        let last = hours.last().copied().unwrap_or(first);
        return format!(
            "{} of every hour from {first:02} to {last:02}",
            minutes_clause(minutes)
        );
    }
    format!(
        "{} of hours {}",
        minutes_clause(minutes),
        list_phrase(hours, Unit::Hour)
    )
}

fn hour_list_phrase(hours: &[u8]) -> String {
    if hours_contiguous(hours) {
        let first = hours.first().copied().unwrap_or(0);
        let last = hours.last().copied().unwrap_or(first);
        return format!("at minute 00 of every hour from {first:02} to {last:02}");
    }
    format!("at minute 00 of hours {}", list_phrase(hours, Unit::Hour))
}

fn every_minutes_phrase(minutes: &[u8], step: u8) -> String {
    if minutes.len() <= 8 {
        let ats: Vec<String> = minutes
            .iter()
            .map(|minute| format!(":{minute:02}"))
            .collect();
        format!("every {step} minutes (at {})", ats.join(", "))
    } else {
        format!("every {step} minutes ({} times an hour)", minutes.len())
    }
}

fn every_minutes_range(minutes: &[u8], step: u8, hours: &[u8]) -> String {
    let first_hour = hours.first().copied().unwrap_or(0);
    let last_hour = hours.last().copied().unwrap_or(first_hour);
    let first_minute = minutes.first().copied().unwrap_or(0);
    let last_minute = minutes.last().copied().unwrap_or(first_minute);
    format!(
        "every {step} minutes from {first_hour:02}:{first_minute:02} to {last_hour:02}:{last_minute:02}"
    )
}

fn minutes_clause(minutes: &[u8]) -> String {
    if minutes.len() > 8 {
        list_phrase(minutes, Unit::Minute)
    } else {
        format!("at minutes {}", list_phrase(minutes, Unit::Minute))
    }
}

fn hours_contiguous(hours: &[u8]) -> bool {
    let Some(first) = hours.first().copied() else {
        return false;
    };
    let Some(last) = hours.last().copied() else {
        return false;
    };
    let expected = last.saturating_sub(first).saturating_add(1);
    u32::try_from(hours.len()).unwrap_or(0) == u32::from(expected)
        && hours.iter().enumerate().all(|(index, value)| {
            u32::try_from(index)
                .is_ok_and(|i| first.saturating_add(u8::try_from(i).unwrap_or(255)) == *value)
        })
}

fn full_progression(vals: &[u8], span: u16) -> Option<u8> {
    let first = vals.first().copied()?;
    let second = vals.get(1).copied()?;
    if first != 0 || second <= first {
        return None;
    }
    let step = second.saturating_sub(first);
    let last = vals.last().copied()?;
    if u16::from(last.saturating_add(step)) < span {
        return None;
    }
    if !span.is_multiple_of(u16::from(step)) {
        return None;
    }
    let arithmetic = vals.iter().enumerate().all(|(index, value)| {
        u16::try_from(index)
            .ok()
            .and_then(|index| index.checked_mul(u16::from(step)))
            .and_then(|expected| u8::try_from(expected).ok())
            == Some(*value)
    });
    arithmetic.then_some(step)
}

/// The English day phrase.
pub(crate) fn day_phrase(rule: &DayRule, _months: Bits12, _source: Dialect) -> String {
    match rule.combine {
        DayCombine::Or => format!(
            "on {} or on {} (cron uses OR when both day fields are restricted)",
            dom_clause(rule),
            weekday_clause(rule)
        ),
        DayCombine::And => {
            let dom_complete = dom_is_full(&rule.dom);
            let weekday_complete = dow_is_full(&rule.dow);
            if dom_complete && weekday_complete {
                "every day".to_string()
            } else if dom_complete {
                format!("on {}", weekday_clause(rule))
            } else if weekday_complete {
                format!("on {}", dom_clause(rule))
            } else {
                format!(
                    "on days {} of the month that are {}",
                    dom_list(&rule.dom),
                    weekday_clause(rule)
                )
            }
        }
        DayCombine::DomOnly => format!("on {}", dom_clause(rule)),
        DayCombine::DowOnly => format!("on {}", weekday_clause(rule)),
    }
}

fn dom_is_full(dom: &[DomItem]) -> bool {
    let mut full = false;
    for item in dom {
        match item {
            DomItem::Days(bits) => {
                if *bits == Bits31::full() {
                    full = true;
                }
            }
            DomItem::Last { .. } | DomItem::NearestWeekday(_) => return false,
        }
    }
    full
}

fn dow_is_full(dow: &[DowItem]) -> bool {
    let mut full = false;
    for item in dow {
        match item {
            DowItem::Days(bits) => {
                if *bits == Bits7::full() {
                    full = true;
                }
            }
            DowItem::Last(_) | DowItem::Nth(_, _) => return false,
        }
    }
    full
}

fn dom_clause(rule: &DayRule) -> String {
    if rule.dom.len() == 1
        && let Some(item) = rule.dom.first()
    {
        match item {
            DomItem::Days(_) => return format!("{} of the month", dom_list(&rule.dom)),
            DomItem::Last { offset } => return last_phrase(*offset),
            DomItem::NearestWeekday(base) => return nearest_phrase(*base),
        }
    }
    let parts: Vec<String> = rule
        .dom
        .iter()
        .map(|item| match item {
            DomItem::Days(bits) => format!("day {} of the month", dom_days(*bits)),
            DomItem::Last { offset } => last_phrase(*offset),
            DomItem::NearestWeekday(base) => nearest_phrase(*base),
        })
        .collect();
    join_and(&parts)
}

fn dom_list(dom: &[DomItem]) -> String {
    let mut values = Vec::new();
    for item in dom {
        if let DomItem::Days(bits) = item {
            values.extend(bits.iter());
        }
    }
    let phrase = join_and(&compressed_pieces(&values));
    format!("day {phrase}")
}

fn dom_days(bits: Bits31) -> String {
    let values: Vec<u8> = bits.iter().collect();
    let phrase = join_and(&compressed_pieces(&values));
    format!("day {phrase}")
}

fn last_phrase(offset: u8) -> String {
    match offset {
        0 => "the last day of the month".to_string(),
        n => format!("{n} days before the last day of the month"),
    }
}

fn nearest_phrase(base: NearestWeekdayBase) -> String {
    match base {
        NearestWeekdayBase::Day(day) => format!("the weekday nearest day {day}"),
        NearestWeekdayBase::DayNoGuard(day) => {
            format!("the weekday nearest day {day} (a month-end Sunday moves to the next month)")
        }
        NearestWeekdayBase::LastMinus(0) => {
            "the last weekday of the month (the weekday nearest to the last day)".to_string()
        }
        NearestWeekdayBase::LastMinus(offset) => {
            format!("the weekday nearest to the day {offset} days before the last day of the month")
        }
    }
}

fn weekday_clause(rule: &DayRule) -> String {
    weekday_items_phrase(&rule.dow)
}

fn weekday_items_phrase(dow: &[DowItem]) -> String {
    if dow.len() == 1
        && let Some(item) = dow.first()
    {
        match item {
            DowItem::Last(day) => return format!("the last {}", weekday_name(*day)),
            DowItem::Nth(day, nth) => {
                return format!("the {} {}", ordinal_word(*nth), weekday_name(*day));
            }
            DowItem::Days(_) => {}
        }
    }
    let mut bits = Bits7::empty();
    for item in dow {
        if let DowItem::Days(days) = item {
            bits = bits.union(*days);
        }
    }
    weekdays_phrase(bits)
}

fn weekdays_phrase(bits: Bits7) -> String {
    if bits == Bits7::full() {
        return "every day".to_string();
    }
    if bits.is_empty() {
        return "no weekday".to_string();
    }
    let start_index = weekday_start(bits);
    let count = WEEK_ORDER.len();
    let mut pieces = Vec::new();
    let mut offset = 0usize;
    while offset < count {
        let day = weekday_at(start_index, offset);
        if !bits.contains(day.number()) {
            offset = offset.saturating_add(1);
            continue;
        }
        let run_end = weekday_run_end(bits, start_index, offset, count);
        push_weekday_run(&mut pieces, start_index, offset, run_end);
        offset = run_end.saturating_add(1);
    }
    join_and(&pieces)
}

fn weekday_at(start_index: usize, offset: usize) -> Weekday {
    let index = start_index
        .saturating_add(offset)
        .checked_rem(WEEK_ORDER.len())
        .unwrap_or(0);
    WEEK_ORDER.get(index).copied().unwrap_or(Weekday::Sun)
}

fn weekday_start(bits: Bits7) -> usize {
    for (index, day) in WEEK_ORDER.iter().enumerate() {
        let previous = index
            .checked_sub(1)
            .and_then(|slot| WEEK_ORDER.get(slot))
            .copied()
            .unwrap_or(Weekday::Sat);
        if bits.contains(day.number()) && !bits.contains(previous.number()) {
            return index;
        }
    }
    0
}

fn weekday_run_end(bits: Bits7, start_index: usize, offset: usize, count: usize) -> usize {
    let mut run_end = offset;
    while run_end.saturating_add(1) < count {
        let next = weekday_at(start_index, run_end.saturating_add(1));
        if bits.contains(next.number()) {
            run_end = run_end.saturating_add(1);
        } else {
            break;
        }
    }
    run_end
}

fn push_weekday_run(pieces: &mut Vec<String>, start_index: usize, offset: usize, run_end: usize) {
    let day = weekday_at(start_index, offset);
    let run = run_end.saturating_sub(offset).saturating_add(1);
    if run >= 3 {
        let end = weekday_at(start_index, run_end);
        pieces.push(format!("{} to {}", weekday_name(day), weekday_name(end)));
    } else {
        for step in offset..=run_end {
            pieces.push(weekday_name(weekday_at(start_index, step)).to_string());
        }
    }
}

/// The canonical week order: Sunday first, matching Vixie numbering.
const WEEK_ORDER: [Weekday; 7] = [
    Weekday::Sun,
    Weekday::Mon,
    Weekday::Tue,
    Weekday::Wed,
    Weekday::Thu,
    Weekday::Fri,
    Weekday::Sat,
];

/// The English month phrase; the full month set is omitted.
pub(crate) fn months_phrase(months: Bits12) -> String {
    if months == Bits12::full() || months.is_empty() {
        return String::new();
    }
    let names: Vec<String> = months
        .iter()
        .filter_map(|month| MONTH_NAMES.get(usize::from(month).saturating_sub(1)))
        .map(|name| (*name).to_string())
        .collect();
    format!("in {}", join_and(&names))
}

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The English year phrase.
pub(crate) fn years_phrase(years: &YearSpec) -> String {
    let YearSpec::Set(values) = years else {
        return String::new();
    };
    match values.as_slice() {
        [] => "in no year".to_string(),
        [only] => format!("in {only} only"),
        [first, rest @ ..] => {
            let last = rest.last().copied().unwrap_or(*first);
            let contiguous = u32::from(last)
                .checked_sub(u32::from(*first))
                .map(|distance| distance.saturating_add(1))
                == u32::try_from(values.len()).ok();
            if contiguous && values.len() > 2 {
                format!("in {first}-{last}")
            } else {
                let texts: Vec<String> = values.iter().map(u16::to_string).collect();
                format!("in {}", join_and(&texts))
            }
        }
    }
}

fn zone_phrase(s: &Schedule) -> String {
    let spec = s.zone.clone().unwrap_or(ZoneSpec::Utc);
    match &spec {
        ZoneSpec::Utc => "in UTC".to_string(),
        ZoneSpec::Fixed { offset_seconds } => {
            format!("in UTC{}", format_offset(*offset_seconds))
        }
        ZoneSpec::Iana(name) => {
            let row = ZoneRef::from_spec(&spec)
                .ok()
                .and_then(|zone| default_row(s.runtime, &zone).ok())
                .map_or("utc", |row| row.id);
            format!(
                "in {name} (runtime {}, DST rule {row})",
                runtime_name(s.runtime)
            )
        }
    }
}

fn runtime_name(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Cronie => "cronie",
        Runtime::Debian => "debian",
        Runtime::Vixie4 => "vixie4",
        Runtime::Posix => "posix",
        Runtime::Gha => "gha",
        Runtime::Robfig => "robfig",
        Runtime::K8s => "k8s",
        Runtime::Quartz => "quartz",
        Runtime::EventbridgeRule => "eventbridge-rule",
        Runtime::EventbridgeScheduler => "eventbridge-scheduler",
        Runtime::Spring => "spring",
        Runtime::Systemd => "systemd",
    }
}

fn format_offset(offset_seconds: i32) -> String {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let total = offset_seconds.unsigned_abs();
    let hours = total / 3_600;
    let minutes = (total % 3_600) / 60;
    let seconds = total % 60;
    if seconds == 0 {
        format!("{sign}{hours:02}:{minutes:02}")
    } else {
        format!("{sign}{hours:02}:{minutes:02}:{seconds:02}")
    }
}

fn weekday_name(day: Weekday) -> &'static str {
    match day {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

fn ordinal_word(nth: u8) -> &'static str {
    match nth {
        1 => "first",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        _ => "last",
    }
}

fn numbering_note(s: &Schedule) -> Option<String> {
    let text = field_text(s, &s.flags.dow);
    if !text.is_empty() && text.bytes().any(|byte| byte.is_ascii_digit()) {
        match s.dialect {
            Dialect::Quartz | Dialect::Aws => {
                let name = if s.dialect == Dialect::Quartz {
                    "Quartz"
                } else {
                    "AWS"
                };
                let (quartz, _) = weekday_text_meanings(s.dialect, text)?;
                return Some(format!(
                    "you wrote \"{}\"; in {name} that is {quartz}",
                    escape(text)
                ));
            }
            Dialect::Vixie | Dialect::Posix | Dialect::Gha | Dialect::K8s => {
                if text.bytes().any(|byte| byte == b'0' || byte == b'7') {
                    let meaning = vixie_meaning(text)?;
                    return Some(format!(
                        "you wrote \"{}\"; in Vixie that is {meaning}",
                        escape(text)
                    ));
                }
                return None;
            }
            Dialect::Spring => {
                if text.bytes().any(|byte| byte == b'0' || byte == b'7') {
                    let meaning = vixie_meaning(text)?;
                    return Some(format!(
                        "you wrote \"{}\"; in Spring that is {meaning}",
                        escape(text)
                    ));
                }
                return None;
            }
            Dialect::Systemd => return None,
        }
    }
    None
}

fn escape(text: &str) -> String {
    crate::escape::escape_for_display(text).into_owned()
}

/// The meaning of weekday-number text under Quartz (SUN=1) and Vixie (SUN=0).
pub(crate) fn weekday_text_meanings(dialect: Dialect, text: &str) -> Option<(String, String)> {
    let _ = dialect;
    if let Some((day_text, nth_text)) = text.split_once('#') {
        let nth: u8 = nth_text.parse().ok()?;
        let quartz_day = quartz_number(day_text)?;
        let vixie_day = vixie_number(day_text)?;
        return Some((
            format!("the {} {}", ordinal_word(nth), weekday_name(quartz_day)),
            format!("the {} {}", ordinal_word(nth), weekday_name(vixie_day)),
        ));
    }
    if let Some(day_text) = text.strip_suffix('L') {
        let quartz_day = quartz_number(day_text)?;
        let vixie_day = vixie_number(day_text)?;
        return Some((
            format!("the last {}", weekday_name(quartz_day)),
            format!("the last {}", weekday_name(vixie_day)),
        ));
    }
    if let Some((low_text, high_text)) = text.split_once('-') {
        let quartz_set = quartz_range(low_text, high_text)?;
        let vixie_set = vixie_range(low_text, high_text)?;
        return Some((weekdays_phrase(quartz_set), weekdays_phrase(vixie_set)));
    }
    let quartz_day = quartz_number(text)?;
    let vixie_day = vixie_number(text)?;
    Some((
        weekday_name(quartz_day).to_string(),
        weekday_name(vixie_day).to_string(),
    ))
}

fn vixie_meaning(text: &str) -> Option<String> {
    if let Some((low_text, high_text)) = text.split_once('-') {
        return Some(weekdays_phrase(vixie_range(low_text, high_text)?));
    }
    Some(weekday_name(vixie_number(text)?).to_string())
}

fn quartz_number(text: &str) -> Option<Weekday> {
    let value: u8 = text.parse().ok()?;
    match value {
        1 => Some(Weekday::Sun),
        2 => Some(Weekday::Mon),
        3 => Some(Weekday::Tue),
        4 => Some(Weekday::Wed),
        5 => Some(Weekday::Thu),
        6 => Some(Weekday::Fri),
        7 => Some(Weekday::Sat),
        _ => None,
    }
}

fn vixie_number(text: &str) -> Option<Weekday> {
    let value: u8 = text.parse().ok()?;
    match value {
        0 | 7 => Some(Weekday::Sun),
        1 => Some(Weekday::Mon),
        2 => Some(Weekday::Tue),
        3 => Some(Weekday::Wed),
        4 => Some(Weekday::Thu),
        5 => Some(Weekday::Fri),
        6 => Some(Weekday::Sat),
        _ => None,
    }
}

fn quartz_range(low: &str, high: &str) -> Option<Bits7> {
    let low_value: u8 = low.parse().ok()?;
    let high_value: u8 = high.parse().ok()?;
    if low_value == 0 || low_value > high_value || high_value > 7 {
        return None;
    }
    let mut bits = Bits7::empty();
    for value in low_value..=high_value {
        bits.insert(quartz_number(&value.to_string())?.number())
            .ok()?;
    }
    Some(bits)
}

fn vixie_range(low: &str, high: &str) -> Option<Bits7> {
    let low_value: u8 = low.parse().ok()?;
    let high_value: u8 = high.parse().ok()?;
    if low_value > high_value || high_value > 7 {
        return None;
    }
    let mut bits = Bits7::empty();
    for value in low_value..=high_value {
        bits.insert(vixie_number(&value.to_string())?.number())
            .ok()?;
    }
    Some(bits)
}

// Test ids covered here: T-13-001 T-13-004 T-13-005 T-13-022 T-13-023 T-13-024
// T-13-025 T-13-026 T-13-045.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
    use crate::ir::{CalendarSpec, FieldOrigin, SyntaxFlags};
    use crate::limits::Limits;
    use crate::span::Span;
    use crate::tz::ZoneSpec;
    use proptest::prelude::*;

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

    /// EC-EXP-001: a quarter-hour job in office hours renders every key phrase.
    #[test]
    fn t_13_001_quarter_hour_office_schedule_reads_naturally() {
        let s = schedule("*/15 9-17 * * 1-5", Dialect::Vixie, Runtime::Cronie, None);
        let text = sentence(&s);
        assert!(text.contains("every 15 minutes"), "{text}");
        assert!(text.contains("from 09:00 to 17:45"), "{text}");
        assert!(text.contains("Monday to Friday"), "{text}");
    }

    /// EC-EXP-004: Quartz's third Friday uses ordinal phrase, never a number pair.
    #[test]
    fn t_13_004_quartz_nth_weekday_says_third_friday() {
        let s = schedule("0 0 0 ? * 6#3", Dialect::Quartz, Runtime::Quartz, None);
        let text = sentence(&s);
        assert!(text.contains("on the third Friday"), "{text}");
    }

    /// EC-EXP-005: LW is "the last weekday of the month".
    #[test]
    fn t_13_005_quartz_last_weekday_says_last_weekday_of_month() {
        let s = schedule("0 0 0 LW * ?", Dialect::Quartz, Runtime::Quartz, None);
        let text = sentence(&s);
        assert!(text.contains("on the last weekday of the month"), "{text}");
    }

    /// EC-EXP-008: a month list prints full month names with "and".
    #[test]
    fn t_13_022_month_list_names_january_april_july_october() {
        let s = schedule("0 9 * 1,4,7,10 *", Dialect::Vixie, Runtime::Cronie, None);
        let text = sentence(&s);
        assert!(
            text.contains("in January, April, July and October"),
            "{text}"
        );
    }

    /// EC-EXP-009: nine minutes are summarised by count and endpoints.
    #[test]
    fn t_13_023_nine_minute_list_is_summarised_by_count() {
        let s = schedule(
            "0,5,10,15,20,25,30,35,40 * * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            None,
        );
        let text = sentence(&s);
        assert!(
            text.contains("at 9 different minutes: 0, 5, ... 40"),
            "{text}"
        );
    }

    /// EC-EXP-010: Quartz L-3 is three days before the last day.
    #[test]
    fn t_13_024_quartz_l_minus_three_names_the_offset() {
        let s = schedule("0 0 0 L-3 * ?", Dialect::Quartz, Runtime::Quartz, None);
        let text = sentence(&s);
        assert!(
            text.contains("3 days before the last day of the month"),
            "{text}"
        );
    }

    /// EC-EXP-011: a single Quartz year says "only".
    #[test]
    fn t_13_025_quartz_single_year_says_in_2027_only() {
        let s = schedule("0 0 0 1 1 ? 2027", Dialect::Quartz, Runtime::Quartz, None);
        let text = sentence(&s);
        assert!(text.contains("in 2027 only"), "{text}");
    }

    /// EC-EXP-012: the AWS numbering note names both readings (constructs the IR).
    #[test]
    fn t_13_026_aws_one_to_five_is_sunday_to_thursday() {
        let mut s = schedule("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz, None);
        s.dialect = Dialect::Aws;
        s.runtime = Runtime::EventbridgeScheduler;
        let text = sentence(&s);
        assert!(
            text.contains("you wrote \"1-5\"; in AWS that is Sunday to Thursday"),
            "{text}"
        );
    }

    /// EC-EXP-013: */40 is a minute list, never "every 40 minutes".
    #[test]
    fn t_13_045_uneven_forty_minute_step_never_says_every_40_minutes() {
        let s = schedule("*/40 * * * *", Dialect::Vixie, Runtime::Cronie, None);
        let text = sentence(&s);
        assert!(text.contains("at minutes 0 and 40 of every hour"), "{text}");
        assert!(!text.contains("every 40 minutes"), "{text}");
    }

    /// The source-numbering note for Quartz 1-5 must name Sunday to Thursday.
    #[test]
    fn numbering_note_for_quartz_one_to_five_is_ascii() {
        let s = schedule("0 0 9 ? * 1-5", Dialect::Quartz, Runtime::Quartz, None);
        let text = sentence(&s);
        assert!(
            text.contains("you wrote \"1-5\"; in Quartz that is Sunday to Thursday"),
            "{text}"
        );
        assert!(text.is_ascii());
    }

    /// A synthetic `FieldOrigin` makes `field_text` return an empty string safely.
    #[test]
    fn field_text_outside_the_source_is_empty() {
        let mut s = schedule("* * * * *", Dialect::Vixie, Runtime::Cronie, None);
        s.flags.dow = FieldOrigin {
            first_char_star: false,
            is_exact_star_or_q: false,
            had_step_gt1: false,
            robfig_star_bit: false,
            text: Span {
                start: 99,
                end: 120,
            },
        };
        assert!(field_text(&s, &s.flags.dow).is_empty());
    }

    /// Two or more values join with "and", while a full month set is omitted.
    #[test]
    fn list_and_month_helpers_cover_small_sets() {
        assert_eq!(list_phrase(&[0, 40], Unit::Minute), "0 and 40");
        assert_eq!(list_phrase(&[1, 2, 3], Unit::Hour), "1-3");
        assert_eq!(months_phrase(Bits12::full()), "");
        let mut months = Bits12::empty();
        months.insert(1).expect("month fits");
        months.insert(2).expect("month fits");
        assert_eq!(months_phrase(months), "in January and February");
    }

    fn bits60(values: Vec<u8>) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            bits.insert(value).expect("minute or second fits");
        }
        bits
    }

    fn bits24(values: Vec<u8>) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            bits.insert(value).expect("hour fits");
        }
        bits
    }

    fn bits31(values: Vec<u8>) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            let _ = bits.insert(value);
        }
        bits
    }

    fn bits7(values: Vec<u8>) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            let _ = bits.insert(value);
        }
        bits
    }

    fn bits12(values: Vec<u8>) -> Bits12 {
        let mut bits = Bits12::empty();
        for value in values {
            let _ = bits.insert(value);
        }
        if bits.is_empty() {
            bits.insert(1).expect("month fits");
        }
        bits
    }

    fn origin() -> FieldOrigin {
        FieldOrigin {
            first_char_star: false,
            is_exact_star_or_q: false,
            had_step_gt1: false,
            robfig_star_bit: false,
            text: Span { start: 0, end: 0 },
        }
    }

    fn select_dialect() -> impl Strategy<Value = Dialect> {
        prop::sample::select(vec![
            Dialect::Vixie,
            Dialect::Posix,
            Dialect::Gha,
            Dialect::K8s,
            Dialect::Quartz,
            Dialect::Aws,
            Dialect::Spring,
            Dialect::Systemd,
        ])
    }

    fn select_runtime() -> impl Strategy<Value = Runtime> {
        prop::sample::select(vec![
            Runtime::Cronie,
            Runtime::Posix,
            Runtime::Gha,
            Runtime::Robfig,
            Runtime::K8s,
            Runtime::Quartz,
            Runtime::EventbridgeScheduler,
        ])
    }

    fn select_combine() -> impl Strategy<Value = DayCombine> {
        prop::sample::select(vec![
            DayCombine::Or,
            DayCombine::And,
            DayCombine::DomOnly,
            DayCombine::DowOnly,
        ])
    }

    fn select_zone() -> impl Strategy<Value = Option<ZoneSpec>> {
        prop::sample::select(vec![
            None,
            Some(ZoneSpec::Utc),
            Some(ZoneSpec::Fixed {
                offset_seconds: 19_800,
            }),
            Some(ZoneSpec::Iana("America/New_York".to_string())),
        ])
    }

    fn select_trigger() -> impl Strategy<Value = Trigger> {
        prop::sample::select(vec![
            Trigger::Reboot,
            Trigger::Anchored {
                period_seconds: 3600,
            },
        ])
    }

    fn field_values(lo: u8, hi: u8, max: usize) -> impl Strategy<Value = Vec<u8>> {
        prop::collection::vec(lo..hi, 0..max)
    }

    #[derive(Debug)]
    struct RandomParts {
        dialect: Dialect,
        runtime: Runtime,
        combine: DayCombine,
        zone: Option<ZoneSpec>,
        trigger: Trigger,
        seconds: Vec<u8>,
        minutes: Vec<u8>,
        hours: Vec<u8>,
        dom: Vec<u8>,
        dow: Vec<u8>,
        months: Vec<u8>,
        calendar_trigger: bool,
    }

    fn random_schedule() -> impl Strategy<Value = Schedule> {
        (
            select_dialect(),
            select_runtime(),
            select_combine(),
            select_zone(),
            select_trigger(),
            field_values(0, 60, 8),
            field_values(0, 60, 8),
            field_values(0, 24, 6),
            field_values(1, 32, 8),
            field_values(1, 8, 6),
            field_values(1, 13, 5),
            any::<bool>(),
        )
            .prop_map(
                |(
                    dialect,
                    runtime,
                    combine,
                    zone,
                    trigger,
                    seconds,
                    minutes,
                    hours,
                    dom,
                    dow,
                    months,
                    calendar_trigger,
                )| RandomParts {
                    dialect,
                    runtime,
                    combine,
                    zone,
                    trigger,
                    seconds,
                    minutes,
                    hours,
                    dom,
                    dow,
                    months,
                    calendar_trigger,
                },
            )
            .prop_map(build_random_schedule)
    }

    fn build_random_schedule(parts: RandomParts) -> Schedule {
        let day = DayRule {
            combine: parts.combine,
            dom: vec![DomItem::Days(bits31(parts.dom))],
            dow: vec![DowItem::Days(bits7(parts.dow))],
        };
        let trigger = if parts.calendar_trigger {
            Trigger::Calendar(CalendarSpec {
                seconds: bits60(parts.seconds),
                minutes: bits60(parts.minutes),
                hours: bits24(parts.hours),
                day,
                months: bits12(parts.months),
                years: YearSpec::Any,
                nondeterministic: false,
            })
        } else {
            parts.trigger
        };
        Schedule {
            dialect: parts.dialect,
            runtime: parts.runtime,
            trigger,
            flags: SyntaxFlags {
                sec: origin(),
                min: origin(),
                hour: origin(),
                dom: origin(),
                month: origin(),
                dow: origin(),
                macro_name: None,
                tz_prefix: false,
                notes: Vec::new(),
            },
            zone: parts.zone,
            source: String::new(),
            warnings: Vec::new(),
        }
    }

    proptest! {
        /// T-13-030: every random IR renders a non-empty sentence with no placeholder words.
        #[test]
        fn t_13_030_every_random_ir_renders_a_nonempty_sentence(schedule in random_schedule()) {
            let text = sentence(&schedule);
            prop_assert!(!text.is_empty());
            prop_assert!(!text.contains("undefined"));
            prop_assert!(!text.contains("TODO"));
        }
    }
}
