//! Vixie/cronie parser: field splitter, checked field grammar and macros.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::field::{DOM, DOW, DOW_POSIX, FieldKind, HOUR, MINUTE, MONTH, STEP};
use crate::hint::{colon_time_fix, damerau_levenshtein, dialect_guess, lookalike_digit_fix};
use crate::ir::{
    Bits7, Bits12, Bits24, Bits31, Bits60, CalendarSpec, DayCombine, DayRule, DomItem, DowItem,
    DstClass, FieldOrigin, LintId, ParseNote, Schedule, SyntaxFlags, Trigger, YearSpec,
};
use crate::span::Span;

/// Number shape for vixie fields.
const VIXIE_NUM: NumberForm = NumberForm {
    allow_plus: false,
    max_digits: 10,
};

const DOM_STAR: u8 = 1;
const DOW_STAR: u8 = 2;
const HR_STAR: u8 = 4;
const MIN_STAR: u8 = 8;

type Flags = u8;

struct MacroRow {
    name: &'static str,
    expansion: &'static str,
    cronie: Flags,
    debian: Flags,
    vixie4: Flags,
    class: DstClass,
}

const MACROS: &[MacroRow] = &[
    MacroRow {
        name: "@yearly",
        expansion: "0 0 1 1 *",
        cronie: DOW_STAR,
        debian: DOW_STAR,
        vixie4: DOW_STAR,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@annually",
        expansion: "0 0 1 1 *",
        cronie: DOW_STAR,
        debian: DOW_STAR,
        vixie4: DOW_STAR,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@monthly",
        expansion: "0 0 1 * *",
        cronie: DOW_STAR,
        debian: DOW_STAR,
        vixie4: DOW_STAR,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@weekly",
        expansion: "0 0 * * 0",
        cronie: DOM_STAR,
        debian: DOM_STAR,
        vixie4: DOW_STAR,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@daily",
        expansion: "0 0 * * *",
        cronie: DOM_STAR | DOW_STAR,
        debian: 0,
        vixie4: 0,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@midnight",
        expansion: "0 0 * * *",
        cronie: DOM_STAR | DOW_STAR,
        debian: 0,
        vixie4: 0,
        class: DstClass::Fixed,
    },
    MacroRow {
        name: "@hourly",
        expansion: "0 * * * *",
        cronie: HR_STAR | DOM_STAR | DOW_STAR,
        debian: HR_STAR,
        vixie4: HR_STAR,
        class: DstClass::Wildcard,
    },
];

#[derive(Clone, Copy)]
struct Field {
    start: u32,
    end: u32,
}

struct Five {
    minute: Field,
    hour: Field,
    dom: Field,
    month: Field,
    dow: Field,
}

enum Fields<'a> {
    Macro(&'a str),
    Five(Five),
}

struct ParsedField {
    values: Vec<u8>,
    origin: FieldOrigin,
    notes: Vec<ParseNote>,
    nondeterministic: bool,
    dom_last: bool,
}

struct ItemResult {
    values: Vec<u8>,
    step_gt1: bool,
    notes: Vec<ParseNote>,
    nondeterministic: bool,
}

#[derive(Clone, Copy)]
struct ItemRange {
    start: u32,
    lo: u32,
    hi: u32,
    step: u32,
}

#[derive(Clone, Copy)]
enum TailMode {
    StarOnly,
    Numeric,
}

pub(crate) fn whole_span(input: &str) -> Span {
    Span {
        start: 0,
        end: u32::try_from(input.len()).unwrap_or(u32::MAX),
    }
}

pub(crate) fn empty_origin(text: Span) -> FieldOrigin {
    FieldOrigin {
        first_char_star: false,
        is_exact_star_or_q: false,
        had_step_gt1: false,
        robfig_star_bit: false,
        text,
    }
}

fn field_span(field: Field) -> Span {
    Span {
        start: field.start,
        end: field.end,
    }
}

/// Parse a vixie/cronie expression into the shared IR.
pub(crate) fn parse_vixie(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let runtime = opts.runtime.unwrap_or(Runtime::Cronie);
    match split_fields(input)? {
        Fields::Macro(text) => parse_macro(text, input, opts, runtime),
        Fields::Five(fields) => {
            let (calendar, flags) = parse_five(input, &fields, runtime)?;
            let schedule = Schedule {
                dialect: Dialect::Vixie,
                runtime,
                trigger: Trigger::Calendar(calendar),
                flags,
                zone: opts.zone.clone(),
                source: input.to_string(),
                warnings: Vec::new(),
            };
            schedule.validate()?;
            Ok(schedule)
        }
    }
}

/// Parse a strict POSIX five-field crontab expression into the shared IR.
pub(crate) fn parse_posix(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    match split_fields(input)? {
        Fields::Macro(_) => Err(Diagnostics::one(not_in_dialect(input, whole_span(input)))),
        Fields::Five(fields) => {
            let (calendar, flags) = parse_five(input, &fields, Runtime::Posix)?;
            let schedule = Schedule {
                dialect: Dialect::Posix,
                runtime: Runtime::Posix,
                trigger: Trigger::Calendar(calendar),
                flags,
                zone: opts.zone.clone(),
                source: input.to_string(),
                warnings: Vec::new(),
            };
            schedule.validate()?;
            Ok(schedule)
        }
    }
}

fn split_fields(input: &str) -> Result<Fields<'_>, Diagnostics> {
    let bytes = input.as_bytes();
    let start = bytes
        .iter()
        .position(|byte| *byte != b' ' && *byte != b'\t')
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| *byte != b' ' && *byte != b'\t')
        .map_or(start, |index| index.saturating_add(1));
    let trimmed = input.get(start..end).unwrap_or("");
    if trimmed.as_bytes().first() == Some(&b'@') {
        return Ok(Fields::Macro(trimmed));
    }
    let mut fields = Vec::new();
    let mut index = start;
    while index < end {
        while index < end && matches!(bytes.get(index).copied(), Some(b' ' | b'\t')) {
            index = index.saturating_add(1);
        }
        if index >= end {
            break;
        }
        let field_start = index;
        while index < end && !matches!(bytes.get(index).copied(), Some(b' ' | b'\t')) {
            index = index.saturating_add(1);
        }
        fields.push(Field {
            start: u32::try_from(field_start).unwrap_or(u32::MAX),
            end: u32::try_from(index).unwrap_or(u32::MAX),
        });
    }
    if fields.len() != 5 {
        let hint = match fields.len() {
            4 => Some("missing day-of-week?"),
            6 => Some("seconds or Quartz?"),
            7 => Some("Quartz with year?"),
            _ => None,
        };
        let mut diagnostic = Diagnostic::new(ErrorCode::WrongFieldCount)
            .span(whole_span(input))
            .arg("n", "5")
            .arg("found", fields.len().to_string())
            .echo(input);
        if let Some(hint) = hint {
            diagnostic = diagnostic.hint(hint);
        }
        return Err(Diagnostics::one(diagnostic));
    }
    let [minute, hour, dom, month, dow] = fields.as_slice() else {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::WrongFieldCount).span(whole_span(input)),
        ));
    };
    Ok(Fields::Five(Five {
        minute: *minute,
        hour: *hour,
        dom: *dom,
        month: *month,
        dow: *dow,
    }))
}

fn parse_five(
    input: &str,
    fields: &Five,
    runtime: Runtime,
) -> Result<(CalendarSpec, SyntaxFlags), Diagnostics> {
    let minute = parse_field(input, fields.minute, &MINUTE, runtime)?;
    let hour = parse_field(input, fields.hour, &HOUR, runtime)?;
    let dom = parse_field(input, fields.dom, &DOM, runtime)?;
    let month = parse_field(input, fields.month, &MONTH, runtime)?;
    let dow_kind = if runtime == Runtime::Posix {
        &DOW_POSIX
    } else {
        &DOW
    };
    let dow = parse_field(input, fields.dow, dow_kind, runtime)?;
    let combine = if dom.origin.first_char_star || dow.origin.first_char_star {
        DayCombine::And
    } else {
        DayCombine::Or
    };
    let dom_items = if dom.dom_last {
        vec![DomItem::Last { offset: 0 }]
    } else {
        vec![DomItem::Days(bits31(&dom.values)?)]
    };
    let day = DayRule {
        combine,
        dom: dom_items,
        dow: vec![DowItem::Days(bits7(&dow.values)?)],
    };
    let calendar = CalendarSpec {
        seconds: bits60(&[0])?,
        minutes: bits60(&minute.values)?,
        hours: bits24(&hour.values)?,
        day,
        months: bits12(&month.values)?,
        years: YearSpec::Any,
        nondeterministic: minute.nondeterministic
            || hour.nondeterministic
            || dom.nondeterministic
            || month.nondeterministic
            || dow.nondeterministic,
    };
    let mut notes = Vec::new();
    notes.extend(minute.notes);
    notes.extend(hour.notes);
    notes.extend(dom.notes);
    notes.extend(month.notes);
    notes.extend(dow.notes);
    let flags = SyntaxFlags {
        sec: empty_origin(Span { start: 0, end: 0 }),
        min: minute.origin,
        hour: hour.origin,
        dom: dom.origin,
        month: month.origin,
        dow: dow.origin,
        macro_name: None,
        tz_prefix: false,
        notes,
    };
    Ok((calendar, flags))
}

pub(crate) fn bits60(values: &[u8]) -> Result<Bits60, Diagnostic> {
    let mut bits = Bits60::empty();
    for value in values {
        bits.insert(*value)?;
    }
    Ok(bits)
}

pub(crate) fn bits24(values: &[u8]) -> Result<Bits24, Diagnostic> {
    let mut bits = Bits24::empty();
    for value in values {
        bits.insert(*value)?;
    }
    Ok(bits)
}

pub(crate) fn bits31(values: &[u8]) -> Result<Bits31, Diagnostic> {
    let mut bits = Bits31::empty();
    for value in values {
        bits.insert(*value)?;
    }
    Ok(bits)
}

pub(crate) fn bits12(values: &[u8]) -> Result<Bits12, Diagnostic> {
    let mut bits = Bits12::empty();
    for value in values {
        bits.insert(*value)?;
    }
    Ok(bits)
}

pub(crate) fn bits7(values: &[u8]) -> Result<Bits7, Diagnostic> {
    let mut bits = Bits7::empty();
    for value in values {
        bits.insert(*value)?;
    }
    Ok(bits)
}

fn parse_field(
    input: &str,
    field: Field,
    kind: &FieldKind,
    runtime: Runtime,
) -> Result<ParsedField, Diagnostic> {
    let text = input
        .get(usize::try_from(field.start).unwrap_or(0)..usize::try_from(field.end).unwrap_or(0))
        .unwrap_or("");
    let first_char_star = text.as_bytes().first() == Some(&b'*');
    let is_exact_star_or_q = text == "*" || text == "?";
    if runtime == Runtime::Posix {
        validate_posix_field(input, field, kind)?;
    }
    // CIT-VIXIE-01: vixie4 accepts `$` only as the whole DOM field and sets
    // DOM_LAST without DOM_STAR, so the OR rule still applies to a restricted DOW.
    if kind.name == "day-of-month" && runtime == Runtime::Vixie4 && text == "$" {
        return Ok(dom_last_field(field));
    }
    let mut cursor = Cursor::new(input, field.start);
    let mut values = Vec::new();
    let mut notes = Vec::new();
    let mut had_step_gt1 = false;
    let mut nondeterministic = false;
    let mut first_item = true;
    loop {
        let item_start = cursor.position();
        if !first_item && matches!(cursor.peek(), None | Some(b',' | b' ' | b'\t')) {
            return Err(empty_item(input, &cursor, item_start));
        }
        let item = parse_item(input, &mut cursor, kind, runtime)?;
        values.extend(item.values);
        notes.extend(item.notes);
        had_step_gt1 |= item.step_gt1;
        nondeterministic |= item.nondeterministic;
        match cursor.peek() {
            Some(b',') => {
                cursor.eat(b',');
                first_item = false;
            }
            None | Some(b' ' | b'\t') => break,
            _ => return Err(unexpected(input, &cursor, kind, item_start)),
        }
    }
    if kind.name == "day-of-week" {
        for value in &mut values {
            if *value == 0 {
                *value = 7;
            }
        }
    }
    Ok(ParsedField {
        values,
        origin: FieldOrigin {
            first_char_star,
            is_exact_star_or_q,
            had_step_gt1,
            robfig_star_bit: false,
            text: field_span(field),
        },
        notes,
        nondeterministic,
        dom_last: false,
    })
}

fn dom_last_field(field: Field) -> ParsedField {
    ParsedField {
        values: Vec::new(),
        origin: FieldOrigin {
            first_char_star: false,
            is_exact_star_or_q: false,
            had_step_gt1: false,
            robfig_star_bit: false,
            text: field_span(field),
        },
        notes: Vec::new(),
        nondeterministic: false,
        dom_last: true,
    }
}

fn validate_posix_field(input: &str, field: Field, kind: &FieldKind) -> Result<(), Diagnostic> {
    let bytes = input.as_bytes();
    let end = usize::try_from(field.end).unwrap_or(bytes.len());
    let mut index = usize::try_from(field.start).unwrap_or(end).min(end);
    let is_dow = kind.name == "day-of-week";
    while index < end {
        let Some(byte) = bytes.get(index).copied() else {
            break;
        };
        match byte {
            b'/' | b'~' => {
                let span = Span {
                    start: u32::try_from(index).unwrap_or(u32::MAX),
                    end: u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
                };
                return Err(not_in_dialect(input, span));
            }
            byte if byte.is_ascii_alphabetic() => {
                let mut run_end = index.saturating_add(1);
                while matches!(bytes.get(run_end), Some(next) if next.is_ascii_alphabetic()) {
                    run_end = run_end.saturating_add(1);
                }
                if matches!(byte, b'L' | b'W' | b'H') {
                    index = run_end;
                    continue;
                }
                let span = Span {
                    start: u32::try_from(index).unwrap_or(u32::MAX),
                    end: u32::try_from(run_end).unwrap_or(u32::MAX),
                };
                return Err(not_in_dialect(input, span));
            }
            byte if is_dow && byte.is_ascii_digit() => {
                let mut cursor = Cursor::new(input, u32::try_from(index).unwrap_or(u32::MAX));
                if let Ok((7, span)) = cursor.read_number(&STEP, VIXIE_NUM) {
                    return Err(not_in_dialect(input, span));
                }
                index = usize::try_from(cursor.position()).unwrap_or(end).min(end);
            }
            _ => index = index.saturating_add(1),
        }
    }
    Ok(())
}

fn parse_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
) -> Result<ItemResult, Diagnostic> {
    let start = cursor.position();
    match cursor.peek() {
        Some(b'*') => parse_star_item(input, cursor, kind, runtime, start),
        Some(b'W') if starts_name_candidate(input, cursor, kind) => {
            parse_range_item(input, cursor, kind, runtime, start)
        }
        Some(b'?' | b'#' | b'L' | b'W') => Err(foreign_quartz(input, cursor, start)),
        Some(b'H') => Err(e040(input, cursor, start)),
        Some(b'$') => Err(e024(input, cursor, start)),
        Some(b'~') if runtime == Runtime::Cronie => {
            cursor.eat(b'~');
            finish_random(input, cursor, kind, runtime, start, kind.lo)
        }
        Some(b'-' | b'~') => Err(e014(input, cursor, start)),
        Some(b',') | None => Err(empty_item(input, cursor, start)),
        Some(byte) if byte.is_ascii_digit() || byte.is_ascii_alphabetic() => {
            parse_range_item(input, cursor, kind, runtime, start)
        }
        Some(_) => Err(e014(input, cursor, start)),
    }
}

/// Whether a three-or-more-letter name token starts at the cursor.
///
/// WED begins with W, so the name path must run before the single-letter Quartz
/// W check; otherwise a valid uppercase weekday is refused (EC-VIX-014). A bare
/// W or W5 still takes the Quartz-token path.
fn starts_name_candidate(input: &str, cursor: &Cursor<'_>, kind: &FieldKind) -> bool {
    if kind.names.is_empty() {
        return false;
    }
    let start = usize::try_from(cursor.position()).unwrap_or(usize::MAX);
    let bytes = input.as_bytes();
    (0..3).all(|offset| {
        bytes
            .get(start.saturating_add(offset))
            .is_some_and(u8::is_ascii_alphabetic)
    })
}

fn parse_star_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    start: u32,
) -> Result<ItemResult, Diagnostic> {
    cursor.eat(b'*');
    let step_present = cursor.eat(b'/');
    let step = if step_present {
        parse_step(input, cursor)?
    } else {
        1
    };
    if cursor.peek() == Some(b'/') {
        return Err(e014(input, cursor, start));
    }
    let mode = if step_present {
        TailMode::Numeric
    } else {
        TailMode::StarOnly
    };
    let junk = tail_junk(input, cursor, kind, runtime, start, mode)?;
    let mut result = emit_item(
        input,
        cursor,
        kind,
        runtime,
        ItemRange {
            start,
            lo: kind.lo,
            hi: kind.hi,
            step,
        },
    )?;
    if let Some(note) = junk {
        result.notes.push(note);
    }
    Ok(result)
}

/// Debian skips the rest of a token after a valid item and records CP014.
/// `Numeric` mirrors the alphanumeric token reader: trailing letters attached
/// to a number are still an error, while punctuation junk is ignored.
fn tail_junk(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    start: u32,
    mode: TailMode,
) -> Result<Option<ParseNote>, Diagnostic> {
    match cursor.peek() {
        None | Some(b',' | b' ' | b'\t') => Ok(None),
        Some(b'/') if matches!(mode, TailMode::Numeric) => Err(e014(input, cursor, start)),
        Some(byte) if runtime == Runtime::Debian => {
            let allowed = match mode {
                TailMode::StarOnly => true,
                TailMode::Numeric => !byte.is_ascii_alphanumeric() && byte != b'-',
            };
            if !allowed {
                return Err(unexpected(input, cursor, kind, start));
            }
            let junk_start = cursor.position();
            loop {
                match cursor.peek() {
                    None | Some(b' ' | b'\t') => break,
                    Some(byte) => {
                        cursor.eat(byte);
                    }
                }
            }
            let span = cursor.span_from(junk_start);
            let text = input
                .get(
                    usize::try_from(span.start).unwrap_or(0)
                        ..usize::try_from(span.end).unwrap_or(0),
                )
                .unwrap_or("");
            Ok(Some(ParseNote {
                lint: LintId::CP014,
                span,
                fact: format!("ignores trailing junk `{text}` after a valid item"),
            }))
        }
        _ => Err(unexpected(input, cursor, kind, start)),
    }
}

fn parse_range_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    start: u32,
) -> Result<ItemResult, Diagnostic> {
    let lo = parse_value(input, cursor, kind, start)?;
    let mut hi = lo;
    let mut has_range = false;
    if cursor.eat(b'-') {
        has_range = true;
        hi = parse_value(input, cursor, kind, start)?;
    }
    if !has_range && cursor.peek() == Some(b'~') {
        if runtime != Runtime::Cronie {
            return Err(e014(input, cursor, start));
        }
        cursor.eat(b'~');
        return finish_random(input, cursor, kind, runtime, start, lo);
    }
    if cursor.eat(b'/') {
        if !has_range {
            let step = parse_step(input, cursor)?;
            return Err(e013(input, cursor, start, kind, lo, step));
        }
        let step = parse_step(input, cursor)?;
        return finish_item(
            input,
            cursor,
            kind,
            runtime,
            ItemRange {
                start,
                lo,
                hi,
                step,
            },
        );
    }
    if has_range {
        return finish_range(input, cursor, kind, runtime, start, lo, hi);
    }
    let junk = match cursor.peek() {
        Some(b',' | b' ' | b'\t') | None => None,
        Some(b'?' | b'#' | b'L' | b'W') if runtime != Runtime::Debian => {
            return Err(foreign_quartz(input, cursor, start));
        }
        _ => tail_junk(input, cursor, kind, runtime, start, TailMode::Numeric)?,
    };
    let mut result = emit_item(
        input,
        cursor,
        kind,
        runtime,
        ItemRange {
            start,
            lo,
            hi: lo,
            step: 1,
        },
    )?;
    if let Some(note) = junk {
        result.notes.push(note);
    }
    Ok(result)
}

fn finish_range(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    start: u32,
    lo: u32,
    hi: u32,
) -> Result<ItemResult, Diagnostic> {
    match cursor.peek() {
        Some(b'-') => return Err(e014(input, cursor, start)),
        Some(b'?' | b'#' | b'L' | b'W') if runtime != Runtime::Debian => {
            return Err(foreign_quartz(input, cursor, start));
        }
        _ => {}
    }
    let junk = tail_junk(input, cursor, kind, runtime, start, TailMode::Numeric)?;
    let mut result = emit_item(
        input,
        cursor,
        kind,
        runtime,
        ItemRange {
            start,
            lo,
            hi,
            step: 1,
        },
    )?;
    if let Some(note) = junk {
        result.notes.push(note);
    }
    Ok(result)
}

fn finish_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    range: ItemRange,
) -> Result<ItemResult, Diagnostic> {
    match cursor.peek() {
        Some(b'/') => return Err(e014(input, cursor, range.start)),
        Some(b')' | b',' | b' ' | b'\t') | None => {
            return emit_item(input, cursor, kind, runtime, range);
        }
        _ => {}
    }
    let junk = tail_junk(input, cursor, kind, runtime, range.start, TailMode::Numeric)?;
    let mut result = emit_item(input, cursor, kind, runtime, range)?;
    if let Some(note) = junk {
        result.notes.push(note);
    }
    Ok(result)
}

fn parse_value(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    item_start: u32,
) -> Result<u32, Diagnostic> {
    match cursor.peek() {
        Some(byte) if byte.is_ascii_digit() => {
            let (value, _) = cursor.read_number(kind, VIXIE_NUM)?;
            Ok(value)
        }
        Some(byte) if byte.is_ascii_alphabetic() => match cursor.read_name(kind) {
            Ok(Some((value, _))) => Ok(u32::from(value)),
            Ok(None) => Err(e014(input, cursor, item_start)),
            Err(error) => Err(convert_name_error(input, cursor, kind, item_start, error)),
        },
        _ => Err(e014(input, cursor, item_start)),
    }
}

fn parse_step(input: &str, cursor: &mut Cursor<'_>) -> Result<u32, Diagnostic> {
    let start = cursor.position();
    match cursor.peek() {
        Some(byte) if byte.is_ascii_alphabetic() => Err(e016(input, start)),
        Some(byte) if byte.is_ascii_digit() => {
            let (step, _) = cursor.read_number(&STEP, VIXIE_NUM)?;
            if step == 0 {
                return Err(e012(input, cursor, start));
            }
            Ok(step)
        }
        Some(b'/') => Err(e014(input, cursor, start)),
        _ => Err(e006_step(input, cursor, start)),
    }
}

fn finish_random(
    input: &str,
    cursor: &mut Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    start: u32,
    lo: u32,
) -> Result<ItemResult, Diagnostic> {
    let hi = if matches!(cursor.peek(), Some(byte) if byte.is_ascii_digit()) {
        parse_value(input, cursor, kind, start)?
    } else {
        kind.hi
    };
    let mut result = emit_item(
        input,
        cursor,
        kind,
        runtime,
        ItemRange {
            start,
            lo,
            hi,
            step: 1,
        },
    )?;
    result.nondeterministic = true;
    Ok(result)
}

fn emit_item(
    input: &str,
    cursor: &Cursor<'_>,
    kind: &FieldKind,
    runtime: Runtime,
    range: ItemRange,
) -> Result<ItemResult, Diagnostic> {
    let ItemRange {
        start,
        lo,
        hi,
        step,
    } = range;
    let span = cursor.span_from(start);
    if lo < kind.lo || lo > kind.hi || hi > kind.hi {
        let value = if lo > kind.hi { lo } else { hi };
        return Err(Diagnostic::new(ErrorCode::OutOfRange)
            .span(span)
            .arg("field", kind.name)
            .arg("value", value.to_string())
            .arg("lo", kind.lo.to_string())
            .arg("hi", kind.hi.to_string())
            .echo(input));
    }
    let mut hi = hi;
    if lo > hi {
        if kind.name == "day-of-week" && hi == 0 && runtime == Runtime::Cronie {
            // CIT-CRONIE-01: cronie wraps DOW x-0 to x-7, so fri-sun is 5-7.
            hi = 7;
        } else if runtime == Runtime::Debian {
            // CIT-DEBIAN-02: Debian has no reversed-range check; the loop sets no bits.
            return Ok(ItemResult {
                values: Vec::new(),
                step_gt1: step > 1,
                notes: vec![ParseNote {
                    lint: LintId::CP014,
                    span,
                    fact: "reversed range is empty: this field matches no value".to_string(),
                }],
                nondeterministic: false,
            });
        } else {
            return Err(Diagnostic::new(ErrorCode::RangeReversed)
                .span(span)
                .echo(input));
        }
    }
    let (values, notes) = item_values(kind, runtime, lo, hi, step, span);
    Ok(ItemResult {
        values,
        step_gt1: step > 1,
        notes,
        nondeterministic: false,
    })
}

fn item_values(
    kind: &FieldKind,
    runtime: Runtime,
    lo: u32,
    hi: u32,
    step: u32,
    span: Span,
) -> (Vec<u8>, Vec<ParseNote>) {
    let mut values = Vec::new();
    let mut notes = Vec::new();
    if runtime == Runtime::Vixie4 && step > 1 && step > hi.saturating_sub(kind.lo) {
        // CIT-VIXIE-01: vixie4 set_range fills start..stop when the step exceeds stop-low.
        for value in lo..=hi {
            values.extend(u8::try_from(value).ok());
        }
        return (values, notes);
    }
    if runtime != Runtime::Vixie4 && step > 1 && step > hi.saturating_sub(lo) {
        // CIT-CRONIE-01 / CIT-DEBIAN-02: cronie and Debian warn and set only the low value.
        values.extend(u8::try_from(lo).ok());
        notes.push(ParseNote {
            lint: LintId::CP014,
            span,
            fact: format!("step larger than range: only {lo} is set"),
        });
        return (values, notes);
    }
    let mut value = lo;
    loop {
        values.extend(u8::try_from(value).ok());
        let Some(next) = value.checked_add(step) else {
            break;
        };
        if next > hi {
            break;
        }
        value = next;
    }
    (values, notes)
}

pub(crate) fn item_token(input: &str, start: u32) -> &str {
    let bytes = input.as_bytes();
    let mut end = usize::try_from(start).unwrap_or(bytes.len());
    while let Some(byte) = bytes.get(end).copied() {
        if byte == b',' || byte == b' ' || byte == b'\t' {
            break;
        }
        end = end.saturating_add(1);
    }
    input
        .get(usize::try_from(start).unwrap_or(0)..end)
        .unwrap_or("")
}

pub(crate) fn unexpected(
    input: &str,
    cursor: &Cursor<'_>,
    kind: &FieldKind,
    start: u32,
) -> Diagnostic {
    let token = item_token(input, start);
    let hint = colon_time_fix(token).or_else(|| lookalike_digit_fix(token, kind.lo, kind.hi));
    let mut diagnostic = Diagnostic::new(ErrorCode::TrailingGarbage)
        .span(cursor.span_from(start))
        .arg("text", token)
        .echo(input);
    if let Some(hint) = hint {
        diagnostic = diagnostic.hint(hint);
    }
    diagnostic
}

fn convert_name_error(
    input: &str,
    cursor: &Cursor<'_>,
    kind: &FieldKind,
    start: u32,
    error: Diagnostic,
) -> Diagnostic {
    let token = item_token(input, start);
    if let Some(hint) = lookalike_digit_fix(token, kind.lo, kind.hi) {
        return Diagnostic::new(ErrorCode::TrailingGarbage)
            .span(cursor.span_from(start))
            .arg("text", token)
            .hint(hint)
            .echo(input);
    }
    let first = input
        .as_bytes()
        .get(usize::try_from(start).unwrap_or(0))
        .copied();
    if matches!(first, Some(b'l' | b'I' | b'O' | b'o'))
        && cursor.peek().is_some_and(|byte| byte.is_ascii_digit())
    {
        return Diagnostic::new(ErrorCode::TrailingGarbage)
            .span(cursor.span_from(start))
            .arg("text", token)
            .echo(input);
    }
    error
}

pub(crate) fn e006_step(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::TrailingGarbage)
        .span(caret_span(input, cursor, start))
        .arg("text", "expected a step")
        .echo(input)
}

pub(crate) fn empty_item(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::EmptyElement)
        .span(caret_span(input, cursor, start))
        .echo(input)
}

pub(crate) fn e012(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::StepZero)
        .span(cursor.span_from(start))
        .echo(input)
}

pub(crate) fn e014(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::MalformedRange)
        .span(caret_span(input, cursor, start))
        .echo(input)
}

/// A caret at a field end points at the last field byte instead of the separator.
fn caret_span(input: &str, cursor: &Cursor<'_>, start: u32) -> Span {
    let span = cursor.span_from(start);
    if span.end > span.start {
        return span;
    }
    let at_separator = input
        .as_bytes()
        .get(usize::try_from(start).unwrap_or(usize::MAX))
        .is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if start > 0 && at_separator {
        Span {
            start: start.saturating_sub(1),
            end: start,
        }
    } else {
        Span {
            start,
            end: start.saturating_add(1),
        }
    }
}

fn not_in_dialect(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::NotInDialect)
        .span(span)
        .hint("--dialect vixie")
        .echo(input)
}

pub(crate) fn e016(input: &str, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::NameAsStep)
        .span(Span {
            start,
            end: start.saturating_add(1),
        })
        .echo(input)
}

pub(crate) fn nonempty_span(cursor: &Cursor<'_>, start: u32) -> Span {
    let span = cursor.span_from(start);
    if span.end > span.start {
        span
    } else {
        Span {
            start,
            end: start.saturating_add(1),
        }
    }
}

pub(crate) fn e024(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::DollarNotInRuntime)
        .span(nonempty_span(cursor, start))
        .hint("use `L` in Quartz")
        .echo(input)
}

fn e040(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::JenkinsH)
        .span(nonempty_span(cursor, start))
        .echo(input)
}

pub(crate) fn foreign_quartz(input: &str, cursor: &Cursor<'_>, start: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::ForeignToken)
        .span(nonempty_span(cursor, start))
        .hint(dialect_guess(input).unwrap_or("--dialect quartz"))
        .echo(input)
}

fn e013(
    input: &str,
    cursor: &Cursor<'_>,
    start: u32,
    kind: &FieldKind,
    lo: u32,
    step: u32,
) -> Diagnostic {
    let hint = format!("{lo}-{}/{step}", kind.hi);
    Diagnostic::new(ErrorCode::StepOnSingle)
        .span(cursor.span_from(start))
        .hint(hint)
        .echo(input)
}

fn parse_macro(
    text: &str,
    original: &str,
    opts: &ParseOptions,
    runtime: Runtime,
) -> Result<Schedule, Diagnostics> {
    if text.starts_with("@every") {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::ForeignToken)
                .span(whole_span(original))
                .hint("--dialect k8s")
                .echo(original),
        ));
    }
    if text == "@reboot" {
        let mut flags = empty_flags_holder();
        flags.macro_name = Some("@reboot");
        return Ok(Schedule {
            dialect: Dialect::Vixie,
            runtime,
            trigger: Trigger::Reboot,
            flags,
            zone: opts.zone.clone(),
            source: original.to_string(),
            warnings: Vec::new(),
        });
    }
    if let Some(row) = MACROS.iter().find(|row| row.name == text) {
        return macro_schedule(row, original, opts, runtime);
    }
    let hint = MACROS
        .iter()
        .find(|row| row.name.eq_ignore_ascii_case(text))
        .map(|row| row.name)
        .or_else(|| {
            if text.eq_ignore_ascii_case("@reboot") {
                Some("@reboot")
            } else {
                nearest_macro(text)
            }
        });
    let mut diagnostic = Diagnostic::new(ErrorCode::UnknownMacro)
        .span(whole_span(original))
        .arg("name", text)
        .echo(original);
    if let Some(hint) = hint {
        diagnostic = diagnostic.hint(hint);
    }
    Err(Diagnostics::one(diagnostic))
}

fn macro_schedule(
    row: &MacroRow,
    original: &str,
    opts: &ParseOptions,
    runtime: Runtime,
) -> Result<Schedule, Diagnostics> {
    let (calendar, mut flags) = parse_calendar(row.expansion, runtime)?;
    // CIT-CRONIE-01 / CIT-DEBIAN-01 / CIT-VIXIE-01: macro star flags differ per runtime.
    let macro_flags = match runtime {
        Runtime::Debian => row.debian,
        Runtime::Vixie4 => row.vixie4,
        Runtime::Cronie
        | Runtime::Posix
        | Runtime::Gha
        | Runtime::Robfig
        | Runtime::K8s
        | Runtime::Quartz
        | Runtime::EventbridgeRule
        | Runtime::EventbridgeScheduler
        | Runtime::Spring
        | Runtime::Systemd => row.cronie,
    };
    flags.min.first_char_star = macro_flags & MIN_STAR != 0;
    flags.hour.first_char_star = macro_flags & HR_STAR != 0;
    flags.dom.first_char_star = macro_flags & DOM_STAR != 0;
    flags.dow.first_char_star = macro_flags & DOW_STAR != 0;
    if flags.dst_class() != row.class {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "macro DST class does not match the flags table"),
        ));
    }
    flags.macro_name = Some(row.name);
    let schedule = Schedule {
        dialect: Dialect::Vixie,
        runtime,
        trigger: Trigger::Calendar(calendar),
        flags,
        zone: opts.zone.clone(),
        source: original.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn parse_calendar(
    input: &str,
    runtime: Runtime,
) -> Result<(CalendarSpec, SyntaxFlags), Diagnostics> {
    match split_fields(input)? {
        Fields::Five(fields) => parse_five(input, &fields, runtime),
        Fields::Macro(_) => Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "macro expansion is not a five-field expression"),
        )),
    }
}

fn nearest_macro(text: &str) -> Option<&'static str> {
    let mut best = 3u32;
    let mut winner = None;
    let mut tied = false;
    for row in MACROS {
        let distance = damerau_levenshtein(text, row.name);
        if distance < best {
            best = distance;
            winner = Some(row.name);
            tied = false;
        } else if distance == best {
            tied = true;
        }
    }
    let distance = damerau_levenshtein(text, "@reboot");
    if distance < best {
        best = distance;
        winner = Some("@reboot");
        tied = false;
    } else if distance == best {
        tied = true;
    }
    if best <= 2 && !tied { winner } else { None }
}

fn empty_flags_holder() -> SyntaxFlags {
    let origin = empty_origin(Span { start: 0, end: 0 });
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

// Test ids covered here: T-03-001 T-03-002 T-03-003 T-03-004 T-03-005 T-03-006
// T-03-007 T-03-008 T-03-009 T-03-010 T-03-011 T-03-012 T-03-013 T-03-014 T-03-015
// T-03-016 T-03-017 T-03-018 T-03-019 T-03-020 T-03-021 T-03-022 T-03-023 T-03-025
// T-03-029 T-03-031 T-03-032 T-03-033 T-03-034 T-03-035 T-03-040 T-03-041 T-03-042
// T-03-043 T-03-044 T-03-045 T-03-068 T-03-070 T-03-071 T-03-073 T-03-074.
// T-01-063 T-01-068 T-01-069 T-01-070 T-01-071 T-01-074.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::ParseOptions;
    use crate::parse;
    use proptest::prelude::*;

    fn parse_ok(input: &str) -> Schedule {
        parse(input, &ParseOptions::default())
            .unwrap_or_else(|error| panic!("expected success for {input}: {error}"))
    }

    fn parse_err(input: &str) -> Diagnostic {
        parse(input, &ParseOptions::default())
            .expect_err("expected a diagnostic")
            .0
            .into_iter()
            .next()
            .expect("one diagnostic")
    }

    fn parse_runtime_ok(input: &str, runtime: Runtime) -> Schedule {
        parse(
            input,
            &ParseOptions {
                runtime: Some(runtime),
                ..ParseOptions::default()
            },
        )
        .unwrap_or_else(|error| panic!("expected success for {input} under {runtime:?}: {error}"))
    }

    fn parse_runtime_err(input: &str, runtime: Runtime) -> Diagnostic {
        parse(
            input,
            &ParseOptions {
                runtime: Some(runtime),
                ..ParseOptions::default()
            },
        )
        .expect_err("expected a diagnostic")
        .0
        .into_iter()
        .next()
        .expect("one diagnostic")
    }

    fn has_cp014(schedule: &Schedule) -> bool {
        schedule
            .flags
            .notes
            .iter()
            .any(|note| note.lint == LintId::CP014)
    }

    fn calendar(schedule: &Schedule) -> &CalendarSpec {
        match &schedule.trigger {
            Trigger::Calendar(calendar) => calendar,
            _ => panic!("expected a calendar trigger"),
        }
    }

    fn dom_bits(schedule: &Schedule) -> Vec<u8> {
        let item = calendar(schedule)
            .day
            .dom
            .first()
            .copied()
            .expect("one dom item");
        let DomItem::Days(bits) = item else {
            panic!("expected a days item");
        };
        bits.iter().collect()
    }

    fn dow_bits(schedule: &Schedule) -> Vec<u8> {
        let item = calendar(schedule)
            .day
            .dow
            .first()
            .copied()
            .expect("one dow item");
        let DowItem::Days(bits) = item else {
            panic!("expected a days item");
        };
        bits.iter().collect()
    }

    fn minutes(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).minutes.iter().collect()
    }

    fn hours(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).hours.iter().collect()
    }

    fn months(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).months.iter().collect()
    }

    fn combine(schedule: &Schedule) -> DayCombine {
        calendar(schedule).day.combine
    }

    #[test]
    fn t_03_001_all_star_is_and() {
        let schedule = parse_ok("* * * * *");
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert_eq!(hours(&schedule), (0u8..=23).collect::<Vec<_>>());
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(months(&schedule), (1u8..=12).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), (1u8..=7).collect::<Vec<_>>());
        assert!(schedule.flags.min.first_char_star);
        assert!(schedule.flags.hour.first_char_star);
        assert!(schedule.flags.dom.first_char_star);
        assert!(schedule.flags.dow.first_char_star);
    }

    #[test]
    fn t_03_002_steps_and_ranges() {
        let schedule = parse_ok("*/15 9-17 * * 1-5");
        assert_eq!(minutes(&schedule), vec![0, 15, 30, 45]);
        assert_eq!(hours(&schedule), (9u8..=17).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1, 2, 3, 4, 5]);
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
    }

    #[test]
    fn t_03_003_list_of_days_is_or() {
        let schedule = parse_ok("0 0 1,15 * 5");
        assert_eq!(dom_bits(&schedule), vec![1, 15]);
        assert_eq!(dow_bits(&schedule), vec![5]);
        assert_eq!(combine(&schedule), DayCombine::Or);
    }

    #[test]
    fn t_03_004_star_step_sets_and() {
        let schedule = parse_ok("0 0 */2 * sun");
        assert_eq!(
            dom_bits(&schedule),
            (1u8..=31).step_by(2).collect::<Vec<_>>()
        );
        assert_eq!(dow_bits(&schedule), vec![7]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_005_range_without_star_is_or() {
        let schedule = parse_ok("0 0 1-31 * 1");
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(combine(&schedule), DayCombine::Or);
    }

    #[test]
    fn t_03_006_star_step_one_is_and() {
        let schedule = parse_ok("0 0 */1 * 1");
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_007_star_not_first_is_or() {
        let schedule = parse_ok("0 0 5,* * 1");
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(combine(&schedule), DayCombine::Or);
    }

    #[test]
    fn t_03_008_star_first_is_and() {
        let schedule = parse_ok("0 0 *,5 * 1");
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_009_seven_is_sunday() {
        let schedule = parse_ok("0 0 * * 7");
        assert_eq!(dow_bits(&schedule), vec![7]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_010_dom_zero_is_e010() {
        let diagnostic = parse_err("0 0 0 * *");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    #[test]
    fn t_03_011_month_zero_is_e010() {
        let diagnostic = parse_err("0 0 * 0 *");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    #[test]
    fn t_03_012_fri_sun_wraps() {
        let schedule = parse_ok("0 0 * * fri-sun");
        assert_eq!(dow_bits(&schedule), vec![5, 6, 7]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_013_sat_mon_is_e011() {
        let diagnostic = parse_err("0 0 * * sat-mon");
        assert_eq!(diagnostic.code, ErrorCode::RangeReversed.into());
    }

    #[test]
    fn t_03_014_names_are_case_insensitive() {
        let schedule = parse_ok("0 0 * * MON-FRI");
        assert_eq!(dow_bits(&schedule), vec![1, 2, 3, 4, 5]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    /// WED starts with W, but the uppercase weekday name must parse as Wednesday (EC-VIX-014).
    #[test]
    fn t_03_014b_uppercase_wed_parses_as_wednesday() {
        let schedule = parse_ok("0 0 * * WED");
        assert_eq!(dow_bits(&schedule), vec![3]);
        assert_eq!(combine(&schedule), DayCombine::And);
        let diagnostic = parse_err("0 0 * * W");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
        let full = parse_err("0 0 * * WEDNESDAY");
        assert_eq!(full.code, ErrorCode::BadName.into());
    }

    #[test]
    fn t_03_015_month_range() {
        let schedule = parse_ok("0 0 * jan-mar *");
        assert_eq!(months(&schedule), vec![1, 2, 3]);
    }

    #[test]
    fn t_03_016_full_month_name_is_e015() {
        let diagnostic = parse_err("0 0 * january *");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("JAN"));
    }

    #[test]
    fn t_03_017_step_on_name_is_e013() {
        let diagnostic = parse_err("0 0 * * mon/2");
        assert_eq!(diagnostic.code, ErrorCode::StepOnSingle.into());
    }

    #[test]
    fn t_03_018_name_as_step_is_e016() {
        let diagnostic = parse_err("0 0 * * */mon");
        assert_eq!(diagnostic.code, ErrorCode::NameAsStep.into());
    }

    #[test]
    fn t_03_019_single_step_hint() {
        let diagnostic = parse_err("5/15 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::StepOnSingle.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("5-59/15"));
    }

    #[test]
    fn t_03_020_zero_step_is_e012() {
        let diagnostic = parse_err("*/0 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::StepZero.into());
    }

    #[test]
    fn t_03_021_huge_range_bound_is_e010() {
        let diagnostic = parse_err("1-234/5678 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    #[test]
    fn t_03_022_step_larger_than_span_notes_cp014() {
        let schedule = parse_ok("0 */100 * * *");
        assert_eq!(hours(&schedule), vec![0]);
        assert!(
            schedule
                .flags
                .notes
                .iter()
                .any(|note| note.lint == LintId::CP014)
        );
    }

    #[test]
    fn t_03_023_star_trailing_is_e006() {
        let diagnostic = parse_err("*x * * * *");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
    }

    /// T-03-024: Debian skips junk after a star and records CP014.
    #[test]
    fn t_03_024_debian_star_junk_is_whole_range_with_cp014() {
        let schedule = parse_runtime_ok("*x * * * *", Runtime::Debian);
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert!(has_cp014(&schedule));
        assert_eq!(schedule.runtime, Runtime::Debian);
        assert_eq!(
            parse_runtime_err("*x * * * *", Runtime::Vixie4).code,
            ErrorCode::TrailingGarbage.into()
        );
    }

    #[test]
    fn t_03_025_colon_time_hint() {
        let diagnostic = parse_err("5:30 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("30 5 * * *"));
    }

    /// T-03-026: Debian reads 5:30 as minute 5 and records CP014.
    #[test]
    fn t_03_026_debian_colon_junk_is_minute_five_with_cp014() {
        let schedule = parse_runtime_ok("5:30 * * * *", Runtime::Debian);
        assert_eq!(minutes(&schedule), vec![5]);
        assert!(has_cp014(&schedule));
        assert_eq!(
            parse_runtime_err("5x * * * *", Runtime::Debian).code,
            ErrorCode::TrailingGarbage.into()
        );
    }

    /// T-03-027: Debian accepts a reversed range as an empty set.
    #[test]
    fn t_03_027_debian_reversed_range_is_empty_with_cp014() {
        let schedule = parse_runtime_ok("10-5 * * * *", Runtime::Debian);
        assert!(minutes(&schedule).is_empty());
        assert!(has_cp014(&schedule));
        assert_eq!(
            parse_runtime_err("10-5 * * * *", Runtime::Vixie4).code,
            ErrorCode::RangeReversed.into()
        );
    }

    /// T-03-028: vixie4 accepts `$` as the last DOM and keeps the OR rule for a restricted DOW.
    #[test]
    fn t_03_028_vixie4_dollar_is_last_dom() {
        let schedule = parse_runtime_ok("0 0 $ * *", Runtime::Vixie4);
        assert_eq!(
            calendar(&schedule).day.dom,
            vec![DomItem::Last { offset: 0 }]
        );
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(dow_bits(&schedule), (1u8..=7).collect::<Vec<_>>());
        let or_form = parse_runtime_ok("0 0 $ * 5", Runtime::Vixie4);
        assert_eq!(combine(&or_form), DayCombine::Or);
        assert_eq!(
            parse_runtime_err("0 0 $ * *", Runtime::Cronie).code,
            ErrorCode::DollarNotInRuntime.into()
        );
        assert_eq!(
            parse_runtime_err("0 0 $,1 * *", Runtime::Vixie4).code,
            ErrorCode::DollarNotInRuntime.into()
        );
    }

    #[test]
    fn t_03_029_dollar_is_e024() {
        let diagnostic = parse_err("0 0 $ * *");
        assert_eq!(diagnostic.code, ErrorCode::DollarNotInRuntime.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("use `L` in Quartz"));
    }

    /// T-03-030: vixie4 fills every hour when the step exceeds the stop index.
    #[test]
    fn t_03_030_vixie4_step_above_stop_fills_all_hours() {
        let schedule = parse_runtime_ok("0 */100 * * *", Runtime::Vixie4);
        assert_eq!(hours(&schedule), (0u8..=23).collect::<Vec<_>>());
        assert!(!has_cp014(&schedule));
        let cronie = parse_ok("0 */100 * * *");
        assert_eq!(hours(&cronie), vec![0]);
        assert!(has_cp014(&cronie));
        let limited = parse_runtime_ok("10-50/45 * * * *", Runtime::Vixie4);
        assert_eq!(minutes(&limited), vec![10]);
        let filled = parse_runtime_ok("0-30/45 * * * *", Runtime::Vixie4);
        assert_eq!(minutes(&filled), (0u8..=30).collect::<Vec<_>>());
    }

    #[test]
    fn t_03_031_leading_zeros() {
        let schedule = parse_ok("05 08 * * *");
        assert_eq!(minutes(&schedule), vec![5]);
        assert_eq!(hours(&schedule), vec![8]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_032_leap_day_star_step() {
        let schedule = parse_ok("0 0 29 2 */7");
        assert_eq!(dom_bits(&schedule), vec![29]);
        assert_eq!(months(&schedule), vec![2]);
        assert_eq!(dow_bits(&schedule), vec![7]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_033_tab_separator() {
        let schedule = parse_ok("0\t0\t*\t*\t*");
        assert_eq!(minutes(&schedule), vec![0]);
        assert_eq!(hours(&schedule), vec![0]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_034_six_fields_hint() {
        let diagnostic = parse_err("0 0 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::WrongFieldCount.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("seconds or Quartz?"));
    }

    #[test]
    fn t_03_035_quartz_l_hint() {
        let diagnostic = parse_err("0 0 L * *");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect quartz"));
    }

    /// T-03-036: cronie `6~15` is a random range and a time question refuses with E200.
    #[test]
    fn t_03_036_random_range_is_accepted_and_time_questions_refuse() {
        let schedule = parse_ok("0 6~15 * * *");
        let calendar = calendar(&schedule);
        assert!(calendar.nondeterministic);
        assert_eq!(
            calendar.hours.iter().collect::<Vec<_>>(),
            (6..=15).collect::<Vec<_>>()
        );
        let Err(error) = crate::occur::EvalCtx::for_schedule(
            &schedule,
            None,
            None,
            crate::limits::Limits::default(),
        ) else {
            panic!("a random field refuses time questions")
        };
        assert_eq!(error.0[0].code, ErrorCode::NondeterministicField.into());
    }

    #[test]
    fn t_03_040_daily_flags() {
        let schedule = parse_ok("@daily");
        assert_eq!(combine(&schedule), DayCombine::And);
        assert!(schedule.flags.dom.first_char_star);
        assert!(schedule.flags.dow.first_char_star);
        assert_eq!(schedule.flags.dst_class(), DstClass::Fixed);
        assert_eq!(schedule.flags.macro_name, Some("@daily"));
    }

    #[test]
    fn t_03_041_each_macro_matches_its_expansion() {
        for row in MACROS {
            let macro_schedule = parse_ok(row.name);
            let expansion_schedule = parse_ok(row.expansion);
            assert_eq!(
                macro_schedule.canonical(),
                expansion_schedule.canonical(),
                "{}",
                row.name
            );
        }
        for runtime in [Runtime::Debian, Runtime::Vixie4] {
            for row in MACROS {
                let macro_schedule = parse_runtime_ok(row.name, runtime);
                let expansion_schedule = parse_runtime_ok(row.expansion, runtime);
                assert_eq!(
                    macro_schedule.flags.dst_class(),
                    row.class,
                    "{} {runtime:?}",
                    row.name
                );
                let left = calendar(&macro_schedule);
                let right = calendar(&expansion_schedule);
                assert_eq!(left.minutes, right.minutes, "{} {runtime:?}", row.name);
                assert_eq!(left.hours, right.hours, "{} {runtime:?}", row.name);
                assert_eq!(left.months, right.months, "{} {runtime:?}", row.name);
                assert_eq!(left.day, right.day, "{} {runtime:?}", row.name);
            }
        }
    }

    #[test]
    fn t_03_042_hourly_is_wildcard() {
        let schedule = parse_ok("@hourly");
        assert!(schedule.flags.hour.first_char_star);
        assert_eq!(schedule.flags.dst_class(), DstClass::Wildcard);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    #[test]
    fn t_03_043_daily_case_hint() {
        let diagnostic = parse_err("@Daily");
        assert_eq!(diagnostic.code, ErrorCode::UnknownMacro.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("@daily"));
    }

    #[test]
    fn t_03_044_reboot_trigger() {
        let schedule = parse_ok("@reboot");
        assert!(matches!(schedule.trigger, Trigger::Reboot));
        assert_eq!(schedule.flags.macro_name, Some("@reboot"));
        assert!(!schedule.is_time_based());
    }

    #[test]
    fn t_03_045_every_is_k8s_hint() {
        let diagnostic = parse_err("@every 5m");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect k8s"));
    }

    #[test]
    fn t_03_068_step_sixty_note() {
        let schedule = parse_ok("*/60 * * * *");
        assert_eq!(minutes(&schedule), vec![0]);
        assert!(has_cp014(&schedule));
    }

    /// T-03-067: Debian does not wrap fri-sun, so the DOW set is empty and CP014 is recorded.
    #[test]
    fn t_03_067_debian_fri_sun_is_empty_dow_with_cp014() {
        let schedule = parse_runtime_ok("0 9 * * fri-sun", Runtime::Debian);
        assert!(dow_bits(&schedule).is_empty());
        assert!(has_cp014(&schedule));
        let cronie = parse_ok("0 9 * * fri-sun");
        assert_eq!(dow_bits(&cronie), vec![5, 6, 7]);
        assert!(!has_cp014(&cronie));
    }

    /// T-03-069: vixie4 `*/60` fills all minutes where cronie keeps only minute 0.
    #[test]
    fn t_03_069_vixie4_step_sixty_fills_all_minutes() {
        let schedule = parse_runtime_ok("*/60 * * * *", Runtime::Vixie4);
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert!(!has_cp014(&schedule));
    }

    #[test]
    fn t_03_070_double_slash_is_e014() {
        let diagnostic = parse_err("1//2 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::MalformedRange.into());
    }

    #[test]
    fn t_03_071_name_case_is_accepted() {
        let schedule = parse_ok("0 0 * * Mon");
        assert_eq!(dow_bits(&schedule), vec![1]);
    }

    #[test]
    fn t_03_072_mond_hint_uses_upper_case_mon() {
        let diagnostic = parse_err("0 0 * * mond");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("MON"));
    }

    #[test]
    fn t_03_073_eleven_digits_is_e008() {
        let diagnostic = parse_err("00000000001 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::NumberOverflow.into());
    }

    #[test]
    fn t_03_074_eight_sun_is_e010() {
        let diagnostic = parse_err("0 0 * * 8-sun");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    fn parse_posix(input: &str) -> Result<Schedule, Diagnostics> {
        parse(
            input,
            &ParseOptions {
                dialect: Dialect::Posix,
                ..ParseOptions::default()
            },
        )
    }

    fn parse_posix_ok(input: &str) -> Schedule {
        parse_posix(input).unwrap_or_else(|error| panic!("expected success for {input}: {error}"))
    }

    fn parse_posix_err(input: &str) -> Diagnostic {
        parse_posix(input)
            .expect_err("expected a diagnostic")
            .0
            .into_iter()
            .next()
            .expect("one diagnostic")
    }

    #[test]
    fn t_03_050_posix_rejects_names() {
        let diagnostic = parse_posix_err("0 0 * * mon");
        assert_eq!(diagnostic.code, ErrorCode::NotInDialect.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect vixie"));
    }

    #[test]
    fn t_03_051_posix_rejects_steps() {
        let diagnostic = parse_posix_err("*/5 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::NotInDialect.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect vixie"));
    }

    #[test]
    fn t_03_052_posix_rejects_dow_seven() {
        let diagnostic = parse_posix_err("0 0 * * 7");
        assert_eq!(diagnostic.code, ErrorCode::NotInDialect.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect vixie"));
    }

    #[test]
    fn t_03_053_posix_rejects_macros() {
        let diagnostic = parse_posix_err("@daily");
        assert_eq!(diagnostic.code, ErrorCode::NotInDialect.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect vixie"));
    }

    #[test]
    fn t_03_054_posix_or_rule() {
        let schedule = parse_posix_ok("0 0 1,15 * 1");
        assert_eq!(combine(&schedule), DayCombine::Or);
        assert_eq!(dom_bits(&schedule), vec![1, 15]);
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(schedule.dialect, Dialect::Posix);
        assert_eq!(schedule.runtime, Runtime::Posix);
    }

    #[test]
    fn posix_accepts_numbers_ranges_lists_and_stars() {
        let schedule = parse_posix_ok("0,30 9-17 1-15 * 0");
        assert_eq!(minutes(&schedule), vec![0, 30]);
        assert_eq!(hours(&schedule), (9u8..=17).collect::<Vec<_>>());
        assert_eq!(dom_bits(&schedule), (1u8..=15).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![7]);
        assert_eq!(combine(&schedule), DayCombine::Or);
    }

    #[test]
    fn t_01_068_lookalike_minute_hint() {
        let diagnostic = parse_err("l5 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("15"));
    }

    #[test]
    fn t_01_069_colon_time_second_example() {
        let diagnostic = parse_err("17:05 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("5 17 * * *"));
    }

    #[test]
    fn t_01_070_ju_month_has_no_hint() {
        let diagnostic = parse_err("0 0 * ju *");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint, None);
    }

    #[test]
    fn t_01_071_thrusday_gets_thu_hint() {
        let diagnostic = parse_err("0 0 * * thrusday");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("THU"));
    }

    fn arb_value(lo: u8, hi: u8, names: &'static [&'static str]) -> BoxedStrategy<String> {
        let numbers = (lo..=hi).prop_map(|value| value.to_string());
        if names.is_empty() {
            numbers.boxed()
        } else {
            let name_pick = (0..names.len()).prop_map(move |index| names[index].to_string());
            prop_oneof![9 => numbers, 1 => name_pick].boxed()
        }
    }

    fn arb_field(lo: u8, hi: u8, names: &'static [&'static str]) -> BoxedStrategy<String> {
        let scalar = arb_value(lo, hi, names);
        let range = (lo..=hi, lo..=hi).prop_map(|(left, right)| {
            let (low, high) = if left <= right {
                (left, right)
            } else {
                (right, left)
            };
            format!("{low}-{high}")
        });
        let list = prop::collection::vec(scalar.clone(), 2..5).prop_map(|items| items.join(","));
        let step = prop_oneof![
            (1u8..=20).prop_map(|step| format!("*/{step}")),
            (lo..=hi, lo..=hi, 1u8..=20).prop_map(|(left, right, step)| {
                let (low, high) = if left <= right {
                    (left, right)
                } else {
                    (right, left)
                };
                format!("{low}-{high}/{step}")
            }),
        ];
        prop_oneof![
            30 => Just("*".to_string()),
            25 => scalar,
            15 => range,
            15 => list,
            15 => step,
        ]
        .boxed()
    }

    fn arb_vixie_expression() -> impl Strategy<Value = String> {
        (
            arb_field(0, 59, &[]),
            arb_field(0, 23, &[]),
            arb_field(1, 31, &[]),
            arb_field(1, 12, MONTH.names),
            arb_field(0, 7, DOW.names),
        )
            .prop_map(|(minute, hour, dom, month, dow)| {
                format!("{minute} {hour} {dom} {month} {dow}")
            })
    }

    fn allowed_vixie_error(code: ErrorCode) -> bool {
        matches!(
            code,
            ErrorCode::EmptyInput
                | ErrorCode::InputTooLong
                | ErrorCode::ControlChar
                | ErrorCode::NonAscii
                | ErrorCode::WrongFieldCount
                | ErrorCode::TrailingGarbage
                | ErrorCode::EmptyElement
                | ErrorCode::NumberOverflow
                | ErrorCode::TooManyItems
                | ErrorCode::OutOfRange
                | ErrorCode::RangeReversed
                | ErrorCode::StepZero
                | ErrorCode::StepOnSingle
                | ErrorCode::MalformedRange
                | ErrorCode::BadName
                | ErrorCode::NameAsStep
                | ErrorCode::ForeignToken
                | ErrorCode::NotInDialect
                | ErrorCode::UnknownMacro
                | ErrorCode::MacroNotInDialect
                | ErrorCode::DollarNotInRuntime
                | ErrorCode::JenkinsH
        )
    }

    proptest! {
        #[test]
        fn t_01_063_parse_never_panics(
            bytes in prop::collection::vec(any::<u8>(), 0..200),
        ) {
            let input = String::from_utf8_lossy(&bytes);
            for dialect in [
                Dialect::Vixie,
                Dialect::Posix,
                Dialect::Gha,
                Dialect::K8s,
                Dialect::Quartz,
                Dialect::Aws,
                Dialect::Spring,
                Dialect::Systemd,
            ] {
                let result = parse(
                    &input,
                    &ParseOptions {
                        dialect,
                        ..ParseOptions::default()
                    },
                );
                if let Err(diagnostics) = result {
                    prop_assert!(!diagnostics.0.is_empty());
                    let diagnostic = diagnostics
                        .0
                        .first()
                        .expect("a diagnostic is present");
                    prop_assert!(matches!(
                        diagnostic.code,
                        crate::error::Code::E(_) | crate::error::Code::W(_)
                    ));
                }
            }
        }
    }

    proptest! {
        #[test]
        fn t_03_060_vixie_grammar_round_trips(expr in arb_vixie_expression()) {
            let schedule = parse_ok(&expr);
            let text = crate::to_dialect_text(&schedule, Dialect::Vixie)
                .unwrap_or_else(|error| panic!("expected vixie rendering for {expr}: {error}"));
            let reparsed = parse_ok(&text);
            prop_assert_eq!(reparsed.canonical(), schedule.canonical());
        }

        #[test]
        fn t_03_061_arbitrary_bytes_never_panic(
            bytes in prop::collection::vec(any::<u8>(), 0..300),
        ) {
            let input = String::from_utf8_lossy(&bytes);
            for dialect in [Dialect::Vixie, Dialect::Posix] {
                let result = parse(
                    &input,
                    &ParseOptions {
                        dialect,
                        ..ParseOptions::default()
                    },
                );
                if let Err(diagnostics) = result {
                    prop_assert!(!diagnostics.0.is_empty());
                    let diagnostic = diagnostics
                        .0
                        .first()
                        .expect("a diagnostic is present");
                    prop_assert!(
                        matches!(
                            diagnostic.code,
                            crate::error::Code::E(code) if allowed_vixie_error(code)
                        ),
                        "unexpected code {:?} for {input:?}",
                        diagnostic.code
                    );
                }
            }
        }
    }

    #[test]
    fn t_01_074_parse_errors_have_nonempty_spans() {
        let inputs = [
            "0 0 0 * *",
            "0 0 * 0 *",
            "0 0 * * sat-mon",
            "*/0 * * * *",
            "5/15 * * * *",
            "*x * * * *",
            "1-234 * * * *",
            "00000000001 * * * *",
            "0 0 * january *",
            "0 0 * * */mon",
            "5:30 * * * *",
            "0 0 $ * *",
            "@Daily",
            "0 0 L * *",
            "0 0 * * * *",
            "1//2 * * * *",
        ];
        for input in inputs {
            let diagnostic = parse_err(input);
            let span = diagnostic.span.expect("every parse error names a span");
            assert!(span.end > span.start, "{input}");
        }
    }

    #[test]
    fn runtime_switches_accept_debian_and_vixie4_and_refuse_other_dialects_runtimes() {
        for runtime in [Runtime::Debian, Runtime::Vixie4] {
            let schedule = parse_runtime_ok("0 0 * * *", runtime);
            assert_eq!(schedule.runtime, runtime);
        }
        let options = ParseOptions {
            runtime: Some(Runtime::K8s),
            ..ParseOptions::default()
        };
        let error = parse("0 0 * * *", &options).expect_err("k8s runtime under vixie is refused");
        assert_eq!(error.0[0].code, ErrorCode::RuntimeNotAllowed.into());
        assert_eq!(
            error.0[0].hint.as_deref(),
            Some("runtime must be one of: cronie, debian, vixie4")
        );
    }
}
