//! Spring `CronExpression` dialect (R-03 §5): six space-separated fields, DOW 0-7,
//! DOM AND DOW, Quartz `L`/`W`/`#` constructs and seven macros.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::field::{DOM, FieldKind, HOUR, MINUTE, MONTH, STEP};
use crate::ir::{
    Bits7, Bits31, CalendarSpec, DayCombine, DayRule, DomItem, DowItem, FieldOrigin,
    NearestWeekdayBase, Schedule, SyntaxFlags, Trigger, Weekday, YearSpec, weekday_from_dialect,
};
use crate::span::Span;

/// Spring numbers are digits only, with no sign.
const SPRING_NUM: NumberForm = NumberForm {
    allow_plus: false,
    max_digits: 10,
};

const SECOND: FieldKind = FieldKind {
    name: "second",
    lo: 0,
    hi: 59,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::OutOfRange,
};

/// Spring weekdays are 0-7 with SUN=0 or 7, MON=1..SAT=6; names are MON..SUN
/// (MON=1 .. SUN=7), and the `L`-suffixed names map to 8..14 so `read_name` can
/// read `THUL` without a hand-written name reader.
const SPRING_DOW: FieldKind = FieldKind {
    name: "day-of-week",
    lo: 0,
    hi: 7,
    names: &[
        "mon", "tue", "wed", "thu", "fri", "sat", "sun", "monl", "tuel", "wedl", "thul", "fril",
        "satl", "sunl",
    ],
    name_base: 1,
    below_lo: ErrorCode::OutOfRange,
};

const MACROS: [(&str, &str); 7] = [
    ("@yearly", "0 0 0 1 1 *"),
    ("@annually", "0 0 0 1 1 *"),
    ("@monthly", "0 0 0 1 * *"),
    ("@weekly", "0 0 0 * * 0"),
    ("@daily", "0 0 0 * * *"),
    ("@midnight", "0 0 0 * * *"),
    ("@hourly", "0 0 * * * *"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SpringField {
    Second,
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
}

impl SpringField {
    fn kind(self) -> &'static FieldKind {
        match self {
            Self::Second => &SECOND,
            Self::Minute => &MINUTE,
            Self::Hour => &HOUR,
            Self::Dom => &DOM,
            Self::Month => &MONTH,
            Self::Dow => &SPRING_DOW,
        }
    }

    fn star_lo(self) -> u32 {
        match self {
            Self::Second | Self::Minute | Self::Hour => 0,
            Self::Dom | Self::Month | Self::Dow => 1,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Token {
    start: u32,
    end: u32,
}

#[derive(Clone, Copy, Debug)]
struct Operand {
    value: u32,
    span: Span,
}

struct NumericItem {
    values: Vec<u8>,
    step_gt1: bool,
}

struct ParsedPlain {
    values: Vec<u8>,
    origin: FieldOrigin,
}

struct ParsedDom {
    items: Vec<DomItem>,
    origin: FieldOrigin,
}

struct ParsedDow {
    items: Vec<DowItem>,
    origin: FieldOrigin,
}

/// Parse a Spring expression into the shared IR.
pub(crate) fn parse_spring(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let trimmed = input.trim_matches(|character: char| character == ' ' || character == '\t');
    let result = if let Some((name, expansion)) = macro_for(trimmed) {
        parse_expression(input, expansion, Some(name), opts)
    } else if trimmed.starts_with('@') {
        Err(Diagnostics::one(unknown_macro(input, trimmed)))
    } else {
        parse_expression(input, input, None, opts)
    };
    result.map_err(|mut diagnostics| {
        for diagnostic in &mut diagnostics.0 {
            if diagnostic.echo.is_some() {
                diagnostic.echo = Some(crate::escape::escape_for_display(input).into_owned());
            }
        }
        diagnostics
    })
}

fn macro_for(text: &str) -> Option<(&'static str, &'static str)> {
    MACROS
        .iter()
        .find(|(name, _)| text.eq_ignore_ascii_case(name))
        .copied()
}

fn parse_expression(
    original: &str,
    parse_text: &str,
    macro_name: Option<&'static str>,
    opts: &ParseOptions,
) -> Result<Schedule, Diagnostics> {
    let tokens = tokenize(parse_text);
    let [
        seconds_token,
        minutes_token,
        hours_token,
        day_of_month_token,
        month_token,
        weekday_token,
    ] = match tokens.as_slice() {
        [first, second, third, fourth, fifth, sixth] => {
            [*first, *second, *third, *fourth, *fifth, *sixth]
        }
        _ => return Err(Diagnostics::one(e005(original, tokens.len()))),
    };
    let mut errors = Vec::new();
    let second = collect(
        parse_plain_field(parse_text, seconds_token, SpringField::Second),
        &mut errors,
    );
    let minute = collect(
        parse_plain_field(parse_text, minutes_token, SpringField::Minute),
        &mut errors,
    );
    let hour = collect(
        parse_plain_field(parse_text, hours_token, SpringField::Hour),
        &mut errors,
    );
    let dom = collect(parse_dom_field(parse_text, day_of_month_token), &mut errors);
    let month = collect(
        parse_plain_field(parse_text, month_token, SpringField::Month),
        &mut errors,
    );
    let dow = collect(parse_dow_field(parse_text, weekday_token), &mut errors);
    if !errors.is_empty() {
        return Err(Diagnostics(errors));
    }
    let (Some(second), Some(minute), Some(hour), Some(dom), Some(month), Some(dow)) =
        (second, minute, hour, dom, month, dow)
    else {
        return Err(Diagnostics::one(internal_diagnostic(
            "missing field result",
        )));
    };
    build_schedule(
        original, opts, &second, &minute, &hour, dom, &month, dow, macro_name,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: one argument per parsed field keeps the constructor explicit"
)]
fn build_schedule(
    original: &str,
    opts: &ParseOptions,
    second: &ParsedPlain,
    minute: &ParsedPlain,
    hour: &ParsedPlain,
    dom: ParsedDom,
    month: &ParsedPlain,
    dow: ParsedDow,
    macro_name: Option<&'static str>,
) -> Result<Schedule, Diagnostics> {
    let day = DayRule {
        combine: DayCombine::And,
        dom: dom.items,
        dow: dow.items,
    };
    let flags = SyntaxFlags {
        sec: second.origin,
        min: minute.origin,
        hour: hour.origin,
        dom: dom.origin,
        month: month.origin,
        dow: dow.origin,
        macro_name,
        tz_prefix: false,
        notes: Vec::new(),
    };
    let calendar = CalendarSpec {
        seconds: crate::dialect_vixie::bits60(&second.values).map_err(Diagnostics::one)?,
        minutes: crate::dialect_vixie::bits60(&minute.values).map_err(Diagnostics::one)?,
        hours: crate::dialect_vixie::bits24(&hour.values).map_err(Diagnostics::one)?,
        day,
        months: crate::dialect_vixie::bits12(&month.values).map_err(Diagnostics::one)?,
        years: YearSpec::Any,
        nondeterministic: false,
    };
    let schedule = Schedule {
        dialect: Dialect::Spring,
        runtime: opts.runtime.unwrap_or(Runtime::Spring),
        trigger: Trigger::Calendar(calendar),
        flags,
        zone: opts.zone.clone(),
        source: original.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn tokenize(input: &str) -> Vec<Token> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::new();
    let mut index = 0usize;
    while index < len {
        while matches!(bytes.get(index), Some(b' ')) {
            index = index.saturating_add(1);
        }
        if index >= len {
            break;
        }
        let segment_start = index;
        while index < len && !matches!(bytes.get(index), Some(b' ')) {
            index = index.saturating_add(1);
        }
        let mut start = segment_start;
        let mut end = index;
        while start < end && matches!(bytes.get(start), Some(b' ' | b'\t')) {
            start = start.saturating_add(1);
        }
        while end > start && matches!(bytes.get(end.saturating_sub(1)), Some(b' ' | b'\t')) {
            end = end.saturating_sub(1);
        }
        if end > start {
            tokens.push(Token {
                start: u32::try_from(start).unwrap_or(u32::MAX),
                end: u32::try_from(end).unwrap_or(u32::MAX),
            });
        }
    }
    tokens
}

fn collect<T>(result: Result<T, Diagnostic>, errors: &mut Vec<Diagnostic>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            errors.push(error);
            None
        }
    }
}

fn parse_plain_field(
    input: &str,
    token: Token,
    field: SpringField,
) -> Result<ParsedPlain, Diagnostic> {
    let text = field_text(input, token);
    let mut cursor = Cursor::new(input, token.start);
    let mut values = Vec::new();
    let mut had_step_gt1 = false;
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        let item = parse_numeric_item(input, &mut cursor, token, field, start)?;
        values.extend(item.values);
        had_step_gt1 |= item.step_gt1;
        if at_field_end(&cursor, token) {
            break;
        }
        if cursor.eat(b',') {
            if at_field_end(&cursor, token) {
                return Err(e007(input, cursor.position(), token));
            }
            continue;
        }
        return Err(trailing_error(input, &cursor, token));
    }
    Ok(ParsedPlain {
        values,
        origin: make_origin(text, token, had_step_gt1),
    })
}

fn parse_numeric_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: SpringField,
    start: u32,
) -> Result<NumericItem, Diagnostic> {
    match cursor.peek() {
        Some(b'*') => parse_star_item(input, cursor, token, field, start),
        Some(b'/' | b'?') => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "expected a number",
        )),
        Some(b',') | None => Err(e007(input, start, token)),
        Some(byte) if byte.is_ascii_digit() || byte.is_ascii_alphabetic() => {
            let left = read_operand(input, cursor, field.kind())?;
            finish_numeric(input, cursor, token, field, left, start)
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "expected a number",
        )),
    }
}

fn parse_star_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: SpringField,
    start: u32,
) -> Result<NumericItem, Diagnostic> {
    cursor.eat(b'*');
    let (step, step_span) = parse_step_part(input, cursor, token)?;
    if let Some(step) = step {
        validate_step(
            input,
            step,
            step_span.unwrap_or_else(|| cursor.span_from(start)),
        )?;
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(dom_or_trailing_error(input, cursor, token, field));
    }
    let step = step.unwrap_or(1);
    Ok(NumericItem {
        values: fill_values(field.star_lo(), field.kind().hi, step),
        step_gt1: step > 1,
    })
}

fn finish_numeric(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: SpringField,
    left: Operand,
    item_start: u32,
) -> Result<NumericItem, Diagnostic> {
    let right = if peek_is(cursor, token, b'-') {
        cursor.eat(b'-');
        Some(read_operand(input, cursor, field.kind())?)
    } else {
        None
    };
    let (start, end) = if let Some(right) = right {
        if right.value < left.value {
            return Err(e011(input, item_span(input, item_start, cursor.position())));
        }
        (left.value, right.value)
    } else {
        (left.value, left.value)
    };
    let (step, step_span) = parse_step_part(input, cursor, token)?;
    if let Some(step) = step {
        validate_step(input, step, step_span.unwrap_or(left.span))?;
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(dom_or_trailing_error(input, cursor, token, field));
    }
    let end = if right.is_none() && step.is_some() {
        field.kind().hi
    } else {
        end
    };
    let step = step.unwrap_or(1);
    Ok(NumericItem {
        values: fill_values(start, end, step),
        step_gt1: step > 1,
    })
}

fn parse_step_part(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
) -> Result<(Option<u32>, Option<Span>), Diagnostic> {
    if !peek_is(cursor, token, b'/') {
        return Ok((None, None));
    }
    cursor.eat(b'/');
    let start = cursor.position();
    if at_field_end(cursor, token) || !matches!(cursor.peek(), Some(byte) if byte.is_ascii_digit())
    {
        return Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "expected a step",
        ));
    }
    let (value, span) = cursor.read_number(&STEP, SPRING_NUM)?;
    Ok((Some(value), Some(span)))
}

fn validate_step(input: &str, step: u32, span: Span) -> Result<(), Diagnostic> {
    if step == 0 {
        return Err(e012(input, span));
    }
    Ok(())
}

fn read_operand(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
) -> Result<Operand, Diagnostic> {
    match cursor.peek() {
        Some(byte) if byte.is_ascii_digit() => {
            let (value, span) = cursor.read_number(kind, SPRING_NUM)?;
            Ok(Operand { value, span })
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            if let Some((value, span)) = cursor.read_name(kind)? {
                Ok(Operand {
                    value: u32::from(value),
                    span,
                })
            } else {
                let position = cursor.position();
                Err(e006(
                    input,
                    nonempty(input, position, position.saturating_add(1)),
                    "expected a number",
                ))
            }
        }
        _ => {
            let position = cursor.position();
            Err(e006(
                input,
                nonempty(input, position, position.saturating_add(1)),
                "expected a number",
            ))
        }
    }
}

fn fill_values(start: u32, end: u32, step: u32) -> Vec<u8> {
    let mut values = Vec::new();
    let mut value = start;
    loop {
        values.push(u8::try_from(value).unwrap_or(0));
        match value.checked_add(step) {
            Some(next) if next <= end => value = next,
            _ => break,
        }
    }
    values
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one loop parses every DOM item form and reports the first diagnostic"
)]
fn parse_dom_field(input: &str, token: Token) -> Result<ParsedDom, Diagnostic> {
    let text = field_text(input, token);
    if text == "?" {
        return Ok(ParsedDom {
            items: vec![DomItem::Days(Bits31::full())],
            origin: make_origin(text, token, false),
        });
    }
    let mut cursor = Cursor::new(input, token.start);
    let mut bits = Bits31::empty();
    let mut items = Vec::new();
    let mut had_step_gt1 = false;
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        let mut numeric: Option<NumericItem> = None;
        match cursor.peek() {
            Some(b'L') => items.push(parse_dom_l(input, &mut cursor, token, start)?),
            Some(b'W') => {
                return Err(e044(input, nonempty(input, start, start.saturating_add(1))));
            }
            Some(b'w' | b'l') => {
                return Err(e015_lowercase(
                    input,
                    nonempty(input, start, start.saturating_add(1)),
                ));
            }
            Some(byte) if byte.is_ascii_alphabetic() => {
                return Err(cursor.read_name(&DOM).err().unwrap_or_else(|| {
                    internal_diagnostic("Spring DOM name error without a diagnostic")
                }));
            }
            Some(byte) if byte.is_ascii_digit() => {
                let (day, span) = cursor.read_number(&DOM, SPRING_NUM)?;
                if matches!(cursor.peek(), Some(b'W')) {
                    cursor.eat(b'W');
                    if !at_field_end(&cursor, token) && cursor.peek() != Some(b',') {
                        return Err(trailing_error(input, &cursor, token));
                    }
                    items.push(DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(
                        u8::try_from(day).unwrap_or(1),
                    )));
                } else if matches!(cursor.peek(), Some(b'w' | b'l')) {
                    return Err(e015_lowercase(
                        input,
                        nonempty(
                            input,
                            cursor.position(),
                            cursor.position().saturating_add(1),
                        ),
                    ));
                } else if matches!(cursor.peek(), Some(b'L')) {
                    return Err(e044(
                        input,
                        nonempty(
                            input,
                            cursor.position(),
                            cursor.position().saturating_add(1),
                        ),
                    ));
                } else {
                    let left = Operand { value: day, span };
                    numeric = Some(finish_numeric(
                        input,
                        &mut cursor,
                        token,
                        SpringField::Dom,
                        left,
                        start,
                    )?);
                }
            }
            Some(_) => {
                numeric = Some(parse_numeric_item(
                    input,
                    &mut cursor,
                    token,
                    SpringField::Dom,
                    start,
                )?);
            }
            None => return Err(e007(input, start, token)),
        }
        if let Some(item) = numeric {
            insert_bits31(&mut bits, &item.values)?;
            had_step_gt1 |= item.step_gt1;
        }
        if at_field_end(&cursor, token) {
            break;
        }
        if cursor.eat(b',') {
            if at_field_end(&cursor, token) {
                return Err(e007(input, cursor.position(), token));
            }
            continue;
        }
        return Err(dom_or_trailing_error(
            input,
            &cursor,
            token,
            SpringField::Dom,
        ));
    }
    if !bits.is_empty() {
        items.push(DomItem::Days(bits));
    }
    Ok(ParsedDom {
        items,
        origin: make_origin(text, token, had_step_gt1),
    })
}

fn parse_dom_l(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
) -> Result<DomItem, Diagnostic> {
    cursor.eat(b'L');
    if peek_is(cursor, token, b'W') {
        cursor.eat(b'W');
        if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
            return Err(trailing_error(input, cursor, token));
        }
        return Ok(DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0)));
    }
    if peek_is(cursor, token, b'-') {
        cursor.eat(b'-');
        if matches!(cursor.peek(), Some(b'W' | b'w')) {
            return Err(e044(input, item_span(input, start, cursor.position())));
        }
        let digit_start = cursor.position();
        if !matches!(cursor.peek(), Some(byte) if byte.is_ascii_digit()) {
            return Err(e006(
                input,
                nonempty(input, digit_start, digit_start.saturating_add(1)),
                "expected a number",
            ));
        }
        let (offset, span) = cursor.read_number(&STEP, SPRING_NUM)?;
        if offset == 0 {
            return Err(e030(
                input,
                span,
                "Spring writes L-n with n of 1 or more; use L for the last day",
            ));
        }
        if offset > 30 {
            return Err(e030(
                input,
                span,
                "Spring accepts larger offsets; Chronotary caps L-n at 30",
            ));
        }
        if matches!(cursor.peek(), Some(b'W' | b'w')) {
            return Err(e044(input, item_span(input, start, cursor.position())));
        }
        if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
            return Err(trailing_error(input, cursor, token));
        }
        return Ok(DomItem::Last {
            offset: u8::try_from(offset).unwrap_or(0),
        });
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(dom_or_trailing_error(
            input,
            cursor,
            token,
            SpringField::Dom,
        ));
    }
    Ok(DomItem::Last { offset: 0 })
}

fn parse_dow_field(input: &str, token: Token) -> Result<ParsedDow, Diagnostic> {
    let text = field_text(input, token);
    if text == "?" {
        return Ok(ParsedDow {
            items: vec![DowItem::Days(Bits7::full())],
            origin: make_origin(text, token, false),
        });
    }
    let mut cursor = Cursor::new(input, token.start);
    let mut bits = Bits7::empty();
    let mut items = Vec::new();
    let mut had_step_gt1 = false;
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        let item = parse_dow_item(input, &mut cursor, token, start)?;
        match item {
            DowItem::Days(values) => {
                bits = bits.union(values);
                had_step_gt1 |= item_step_gt1(input, start, cursor.position());
            }
            special => items.push(special),
        }
        if at_field_end(&cursor, token) {
            break;
        }
        if cursor.eat(b',') {
            if at_field_end(&cursor, token) {
                return Err(e007(input, cursor.position(), token));
            }
            continue;
        }
        return Err(trailing_error(input, &cursor, token));
    }
    if !bits.is_empty() {
        items.push(DowItem::Days(bits));
    }
    Ok(ParsedDow {
        items,
        origin: make_origin(text, token, had_step_gt1),
    })
}

fn item_step_gt1(input: &str, start: u32, end: u32) -> bool {
    let text = input
        .get(usize::try_from(start).unwrap_or(0)..usize::try_from(end).unwrap_or(0))
        .unwrap_or("");
    text.split('/').nth(1).is_some_and(|step| {
        step.split(',')
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .is_some_and(|value| value > 1)
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one function parses every DOW item form and reports the first diagnostic"
)]
fn parse_dow_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
) -> Result<DowItem, Diagnostic> {
    match cursor.peek() {
        Some(b'*') => {
            let item = parse_star_item(input, cursor, token, SpringField::Dow, start)?;
            let mut bits = Bits7::empty();
            insert_dow_values(&mut bits, input, &item.values)?;
            Ok(DowItem::Days(bits))
        }
        Some(b'/' | b'?') => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "expected a number",
        )),
        Some(b',') | None => Err(e007(input, start, token)),
        Some(b'L' | b'l') => Err(e044(input, nonempty(input, start, start.saturating_add(1)))),
        Some(byte) if byte.is_ascii_digit() => {
            let (day, span) = cursor.read_number(&SPRING_DOW, SPRING_NUM)?;
            if matches!(cursor.peek(), Some(b'L' | b'l')) {
                let suffix = cursor.peek();
                cursor.eat(if suffix == Some(b'L') { b'L' } else { b'l' });
                if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
                    return Err(trailing_error(input, cursor, token));
                }
                let weekday = spring_weekday(input, day, span)?;
                return Ok(DowItem::Last(weekday));
            }
            if peek_is(cursor, token, b'#') {
                cursor.eat(b'#');
                let (ordinal, ordinal_span) = cursor.read_number(&STEP, SPRING_NUM)?;
                if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
                    return Err(trailing_error(input, cursor, token));
                }
                if !(1..=5).contains(&ordinal) {
                    return Err(e029_spring(input, ordinal, ordinal_span));
                }
                let weekday = spring_weekday(input, day, span)?;
                return Ok(DowItem::Nth(weekday, u8::try_from(ordinal).unwrap_or(1)));
            }
            let left = Operand { value: day, span };
            finish_dow_numeric(input, cursor, token, left, start)
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            let Some((value, span)) = cursor.read_name(&SPRING_DOW)? else {
                return Err(e006(
                    input,
                    nonempty(input, start, start.saturating_add(1)),
                    "expected a number",
                ));
            };
            if value >= 8 {
                if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
                    return Err(e044(input, item_span(input, start, cursor.position())));
                }
                let day = u32::from(value).saturating_sub(7);
                let weekday = spring_weekday(input, day, span)?;
                return Ok(DowItem::Last(weekday));
            }
            if peek_is(cursor, token, b'#') {
                cursor.eat(b'#');
                let (ordinal, ordinal_span) = cursor.read_number(&STEP, SPRING_NUM)?;
                if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
                    return Err(trailing_error(input, cursor, token));
                }
                if !(1..=5).contains(&ordinal) {
                    return Err(e029_spring(input, ordinal, ordinal_span));
                }
                let weekday = spring_weekday(input, u32::from(value), span)?;
                return Ok(DowItem::Nth(weekday, u8::try_from(ordinal).unwrap_or(1)));
            }
            let left = Operand {
                value: u32::from(value),
                span,
            };
            finish_dow_numeric(input, cursor, token, left, start)
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "expected a number",
        )),
    }
}

fn finish_dow_numeric(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    left: Operand,
    item_start: u32,
) -> Result<DowItem, Diagnostic> {
    let right = if peek_is(cursor, token, b'-') {
        cursor.eat(b'-');
        Some(read_dow_operand(input, cursor)?)
    } else {
        None
    };
    let (start, end) = if let Some(right) = right {
        let mut start = left.value;
        if start == 7 && right.value != 7 {
            // BitsCronField.parseRange: SUN as a range minimum means 0 unless the range ends at SUN.
            start = 0;
        }
        if right.value < start {
            return Err(e011(input, item_span(input, item_start, cursor.position())));
        }
        (start, right.value)
    } else {
        (left.value, left.value)
    };
    let (step, step_span) = parse_step_part(input, cursor, token)?;
    if let Some(step) = step {
        validate_step(input, step, step_span.unwrap_or(left.span))?;
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    let end = if right.is_none() && step.is_some() {
        7
    } else {
        end
    };
    let step = step.unwrap_or(1);
    let values = fill_values(start, end, step);
    let mut bits = Bits7::empty();
    insert_dow_values(&mut bits, input, &values)?;
    Ok(DowItem::Days(bits))
}

fn read_dow_operand(input: &str, cursor: &mut Cursor<'_>) -> Result<Operand, Diagnostic> {
    match cursor.peek() {
        Some(byte) if byte.is_ascii_digit() => {
            let (value, span) = cursor.read_number(&SPRING_DOW, SPRING_NUM)?;
            Ok(Operand { value, span })
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            let Some((value, span)) = cursor.read_name(&SPRING_DOW)? else {
                return Err(e006(
                    input,
                    nonempty(
                        input,
                        cursor.position(),
                        cursor.position().saturating_add(1),
                    ),
                    "expected a number",
                ));
            };
            if value > 7 {
                return Err(e044(input, span));
            }
            Ok(Operand {
                value: u32::from(value),
                span,
            })
        }
        _ => Err(e006(
            input,
            nonempty(
                input,
                cursor.position(),
                cursor.position().saturating_add(1),
            ),
            "expected a number",
        )),
    }
}

fn spring_weekday(input: &str, raw: u32, span: Span) -> Result<Weekday, Diagnostic> {
    let value = u8::try_from(raw).unwrap_or(u8::MAX);
    weekday_from_dialect(Dialect::Spring, value).ok_or_else(|| {
        internal_diagnostic("spring weekday outside 0-7")
            .span(span)
            .echo(input)
    })
}

fn insert_bits31(bits: &mut Bits31, values: &[u8]) -> Result<(), Diagnostic> {
    for value in values {
        bits.insert(*value).map_err(|_| {
            internal_diagnostic("day-of-month value outside the bitset")
                .arg("why", "day-of-month value outside the bitset")
        })?;
    }
    Ok(())
}

fn insert_dow_values(bits: &mut Bits7, input: &str, values: &[u8]) -> Result<(), Diagnostic> {
    for value in values {
        let weekday = spring_weekday(input, u32::from(*value), whole_span(input))?;
        bits.insert(weekday.number()).map_err(|_| {
            internal_diagnostic("day-of-week value outside the bitset")
                .arg("why", "day-of-week value outside the bitset")
        })?;
    }
    Ok(())
}

fn whole_span(input: &str) -> Span {
    Span {
        start: 0,
        end: u32::try_from(input.len()).unwrap_or(u32::MAX),
    }
}

fn nonempty(input: &str, start: u32, end: u32) -> Span {
    let len = u32::try_from(input.len()).unwrap_or(u32::MAX);
    let start = start.min(len);
    let end = end.min(len);
    let byte = input
        .as_bytes()
        .get(usize::try_from(start).unwrap_or(usize::MAX))
        .copied();
    let at_separator = byte.is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if end > start {
        if end == start.saturating_add(1) && at_separator && start > 0 {
            Span {
                start: start.saturating_sub(1),
                end: start,
            }
        } else {
            Span { start, end }
        }
    } else if start < len && !at_separator {
        Span {
            start,
            end: start.saturating_add(1),
        }
    } else if start > 0 {
        Span {
            start: start.saturating_sub(1),
            end: start,
        }
    } else {
        Span { start: 0, end: 0 }
    }
}

fn token_span(token: Token) -> Span {
    Span {
        start: token.start,
        end: token.end,
    }
}

fn field_text(input: &str, token: Token) -> &str {
    input
        .get(usize::try_from(token.start).unwrap_or(0)..usize::try_from(token.end).unwrap_or(0))
        .unwrap_or("")
}

fn item_span(input: &str, start: u32, end: u32) -> Span {
    nonempty(input, start, end)
}

fn at_field_end(cursor: &Cursor<'_>, token: Token) -> bool {
    cursor.position() >= token.end
}

fn peek_is(cursor: &Cursor<'_>, token: Token, byte: u8) -> bool {
    !at_field_end(cursor, token) && cursor.peek() == Some(byte)
}

fn make_origin(text: &str, token: Token, had_step_gt1: bool) -> FieldOrigin {
    FieldOrigin {
        first_char_star: text.as_bytes().first() == Some(&b'*'),
        is_exact_star_or_q: text == "*" || text == "?",
        had_step_gt1,
        robfig_star_bit: false,
        text: token_span(token),
    }
}

fn internal_diagnostic(why: &'static str) -> Diagnostic {
    Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why)
}

fn e005(input: &str, found: usize) -> Diagnostic {
    Diagnostic::new(ErrorCode::WrongFieldCount)
        .span(whole_span(input))
        .arg("n", "6")
        .arg("found", found.to_string())
        .hint(
            "Spring needs exactly 6 space-separated fields: second minute hour day-of-month month day-of-week; TAB is not a separator",
        )
        .echo(input)
}

fn unknown_macro(input: &str, trimmed: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::UnknownMacro)
        .span(whole_span(input))
        .arg("name", trimmed)
        .hint(
            "Spring supports @yearly, @annually, @monthly, @weekly, @daily, @midnight and @hourly",
        )
        .echo(input)
}

fn e006(input: &str, span: Span, text: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::TrailingGarbage)
        .span(nonempty(input, span.start, span.end))
        .arg("text", text)
        .echo(input)
}

fn e007(input: &str, position: u32, token: Token) -> Diagnostic {
    let span = if position < token.end {
        nonempty(input, position, position.saturating_add(1))
    } else {
        nonempty(input, position.saturating_sub(1), position)
    };
    Diagnostic::new(ErrorCode::EmptyElement)
        .span(span)
        .echo(input)
}

fn e011(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::RangeReversed)
        .span(span)
        .hint("Spring ranges do not wrap; write the values as a list")
        .echo(input)
}

fn e012(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::StepZero).span(span).echo(input)
}

fn e015_lowercase(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::BadName)
        .span(span)
        .arg("name", span_text(input, span))
        .arg("field", "day-of-month")
        .hint("Spring does not upper-case the day-of-month field; write L or W")
        .echo(input)
}

fn span_text(input: &str, span: Span) -> &str {
    input
        .get(usize::try_from(span.start).unwrap_or(0)..usize::try_from(span.end).unwrap_or(0))
        .unwrap_or("")
}

fn e029_spring(input: &str, ordinal: u32, span: Span) -> Diagnostic {
    let hint = if ordinal == 0 {
        "Spring requires an ordinal of 1 or more".to_owned()
    } else {
        "Spring accepts this and never fires; Chronotary refuses nth values above 5".to_owned()
    };
    Diagnostic::new(ErrorCode::NthOutOfRange)
        .span(span)
        .hint(hint)
        .echo(input)
}

fn e030(input: &str, span: Span, hint: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::LastOffsetOutOfRange)
        .span(span)
        .hint(hint)
        .echo(input)
}

fn e044(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::SpecialPosition)
        .span(span)
        .hint("`L`/`W`/`#` cannot appear in this position")
        .echo(input)
}

fn trailing_error(input: &str, cursor: &Cursor<'_>, token: Token) -> Diagnostic {
    let position = cursor.position();
    let end = token
        .end
        .min(u32::try_from(input.len()).unwrap_or(u32::MAX));
    let bytes = input.as_bytes();
    let mut junk_end = position;
    while junk_end < end
        && bytes
            .get(usize::try_from(junk_end).unwrap_or(usize::MAX))
            .copied()
            != Some(b',')
    {
        junk_end = junk_end.saturating_add(1);
    }
    let text = input
        .get(usize::try_from(position).unwrap_or(0)..usize::try_from(junk_end).unwrap_or(0))
        .unwrap_or("");
    e006(input, nonempty(input, position, junk_end), text)
}

fn dom_or_trailing_error(
    input: &str,
    cursor: &Cursor<'_>,
    token: Token,
    field: SpringField,
) -> Diagnostic {
    let position = cursor.position();
    let span = nonempty(input, position, position.saturating_add(1));
    if field == SpringField::Dom {
        match cursor.peek() {
            Some(b'W' | b'L') => return e044(input, span),
            Some(b'w' | b'l') => return e015_lowercase(input, span),
            _ => {}
        }
    }
    trailing_error(input, cursor, token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;
    use crate::occur::{EvalCtx, next};
    use crate::tz::ZoneSpec;
    use jiff::Timestamp;

    fn options() -> ParseOptions {
        ParseOptions {
            dialect: Dialect::Spring,
            runtime: Some(Runtime::Spring),
            zone: None,
            limits: Limits::default(),
        }
    }

    fn parse_ok(input: &str) -> Schedule {
        parse_spring(input, &options()).expect("spring expression parses")
    }

    fn parse_err(input: &str) -> Diagnostic {
        parse_spring(input, &options())
            .expect_err("spring expression must be refused")
            .0
            .into_iter()
            .next()
            .expect("one diagnostic")
    }

    fn calendar(schedule: &Schedule) -> &CalendarSpec {
        match &schedule.trigger {
            Trigger::Calendar(calendar) => calendar,
            other => panic!("expected a calendar trigger, got {other:?}"),
        }
    }

    fn bits7(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            bits.insert(*value).expect("weekday fits");
        }
        bits
    }

    fn dow_bits(schedule: &Schedule) -> Bits7 {
        let mut bits = Bits7::empty();
        for item in &calendar(schedule).day.dow {
            if let DowItem::Days(set) = item {
                bits = bits.union(*set);
            }
        }
        bits
    }

    fn next_instants(input: &str, now: &str, count: usize) -> Vec<String> {
        next_in_zone(input, None, now, count)
    }

    fn next_in_zone(input: &str, zone: Option<ZoneSpec>, now: &str, count: usize) -> Vec<String> {
        let schedule = parse_spring(input, &ParseOptions { zone, ..options() })
            .expect("spring expression parses");
        let ctx = EvalCtx::for_schedule(&schedule, None, None, Limits::default()).expect("ctx");
        let mut cursor = now.parse::<Timestamp>().expect("now parses");
        let mut out = Vec::new();
        for _ in 0..count {
            let Some(occurrence) = next(&schedule, cursor, &ctx).expect("next succeeds") else {
                break;
            };
            out.push(occurrence.instant.to_string());
            cursor = occurrence.instant;
        }
        out
    }

    /// EC-SP-001 / T-05-080: Spring `31W` skips a month whose 31st is a Sunday.
    #[test]
    fn t_05_080_spring_31w_skips_a_sunday_month_end() {
        let schedule = parse_ok("0 0 0 31W * *");
        assert_eq!(calendar(&schedule).day.combine, DayCombine::And);
        assert_eq!(
            calendar(&schedule).day.dom,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(31))]
        );
        assert_eq!(
            next_instants("0 0 0 31W * *", "2026-05-01T00:00:00Z", 3),
            vec![
                "2026-07-31T00:00:00Z",
                "2026-08-31T00:00:00Z",
                "2026-10-30T00:00:00Z"
            ]
        );
    }

    /// EC-SP-006 / T-05-081: Spring DOW `*/2` is MON, WED, FRI, SUN.
    #[test]
    fn t_05_081_spring_dow_star_step_two_is_mon_wed_fri_sun() {
        let schedule = parse_ok("0 0 0 * * */2");
        assert_eq!(dow_bits(&schedule), bits7(&[1, 3, 5, 7]));
        assert_eq!(
            next_instants("0 0 0 * * */2", "2026-12-18T18:00:00Z", 4),
            vec![
                "2026-12-20T00:00:00Z",
                "2026-12-21T00:00:00Z",
                "2026-12-23T00:00:00Z",
                "2026-12-25T00:00:00Z"
            ]
        );
    }

    /// Spring weekdays are 0-7 with 0 and 7 Sunday; names are MON=1..SUN=7.
    #[test]
    fn t_05_082_spring_weekday_numbers_and_names() {
        assert_eq!(dow_bits(&parse_ok("0 0 0 * * 0")), bits7(&[7]));
        assert_eq!(dow_bits(&parse_ok("0 0 0 * * 7")), bits7(&[7]));
        assert_eq!(
            dow_bits(&parse_ok("0 0 0 * * 1-5")),
            bits7(&[1, 2, 3, 4, 5])
        );
        assert_eq!(
            dow_bits(&parse_ok("0 0 0 * * 2-6")),
            bits7(&[2, 3, 4, 5, 6])
        );
        assert_eq!(
            dow_bits(&parse_ok("0 0 0 * * SUN-FRI")),
            bits7(&[1, 2, 3, 4, 5, 7])
        );
        assert_eq!(dow_bits(&parse_ok("0 0 0 * * 7-1")), bits7(&[1, 7]));
        assert_eq!(dow_bits(&parse_ok("0 0 0 * * 0/2")), bits7(&[2, 4, 6, 7]));
        assert!(
            calendar(&parse_ok("0 0 0 * * 5L"))
                .day
                .dow
                .contains(&DowItem::Last(Weekday::Fri))
        );
    }

    /// Spring ANDs the day fields: `13 * FRI` is Friday the 13th.
    #[test]
    fn t_05_083_spring_dom_and_dow_are_anded() {
        let schedule = parse_ok("0 0 0 13 * FRI");
        assert_eq!(calendar(&schedule).day.combine, DayCombine::And);
        let mut thirteen = Bits31::empty();
        thirteen.insert(13).expect("13 fits");
        assert_eq!(calendar(&schedule).day.dom, vec![DomItem::Days(thirteen)]);
        assert_eq!(
            next_instants("0 0 0 13 * FRI", "2026-12-18T18:00:00Z", 1),
            vec!["2027-08-13T00:00:00Z"]
        );
    }

    /// The seven macros expand case-insensitively to the documented expressions.
    #[test]
    fn t_05_084_spring_macros_expand_case_insensitively() {
        for (macro_text, expanded) in [
            ("@yearly", "0 0 0 1 1 *"),
            ("@annually", "0 0 0 1 1 *"),
            ("@monthly", "0 0 0 1 * *"),
            ("@weekly", "0 0 0 * * 0"),
            ("@daily", "0 0 0 * * *"),
            ("@midnight", "0 0 0 * * *"),
            ("@hourly", "0 0 * * * *"),
        ] {
            let upper = macro_text.to_ascii_uppercase();
            for text in [macro_text, upper.as_str()] {
                let schedule = parse_ok(text);
                assert_eq!(
                    schedule.canonical(),
                    parse_ok(expanded).canonical(),
                    "{text}"
                );
            }
        }
        assert_eq!(parse_ok("@daily").flags.macro_name, Some("@daily"));
    }

    /// Spring's tokenizer separates on spaces only: an embedded TAB changes the count.
    #[test]
    fn t_05_085_spring_tab_is_not_a_separator() {
        assert_eq!(
            parse_err("0 0\t0 * * *").code,
            ErrorCode::WrongFieldCount.into()
        );
        assert_eq!(
            parse_err("0\t0 0 * * *").code,
            ErrorCode::WrongFieldCount.into()
        );
        assert_eq!(parse_ok("0 0 0 * * *\t").source, "0 0 0 * * *\t");
        assert_eq!(parse_ok("  0 0 0 * * *  ").source, "  0 0 0 * * *  ");
    }

    /// Spring refuses DOW `L` alone although its docs describe it.
    #[test]
    fn t_05_086_spring_dow_l_alone_is_e044() {
        assert_eq!(
            parse_err("0 0 0 * * L").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    /// Spring ranges do not wrap: `5-1` and `22-2` are E011.
    #[test]
    fn t_05_087_spring_reverse_range_is_e011() {
        assert_eq!(
            parse_err("0 0 0 * * 5-1").code,
            ErrorCode::RangeReversed.into()
        );
        assert_eq!(
            parse_err("0 0 22-2 * * *").code,
            ErrorCode::RangeReversed.into()
        );
    }

    /// Spring allows a step larger than the span; it fires on the first value only.
    #[test]
    fn t_05_088_spring_step_above_span_is_allowed() {
        let minute = parse_ok("0 */60 * * * *");
        assert_eq!(
            calendar(&minute).minutes.iter().collect::<Vec<_>>(),
            vec![0]
        );
        let month = parse_ok("0 0 0 1 */13 *");
        assert_eq!(calendar(&month).months.iter().collect::<Vec<_>>(), vec![1]);
        assert_eq!(dow_bits(&parse_ok("0 0 0 * * */13")), bits7(&[1]));
    }

    /// Spring `L-n` has no upstream bound; Chronotary caps it at 30 and refuses L-0.
    #[test]
    fn t_05_089_spring_l_minus_is_capped_at_thirty() {
        let schedule = parse_ok("0 0 0 L-30 * *");
        assert_eq!(
            calendar(&schedule).day.dom,
            vec![DomItem::Last { offset: 30 }]
        );
        assert_eq!(
            parse_err("0 0 0 L-31 * *").code,
            ErrorCode::LastOffsetOutOfRange.into()
        );
        assert_eq!(
            parse_err("0 0 0 L-0 * *").code,
            ErrorCode::LastOffsetOutOfRange.into()
        );
    }

    /// Spring refuses `L-nW` (E044).
    #[test]
    fn t_05_090_spring_l_minus_w_is_e044() {
        assert_eq!(
            parse_err("0 0 0 L-3W * *").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    /// Spring accepts `d#n` with n > 5 but never fires it; Chronotary refuses with E029.
    #[test]
    fn t_05_091_spring_nth_above_five_is_e029_with_note() {
        let error = parse_err("0 0 0 * * 6#6");
        assert_eq!(error.code, ErrorCode::NthOutOfRange.into());
        assert!(
            error
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("never fires"))
        );
    }

    /// Spring does not upper-case day-of-month: `l`/`w` are E015, but DOW `5l` is accepted.
    #[test]
    fn t_05_092_spring_dom_lowercase_is_refused() {
        assert_eq!(parse_err("0 0 0 l * *").code, ErrorCode::BadName.into());
        assert_eq!(parse_err("0 0 0 5w * *").code, ErrorCode::BadName.into());
        let schedule = parse_ok("0 0 0 * * 5l");
        assert!(
            calendar(&schedule)
                .day
                .dow
                .contains(&DowItem::Last(Weekday::Fri))
        );
    }

    /// `?` in both day fields is legal in Spring and means `*` (every day).
    #[test]
    fn t_05_093_spring_question_means_star_in_both_day_fields() {
        let schedule = parse_ok("0 0 0 ? * ?");
        assert_eq!(calendar(&schedule).day.combine, DayCombine::And);
        assert_eq!(
            calendar(&schedule).day.dom,
            vec![DomItem::Days(Bits31::full())]
        );
        assert_eq!(
            calendar(&schedule).day.dow,
            vec![DowItem::Days(Bits7::full())]
        );
        assert_eq!(
            next_instants("0 0 0 ? * ?", "2026-12-18T18:00:00Z", 1),
            vec!["2026-12-19T00:00:00Z"]
        );
    }

    /// Spring has no year field: a seventh field is E005.
    #[test]
    fn t_05_094_spring_year_field_is_e005() {
        assert_eq!(
            parse_err("0 0 0 1 1 * 2027").code,
            ErrorCode::WrongFieldCount.into()
        );
        assert_eq!(
            parse_err("0 0 0 * *").code,
            ErrorCode::WrongFieldCount.into()
        );
    }

    /// Step zero is E012 in every Spring field.
    #[test]
    fn t_05_095_spring_step_zero_is_e012() {
        assert_eq!(parse_err("0 0 0 * * */0").code, ErrorCode::StepZero.into());
        assert_eq!(parse_err("0 0 0 * * 1/0").code, ErrorCode::StepZero.into());
        assert_eq!(parse_err("0 0 0 1/0 * *").code, ErrorCode::StepZero.into());
    }

    /// Spring allows Quartz items in lists: `1W,15,LW`, `THU#1,THU#3`, `5L,MON`.
    #[test]
    fn t_05_096_spring_special_items_in_lists() {
        let dom = parse_ok("0 0 0 1W,15,LW * *");
        assert!(
            calendar(&dom)
                .day
                .dom
                .contains(&DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(1)))
        );
        assert!(
            calendar(&dom)
                .day
                .dom
                .contains(&DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0)))
        );
        let dow = parse_ok("0 0 0 * * THU#1,THU#3,THU#5");
        assert!(
            calendar(&dow)
                .day
                .dow
                .contains(&DowItem::Nth(Weekday::Thu, 1))
        );
        let mixed = parse_ok("0 0 0 * * 5L,MON");
        assert!(
            calendar(&mixed)
                .day
                .dow
                .contains(&DowItem::Last(Weekday::Fri))
        );
        assert!(
            calendar(&mixed)
                .day
                .dow
                .contains(&DowItem::Days(bits7(&[1])))
        );
    }

    /// DOW names are exactly three letters; `MONDAY` is E015 and `THUL` is accepted.
    #[test]
    fn t_05_097_spring_dow_names_are_three_letters() {
        assert_eq!(
            parse_err("0 0 0 * * MONDAY").code,
            ErrorCode::BadName.into()
        );
        let schedule = parse_ok("0 0 0 * * THUL");
        assert!(
            calendar(&schedule)
                .day
                .dow
                .contains(&DowItem::Last(Weekday::Thu))
        );
        assert_eq!(
            dow_bits(&parse_ok("0 0 0 * * MON-SUN")),
            bits7(&[1, 2, 3, 4, 5, 6, 7])
        );
    }

    /// Spring `nW` has no month-end guard; `LW` still backs up within the month.
    #[test]
    fn t_05_098_spring_w_semantics() {
        let first = parse_ok("0 0 0 1W * *");
        assert_eq!(
            calendar(&first).day.dom,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(1))]
        );
        assert_eq!(
            next_instants("0 0 0 1W * *", "2022-01-01T00:00:00Z", 1),
            vec!["2022-01-03T00:00:00Z"]
        );
        let last = parse_ok("0 0 0 LW * *");
        assert_eq!(
            calendar(&last).day.dom,
            vec![DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0))]
        );
        assert_eq!(
            next_instants("0 0 0 LW * *", "2027-02-01T00:00:00Z", 1),
            vec!["2027-02-26T00:00:00Z"]
        );
    }

    /// `0/2` in DOW is {0,2,4,6} = SUN, TUE, THU, SAT before 0 moves to 7.
    #[test]
    fn t_05_099_spring_dow_zero_step_two() {
        let schedule = parse_ok("0 0 0 * * 0/2");
        assert_eq!(dow_bits(&schedule), bits7(&[2, 4, 6, 7]));
        assert_eq!(
            next_instants("0 0 0 * * 0/2", "2026-12-18T18:00:00Z", 4),
            vec![
                "2026-12-19T00:00:00Z",
                "2026-12-20T00:00:00Z",
                "2026-12-22T00:00:00Z",
                "2026-12-24T00:00:00Z"
            ]
        );
    }

    /// Unknown macros and a leading slash are refused, not silently accepted.
    #[test]
    fn t_05_100_spring_bad_macro_and_leading_slash() {
        assert_eq!(parse_err("@nope").code, ErrorCode::UnknownMacro.into());
        assert_eq!(
            parse_err("0 0 0 * * /2").code,
            ErrorCode::TrailingGarbage.into()
        );
        assert_eq!(
            parse_err("0 0 0 ?,5 * *").code,
            ErrorCode::TrailingGarbage.into()
        );
    }

    /// A Spring schedule renders back to Spring text and re-parses to the same IR.
    #[test]
    fn t_05_101_spring_renders_and_round_trips() {
        for expr in [
            "0 0 9 1-7 * MON",
            "0 0 0 31W * *",
            "0 0 0 * * 5L,MON",
            "0 0 0 * * THU#1,THU#3",
            "@daily",
        ] {
            let schedule = parse_ok(expr);
            let text = crate::to_dialect_text(&schedule, Dialect::Spring).expect("renders");
            let reparsed = parse_ok(&text);
            assert_eq!(
                schedule.canonical(),
                reparsed.canonical(),
                "{expr} -> {text}"
            );
        }
    }

    /// Spring's gap row skips a nonexistent wall time (R-03 D-SP-03).
    #[test]
    fn t_05_102_spring_gap_is_skipped() {
        assert_eq!(
            next_in_zone(
                "0 10 2 * * *",
                Some(ZoneSpec::Iana("Europe/Amsterdam".to_owned())),
                "2013-03-31T00:09:00Z",
                1
            ),
            vec!["2013-04-01T00:10:00Z"]
        );
    }

    /// Spring accepts `5l` in DOW but refuses lower-case `w` in DOM; `31W` is uppercase.
    #[test]
    fn t_05_103_spring_case_rules() {
        assert_eq!(parse_err("0 0 0 31w * *").code, ErrorCode::BadName.into());
        assert_eq!(
            parse_err("0 0 0 L-3w * *").code,
            ErrorCode::SpecialPosition.into()
        );
        assert_eq!(parse_err("0 0 0 lw * *").code, ErrorCode::BadName.into());
    }
}
