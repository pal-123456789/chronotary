//! systemd `OnCalendar=` Tier C subset parser.
//!
//! Weekday and date combine with AND; anything outside the documented subset
//! is refused with a named error code.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::field::FieldKind;
use crate::ir::{
    Bits7, Bits12, Bits24, Bits31, Bits60, CalendarSpec, DayCombine, DayRule, DomItem, DowItem,
    FieldOrigin, Schedule, SyntaxFlags, Trigger, YearSpec,
};
use crate::span::Span;
use crate::tz::{ZoneSpec, lookup};

const NUM: NumberForm = NumberForm {
    allow_plus: false,
    max_digits: 10,
};

/// The systemd item cap (ENOBUFS in calendarspec.c).
const MAX_ITEMS: usize = 240;

const SD_HOUR: FieldKind = FieldKind {
    name: "hour",
    lo: 0,
    hi: 23,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_MINUTE: FieldKind = FieldKind {
    name: "minute",
    lo: 0,
    hi: 59,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_SECOND: FieldKind = FieldKind {
    name: "second",
    lo: 0,
    hi: 59,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_MONTH: FieldKind = FieldKind {
    name: "month",
    lo: 1,
    hi: 12,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_DAY: FieldKind = FieldKind {
    name: "day",
    lo: 1,
    hi: 31,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_YEAR: FieldKind = FieldKind {
    name: "year",
    lo: 0,
    hi: 2199,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

const SD_EOM: FieldKind = FieldKind {
    name: "end-of-month",
    lo: 0,
    hi: 28,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::SdEom,
};

const SD_STEP: FieldKind = FieldKind {
    name: "step",
    lo: 0,
    hi: u32::MAX,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

/// Short and long weekday names in pairs; value / 2 + 1 is the ISO weekday.
const SD_WEEKDAY: FieldKind = FieldKind {
    name: "weekday",
    lo: 0,
    hi: 13,
    names: &[
        "mon",
        "monday",
        "tue",
        "tuesday",
        "wed",
        "wednesday",
        "thu",
        "thursday",
        "fri",
        "friday",
        "sat",
        "saturday",
        "sun",
        "sunday",
    ],
    name_base: 0,
    below_lo: ErrorCode::SdSyntax,
};

#[derive(Clone, Copy, Debug)]
struct Token {
    start: usize,
    end: usize,
}

impl Token {
    fn span(self) -> Span {
        Span {
            start: u32::try_from(self.start).unwrap_or(u32::MAX),
            end: u32::try_from(self.end).unwrap_or(u32::MAX),
        }
    }
}

struct Chain {
    values: Vec<u32>,
    star: bool,
    span: Span,
}

struct Weekdays {
    bits: Bits7,
    had_step: bool,
    span: Span,
}

struct DateParts {
    years: YearSpec,
    months: Bits12,
    dom: Vec<DomItem>,
    month_span: Span,
    dom_span: Span,
}

struct TimeParts {
    hours: Bits24,
    minutes: Bits60,
    seconds: Bits60,
    hour_span: Span,
    minute_span: Span,
    second_span: Span,
}

fn slice(input: &str, start: usize, end: usize) -> &str {
    input.get(start..end).unwrap_or("")
}

fn diag(code: ErrorCode, input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(code).span(span).echo(input)
}

fn unsupported(input: &str, span: Span) -> Diagnostic {
    diag(ErrorCode::SdSyntax, input, span)
}

fn point(start: usize, end: usize) -> Span {
    let start = u32::try_from(start).unwrap_or(u32::MAX);
    let end = u32::try_from(end).unwrap_or(u32::MAX);
    Span { start, end }
}

fn remap(error: &Diagnostic, code: ErrorCode, input: &str) -> Diagnostic {
    let span = error.span.unwrap_or(Span { start: 0, end: 0 });
    diag(code, input, span)
}

fn tokens(input: &str, end: usize) -> Vec<Token> {
    let text = slice(input, 0, end);
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (index, byte) in text.bytes().enumerate() {
        if byte == b' ' {
            if let Some(begin) = start.take() {
                out.push(Token {
                    start: begin,
                    end: index,
                });
            }
        } else if start.is_none() {
            start = Some(index);
        }
    }
    if let Some(begin) = start {
        out.push(Token {
            start: begin,
            end: text.len(),
        });
    }
    out
}

fn field(
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    input: &str,
    range: ErrorCode,
    min_value: u32,
) -> Result<(u32, Span), Diagnostic> {
    let result = cursor.read_number(kind, NUM).map_err(|error| {
        if error.code == ErrorCode::OutOfRange.into() {
            remap(&error, range, input)
        } else {
            error
        }
    })?;
    let (value, span) = result;
    if value < min_value {
        return Err(diag(range, input, span));
    }
    Ok((value, span))
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one loop covers star, range, repeat and list forms; the EC-SD rows pin each branch"
)]
fn parse_chain(
    input: &str,
    token: Token,
    kind: &FieldKind,
    lo: u32,
    hi: u32,
    digits: u8,
    range: ErrorCode,
) -> Result<Chain, Diagnostic> {
    let mut cursor = Cursor::new(input, token.span().start);
    let end = u32::try_from(token.end).unwrap_or(u32::MAX);
    let mut values: Vec<u32> = Vec::new();
    let mut star = false;
    if cursor.peek() == Some(b'*') {
        let star_pos = cursor.position();
        cursor.eat(b'*');
        if cursor.peek() == Some(b'/') {
            let mut stop_pos = cursor.position().saturating_add(1);
            while slice(
                input,
                usize::try_from(stop_pos).unwrap_or(usize::MAX),
                usize::try_from(stop_pos.saturating_add(1)).unwrap_or(usize::MAX),
            )
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit())
            {
                stop_pos = stop_pos.saturating_add(1);
            }
            let step_text = slice(
                input,
                usize::try_from(cursor.position().saturating_add(1)).unwrap_or(usize::MAX),
                usize::try_from(stop_pos).unwrap_or(usize::MAX),
            );
            let hint = format!("use 0/{step_text}");
            return Err(diag(
                ErrorCode::SdStarRepeat,
                input,
                point(
                    usize::try_from(star_pos).unwrap_or(0),
                    usize::try_from(stop_pos).unwrap_or(0),
                ),
            )
            .hint(hint));
        }
        if cursor.position() < end {
            return Err(unsupported(
                input,
                point(
                    usize::try_from(star_pos).unwrap_or(0),
                    usize::try_from(end).unwrap_or(0),
                ),
            ));
        }
        star = true;
        let mut value = lo;
        while value <= hi {
            values.push(value);
            value = value.saturating_add(1);
        }
        return Ok(Chain {
            values,
            star,
            span: token.span(),
        });
    }
    loop {
        if cursor.position() >= end {
            break;
        }
        if cursor.peek() == Some(b'*') {
            return Err(unsupported(
                input,
                point(
                    cursor.position() as usize,
                    usize::try_from(end).unwrap_or(0),
                ),
            ));
        }
        let (first, first_span) = field(&mut cursor, kind, input, range, lo)?;
        if digits != 0 && first_span.end.saturating_sub(first_span.start) != u32::from(digits) {
            return Err(diag(ErrorCode::SystemdUnsupported, input, first_span)
                .hint("systemd years need four digits"));
        }
        let mut last = first;
        let mut has_range = false;
        if cursor.peek() == Some(b'.') {
            let dot = cursor.position();
            if !cursor.eat(b'.') || !cursor.eat(b'.') {
                return Err(unsupported(
                    input,
                    point(dot as usize, cursor.position() as usize),
                ));
            }
            let (second, _) = field(&mut cursor, kind, input, range, lo)?;
            if second < first {
                return Err(diag(ErrorCode::RangeReversed, input, first_span)
                    .hint("ranges go forward")
                    .echo(input));
            }
            last = second;
            has_range = true;
        }
        let mut step = 1u32;
        let mut has_step = false;
        if cursor.eat(b'/') {
            let slash = cursor.position();
            let (value, _) = field(&mut cursor, &SD_STEP, input, ErrorCode::SdRepeatBound, 0)?;
            if value == 0 {
                return Err(diag(
                    ErrorCode::SdRepeatBound,
                    input,
                    point(slash as usize, cursor.position() as usize),
                )
                .hint("repeat must be at least 1"));
            }
            step = value;
            has_step = true;
        }
        if has_range {
            if has_step {
                match first.checked_add(step) {
                    Some(next) if next > last => values.push(first),
                    Some(_) => {
                        let mut value = first;
                        let mut guard = 0u32;
                        loop {
                            values.push(value);
                            guard = guard.saturating_add(1);
                            if guard > hi {
                                break;
                            }
                            match value.checked_add(step) {
                                Some(next) if next <= last => value = next,
                                _ => break,
                            }
                        }
                    }
                    None => values.push(first),
                }
            } else {
                let mut value = first;
                while value <= last {
                    values.push(value);
                    value = value.saturating_add(1);
                }
            }
        } else if has_step {
            if step > hi.saturating_sub(lo) || first.checked_add(step).is_none_or(|next| next > hi)
            {
                return Err(diag(
                    ErrorCode::SdRepeatBound,
                    input,
                    point(first_span.start as usize, cursor.position() as usize),
                )
                .hint("the repeat leaves the field after the first value"));
            }
            let mut value = first;
            loop {
                values.push(value);
                match value.checked_add(step) {
                    Some(next) if next <= hi => value = next,
                    _ => break,
                }
            }
        } else {
            values.push(first);
        }
        if cursor.position() >= end {
            break;
        }
        if cursor.eat(b',') {
            if cursor.position() >= end {
                break;
            }
            continue;
        }
        return Err(unsupported(
            input,
            point(
                cursor.position() as usize,
                usize::try_from(end).unwrap_or(0),
            ),
        ));
    }
    values.sort_unstable();
    values.dedup();
    if values.len() > MAX_ITEMS {
        return Err(Diagnostic::new(ErrorCode::TooManyItems)
            .arg("limit", MAX_ITEMS.to_string())
            .span(token.span())
            .echo(input));
    }
    Ok(Chain {
        values,
        star,
        span: token.span(),
    })
}

fn read_weekday(cursor: &mut Cursor<'_>, input: &str) -> Result<(u8, Span), Diagnostic> {
    match cursor.read_name(&SD_WEEKDAY) {
        Ok(Some((value, span))) => {
            let weekday = (value / 2).saturating_add(1);
            Ok((weekday, span))
        }
        Ok(None) => Err(unsupported(
            input,
            point(cursor.position() as usize, cursor.position() as usize),
        )),
        Err(error) => Err(remap(&error, ErrorCode::SdSyntax, input)),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one loop parses weekday lists and both range spellings; EC-SD-006 and the weekday tests pin it"
)]
fn parse_weekdays(input: &str, token: Token) -> Result<Weekdays, Diagnostic> {
    let mut cursor = Cursor::new(input, token.span().start);
    let end = u32::try_from(token.end).unwrap_or(u32::MAX);
    let mut bits = Bits7::empty();
    let mut had_step = false;
    loop {
        let (first, first_span) = read_weekday(&mut cursor, input)?;
        let second = if cursor.peek() == Some(b'.') {
            let dot = cursor.position();
            if !cursor.eat(b'.') || !cursor.eat(b'.') {
                return Err(unsupported(
                    input,
                    point(dot as usize, cursor.position() as usize),
                ));
            }
            Some(read_weekday(&mut cursor, input)?)
        } else if cursor.peek() == Some(b'-') {
            cursor.eat(b'-');
            Some(read_weekday(&mut cursor, input)?)
        } else {
            None
        };
        let last = match second {
            Some((value, span)) => {
                if value < first {
                    return Err(diag(
                        ErrorCode::SdWeekdayRange,
                        input,
                        Span {
                            start: first_span.start,
                            end: span.end,
                        },
                    )
                    .hint("weekday ranges go forward in Mon..Sun order"));
                }
                value
            }
            None => first,
        };
        let mut value = first;
        while value <= last {
            let _ = bits.insert(value);
            if value == u8::MAX {
                break;
            }
            value = value.saturating_add(1);
        }
        if cursor.position() >= end {
            break;
        }
        if cursor.eat(b',') {
            if cursor.position() >= end {
                break;
            }
            continue;
        }
        return Err(unsupported(
            input,
            point(
                cursor.position() as usize,
                usize::try_from(end).unwrap_or(0),
            ),
        ));
    }
    if cursor.peek() == Some(b'/') {
        had_step = true;
    }
    Ok(Weekdays {
        bits,
        had_step,
        span: token.span(),
    })
}

fn parse_year(input: &str, token: Token) -> Result<(YearSpec, Span), Diagnostic> {
    // Parse the digits first so a two-digit year gets the trap code E039 rather
    // than the generic out-of-range code; every accepted year still needs four
    // digits and the 1970-2199 span.
    let chain = parse_chain(
        input,
        token,
        &SD_YEAR,
        0,
        2199,
        4,
        ErrorCode::YearOutOfRange,
    )?;
    if chain.star {
        return Ok((YearSpec::Any, chain.span));
    }
    for value in &chain.values {
        if !(1970..=2199).contains(value) {
            return Err(diag(ErrorCode::YearOutOfRange, input, token.span())
                .hint("years use four digits in the range 1970-2199"));
        }
    }
    let years: Vec<u16> = chain
        .values
        .iter()
        .filter_map(|value| u16::try_from(*value).ok())
        .collect();
    Ok((YearSpec::Set(years), chain.span))
}

fn split_parts(input: &str, start: usize, end: usize, sep: u8) -> Vec<Token> {
    let text = slice(input, start, end);
    let mut parts = Vec::new();
    let mut begin = 0usize;
    for (index, byte) in text.bytes().enumerate() {
        if byte == sep {
            parts.push(Token {
                start: start.saturating_add(begin),
                end: start.saturating_add(index),
            });
            begin = index.saturating_add(1);
        }
    }
    parts.push(Token {
        start: start.saturating_add(begin),
        end,
    });
    parts
}

fn bits12(chain: &Chain) -> Bits12 {
    let mut bits = Bits12::empty();
    for value in &chain.values {
        if let Ok(day) = u8::try_from(*value) {
            let _ = bits.insert(day);
        }
    }
    bits
}

fn bits31(chain: &Chain) -> Bits31 {
    let mut bits = Bits31::empty();
    for value in &chain.values {
        if let Ok(day) = u8::try_from(*value) {
            let _ = bits.insert(day);
        }
    }
    bits
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one loop parses end-of-month lists, ranges and repeats with the offset bounds; EC-SD-003/004 and the eom tests pin it"
)]
fn parse_eom(input: &str, token: Token) -> Result<(Vec<DomItem>, Span), Diagnostic> {
    let text = slice(input, token.start, token.end);
    if text == "*" {
        return Ok((vec![DomItem::Days(Bits31::full())], token.span()));
    }
    let mut cursor = Cursor::new(input, token.span().start);
    let end = u32::try_from(token.end).unwrap_or(u32::MAX);
    let mut offsets: Vec<u8> = Vec::new();
    let mut items = 0usize;
    loop {
        items = items.saturating_add(1);
        if cursor.peek() == Some(b'*') {
            return Err(unsupported(
                input,
                point(
                    cursor.position() as usize,
                    usize::try_from(end).unwrap_or(0),
                ),
            ));
        }
        let (first, first_span) = field(&mut cursor, &SD_EOM, input, ErrorCode::SdEom, 1)?;
        let mut last = first;
        let mut has_range = false;
        if cursor.peek() == Some(b'.') {
            let dot = cursor.position();
            if !cursor.eat(b'.') || !cursor.eat(b'.') {
                return Err(unsupported(
                    input,
                    point(dot as usize, cursor.position() as usize),
                ));
            }
            let (second, _) = field(&mut cursor, &SD_EOM, input, ErrorCode::SdEom, 1)?;
            if second < first {
                return Err(diag(
                    ErrorCode::RangeReversed,
                    input,
                    Span {
                        start: first_span.start,
                        end: first_span.end,
                    },
                ));
            }
            last = second;
            has_range = true;
        }
        if cursor.peek() == Some(b'/') {
            if has_range {
                return Err(diag(
                    ErrorCode::SdEom,
                    input,
                    point(
                        cursor.position() as usize,
                        cursor.position().saturating_add(1) as usize,
                    ),
                )
                .hint("range plus repeat is not supported with ~"));
            }
            cursor.eat(b'/');
            let slash = cursor.position();
            let (step, _) = field(&mut cursor, &SD_STEP, input, ErrorCode::SdRepeatBound, 0)?;
            if step == 0 {
                return Err(diag(
                    ErrorCode::SdRepeatBound,
                    input,
                    point(slash as usize, cursor.position() as usize),
                ));
            }
            if first <= step {
                return Err(diag(
                    ErrorCode::SdEom,
                    input,
                    Span {
                        start: first_span.start,
                        end: first_span.end,
                    },
                )
                .hint("d - r must be at least 1"));
            }
            let mut current = first.saturating_sub(1);
            loop {
                offsets.push(u8::try_from(current).unwrap_or(0));
                if current < step {
                    break;
                }
                current = current.saturating_sub(step);
            }
        } else {
            let mut value = first;
            while value <= last {
                offsets.push(u8::try_from(value.saturating_sub(1)).unwrap_or(0));
                value = value.saturating_add(1);
            }
        }
        if cursor.position() >= end {
            break;
        }
        if cursor.eat(b',') {
            if cursor.position() >= end {
                break;
            }
            continue;
        }
        return Err(unsupported(
            input,
            point(
                cursor.position() as usize,
                usize::try_from(end).unwrap_or(0),
            ),
        ));
    }
    offsets.sort_unstable();
    offsets.dedup();
    if items > MAX_ITEMS || offsets.len() > MAX_ITEMS {
        return Err(Diagnostic::new(ErrorCode::TooManyItems)
            .arg("limit", MAX_ITEMS.to_string())
            .span(token.span())
            .echo(input));
    }
    Ok((
        offsets
            .iter()
            .map(|offset| DomItem::Last { offset: *offset })
            .collect(),
        token.span(),
    ))
}

fn parse_date(input: &str, token: Token) -> Result<DateParts, Diagnostic> {
    let text = slice(input, token.start, token.end);
    let Some(tilde) = text.find('~') else {
        let parts = split_parts(input, token.start, token.end, b'-');
        return parse_plain_date(input, token, &parts);
    };
    let cut = token.start.saturating_add(tilde);
    let eom_token = Token {
        start: cut.saturating_add(1),
        end: token.end,
    };
    let date_parts = split_parts(input, token.start, cut, b'-');
    let (years, month_token) = match date_parts.as_slice() {
        [month] => (YearSpec::Any, *month),
        [year, month] => (parse_year(input, *year)?.0, *month),
        _ => return Err(unsupported(input, token.span())),
    };
    let month_chain = parse_chain(
        input,
        month_token,
        &SD_MONTH,
        1,
        12,
        0,
        ErrorCode::OutOfRange,
    )?;
    let months = if month_chain.star {
        Bits12::full()
    } else {
        bits12(&month_chain)
    };
    let (dom, dom_span) = parse_eom(input, eom_token)?;
    Ok(DateParts {
        years,
        months,
        dom,
        month_span: month_chain.span,
        dom_span,
    })
}

fn parse_plain_date(input: &str, token: Token, parts: &[Token]) -> Result<DateParts, Diagnostic> {
    let (years, month_token, day_token) = match parts {
        [month, day] => (YearSpec::Any, *month, *day),
        [year, month, day] => (parse_year(input, *year)?.0, *month, *day),
        _ => return Err(unsupported(input, token.span())),
    };
    let month_chain = parse_chain(
        input,
        month_token,
        &SD_MONTH,
        1,
        12,
        0,
        ErrorCode::OutOfRange,
    )?;
    let day_chain = parse_chain(input, day_token, &SD_DAY, 1, 31, 0, ErrorCode::OutOfRange)?;
    let months = if month_chain.star {
        Bits12::full()
    } else {
        bits12(&month_chain)
    };
    let dom = vec![DomItem::Days(if day_chain.star {
        Bits31::full()
    } else {
        bits31(&day_chain)
    })];
    Ok(DateParts {
        years,
        months,
        dom,
        month_span: month_chain.span,
        dom_span: day_chain.span,
    })
}

fn bits24(chain: &Chain) -> Bits24 {
    let mut bits = Bits24::empty();
    for value in &chain.values {
        if let Ok(hour) = u8::try_from(*value) {
            let _ = bits.insert(hour);
        }
    }
    bits
}

fn bits60(chain: &Chain) -> Bits60 {
    let mut bits = Bits60::empty();
    for value in &chain.values {
        if let Ok(unit) = u8::try_from(*value) {
            let _ = bits.insert(unit);
        }
    }
    bits
}

fn parse_time(input: &str, token: Token) -> Result<TimeParts, Diagnostic> {
    let text = slice(input, token.start, token.end);
    let has_fraction = text.as_bytes().windows(3).any(|window| {
        window.first().is_some_and(u8::is_ascii_digit)
            && window.get(1) == Some(&b'.')
            && window.get(2).is_some_and(u8::is_ascii_digit)
    });
    if has_fraction {
        return Err(diag(ErrorCode::SystemdUnsupported, input, token.span())
            .hint("fractional seconds are not supported"));
    }
    let parts = split_parts(input, token.start, token.end, b':');
    let (hour_token, minute_token, second_token) = match parts.as_slice() {
        [hour, minute] => (*hour, *minute, None),
        [hour, minute, second] => (*hour, *minute, Some(*second)),
        _ => return Err(unsupported(input, token.span())),
    };
    let hour = parse_chain(input, hour_token, &SD_HOUR, 0, 23, 0, ErrorCode::OutOfRange)?;
    let minute = parse_chain(
        input,
        minute_token,
        &SD_MINUTE,
        0,
        59,
        0,
        ErrorCode::OutOfRange,
    )?;
    let (seconds, second_span) = if let Some(second) = second_token {
        let chain = parse_chain(input, second, &SD_SECOND, 0, 59, 0, ErrorCode::OutOfRange)?;
        (
            if chain.star {
                Bits60::full()
            } else {
                bits60(&chain)
            },
            chain.span,
        )
    } else {
        let mut bits = Bits60::empty();
        let _ = bits.insert(0);
        (bits, token.span())
    };
    Ok(TimeParts {
        hours: bits24(&hour),
        minutes: bits60(&minute),
        seconds,
        hour_span: hour.span,
        minute_span: minute.span,
        second_span,
    })
}

fn origin(input: &str, span: Span, exact_star: bool, had_step: bool) -> FieldOrigin {
    let start = usize::try_from(span.start).unwrap_or(0);
    let end = usize::try_from(span.end).unwrap_or(0);
    let text = slice(input, start, end);
    FieldOrigin {
        first_char_star: text.starts_with('*'),
        is_exact_star_or_q: exact_star,
        had_step_gt1: had_step,
        robfig_star_bit: false,
        text: span,
    }
}

fn zero_span(at: u32) -> Span {
    Span { start: at, end: at }
}

fn empty_flags(span: Span) -> SyntaxFlags {
    let origin = FieldOrigin {
        first_char_star: false,
        is_exact_star_or_q: false,
        had_step_gt1: false,
        robfig_star_bit: false,
        text: span,
    };
    SyntaxFlags {
        sec: origin,
        min: origin,
        hour: origin,
        dom: origin,
        month: origin,
        dow: origin,
        macro_name: None,
        tz_prefix: false,
        notes: Vec::new(),
    }
}

fn shorthand_name(text: &str) -> Option<(&'static str, &'static str)> {
    let lower = text.to_ascii_lowercase();
    let pair = match lower.as_str() {
        "minutely" => ("minutely", "*-*-* *:*:00"),
        "hourly" => ("hourly", "*-*-* *:00:00"),
        "daily" => ("daily", "*-*-* 00:00:00"),
        "monthly" => ("monthly", "*-*-01 00:00:00"),
        "weekly" => ("weekly", "Mon *-*-* 00:00:00"),
        "yearly" => ("yearly", "*-01-01 00:00:00"),
        "annually" => ("annually", "*-01-01 00:00:00"),
        "anually" => ("anually", "*-01-01 00:00:00"),
        "quarterly" => ("quarterly", "*-01,04,07,10-01 00:00:00"),
        "semiannually" | "semi-annually" => ("semiannually", "*-01,07-01 00:00:00"),
        "biannually" | "bi-annually" => ("biannually", "*-01,07-01 00:00:00"),
        _ => return None,
    };
    Some(pair)
}

fn is_weekday_name(text: &str) -> bool {
    SD_WEEKDAY
        .names
        .iter()
        .any(|name| text.eq_ignore_ascii_case(name))
}

/// Host-dependent zone abbreviations (research R-04 section 2B.6): systemd only
/// accepts these when they match the host's own abbreviation, so the subset
/// refuses them and asks for the IANA name.
fn is_zone_abbreviation(text: &str) -> bool {
    const ABBREVIATIONS: [&str; 32] = [
        "ACDT", "ACST", "AEDT", "AEST", "AKDT", "AKST", "AWST", "BST", "CDT", "CEST", "CET", "CST",
        "EAT", "EDT", "EEST", "EET", "EST", "GMT", "HST", "IST", "JST", "MDT", "MST", "MSK",
        "NZDT", "NZST", "PDT", "PST", "WAT", "WEST", "WET", "WITA",
    ];
    ABBREVIATIONS
        .iter()
        .any(|name| text.eq_ignore_ascii_case(name))
}

fn is_iana_shape(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('/')
        && !text.ends_with('/')
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'+' | b'-' | b'/'))
}

struct ZoneSplit {
    body_end: usize,
    zone: Option<ZoneSpec>,
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the suffix classifier tests UTC, abbreviations, offsets, IANA names and the body fallback in one order; EC-SD-009/010 pin it"
)]
fn split_zone(input: &str, opts: &ParseOptions) -> Result<ZoneSplit, Diagnostic> {
    let trimmed = input.trim_end_matches(' ');
    let start = trimmed
        .rfind(' ')
        .map_or(0, |index| index.saturating_add(1));
    let candidate = slice(input, start, trimmed.len());
    let body_end = trimmed[..start].trim_end_matches(' ').len();
    if candidate.is_empty() {
        return Ok(ZoneSplit {
            body_end: trimmed.len(),
            zone: opts.zone.clone(),
        });
    }
    if candidate.eq_ignore_ascii_case("UTC") {
        return Ok(ZoneSplit {
            body_end,
            zone: Some(ZoneSpec::Utc),
        });
    }
    if start > 0 && is_zone_abbreviation(candidate) {
        return Err(diag(
            ErrorCode::ZoneFormUnsupported,
            input,
            point(start, trimmed.len()),
        )
        .hint("zone abbreviations depend on the host; name the IANA zone"));
    }
    if start > 0 && candidate.eq_ignore_ascii_case("Z") {
        return Err(diag(ErrorCode::BadZone, input, point(start, trimmed.len()))
            .hint("name the IANA zone, for example Etc/UTC"));
    }
    if start > 0
        && (candidate.starts_with('+') || candidate.starts_with('-'))
        && candidate.contains(':')
    {
        return Err(diag(ErrorCode::BadZone, input, point(start, trimmed.len()))
            .hint("calendar specs use UTC or an IANA name, not a numeric offset"));
    }
    if candidate.contains('/') && is_iana_shape(candidate) {
        return match lookup(candidate) {
            Ok((_, _)) => Ok(ZoneSplit {
                body_end,
                zone: Some(ZoneSpec::Iana(candidate.to_string())),
            }),
            Err(error) => {
                let code = if error.code == ErrorCode::BadZone.into() {
                    ErrorCode::BadZone
                } else {
                    ErrorCode::ZoneFormUnsupported
                };
                let span = point(start, trimmed.len());
                let mut diagnostic = diag(code, input, span);
                if let Some(hint) = error.hint {
                    diagnostic = diagnostic.hint(hint);
                }
                Err(diagnostic)
            }
        };
    }
    if start > 0
        && is_iana_shape(candidate)
        && !is_weekday_name(candidate)
        && shorthand_name(candidate).is_none()
        && lookup(candidate).is_ok()
    {
        return Ok(ZoneSplit {
            body_end,
            zone: Some(ZoneSpec::Iana(candidate.to_string())),
        });
    }
    Ok(ZoneSplit {
        body_end: trimmed.len(),
        zone: opts.zone.clone(),
    })
}

fn build_schedule(
    input: &str,
    parts: &DateParts,
    weekdays: &Weekdays,
    time: &TimeParts,
    flags: SyntaxFlags,
    zone: Option<ZoneSpec>,
) -> Schedule {
    Schedule {
        dialect: Dialect::Systemd,
        runtime: Runtime::Systemd,
        trigger: Trigger::Calendar(CalendarSpec {
            seconds: time.seconds,
            minutes: time.minutes,
            hours: time.hours,
            day: DayRule {
                combine: DayCombine::And,
                dom: parts.dom.clone(),
                dow: vec![DowItem::Days(weekdays.bits)],
            },
            months: parts.months,
            years: parts.years.clone(),
            nondeterministic: false,
        }),
        flags,
        zone,
        source: input.to_string(),
        warnings: Vec::new(),
    }
}

fn default_date(body_start: u32) -> DateParts {
    DateParts {
        years: YearSpec::Any,
        months: Bits12::full(),
        dom: vec![DomItem::Days(Bits31::full())],
        month_span: zero_span(body_start),
        dom_span: zero_span(body_start),
    }
}

fn default_weekdays(body_start: u32) -> Weekdays {
    Weekdays {
        bits: Bits7::full(),
        had_step: false,
        span: zero_span(body_start),
    }
}

fn default_time(body_start: u32) -> TimeParts {
    let mut minutes = Bits60::empty();
    let _ = minutes.insert(0);
    let mut seconds = Bits60::empty();
    let _ = seconds.insert(0);
    let mut hours = Bits24::empty();
    let _ = hours.insert(0);
    TimeParts {
        hours,
        minutes,
        seconds,
        hour_span: zero_span(body_start),
        minute_span: zero_span(body_start),
        second_span: zero_span(body_start),
    }
}

fn parse_spec(
    input: &str,
    body: &[Token],
    body_start: u32,
    zone: Option<ZoneSpec>,
) -> Result<Schedule, Diagnostics> {
    let mut weekdays = default_weekdays(body_start);
    let mut date = default_date(body_start);
    let mut time = default_time(body_start);
    let mut index = 0usize;
    let mut saw_week = false;
    let mut saw_date = false;
    let mut saw_time = false;
    if let Some(token) = body.first()
        && slice(input, token.start, token.end)
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic())
    {
        weekdays = parse_weekdays(input, *token).map_err(Diagnostics::one)?;
        saw_week = true;
        index = index.saturating_add(1);
    }
    if let Some(token) = body.get(index) {
        let text = slice(input, token.start, token.end);
        if text.contains('-') || text.contains('~') {
            date = parse_date(input, *token).map_err(Diagnostics::one)?;
            saw_date = true;
            index = index.saturating_add(1);
        }
    }
    if let Some(token) = body.get(index) {
        let text = slice(input, token.start, token.end);
        if text.contains(':') {
            time = parse_time(input, *token).map_err(Diagnostics::one)?;
            saw_time = true;
            index = index.saturating_add(1);
        }
    }
    if let Some(extra) = body.get(index) {
        return Err(Diagnostics::one(unsupported(input, extra.span())));
    }
    if !saw_week && !saw_date && !saw_time {
        return Err(Diagnostics::one(unsupported(
            input,
            point(body_start as usize, body_start as usize),
        )));
    }
    let mut flags = empty_flags(zero_span(body_start));
    flags.sec = origin(input, time.second_span, false, false);
    flags.min = origin(input, time.minute_span, false, false);
    flags.hour = origin(input, time.hour_span, false, false);
    flags.dom = origin(input, date.dom_span, false, false);
    flags.month = origin(input, date.month_span, false, false);
    flags.dow = origin(input, weekdays.span, false, weekdays.had_step);
    Ok(build_schedule(input, &date, &weekdays, &time, flags, zone))
}

/// Parse one systemd `OnCalendar=` expression into the shared IR.
pub(crate) fn parse_systemd(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let result = parse_systemd_inner(input, opts);
    result.map_err(|mut diagnostics| {
        for diagnostic in &mut diagnostics.0 {
            if diagnostic.echo.is_none() {
                diagnostic.echo = Some(crate::escape::escape_for_display(input).into_owned());
            }
        }
        diagnostics
    })
}

fn parse_systemd_inner(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    if input.starts_with(' ') {
        return Err(Diagnostics::one(unsupported(input, point(0, 1))));
    }
    if let Some(index) = input.find('%') {
        return Err(Diagnostics::one(
            diag(
                ErrorCode::SdSpecifier,
                input,
                point(index, index.saturating_add(1)),
            )
            .hint("unit specifiers expand to host- or unit-dependent text"),
        ));
    }
    if input.starts_with('@') {
        return Err(Diagnostics::one(
            diag(ErrorCode::SystemdUnsupported, input, point(0, input.len()))
                .hint("epoch timestamps are not calendar specs"),
        ));
    }
    let split = split_zone(input, opts)?;
    let body_end = split.body_end;
    if slice(input, 0, body_end).trim().is_empty() {
        return Err(Diagnostics::one(unsupported(input, point(0, input.len()))));
    }
    let body = tokens(input, body_end);
    let Some(first) = body.first().copied() else {
        return Err(Diagnostics::one(unsupported(input, point(0, input.len()))));
    };
    if body.len() == 1 {
        let text = slice(input, first.start, first.end);
        if let Some((_, normal)) = shorthand_name(text) {
            return shorthand_schedule(input, normal, first, split.zone.as_ref(), opts);
        }
    }
    let body_start = first.span().start;
    parse_spec(input, &body, body_start, split.zone)
}

fn shorthand_schedule(
    input: &str,
    normal: &str,
    token: Token,
    zone: Option<&ZoneSpec>,
    opts: &ParseOptions,
) -> Result<Schedule, Diagnostics> {
    let nested = ParseOptions {
        dialect: Dialect::Systemd,
        runtime: Some(Runtime::Systemd),
        zone: zone.cloned(),
        limits: opts.limits,
    };
    let mut schedule = parse_systemd_inner(normal, &nested)?;
    schedule.source = input.to_string();
    let span = token.span();
    schedule.flags = empty_flags(span);
    schedule.flags.sec = origin(input, span, false, false);
    schedule.flags.min = origin(input, span, false, false);
    schedule.flags.hour = origin(input, span, false, false);
    schedule.flags.dom = origin(input, span, false, false);
    schedule.flags.month = origin(input, span, false, false);
    schedule.flags.dow = origin(input, span, false, false);
    Ok(schedule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::to_dialect_text;
    use crate::limits::Limits;

    fn parse(input: &str, zone: Option<&str>) -> Result<Schedule, Diagnostics> {
        parse_systemd(
            input,
            &ParseOptions {
                dialect: Dialect::Systemd,
                runtime: Some(Runtime::Systemd),
                zone: zone.map(|name| ZoneSpec::Iana(name.to_string())),
                limits: Limits::default(),
            },
        )
    }

    fn code(input: &str) -> String {
        match parse(input, None) {
            Ok(_) => "ok".to_string(),
            Err(diagnostics) => diagnostics
                .0
                .first()
                .map_or("<none>".to_string(), |d| d.code.as_str().to_string()),
        }
    }

    fn normal(input: &str, zone: Option<&str>) -> String {
        let schedule = parse(input, zone).expect("expression parses");
        to_dialect_text(&schedule, Dialect::Systemd).expect("renders")
    }

    /// T-06-030 / EC-SD-001: weekdays combine with the time in a zoned schedule.
    #[test]
    fn t_06_030_weekdays_at_nine_in_berlin() {
        let schedule = parse("Mon..Fri 09:00", Some("Europe/Berlin")).expect("parses");
        let Trigger::Calendar(calendar) = &schedule.trigger else {
            panic!("calendar trigger");
        };
        assert_eq!(calendar.day.combine, DayCombine::And);
        assert_eq!(
            normal("Mon..Fri 09:00", Some("Europe/Berlin")),
            "Mon..Fri *-*-* 09:00:00 Europe/Berlin"
        );
        assert_eq!(code("Mon..Fri 09:00"), "ok");
    }

    /// T-06-031 / EC-SD-002: `daily` expands to the systemd normal form.
    #[test]
    fn t_06_031_daily_renders_its_normal_form() {
        assert_eq!(normal("daily", None), "*-*-* 00:00:00");
        assert_eq!(normal("DAILY", Some("UTC")), "*-*-* 00:00:00 UTC");
    }

    /// T-06-032 / EC-SD-003: `~1` is the last day of every month.
    #[test]
    fn t_06_032_tilde_one_is_the_last_day_of_every_month() {
        let schedule = parse("*-*~1", None).expect("parses");
        let Trigger::Calendar(calendar) = &schedule.trigger else {
            panic!("calendar trigger");
        };
        assert!(matches!(
            calendar.day.dom.as_slice(),
            [DomItem::Last { offset: 0 }]
        ));
        assert_eq!(normal("*-*~1", None), "*-*~01 00:00:00");
    }

    /// T-06-033 / EC-SD-004: an end-of-month offset above 28 is refused.
    #[test]
    fn t_06_033_tilde_twenty_nine_is_e055() {
        assert_eq!(code("*-*~29"), "E055");
    }

    /// T-06-034 / EC-SD-005: `*/15` is refused with the `0/15` fix hint.
    #[test]
    fn t_06_034_star_repeat_is_e052_with_hint() {
        let error = parse("*-*-* */15:00", None).expect_err("refused");
        assert_eq!(error.0[0].code.as_str(), "E052");
        assert!(
            error.0[0]
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("0/15"))
        );
    }

    /// T-06-035 / EC-SD-006: weekday ranges must run forward.
    #[test]
    fn t_06_035_reversed_weekday_range_is_e054() {
        assert_eq!(code("Fri..Mon"), "E054");
    }

    /// T-06-036 / EC-SD-007: two-digit years are refused as traps.
    #[test]
    fn t_06_036_two_digit_year_is_e039() {
        assert_eq!(code("26-01-01"), "E039");
    }

    /// T-06-037 / EC-SD-008: fractional seconds are refused.
    #[test]
    fn t_06_037_fractional_seconds_is_e039() {
        assert_eq!(code("*-*-* 00:00:00.5"), "E039");
    }

    /// T-06-038 / EC-SD-009: zone abbreviations are host-dependent and refused.
    #[test]
    fn t_06_038_zone_abbreviation_is_e101() {
        assert_eq!(code("Mon 09:00 CET"), "E101");
    }

    /// T-06-039 / EC-SD-010: an IANA suffix sets the schedule zone.
    #[test]
    fn t_06_039_iana_suffix_sets_tokyo() {
        let schedule = parse("Mon 09:00 Asia/Tokyo", None).expect("parses");
        assert_eq!(
            schedule.zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
        assert_eq!(
            normal("Mon 09:00 Asia/Tokyo", None),
            "Mon *-*-* 09:00:00 Asia/Tokyo"
        );
    }

    /// T-06-040 / EC-SD-011: date and weekday are combined with AND.
    #[test]
    fn t_06_040_saturday_and_the_first_seven_days_is_and() {
        let schedule = parse("Sat *-*-1..7 18:00", Some("UTC")).expect("parses");
        let Trigger::Calendar(calendar) = &schedule.trigger else {
            panic!("calendar trigger");
        };
        assert_eq!(calendar.day.combine, DayCombine::And);
        assert_eq!(
            normal("Sat *-*-1..7 18:00", Some("UTC")),
            "Sat *-*-01..07 18:00:00 UTC"
        );
    }

    /// T-06-041 / EC-SD-012: the systemd fold row fires the first (EDT) instance.
    #[test]
    fn t_06_041_new_york_fold_fires_the_first_instance() {
        let schedule = parse("*-*-* 01:30", Some("America/New_York")).expect("parses");
        let ctx = crate::EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .expect("policy row exists");
        let from = "2027-11-07T00:00:00Z"
            .parse::<jiff::Timestamp>()
            .expect("clock");
        let found = crate::next(&schedule, from, &ctx).expect("next");
        assert_eq!(
            found.map(|occurrence| occurrence.instant.to_string()),
            Some("2027-11-07T05:30:00Z".to_string())
        );
    }

    /// T-06-042 / EC-SD-013: a unit specifier is refused before parsing.
    #[test]
    fn t_06_042_percent_specifier_is_e056() {
        assert_eq!(code("%H:00"), "E056");
    }

    /// CK-06-3: the first Saturday among days 1-7 after the demo clock is 2027-01-02.
    #[test]
    fn ck_06_3_saturday_in_the_first_seven_days_next_is_january_second() {
        let schedule = parse("Sat *-*-1..7 18:00", Some("UTC")).expect("parses");
        let ctx = crate::EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .expect("policy row exists");
        let from = "2026-12-18T18:00:00Z"
            .parse::<jiff::Timestamp>()
            .expect("clock");
        let found = crate::next(&schedule, from, &ctx).expect("next");
        assert_eq!(
            found.map(|occurrence| occurrence.instant.to_string()),
            Some("2027-01-02T18:00:00Z".to_string())
        );
    }

    /// Every documented shorthand expands to the normal form of the man page table.
    #[test]
    fn shorthands_render_the_documented_normal_forms() {
        let expected = [
            ("minutely", "*-*-* *:*:00"),
            ("hourly", "*-*-* *:00:00"),
            ("daily", "*-*-* 00:00:00"),
            ("monthly", "*-*-01 00:00:00"),
            ("weekly", "Mon *-*-* 00:00:00"),
            ("yearly", "*-01-01 00:00:00"),
            ("annually", "*-01-01 00:00:00"),
            ("anually", "*-01-01 00:00:00"),
            ("quarterly", "*-01,04,07,10-01 00:00:00"),
            ("semiannually", "*-01,07-01 00:00:00"),
            ("semi-annually", "*-01,07-01 00:00:00"),
            ("biannually", "*-01,07-01 00:00:00"),
            ("bi-annually", "*-01,07-01 00:00:00"),
        ];
        for (input, want) in expected {
            assert_eq!(normal(input, None), want, "shorthand {input}");
        }
    }

    /// Date and time ranges keep systemd's `..` spelling and step syntax in the normal form.
    #[test]
    fn range_and_step_normal_forms_match_systemd() {
        assert_eq!(
            normal("*-*-01..03 05:20..39/5", None),
            "*-*-01..03 05:20..35/5:00"
        );
        assert_eq!(normal("*:20..39/5", None), "*-*-* *:20..35/5:00");
        assert_eq!(normal("*:05..10/6", None), "*-*-* *:05:00");
        assert_eq!(normal("00:00/15", None), "*-*-* 00:00/15:00");
    }

    /// Range bounds are validated like systemd's `chain_valid` (E011 and E053).
    #[test]
    fn range_and_step_bounds_are_refused() {
        assert_eq!(code("*-*-10..5"), "E011");
        assert_eq!(code("*-*-* 00:50/10"), "E053");
        assert_eq!(code("*-*-* 00:00/0"), "E053");
    }

    /// End-of-month ranges, repeats and `*` follow the documented offset rules.
    #[test]
    fn end_of_month_forms_follow_the_offset_rules() {
        assert_eq!(normal("*-*~*", None), "*-*-* 00:00:00");
        assert_eq!(normal("*-*~01..03", None), "*-*~01..03 00:00:00");
        assert_eq!(normal("*-*~03,05", None), "*-*~03,05 00:00:00");
        assert_eq!(code("*-*~05/5"), "E055");
        assert_eq!(code("*-*~01..03/2"), "E055");
        assert_eq!(code("*-*~05/2"), "ok");
    }

    /// Weekday lists accept commas, trailing commas and the legacy dash range.
    #[test]
    fn weekday_lists_and_dash_ranges_are_accepted() {
        assert_eq!(normal("Mon-Fri 09:00", None), "Mon..Fri *-*-* 09:00:00");
        assert_eq!(normal("Wednesday,Friday,", None), "Wed,Fri *-*-* 00:00:00");
        assert_eq!(code("Thurs 12:00"), "E051");
        assert_eq!(code("Mon,,Tue"), "E051");
    }

    /// Zone handling: case-insensitive UTC, typo and offset refusals, and double spaces.
    #[test]
    fn zone_suffix_rules_are_strict() {
        assert_eq!(normal("Mon 09:00 utc", None), "Mon *-*-* 09:00:00 UTC");
        assert_eq!(code("Mon 09:00 Europe/Berln"), "E100");
        assert_eq!(code("Mon 09:00 +05:30"), "E100");
        assert_eq!(code("Mon 09:00 Z"), "E100");
        assert_eq!(normal("Mon   09:00", None), "Mon *-*-* 09:00:00");
        assert_eq!(code(" daily"), "E051");
    }

    /// Epoch timestamps are outside the calendar subset and map to E039.
    #[test]
    fn epoch_form_is_e039() {
        assert_eq!(code("@1700000000"), "E039");
    }
}
