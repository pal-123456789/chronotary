//! Clean-room text parser for the independent oracle.
//!
//! Written only from the research tables R-01, R-02 and R-03. It is a naive
//! split-and-expand reader with no diagnostics and no source positions.

use crate::model::{OCombine, ODom, ODow, OracleError, OracleSchedule};

/// The dialect grammar that [`parse_text`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ODialect {
    /// The Vixie/debian family.
    Vixie,
    /// cronie.
    Cronie,
    /// POSIX crontab.
    Posix,
    /// GitHub Actions.
    Gha,
    /// robfig/Kubernetes.
    K8s,
    /// Quartz.
    Quartz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    Second,
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
    Year,
}

#[derive(Debug, Clone, Copy)]
struct Base {
    start: u16,
    end: u16,
    star: bool,
}

fn reject(reason: &'static str) -> OracleError {
    OracleError::ParseRejected(reason)
}

fn bounds(dialect: ODialect, kind: FieldKind) -> (u16, u16) {
    match kind {
        FieldKind::Second | FieldKind::Minute => (0, 59),
        FieldKind::Hour => (0, 23),
        FieldKind::Dom => (1, 31),
        FieldKind::Month => (1, 12),
        FieldKind::Year => (1970, 2199),
        FieldKind::Dow => match dialect {
            ODialect::Quartz => (1, 7),
            ODialect::Vixie | ODialect::Cronie => (0, 7),
            ODialect::Posix | ODialect::Gha | ODialect::K8s => (0, 6),
        },
    }
}

fn modulus(kind: FieldKind) -> u16 {
    match kind {
        FieldKind::Second | FieldKind::Minute => 60,
        FieldKind::Hour => 24,
        FieldKind::Dom => 31,
        FieldKind::Month => 12,
        FieldKind::Dow => 7,
        FieldKind::Year => 0,
    }
}

fn allows_names(dialect: ODialect, kind: FieldKind) -> bool {
    dialect != ODialect::Posix && matches!(kind, FieldKind::Month | FieldKind::Dow)
}

fn allows_single_step(dialect: ODialect, kind: FieldKind) -> bool {
    kind == FieldKind::Year || matches!(dialect, ODialect::Gha | ODialect::K8s | ODialect::Quartz)
}

fn parse_number(text: &str, allow_plus: bool) -> Result<u16, OracleError> {
    let digits = match text.strip_prefix('+') {
        Some(rest) if allow_plus => rest,
        Some(_) => return Err(reject("number")),
        None => text,
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(reject("number"));
    }
    let mut value: u32 = 0;
    for byte in digits.bytes() {
        value = value
            .checked_mul(10)
            .and_then(|current| current.checked_add(u32::from(byte - b'0')))
            .ok_or_else(|| reject("number"))?;
        if value > u32::from(u16::MAX) {
            return Err(reject("number"));
        }
    }
    u16::try_from(value).map_err(|_| reject("number"))
}

fn parse_month_name(text: &str) -> Option<u16> {
    const NAMES: [&str; 12] = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ];
    NAMES
        .iter()
        .position(|name| text.eq_ignore_ascii_case(name))
        .and_then(|index| u16::try_from(index + 1).ok())
}

fn parse_dow_name(dialect: ODialect, text: &str) -> Option<u16> {
    const NAMES: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
    let index = NAMES
        .iter()
        .position(|name| text.eq_ignore_ascii_case(name))?;
    let index = u16::try_from(index).ok()?;
    if dialect == ODialect::Quartz {
        index.checked_add(1)
    } else {
        Some(index)
    }
}

fn parse_value(dialect: ODialect, kind: FieldKind, text: &str) -> Result<u16, OracleError> {
    if allows_names(dialect, kind) {
        if kind == FieldKind::Month
            && let Some(value) = parse_month_name(text)
        {
            return Ok(value);
        }
        if kind == FieldKind::Dow
            && let Some(value) = parse_dow_name(dialect, text)
        {
            return Ok(value);
        }
    }
    parse_number(text, dialect == ODialect::K8s)
}

fn parse_step(dialect: ODialect, text: &str) -> Result<u16, OracleError> {
    let step = parse_number(text, dialect == ODialect::K8s)?;
    if step == 0 {
        return Err(reject("step"));
    }
    Ok(step)
}

fn check_bounds(value: u16, lo: u16, hi: u16) -> Result<(), OracleError> {
    if value < lo || value > hi {
        Err(reject("range"))
    } else {
        Ok(())
    }
}

fn parse_base(
    dialect: ODialect,
    kind: FieldKind,
    text: &str,
    step_present: bool,
) -> Result<Base, OracleError> {
    let (lo, hi) = bounds(dialect, kind);
    if dialect == ODialect::K8s {
        let head = match text.split('-').next() {
            Some(head) => head,
            None => text,
        };
        if head == "*" || head == "?" {
            return Ok(Base {
                start: lo,
                end: hi,
                star: true,
            });
        }
        return parse_plain_base(dialect, kind, text, step_present, lo, hi);
    }
    if text == "*" {
        return Ok(Base {
            start: lo,
            end: hi,
            star: true,
        });
    }
    if text == "?" {
        return Err(reject("question"));
    }
    if text.is_empty() {
        if dialect == ODialect::Quartz && step_present {
            return Ok(Base {
                start: lo,
                end: hi,
                star: false,
            });
        }
        return Err(reject("item"));
    }
    parse_plain_base(dialect, kind, text, step_present, lo, hi)
}

fn parse_plain_base(
    dialect: ODialect,
    kind: FieldKind,
    text: &str,
    step_present: bool,
    lo: u16,
    hi: u16,
) -> Result<Base, OracleError> {
    let parts: Vec<&str> = text.split('-').collect();
    let (start_text, end_text) = match parts.as_slice() {
        [single] => (*single, None),
        [start, end] => (*start, Some(*end)),
        _ => return Err(reject("range")),
    };
    if start_text.is_empty() || end_text.is_some_and(str::is_empty) {
        return Err(reject("range"));
    }
    let start = parse_value(dialect, kind, start_text)?;
    check_bounds(start, lo, hi)?;
    let end = match end_text {
        Some(end_text) => parse_value(dialect, kind, end_text)?,
        None => start,
    };
    check_bounds(end, lo, hi)?;
    let single = end_text.is_none();
    if single && step_present {
        if !allows_single_step(dialect, kind) {
            return Err(reject("step"));
        }
        return Ok(Base {
            start,
            end: hi,
            star: false,
        });
    }
    if dialect == ODialect::Cronie && kind == FieldKind::Dow && start > end && end == 0 {
        return Ok(Base {
            start,
            end: 7,
            star: false,
        });
    }
    Ok(Base {
        start,
        end,
        star: false,
    })
}

fn expand(
    values: &mut Vec<u16>,
    base: Base,
    step: u16,
    dialect: ODialect,
    kind: FieldKind,
) -> Result<(), OracleError> {
    if dialect == ODialect::Quartz && kind != FieldKind::Year && base.end < base.start {
        let modulus = modulus(kind);
        let end = u32::from(base.end) + u32::from(modulus);
        let mut current = u32::from(base.start);
        while current <= end {
            let mut value =
                u16::try_from(current % u32::from(modulus)).map_err(|_| reject("range"))?;
            if value == 0 && matches!(kind, FieldKind::Dom | FieldKind::Month | FieldKind::Dow) {
                value = modulus;
            }
            values.push(value);
            current = current
                .checked_add(u32::from(step))
                .ok_or_else(|| reject("range"))?;
        }
        return Ok(());
    }
    if base.end < base.start {
        return Err(reject("range"));
    }
    // R-01 3 Q03: vixie4 fills start..stop when step > stop-low (the stop index).
    if dialect == ODialect::Vixie {
        let low = bounds(dialect, kind).0;
        if step > 1 && step > base.end.saturating_sub(low) {
            for value in base.start..=base.end {
                values.push(value);
            }
            return Ok(());
        }
    }
    let mut current = u32::from(base.start);
    let end = u32::from(base.end);
    while current <= end {
        values.push(u16::try_from(current).map_err(|_| reject("range"))?);
        current = current
            .checked_add(u32::from(step))
            .ok_or_else(|| reject("range"))?;
    }
    Ok(())
}

fn parse_values(
    dialect: ODialect,
    kind: FieldKind,
    text: &str,
) -> Result<(Vec<u16>, bool), OracleError> {
    let (_, hi) = bounds(dialect, kind);
    let allow_step = dialect != ODialect::Posix;
    let mut values = Vec::new();
    let mut item_star = false;
    for item in text.split(',') {
        if item.is_empty() {
            if dialect == ODialect::K8s {
                continue;
            }
            return Err(reject("empty item"));
        }
        let (base_text, step_text) = match item.split_once('/') {
            Some((base, step)) => (base, Some(step)),
            None => (item, None),
        };
        if step_text.is_some_and(|step| step.contains('/')) {
            return Err(reject("step"));
        }
        if step_text.is_some() && !allow_step {
            return Err(reject("step"));
        }
        let step = match step_text {
            Some(step) => parse_step(dialect, step)?,
            None => 1,
        };
        if dialect == ODialect::Quartz && kind != FieldKind::Year && step > hi {
            return Err(reject("step range"));
        }
        let base = parse_base(dialect, kind, base_text, step_text.is_some())?;
        let mut star = base.star;
        if dialect == ODialect::K8s && step > 1 {
            star = false;
        }
        item_star |= star;
        expand(&mut values, base, step, dialect, kind)?;
    }
    values.sort_unstable();
    values.dedup();
    Ok((values, item_star))
}

fn parse_field_values(
    dialect: ODialect,
    kind: FieldKind,
    text: &str,
) -> Result<(Vec<u16>, bool), OracleError> {
    let (values, item_star) = parse_values(dialect, kind, text)?;
    let field_star = match dialect {
        ODialect::Cronie | ODialect::Vixie => text.starts_with('*'),
        ODialect::K8s => item_star,
        ODialect::Posix | ODialect::Gha => text == "*",
        ODialect::Quartz => false,
    };
    Ok((values, field_star))
}

fn to_u8s(values: &[u16]) -> Result<Vec<u8>, OracleError> {
    values
        .iter()
        .map(|value| u8::try_from(*value).map_err(|_| reject("range")))
        .collect()
}

fn parse_series(dialect: ODialect, kind: FieldKind, text: &str) -> Result<Vec<u8>, OracleError> {
    let (values, _) = parse_values(dialect, kind, text)?;
    to_u8s(&values)
}

fn dow_to_iso(dialect: ODialect, value: u16) -> Result<u8, OracleError> {
    let iso = match dialect {
        ODialect::Vixie | ODialect::Cronie => match value {
            0 | 7 => 7,
            1..=6 => value,
            _ => return Err(reject("dow")),
        },
        ODialect::Posix | ODialect::Gha | ODialect::K8s => match value {
            0 => 7,
            1..=6 => value,
            _ => return Err(reject("dow")),
        },
        ODialect::Quartz => match value {
            1 => 7,
            2..=7 => value - 1,
            _ => return Err(reject("dow")),
        },
    };
    u8::try_from(iso).map_err(|_| reject("dow"))
}

fn parse_dom_side(
    dialect: ODialect,
    text: &str,
) -> Result<(Vec<ODom>, Vec<u8>, bool), OracleError> {
    // R-01 3 Q16: vixie4 `$` is the whole DOM field and sets DOM_LAST, not DOM_STAR.
    if dialect == ODialect::Vixie && text == "$" {
        return Ok((vec![ODom::Last(0)], Vec::new(), false));
    }
    let (values, star) = parse_field_values(dialect, FieldKind::Dom, text)?;
    let days = to_u8s(&values)?;
    let rules = days.iter().map(|day| ODom::Day(*day)).collect();
    Ok((rules, days, star))
}

fn parse_dow_side(
    dialect: ODialect,
    text: &str,
) -> Result<(Vec<ODow>, Vec<u8>, bool), OracleError> {
    let (values, star) = parse_field_values(dialect, FieldKind::Dow, text)?;
    let mut days = Vec::new();
    for value in values {
        days.push(dow_to_iso(dialect, value)?);
    }
    days.sort_unstable();
    days.dedup();
    let rules = days.iter().map(|day| ODow::Day(*day)).collect();
    Ok((rules, days, star))
}

enum QuartzDomEntry {
    Plain(Vec<u8>),
    Special(ODom),
}

fn parse_quartz_dom_l(item: &str) -> Result<ODom, OracleError> {
    let rest = &item[1..];
    if rest.is_empty() {
        return Ok(ODom::Last(0));
    }
    if let Some(after) = rest.strip_prefix('-') {
        let (number, wants_weekday) = match after.as_bytes().last() {
            Some(b'W' | b'w') => (&after[..after.len() - 1], true),
            _ => (after, false),
        };
        if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(reject("range"));
        }
        let offset = parse_number(number, false)?;
        if offset > 30 {
            return Err(reject("range"));
        }
        let offset = u8::try_from(offset).map_err(|_| reject("range"))?;
        if wants_weekday {
            return Ok(ODom::NearestWeekdayLastMinus(offset));
        }
        return Ok(ODom::Last(offset));
    }
    if rest.eq_ignore_ascii_case("W") {
        return Ok(ODom::NearestWeekdayLastMinus(0));
    }
    Err(reject("special"))
}

fn parse_quartz_dom_w(item: &str) -> Result<ODom, OracleError> {
    let day_text = &item[..item.len() - 1];
    if day_text.is_empty() || !day_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(reject("range"));
    }
    let day = parse_number(day_text, false)?;
    if !(1..=31).contains(&day) {
        return Err(reject("range"));
    }
    let day = u8::try_from(day).map_err(|_| reject("range"))?;
    Ok(ODom::NearestWeekday(day))
}

fn parse_quartz_dom(text: &str) -> Result<Vec<ODom>, OracleError> {
    let mut entries: Vec<QuartzDomEntry> = Vec::new();
    let mut plain_slot: Option<usize> = None;
    for item in text.split(',') {
        if item.is_empty() {
            return Err(reject("empty item"));
        }
        let first = item.as_bytes().first().copied();
        let last = item.as_bytes().last().copied();
        if first.is_some_and(|byte| byte == b'L' || byte == b'l') {
            entries.push(QuartzDomEntry::Special(parse_quartz_dom_l(item)?));
        } else if last.is_some_and(|byte| byte == b'W' || byte == b'w') {
            entries.push(QuartzDomEntry::Special(parse_quartz_dom_w(item)?));
        } else {
            let (values, _) = parse_values(ODialect::Quartz, FieldKind::Dom, item)?;
            let days = to_u8s(&values)?;
            let slot = if let Some(slot) = plain_slot {
                slot
            } else {
                let slot = entries.len();
                entries.push(QuartzDomEntry::Plain(Vec::new()));
                plain_slot = Some(slot);
                slot
            };
            if let Some(QuartzDomEntry::Plain(current)) = entries.get_mut(slot) {
                current.extend(days);
            }
        }
    }
    let mut rules = Vec::new();
    for entry in entries {
        match entry {
            QuartzDomEntry::Plain(mut days) => {
                days.sort_unstable();
                days.dedup();
                rules.extend(days.into_iter().map(ODom::Day));
            }
            QuartzDomEntry::Special(rule) => rules.push(rule),
        }
    }
    Ok(rules)
}

fn parse_quartz_dow_value(text: &str) -> Result<u8, OracleError> {
    if text.is_empty() {
        return Err(reject("dow"));
    }
    let value = if text.bytes().all(|byte| byte.is_ascii_digit()) {
        let value = parse_number(text, false)?;
        if !(1..=7).contains(&value) {
            return Err(reject("dow"));
        }
        value
    } else if let Some(value) = parse_dow_name(ODialect::Quartz, text) {
        value
    } else {
        return Err(reject("dow"));
    };
    dow_to_iso(ODialect::Quartz, value)
}

fn parse_quartz_dow_last(item: &str) -> Result<ODow, OracleError> {
    if item.eq_ignore_ascii_case("L") {
        return Ok(ODow::Day(6));
    }
    let prefix = &item[..item.len() - 1];
    Ok(ODow::Last(parse_quartz_dow_value(prefix)?))
}

fn parse_quartz_dow_hash(item: &str) -> Result<ODow, OracleError> {
    let (prefix, nth_text) = item.split_once('#').ok_or_else(|| reject("special"))?;
    if nth_text.contains('#') {
        return Err(reject("special"));
    }
    let weekday = parse_quartz_dow_value(prefix)?;
    let nth = parse_number(nth_text, false)?;
    if !(1..=5).contains(&nth) {
        return Err(reject("range"));
    }
    let nth = u8::try_from(nth).map_err(|_| reject("range"))?;
    Ok(ODow::Nth(weekday, nth))
}

fn parse_quartz_dow(text: &str) -> Result<Vec<ODow>, OracleError> {
    let items: Vec<&str> = text.split(',').collect();
    if items.iter().any(|item| item.is_empty()) {
        return Err(reject("empty item"));
    }
    let mut values: Vec<u16> = Vec::new();
    let mut specials: Vec<ODow> = Vec::new();
    let mut has_special = false;
    for item in &items {
        if item.contains('#') {
            specials.push(parse_quartz_dow_hash(item)?);
            has_special = true;
        } else if item
            .as_bytes()
            .last()
            .is_some_and(|byte| *byte == b'L' || *byte == b'l')
        {
            specials.push(parse_quartz_dow_last(item)?);
            has_special = true;
        } else {
            let (item_values, _) = parse_values(ODialect::Quartz, FieldKind::Dow, item)?;
            values.extend(item_values);
        }
    }
    if has_special {
        if items.len() > 1 {
            return Err(reject("special"));
        }
        return Ok(specials);
    }
    let mut days = Vec::new();
    for value in values {
        days.push(dow_to_iso(ODialect::Quartz, value)?);
    }
    days.sort_unstable();
    days.dedup();
    Ok(days.into_iter().map(ODow::Day).collect())
}

fn is_full_dom(days: &[u8]) -> bool {
    days.len() == 31 && days.iter().copied().eq(1..=31)
}

fn is_full_dow(days: &[u8]) -> bool {
    days.len() == 7 && days.iter().copied().eq(1..=7)
}

fn parse_year(text: &str) -> Result<Option<Vec<u16>>, OracleError> {
    if text == "*" {
        return Ok(None);
    }
    let (values, _) = parse_values(ODialect::Quartz, FieldKind::Year, text)?;
    if values.is_empty() {
        return Err(reject("year"));
    }
    Ok(Some(values))
}

fn parse_standard(dialect: ODialect, fields: &[&str]) -> Result<OracleSchedule, OracleError> {
    let [minute_field, hour_field, day_field, month_field, week_field] = fields else {
        return Err(reject("field count"));
    };
    let minutes = parse_series(dialect, FieldKind::Minute, minute_field)?;
    let hours = parse_series(dialect, FieldKind::Hour, hour_field)?;
    let (day_rules, day_numbers, day_starred) = parse_dom_side(dialect, day_field)?;
    let months = parse_series(dialect, FieldKind::Month, month_field)?;
    let (week_rules, week_numbers, week_starred) = parse_dow_side(dialect, week_field)?;
    let day_complete = is_full_dom(&day_numbers);
    let week_complete = is_full_dow(&week_numbers);
    let combine = if dialect == ODialect::Gha {
        // DIV-GHA-01: GitHub Actions uses the POSIX "first character is `*`"
        // reading for the day combine; a `*/n` field is starred on that reading.
        if day_field.starts_with('*') || week_field.starts_with('*') {
            OCombine::And
        } else {
            OCombine::Or
        }
    } else if !(day_starred || week_starred) {
        OCombine::Or
    } else if day_complete && week_complete {
        OCombine::DomOnly
    } else if day_complete {
        OCombine::DowOnly
    } else if week_complete {
        OCombine::DomOnly
    } else {
        OCombine::And
    };
    let wildcard_class = minute_field.starts_with('*') || hour_field.starts_with('*');
    Ok(OracleSchedule {
        seconds: vec![0],
        minutes,
        hours,
        months,
        dom: day_rules,
        dow: week_rules,
        combine,
        years: None,
        wildcard_class,
    })
}

fn parse_quartz(fields: &[&str]) -> Result<OracleSchedule, OracleError> {
    let (seconds_field, minutes_field, hours_field, day_field, month_field, week_field, year_field) =
        match fields {
            [seconds, minutes, hours, day, month, week] => {
                (*seconds, *minutes, *hours, *day, *month, *week, None)
            }
            [seconds, minutes, hours, day, month, week, year] => {
                (*seconds, *minutes, *hours, *day, *month, *week, Some(*year))
            }
            _ => return Err(reject("field count")),
        };
    let seconds = parse_series(ODialect::Quartz, FieldKind::Second, seconds_field)?;
    let minutes = parse_series(ODialect::Quartz, FieldKind::Minute, minutes_field)?;
    let hours = parse_series(ODialect::Quartz, FieldKind::Hour, hours_field)?;
    let day_question = day_field == "?";
    let week_question = week_field == "?";
    if day_question == week_question {
        return Err(reject("question"));
    }
    let months = parse_series(ODialect::Quartz, FieldKind::Month, month_field)?;
    let (dom, dow, combine) = if day_question {
        let dow = parse_quartz_dow(week_field)?;
        (Vec::new(), dow, OCombine::DowOnly)
    } else {
        let dom = parse_quartz_dom(day_field)?;
        (dom, Vec::new(), OCombine::DomOnly)
    };
    let years = match year_field {
        Some(year_field) => parse_year(year_field)?,
        None => None,
    };
    let wildcard_class = minutes_field.starts_with('*') || hours_field.starts_with('*');
    Ok(OracleSchedule {
        seconds,
        minutes,
        hours,
        months,
        dom,
        dow,
        combine,
        years,
        wildcard_class,
    })
}

fn parse_macro(dialect: ODialect, text: &str) -> Result<OracleSchedule, OracleError> {
    match dialect {
        ODialect::Vixie | ODialect::Cronie | ODialect::K8s => {}
        ODialect::Posix | ODialect::Gha | ODialect::Quartz => return Err(reject("macro")),
    }
    let expansion = match text {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        _ => return Err(reject("macro")),
    };
    parse_text(dialect, expansion)
}

/// Reads `text` as `dialect` into the oracle's plain-data schedule.
pub fn parse_text(dialect: ODialect, text: &str) -> Result<OracleSchedule, OracleError> {
    // DIV-ROBFIG-01: robfig's FieldsFunc splits on Unicode White_Space, so the
    // K8s/robfig oracle accepts NBSP and the other Unicode separators as field
    // separators. Every other dialect stays ASCII in the hand table (T-11-033).
    let trimmed = if dialect == ODialect::K8s {
        text.trim_matches(|ch: char| ch.is_whitespace())
    } else {
        let trimmed = text.trim_matches([' ', '\t']);
        if trimmed
            .bytes()
            .any(|byte| !(byte == b' ' || byte == b'\t' || (0x21..=0x7e).contains(&byte)))
        {
            return Err(reject("byte"));
        }
        trimmed
    };
    if trimmed.is_empty() {
        return Err(reject("empty"));
    }
    if trimmed.starts_with("TZ=") || trimmed.starts_with("CRON_TZ=") {
        return Err(reject("prefix"));
    }
    if trimmed.starts_with('@') {
        return parse_macro(dialect, trimmed);
    }
    let fields: Vec<&str> = if dialect == ODialect::K8s {
        trimmed.split_whitespace().collect()
    } else {
        trimmed
            .split([' ', '\t'])
            .filter(|part| !part.is_empty())
            .collect()
    };
    if dialect == ODialect::Quartz {
        if !matches!(fields.len(), 6 | 7) {
            return Err(reject("field count"));
        }
        parse_quartz(&fields)
    } else {
        if fields.len() != 5 {
            return Err(reject("field count"));
        }
        parse_standard(dialect, &fields)
    }
}
