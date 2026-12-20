//! Kubernetes/robfig parser: descriptors, the robfig field grammar and quirks.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::dialect_vixie::{bits7, bits12, bits24, bits31, bits60, e016, empty_origin, whole_span};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::field::{DOM, DOW, FieldKind, HOUR, MINUTE, MONTH, STEP};
use crate::ir::{
    CalendarSpec, DayCombine, DayRule, DomItem, DowItem, FieldOrigin, LintId, ParseNote, Schedule,
    SyntaxFlags, Trigger, YearSpec,
};
use crate::span::Span;
use crate::tz::{ZoneSpec, lookup};

/// Number shape for robfig fields: Atoi accepts a leading `+` and leading zeros.
const ROBFIG_NUM: NumberForm = NumberForm {
    allow_plus: true,
    max_digits: 10,
};

#[derive(Clone, Copy)]
struct Bounds {
    min: u32,
    max: u32,
    kind: FieldKind,
    is_dow: bool,
}

const R_MINUTE: Bounds = Bounds {
    min: 0,
    max: 59,
    kind: MINUTE,
    is_dow: false,
};
const R_HOUR: Bounds = Bounds {
    min: 0,
    max: 23,
    kind: HOUR,
    is_dow: false,
};
const R_DOM: Bounds = Bounds {
    min: 1,
    max: 31,
    kind: DOM,
    is_dow: false,
};
const R_MONTH: Bounds = Bounds {
    min: 1,
    max: 12,
    kind: MONTH,
    is_dow: false,
};
const R_DOW: Bounds = Bounds {
    min: 0,
    max: 6,
    kind: DOW,
    is_dow: true,
};

#[derive(Clone, Copy)]
struct RobfigField {
    start: u32,
    end: u32,
}

struct RobfigFive {
    minute: RobfigField,
    hour: RobfigField,
    dom: RobfigField,
    month: RobfigField,
    dow: RobfigField,
}

struct RobfigParsedField {
    values: Vec<u8>,
    origin: FieldOrigin,
}

struct RobfigItemResult {
    values: Vec<u8>,
    star_bit: bool,
    step_gt1: bool,
}

struct RobfigHead {
    start: u32,
    end: u32,
    star: bool,
    single: bool,
}

struct DescriptorRow {
    name: &'static str,
    expansion: &'static str,
    dom_star: bool,
    dow_star: bool,
}

const DESCRIPTORS: &[DescriptorRow] = &[
    DescriptorRow {
        name: "@yearly",
        expansion: "0 0 1 1 *",
        dom_star: false,
        dow_star: true,
    },
    DescriptorRow {
        name: "@annually",
        expansion: "0 0 1 1 *",
        dom_star: false,
        dow_star: true,
    },
    DescriptorRow {
        name: "@monthly",
        expansion: "0 0 1 * *",
        dom_star: false,
        dow_star: true,
    },
    DescriptorRow {
        name: "@weekly",
        expansion: "0 0 * * 0",
        dom_star: true,
        dow_star: false,
    },
    DescriptorRow {
        name: "@daily",
        expansion: "0 0 * * *",
        dom_star: true,
        dow_star: true,
    },
    DescriptorRow {
        name: "@midnight",
        expansion: "0 0 * * *",
        dom_star: true,
        dow_star: true,
    },
    DescriptorRow {
        name: "@hourly",
        expansion: "0 * * * *",
        dom_star: true,
        dow_star: true,
    },
];

/// Parse a Kubernetes/robfig schedule into the shared IR.
pub(crate) fn parse_k8s(
    input: &str,
    opts: &ParseOptions,
    _validate_k8s: bool,
) -> Result<Schedule, Diagnostics> {
    let runtime = opts.runtime.unwrap_or(Runtime::K8s);
    let (rest_start, rest_end, tz_prefix, zone) = match strip_tz_prefix(input)? {
        Some((prefix_zone, space)) => {
            let rest = input.get(space.saturating_add(1)..).unwrap_or("");
            let left = rest.trim_start_matches(char::is_whitespace);
            let start = space
                .saturating_add(1)
                .saturating_add(rest.len().saturating_sub(left.len()));
            let trimmed = left.trim_end_matches(char::is_whitespace);
            let end = start.saturating_add(trimmed.len());
            (start, end, true, Some(prefix_zone))
        }
        None => (0, input.len(), false, opts.zone.clone()),
    };
    let rest = input.get(rest_start..rest_end).unwrap_or("");
    if rest.starts_with('@') {
        return parse_descriptor(input, rest, runtime, zone, tz_prefix);
    }
    let mut notes = Vec::new();
    let fields = split_fields(input, rest_start, rest_end, &mut notes);
    if fields.len() != 5 {
        return Err(field_count_error(input, fields.len()));
    }
    let five = five_from(&fields)?;
    let (calendar, mut flags) = parse_five(input, &five, &mut notes)?;
    flags.tz_prefix = tz_prefix;
    let schedule = Schedule {
        dialect: Dialect::K8s,
        runtime,
        trigger: Trigger::Calendar(calendar),
        flags,
        zone,
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn strip_tz_prefix(input: &str) -> Result<Option<(ZoneSpec, usize)>, Diagnostics> {
    let prefix_len = if input.starts_with("CRON_TZ=") {
        8
    } else if input.starts_with("TZ=") {
        3
    } else {
        return Ok(None);
    };
    let Some(space) = input.bytes().position(|byte| byte == b' ') else {
        // R-02 R4: robfig slices to the first ASCII space and panics when there is none.
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::TzPrefixMalformed)
                .span(whole_span(input))
                .echo(input),
        ));
    };
    let zone_text = input.get(prefix_len..space).unwrap_or("");
    let zone = match zone_text {
        "" | "UTC" => ZoneSpec::Utc,
        "Local" => {
            // R-02 R5: Local means the controller process zone, which we cannot know.
            return Err(Diagnostics::one(
                Diagnostic::new(ErrorCode::ZoneFormUnsupported)
                    .span(whole_span(input))
                    .hint("use `spec.timeZone`")
                    .echo(input),
            ));
        }
        other => match lookup(other) {
            Ok((zone, _warnings)) => zone.spec().clone(),
            // R-02 R5: robfig reports every unusable zone as an unknown time zone.
            Err(error) => return Err(Diagnostics::one(k8s_bad_zone(input, other, error.hint))),
        },
    };
    Ok(Some((zone, space)))
}

fn k8s_bad_zone(input: &str, zone: &str, hint: Option<String>) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::BadZone)
        .span(whole_span(input))
        .arg("zone", zone)
        .echo(input);
    if let Some(hint) = hint {
        diagnostic = diagnostic.hint(hint);
    }
    diagnostic
}

fn five_from(fields: &[RobfigField]) -> Result<RobfigFive, Diagnostics> {
    let [minute, hour, dom, month, dow] = fields else {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::InternalInvariant,
        )));
    };
    Ok(RobfigFive {
        minute: *minute,
        hour: *hour,
        dom: *dom,
        month: *month,
        dow: *dow,
    })
}

fn field_count_error(input: &str, found: usize) -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::WrongFieldCount)
            .span(whole_span(input))
            .arg("n", "5")
            .arg("found", found.to_string())
            .echo(input),
    )
}

fn parse_descriptor(
    input: &str,
    rest: &str,
    runtime: Runtime,
    zone: Option<ZoneSpec>,
    tz_prefix: bool,
) -> Result<Schedule, Diagnostics> {
    if let Some(duration) = rest.strip_prefix("@every ") {
        return parse_every(input, duration, runtime, zone, tz_prefix);
    }
    let Some(row) = DESCRIPTORS.iter().find(|row| row.name == rest) else {
        return Err(unknown_macro(input, rest));
    };
    let (calendar, mut flags) = parse_expansion(row.expansion)?;
    if flags.dom.robfig_star_bit != row.dom_star || flags.dow.robfig_star_bit != row.dow_star {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "descriptor star bits do not match its expansion"),
        ));
    }
    flags.macro_name = Some(row.name);
    flags.tz_prefix = tz_prefix;
    let schedule = Schedule {
        dialect: Dialect::K8s,
        runtime,
        trigger: Trigger::Calendar(calendar),
        flags,
        zone,
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn parse_every(
    input: &str,
    duration: &str,
    runtime: Runtime,
    zone: Option<ZoneSpec>,
    tz_prefix: bool,
) -> Result<Schedule, Diagnostics> {
    let (period_seconds, clamped) = parse_go_duration(input, duration)?;
    let zero = Span { start: 0, end: 0 };
    let fact = if clamped {
        "an @every interval below 1s is clamped to 1s"
    } else {
        "@every counts from its creation or start time"
    };
    let flags = SyntaxFlags {
        sec: empty_origin(zero),
        min: empty_origin(zero),
        hour: empty_origin(zero),
        dom: empty_origin(zero),
        month: empty_origin(zero),
        dow: empty_origin(zero),
        macro_name: Some("@every"),
        tz_prefix,
        notes: vec![ParseNote {
            lint: LintId::CP020,
            span: whole_span(input),
            fact: fact.to_string(),
        }],
    };
    let schedule = Schedule {
        dialect: Dialect::K8s,
        runtime,
        trigger: Trigger::Anchored { period_seconds },
        flags,
        zone,
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

const DURATION_UNITS: &[(&str, i128)] = &[
    ("ns", 1),
    ("us", 1_000),
    ("µs", 1_000),
    ("μs", 1_000),
    ("ms", 1_000_000),
    ("s", 1_000_000_000),
    ("m", 60_000_000_000),
    ("h", 3_600_000_000_000),
];

const DURATION_POW10: [i128; 19] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
    100_000_000_000,
    1_000_000_000_000,
    10_000_000_000_000,
    100_000_000_000_000,
    1_000_000_000_000_000,
    10_000_000_000_000_000,
    100_000_000_000_000_000,
    1_000_000_000_000_000_000,
];

fn parse_go_duration(input: &str, text: &str) -> Result<(u64, bool), Diagnostic> {
    let (negative, rest) = split_duration_sign(text);
    if rest == "0" {
        return Ok((1, true));
    }
    if rest.is_empty() {
        return Err(duration_error(input, None));
    }
    let magnitude = parse_duration_magnitude(input, rest)?;
    if magnitude > i128::from(i64::MAX) {
        return Err(duration_overflow(input));
    }
    let nanos = if negative {
        magnitude
            .checked_neg()
            .ok_or_else(|| duration_overflow(input))?
    } else {
        magnitude
    };
    if nanos < 1_000_000_000 {
        return Ok((1, true));
    }
    let seconds = nanos / 1_000_000_000;
    let seconds = u64::try_from(seconds).map_err(|_| duration_overflow(input))?;
    Ok((seconds, false))
}

fn split_duration_sign(text: &str) -> (bool, &str) {
    if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else {
        (false, text)
    }
}

fn parse_duration_magnitude(input: &str, text: &str) -> Result<i128, Diagnostic> {
    let mut rest = text;
    let mut total: i128 = 0;
    while !rest.is_empty() {
        let (whole, fraction, digits, after) = parse_duration_number(input, rest)?;
        let Some((unit_nanos, remaining)) = duration_unit(after) else {
            return Err(duration_error(input, duration_hint(after)));
        };
        let mut component = whole
            .checked_mul(unit_nanos)
            .ok_or_else(|| duration_overflow(input))?;
        let divisor = DURATION_POW10
            .get(usize::try_from(digits).unwrap_or(0))
            .copied()
            .unwrap_or(1);
        let scaled = fraction
            .checked_mul(unit_nanos)
            .and_then(|value| value.checked_div(divisor))
            .ok_or_else(|| duration_overflow(input))?;
        component = component
            .checked_add(scaled)
            .ok_or_else(|| duration_overflow(input))?;
        total = total
            .checked_add(component)
            .ok_or_else(|| duration_overflow(input))?;
        rest = remaining;
    }
    Ok(total)
}

fn parse_duration_number<'a>(
    input: &str,
    text: &'a str,
) -> Result<(i128, i128, u32, &'a str), Diagnostic> {
    let bytes = text.as_bytes();
    let mut index = 0usize;
    let mut whole: i128 = 0;
    let mut whole_digits: u32 = 0;
    while let Some(byte) = bytes.get(index).copied()
        && byte.is_ascii_digit()
    {
        let digit = i128::from(byte.saturating_sub(b'0'));
        whole = whole
            .checked_mul(10)
            .and_then(|value| value.checked_add(digit))
            .ok_or_else(|| duration_overflow(input))?;
        index = index.saturating_add(1);
        whole_digits = whole_digits.saturating_add(1);
    }
    let mut fraction: i128 = 0;
    let mut fraction_digits: u32 = 0;
    if bytes.get(index).copied() == Some(b'.') {
        index = index.saturating_add(1);
        while let Some(byte) = bytes.get(index).copied()
            && byte.is_ascii_digit()
        {
            if fraction_digits < 18 {
                let digit = i128::from(byte.saturating_sub(b'0'));
                fraction = fraction
                    .checked_mul(10)
                    .and_then(|value| value.checked_add(digit))
                    .ok_or_else(|| duration_overflow(input))?;
                fraction_digits = fraction_digits.saturating_add(1);
            }
            index = index.saturating_add(1);
        }
    }
    if whole_digits == 0 && fraction_digits == 0 {
        return Err(duration_error(input, None));
    }
    let after = text.get(index..).unwrap_or("");
    Ok((whole, fraction, fraction_digits, after))
}

fn duration_unit(rest: &str) -> Option<(i128, &str)> {
    DURATION_UNITS
        .iter()
        .find_map(|&(unit, nanos)| rest.strip_prefix(unit).map(|after| (nanos, after)))
}

fn duration_hint(after: &str) -> Option<&'static str> {
    if after.is_empty() {
        Some("add a unit, e.g. `5m`")
    } else if after.starts_with('d') {
        Some("Go durations have no `d` unit; use `24h`")
    } else {
        None
    }
}

fn duration_error(input: &str, hint: Option<&str>) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::TrailingGarbage)
        .span(whole_span(input))
        .arg("text", "not a Go duration")
        .echo(input);
    if let Some(hint) = hint {
        diagnostic = diagnostic.hint(hint);
    }
    diagnostic
}

fn duration_overflow(input: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::NumberOverflow)
        .span(whole_span(input))
        .arg("field", "duration")
        .echo(input)
}

fn unknown_macro(input: &str, rest: &str) -> Diagnostics {
    let hint = DESCRIPTORS
        .iter()
        .find(|row| row.name.eq_ignore_ascii_case(rest))
        .map(|row| row.name);
    let mut diagnostic = Diagnostic::new(ErrorCode::UnknownMacro)
        .span(whole_span(input))
        .arg("name", rest)
        .echo(input);
    if let Some(hint) = hint {
        diagnostic = diagnostic.hint(hint);
    }
    Diagnostics::one(diagnostic)
}

fn parse_expansion(expansion: &str) -> Result<(CalendarSpec, SyntaxFlags), Diagnostics> {
    let mut notes = Vec::new();
    let fields = split_fields(expansion, 0, expansion.len(), &mut notes);
    if fields.len() != 5 {
        return Err(field_count_error(expansion, fields.len()));
    }
    let five = five_from(&fields)?;
    parse_five(expansion, &five, &mut notes)
}

fn split_fields(
    input: &str,
    start: usize,
    end: usize,
    notes: &mut Vec<ParseNote>,
) -> Vec<RobfigField> {
    let mut fields = Vec::new();
    let Some(slice) = input.get(start..end) else {
        return fields;
    };
    let mut token_start: Option<usize> = None;
    for (offset, character) in slice.char_indices() {
        let absolute = start.saturating_add(offset);
        if character.is_whitespace() {
            if !character.is_ascii() {
                let char_end = absolute.saturating_add(character.len_utf8());
                notes.push(ParseNote {
                    lint: LintId::CP016,
                    span: Span {
                        start: u32::try_from(absolute).unwrap_or(u32::MAX),
                        end: u32::try_from(char_end).unwrap_or(u32::MAX),
                    },
                    fact: format!(
                        "robfig accepts U+{:04X} as a separator; other tools don't",
                        character as u32
                    ),
                });
            }
            if let Some(field_start) = token_start.take() {
                fields.push(RobfigField {
                    start: u32::try_from(field_start).unwrap_or(u32::MAX),
                    end: u32::try_from(absolute).unwrap_or(u32::MAX),
                });
            }
        } else if token_start.is_none() {
            token_start = Some(absolute);
        }
    }
    if let Some(field_start) = token_start {
        fields.push(RobfigField {
            start: u32::try_from(field_start).unwrap_or(u32::MAX),
            end: u32::try_from(end).unwrap_or(u32::MAX),
        });
    }
    fields
}

fn parse_five(
    input: &str,
    fields: &RobfigFive,
    notes: &mut Vec<ParseNote>,
) -> Result<(CalendarSpec, SyntaxFlags), Diagnostics> {
    let minute = parse_field(input, fields.minute, &R_MINUTE, notes)?;
    let hour = parse_field(input, fields.hour, &R_HOUR, notes)?;
    let dom = parse_field(input, fields.dom, &R_DOM, notes)?;
    let month = parse_field(input, fields.month, &R_MONTH, notes)?;
    let dow = parse_field(input, fields.dow, &R_DOW, notes)?;
    let combine = if dom.origin.robfig_star_bit || dow.origin.robfig_star_bit {
        DayCombine::And
    } else {
        DayCombine::Or
    };
    let day = DayRule {
        combine,
        dom: vec![DomItem::Days(bits31(&dom.values)?)],
        dow: vec![DowItem::Days(bits7(&dow.values)?)],
    };
    let calendar = CalendarSpec {
        seconds: bits60(&[0])?,
        minutes: bits60(&minute.values)?,
        hours: bits24(&hour.values)?,
        day,
        months: bits12(&month.values)?,
        years: YearSpec::Any,
        nondeterministic: false,
    };
    let zero = Span { start: 0, end: 0 };
    let flags = SyntaxFlags {
        sec: empty_origin(zero),
        min: minute.origin,
        hour: hour.origin,
        dom: dom.origin,
        month: month.origin,
        dow: dow.origin,
        macro_name: None,
        tz_prefix: false,
        notes: std::mem::take(notes),
    };
    Ok((calendar, flags))
}

fn parse_field(
    input: &str,
    field: RobfigField,
    bounds: &Bounds,
    notes: &mut Vec<ParseNote>,
) -> Result<RobfigParsedField, Diagnostic> {
    let text = field_text(input, field);
    let mut values = Vec::new();
    let mut star_bit = false;
    let mut had_step_gt1 = false;
    for item in split_items(input, field, notes) {
        let parsed = parse_robfig_item(input, item, bounds, notes)?;
        values.extend(parsed.values);
        star_bit |= parsed.star_bit;
        had_step_gt1 |= parsed.step_gt1;
    }
    if bounds.is_dow {
        for value in &mut values {
            if *value == 0 {
                *value = 7;
            }
        }
    }
    Ok(RobfigParsedField {
        values,
        origin: FieldOrigin {
            first_char_star: text.as_bytes().first() == Some(&b'*'),
            is_exact_star_or_q: text == "*" || text == "?",
            had_step_gt1,
            robfig_star_bit: star_bit,
            text: field_span(field),
        },
    })
}

fn split_items(input: &str, field: RobfigField, notes: &mut Vec<ParseNote>) -> Vec<RobfigField> {
    let start = usize::try_from(field.start).unwrap_or(0);
    let end = usize::try_from(field.end).unwrap_or(0);
    let mut items = Vec::new();
    let mut item_start = start;
    let mut index = start;
    while index <= end {
        let at_end = index == end;
        let byte = input.as_bytes().get(index).copied();
        if at_end || byte == Some(b',') {
            if item_start == index {
                let position = u32::try_from(index).unwrap_or(u32::MAX);
                notes.push(ParseNote {
                    lint: LintId::CP016,
                    span: Span {
                        start: position,
                        end: position,
                    },
                    fact: "robfig drops an empty list item".to_string(),
                });
            } else {
                items.push(RobfigField {
                    start: u32::try_from(item_start).unwrap_or(u32::MAX),
                    end: u32::try_from(index).unwrap_or(u32::MAX),
                });
            }
            item_start = index.saturating_add(1);
        }
        index = index.saturating_add(1);
    }
    items
}

fn parse_robfig_item(
    input: &str,
    window: RobfigField,
    bounds: &Bounds,
    notes: &mut Vec<ParseNote>,
) -> Result<RobfigItemResult, Diagnostic> {
    let (head_window, step_window) = split_slash(input, window)?;
    let mut head = parse_head(input, head_window, bounds, notes)?;
    if step_window.is_some() && head.single {
        head.end = bounds.max;
    }
    let step = match step_window {
        Some(window) => parse_step_text(input, window, notes)?,
        None => 1,
    };
    let mut star_bit = head.star;
    if step > 1 {
        star_bit = false;
    }
    check_bounds(input, window, bounds, head.start, head.end, step)?;
    let values = expand_values(input, window, head.start, head.end, step)?;
    Ok(RobfigItemResult {
        values,
        star_bit,
        step_gt1: step > 1,
    })
}

fn split_slash(
    input: &str,
    window: RobfigField,
) -> Result<(RobfigField, Option<RobfigField>), Diagnostic> {
    let start = usize::try_from(window.start).unwrap_or(0);
    let end = usize::try_from(window.end).unwrap_or(0);
    let text = input.get(start..end).unwrap_or("");
    let mut slashes = text.match_indices('/');
    let Some((first, _)) = slashes.next() else {
        return Ok((window, None));
    };
    if slashes.next().is_some() {
        return Err(malformed(input, field_span(window)));
    }
    let head_end = start.saturating_add(first);
    let head = RobfigField {
        start: window.start,
        end: u32::try_from(head_end).unwrap_or(u32::MAX),
    };
    let step_start = head_end.saturating_add(1);
    let step = RobfigField {
        start: u32::try_from(step_start).unwrap_or(u32::MAX),
        end: window.end,
    };
    Ok((head, Some(step)))
}

fn parse_head(
    input: &str,
    window: RobfigField,
    bounds: &Bounds,
    notes: &mut Vec<ParseNote>,
) -> Result<RobfigHead, Diagnostic> {
    let text = field_text(input, window);
    let first_segment = text.split('-').next().unwrap_or("");
    if first_segment == "*" || first_segment == "?" {
        return Ok(star_head(window, text, first_segment, bounds, notes));
    }
    let hyphens = text.bytes().filter(|byte| *byte == b'-').count();
    if hyphens > 1 {
        return Err(malformed(input, field_span(window)));
    }
    if hyphens == 0 {
        let start = parse_value(input, window, bounds, notes)?;
        return Ok(RobfigHead {
            start,
            end: start,
            star: false,
            single: true,
        });
    }
    let Some((dash, _)) = text.match_indices('-').next() else {
        return Err(malformed(input, field_span(window)));
    };
    let window_start = usize::try_from(window.start).unwrap_or(0);
    let dash_abs = window_start.saturating_add(dash);
    let left = RobfigField {
        start: window.start,
        end: u32::try_from(dash_abs).unwrap_or(u32::MAX),
    };
    let right = RobfigField {
        start: u32::try_from(dash_abs.saturating_add(1)).unwrap_or(u32::MAX),
        end: window.end,
    };
    let start = parse_value(input, left, bounds, notes)?;
    let end = parse_value(input, right, bounds, notes)?;
    Ok(RobfigHead {
        start,
        end,
        star: false,
        single: false,
    })
}

fn star_head(
    window: RobfigField,
    text: &str,
    first_segment: &str,
    bounds: &Bounds,
    notes: &mut Vec<ParseNote>,
) -> RobfigHead {
    // R-02 R13: the star head ignores the rest of the hyphen split.
    if first_segment == "?" {
        notes.push(ParseNote {
            lint: LintId::CP016,
            span: Span {
                start: window.start,
                end: window.start.saturating_add(1),
            },
            fact: "robfig accepts ? as *".to_string(),
        });
    }
    if text != "*" && text != "?" {
        notes.push(ParseNote {
            lint: LintId::CP016,
            span: field_span(window),
            fact: "robfig ignores the rest of a range after a star head".to_string(),
        });
    }
    RobfigHead {
        start: bounds.min,
        end: bounds.max,
        star: true,
        single: true,
    }
}

fn parse_value(
    input: &str,
    window: RobfigField,
    bounds: &Bounds,
    notes: &mut Vec<ParseNote>,
) -> Result<u32, Diagnostic> {
    let text = field_text(input, window);
    if text.is_empty() {
        return Err(malformed(input, nonempty(input, field_span(window))));
    }
    let first = text.as_bytes().first().copied();
    match first {
        Some(b'+') => {
            notes.push(ParseNote {
                lint: LintId::CP016,
                span: field_span(window),
                fact: "robfig accepts a leading plus sign in a number".to_string(),
            });
            read_number_segment(input, window, bounds)
        }
        Some(byte) if byte.is_ascii_digit() => read_number_segment(input, window, bounds),
        Some(byte) if byte.is_ascii_alphabetic() => read_name_segment(input, window, bounds),
        _ => Err(malformed(input, nonempty(input, field_span(window)))),
    }
}

fn number_kind(bounds: &Bounds) -> FieldKind {
    FieldKind {
        name: bounds.kind.name,
        lo: 0,
        hi: u32::MAX,
        names: &[],
        name_base: 0,
        below_lo: ErrorCode::OutOfRange,
    }
}

fn read_number_segment(
    input: &str,
    window: RobfigField,
    bounds: &Bounds,
) -> Result<u32, Diagnostic> {
    let mut cursor = Cursor::new(input, window.start);
    let (value, _) = cursor.read_number(&number_kind(bounds), ROBFIG_NUM)?;
    if cursor.position() != window.end {
        return Err(malformed(input, nonempty(input, field_span(window))));
    }
    Ok(value)
}

fn read_name_segment(input: &str, window: RobfigField, bounds: &Bounds) -> Result<u32, Diagnostic> {
    let mut cursor = Cursor::new(input, window.start);
    let Some((value, _)) = cursor.read_name(&bounds.kind)? else {
        return Err(malformed(input, nonempty(input, field_span(window))));
    };
    if cursor.position() != window.end {
        return Err(malformed(input, nonempty(input, field_span(window))));
    }
    Ok(u32::from(value))
}

fn parse_step_text(
    input: &str,
    window: RobfigField,
    notes: &mut Vec<ParseNote>,
) -> Result<u32, Diagnostic> {
    let text = field_text(input, window);
    if text.is_empty() {
        return Err(malformed(input, nonempty(input, field_span(window))));
    }
    match text.as_bytes().first().copied() {
        Some(b'-') => Err(malformed(input, field_span(window))),
        Some(byte) if byte.is_ascii_alphabetic() => Err(e016(input, window.start)),
        _ => {
            if text.as_bytes().first() == Some(&b'+') {
                notes.push(ParseNote {
                    lint: LintId::CP016,
                    span: field_span(window),
                    fact: "robfig accepts a leading plus sign in a step".to_string(),
                });
            }
            let mut cursor = Cursor::new(input, window.start);
            let (step, _) = cursor.read_number(&STEP, ROBFIG_NUM)?;
            if cursor.position() != window.end {
                return Err(malformed(input, nonempty(input, field_span(window))));
            }
            Ok(step)
        }
    }
}

fn check_bounds(
    input: &str,
    window: RobfigField,
    bounds: &Bounds,
    start: u32,
    end: u32,
    step: u32,
) -> Result<(), Diagnostic> {
    let span = field_span(window);
    if start < bounds.min {
        return Err(out_of_range(input, span, bounds, start));
    }
    if end > bounds.max {
        return Err(out_of_range(input, span, bounds, end));
    }
    if start > end {
        return Err(Diagnostic::new(ErrorCode::RangeReversed)
            .span(span)
            .echo(input));
    }
    if step == 0 {
        return Err(Diagnostic::new(ErrorCode::StepZero).span(span).echo(input));
    }
    Ok(())
}

fn expand_values(
    input: &str,
    window: RobfigField,
    start: u32,
    end: u32,
    step: u32,
) -> Result<Vec<u8>, Diagnostic> {
    let mut values = Vec::new();
    let mut value = start;
    while value <= end {
        let Ok(byte) = u8::try_from(value) else {
            return Err(internal(input, window));
        };
        values.push(byte);
        let Some(next) = value.checked_add(step) else {
            break;
        };
        if next > end {
            break;
        }
        value = next;
    }
    Ok(values)
}

fn out_of_range(input: &str, span: Span, bounds: &Bounds, value: u32) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::OutOfRange)
        .span(span)
        .arg("field", bounds.kind.name)
        .arg("value", value.to_string())
        .arg("lo", bounds.min.to_string())
        .arg("hi", bounds.max.to_string())
        .echo(input);
    if bounds.is_dow && value == 7 {
        diagnostic = diagnostic.hint("Vixie uses 7=Sunday; use 0");
    }
    diagnostic
}

fn malformed(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::MalformedRange)
        .span(nonempty(input, span))
        .echo(input)
}

fn nonempty(input: &str, span: Span) -> Span {
    if span.end > span.start {
        return span;
    }
    let at_separator = input
        .as_bytes()
        .get(usize::try_from(span.start).unwrap_or(usize::MAX))
        .is_none_or(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'));
    if span.start > 0 && at_separator {
        Span {
            start: span.start.saturating_sub(1),
            end: span.start,
        }
    } else {
        Span {
            start: span.start,
            end: span.start.saturating_add(1),
        }
    }
}

fn internal(input: &str, window: RobfigField) -> Diagnostic {
    Diagnostic::new(ErrorCode::InternalInvariant)
        .span(field_span(window))
        .arg("why", "robfig field value does not fit a byte")
        .echo(input)
}

fn field_text(input: &str, window: RobfigField) -> &str {
    let start = usize::try_from(window.start).unwrap_or(0);
    let end = usize::try_from(window.end).unwrap_or(0);
    input.get(start..end).unwrap_or("")
}

fn field_span(window: RobfigField) -> Span {
    Span {
        start: window.start,
        end: window.end,
    }
}

// Test ids covered here: T-04-020 T-04-021 T-04-022 T-04-023 T-04-024 T-04-025
// T-04-026 T-04-027 T-04-028 T-04-029 T-04-040 T-04-041 T-04-042 T-04-043 T-04-044
// T-04-045 T-04-046 T-04-047 T-04-048 T-04-049 T-04-050 T-04-051 T-04-060 T-04-062
// T-04-063 T-04-069 T-04-070 T-04-071 T-04-077 T-04-078 T-01-072.
// S3 adds T-04-030 T-04-031 T-04-032 T-04-033 T-04-034 T-04-035.
// S3 zone lookup adds T-04-036 T-04-076; S4 adds T-04-037 T-04-038 T-04-039
// T-04-064 T-04-065 T-04-066.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;
    use proptest::prelude::*;

    fn opts() -> ParseOptions {
        ParseOptions {
            dialect: Dialect::K8s,
            ..ParseOptions::default()
        }
    }

    fn parse_ok(input: &str) -> Schedule {
        parse(input, &opts())
            .unwrap_or_else(|error| panic!("expected success for {input}: {error}"))
    }

    fn parse_err(input: &str) -> Diagnostic {
        parse(input, &opts())
            .expect_err("expected a diagnostic")
            .0
            .into_iter()
            .next()
            .expect("one diagnostic")
    }

    fn parse_as(input: &str, dialect: Dialect) -> Result<Schedule, Diagnostics> {
        parse(
            input,
            &ParseOptions {
                dialect,
                ..ParseOptions::default()
            },
        )
    }

    fn calendar(schedule: &Schedule) -> &CalendarSpec {
        match &schedule.trigger {
            Trigger::Calendar(calendar) => calendar,
            _ => panic!("expected a calendar trigger"),
        }
    }

    fn minutes(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).minutes.iter().collect()
    }

    fn hours(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).hours.iter().collect()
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

    fn combine(schedule: &Schedule) -> DayCombine {
        calendar(schedule).day.combine
    }

    fn has_cp016(schedule: &Schedule) -> bool {
        schedule
            .flags
            .notes
            .iter()
            .any(|note| note.lint == LintId::CP016)
    }

    fn has_cp020(schedule: &Schedule) -> bool {
        schedule
            .flags
            .notes
            .iter()
            .any(|note| note.lint == LintId::CP020)
    }

    fn anchored_period(schedule: &Schedule) -> u64 {
        match &schedule.trigger {
            Trigger::Anchored { period_seconds } => *period_seconds,
            _ => panic!("expected an anchored trigger"),
        }
    }

    /// A ten-minute step is the ordinary robfig step form and keeps the minute set exact.
    #[test]
    fn t_04_020_robfig_ten_minute_step_is_accepted() {
        let schedule = parse_ok("*/10 * * * *");
        assert_eq!(minutes(&schedule), vec![0, 10, 20, 30, 40, 50]);
        assert_eq!(combine(&schedule), DayCombine::And);
        assert!(!schedule.flags.min.robfig_star_bit);
    }

    /// A step greater than one clears the robfig star bit, so DOM * / 2 with Monday is OR.
    #[test]
    fn t_04_021_robfig_step_two_clears_star_bit_to_or() {
        let schedule = parse_ok("0 0 */2 * 1");
        assert_eq!(combine(&schedule), DayCombine::Or);
        assert_eq!(
            dom_bits(&schedule),
            (1u8..=31).step_by(2).collect::<Vec<_>>()
        );
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert!(!schedule.flags.dom.robfig_star_bit);
        assert!(!schedule.flags.dow.robfig_star_bit);
    }

    /// A step of one keeps the star bit, so */1 with Monday stays AND.
    #[test]
    fn t_04_022_robfig_step_one_keeps_star_bit_to_and() {
        let schedule = parse_ok("0 0 */1 * 1");
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert!(schedule.flags.dom.robfig_star_bit);
    }

    /// `*-5` is a star head; robfig ignores the rest of the hyphen split and sets every minute.
    #[test]
    fn t_04_023_robfig_star_head_ignores_range_tail() {
        let schedule = parse_ok("*-5 * * * *");
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert!(schedule.flags.min.robfig_star_bit);
        assert!(has_cp016(&schedule));
    }

    /// `?-3` has the same star-head behaviour as `*-5`, and `?` itself is a CP016 quirk.
    #[test]
    fn t_04_024_robfig_question_head_ignores_range_tail() {
        let schedule = parse_ok("?-3 * * * *");
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert!(schedule.flags.min.robfig_star_bit);
        assert!(has_cp016(&schedule));
    }

    /// A leading plus sign is Atoi-legal in robfig and is recorded as a CP016 quirk.
    #[test]
    fn t_04_025_robfig_leading_plus_is_accepted() {
        let schedule = parse_ok("+5 * * * *");
        assert_eq!(minutes(&schedule), vec![5]);
        assert!(has_cp016(&schedule));
    }

    /// `FieldsFunc(',')` drops empty list items, so 1,,2 is {1,2} plus a CP016 note.
    #[test]
    fn t_04_026_robfig_empty_list_items_are_dropped() {
        let schedule = parse_ok("1,,2 * * * *");
        assert_eq!(minutes(&schedule), vec![1, 2]);
        assert!(has_cp016(&schedule));
    }

    /// A field that is only commas becomes an empty set, which is accepted as never-firing.
    #[test]
    fn t_04_027_robfig_commas_only_give_empty_minutes() {
        let schedule = parse_ok(", * * * *");
        assert!(calendar(&schedule).minutes.is_empty());
        assert!(has_cp016(&schedule));
    }

    /// Go `strings.Fields` accepts U+00A0 as a separator and robfig records the CP016 note.
    #[test]
    fn t_04_028_robfig_nbsp_separator_is_accepted() {
        let schedule = parse_ok("0\u{00a0}0\u{00a0}*\u{00a0}*\u{00a0}*");
        assert_eq!(minutes(&schedule), vec![0]);
        assert_eq!(hours(&schedule), vec![0]);
        assert!(has_cp016(&schedule));
        let note = schedule
            .flags
            .notes
            .iter()
            .find(|note| note.lint == LintId::CP016)
            .expect("one CP016 note");
        assert!(note.fact.contains("U+00A0"), "fact was {}", note.fact);
    }

    /// The K8s NBSP row from MOD-01 is accepted and keeps the CP016 observation.
    #[test]
    fn t_01_072_k8s_nbsp_separator_is_accepted() {
        let schedule = parse_ok("0 0 * * *");
        let nbsp = parse_ok("0\u{00a0}0\u{00a0}*\u{00a0}*\u{00a0}*");
        assert_eq!(calendar(&nbsp).minutes, calendar(&schedule).minutes);
        assert_eq!(calendar(&nbsp).hours, calendar(&schedule).hours);
        assert!(has_cp016(&nbsp));
    }

    /// robfig numbers day-of-week 0-6; 7 is E010 with a Vixie hint.
    #[test]
    fn t_04_029_robfig_dow_seven_is_e010() {
        let diagnostic = parse_err("* * * * 7");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("Vixie uses 7=Sunday; use 0")
        );
    }

    /// Descriptor matching is case-sensitive, so @Daily is an unknown macro.
    #[test]
    fn t_04_040_robfig_daily_wrong_case_is_e022() {
        let diagnostic = parse_err("@Daily");
        assert_eq!(diagnostic.code, ErrorCode::UnknownMacro.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("@daily"));
    }

    /// `@reboot` is not a robfig descriptor and is E022.
    #[test]
    fn t_04_041_robfig_reboot_is_e022() {
        let diagnostic = parse_err("@reboot");
        assert_eq!(diagnostic.code, ErrorCode::UnknownMacro.into());
    }

    /// The robfig parser accepts schedules that can never fire; that is a calendar question.
    #[test]
    fn t_04_042_robfig_february_30_parses() {
        let schedule = parse_ok("0 0 30 2 *");
        assert_eq!(dom_bits(&schedule), vec![30]);
        assert_eq!(
            calendar(&schedule).months.iter().collect::<Vec<_>>(),
            vec![2]
        );
    }

    /// More than one hyphen in a range is a malformed range in robfig.
    #[test]
    fn t_04_043_robfig_too_many_hyphens_is_e014() {
        let diagnostic = parse_err("1-2-3 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::MalformedRange.into());
    }

    /// A zero step is E012 after the range bounds are checked.
    #[test]
    fn t_04_044_robfig_zero_step_is_e012() {
        let diagnostic = parse_err("*/0 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::StepZero.into());
    }

    /// robfig has no wrap-around, so a reversed range is E011.
    #[test]
    fn t_04_045_robfig_reversed_range_is_e011() {
        let diagnostic = parse_err("5-1 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::RangeReversed.into());
    }

    /// Three-letter weekday names cover the full 0-6 range, mapped to ISO weekdays.
    #[test]
    fn t_04_046_robfig_weekday_name_range_is_full_week() {
        let schedule = parse_ok("0 0 * * sun-sat");
        assert_eq!(dow_bits(&schedule), (1u8..=7).collect::<Vec<_>>());
    }

    /// A name can be the N of N/s: mon/2 means 1-6/2, which is Mon, Wed and Fri.
    #[test]
    fn t_04_047_robfig_name_with_step_is_accepted() {
        let schedule = parse_ok("0 0 * * mon/2");
        assert_eq!(dow_bits(&schedule), vec![1, 3, 5]);
    }

    /// A name in the step position is E016.
    #[test]
    fn t_04_048_robfig_name_as_step_is_e016() {
        let diagnostic = parse_err("0 0 * * */mon");
        assert_eq!(diagnostic.code, ErrorCode::NameAsStep.into());
    }

    /// Six fields, including the Quartz year, are E005 in the robfig dialect.
    #[test]
    fn t_04_049_robfig_six_fields_is_e005() {
        let diagnostic = parse_err("0 0 0 29 2 ?");
        assert_eq!(diagnostic.code, ErrorCode::WrongFieldCount.into());
    }

    /// The leap-day schedule parses without a 5-year horizon decision at parse time.
    #[test]
    fn t_04_050_robfig_leap_day_parses() {
        let schedule = parse_ok("0 0 29 2 *");
        assert_eq!(dom_bits(&schedule), vec![29]);
        assert_eq!(
            calendar(&schedule).months.iter().collect::<Vec<_>>(),
            vec![2]
        );
    }

    /// A restricted DOM and DOW have no star bit, so robfig combines them with OR.
    #[test]
    fn t_04_051_robfig_restricted_day_fields_are_or() {
        let schedule = parse_ok("0 0 29 2 1");
        assert_eq!(combine(&schedule), DayCombine::Or);
        assert_eq!(dow_bits(&schedule), vec![1]);
    }

    /// @weekly expands to DOM * and DOW 0, which gives AND and Sunday at midnight.
    #[test]
    fn t_04_069_robfig_weekly_descriptor() {
        let schedule = parse_ok("@weekly");
        assert_eq!(schedule.flags.macro_name, Some("@weekly"));
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![7]);
        assert_eq!(minutes(&schedule), vec![0]);
        assert_eq!(hours(&schedule), vec![0]);
    }

    /// A negative step is not a valid robfig step and is E014.
    #[test]
    fn t_04_070_robfig_negative_step_is_e014() {
        let diagnostic = parse_err("*/-5 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::MalformedRange.into());
    }

    /// 0-6/2 has no DOW star bit but DOM * does, so the days are AND and the set is Sun/Tue/Thu/Sat.
    #[test]
    fn t_04_071_robfig_dow_range_step_keeps_dom_star() {
        let schedule = parse_ok("0 0 * * 0-6/2");
        assert_eq!(combine(&schedule), DayCombine::And);
        assert_eq!(dow_bits(&schedule), vec![2, 4, 6, 7]);
        assert!(!schedule.flags.dow.robfig_star_bit);
        assert!(schedule.flags.dom.robfig_star_bit);
    }

    /// Any item headed by `*` sets the field star bit, even when it is not the first item.
    #[test]
    fn t_04_077_robfig_any_star_item_sets_star_bit() {
        for input in ["0 0 *,1 * 1", "0 0 1,* * 1"] {
            let schedule = parse_ok(input);
            assert_eq!(combine(&schedule), DayCombine::And, "{input}");
            assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
            assert_eq!(dow_bits(&schedule), vec![1]);
            assert!(schedule.flags.dom.robfig_star_bit, "{input}");
        }
    }

    /// A name range with a step is read as 1-5/2, i.e. Mon, Wed and Fri.
    #[test]
    fn t_04_078_robfig_weekday_name_range_with_step() {
        let schedule = parse_ok("0 9 * * MON-FRI/2");
        assert_eq!(dow_bits(&schedule), vec![1, 3, 5]);
        assert_eq!(minutes(&schedule), vec![0]);
        assert_eq!(hours(&schedule), vec![9]);
    }

    /// The star-step divergence table from MOD-04: cronie and robfig differ on */2 day fields.
    #[test]
    fn t_04_063_star_step_divergence() {
        let cronie = parse_as("0 0 */2 * 1", Dialect::Vixie).expect("cronie accepts */2");
        let robfig = parse_as("0 0 */2 * 1", Dialect::K8s).expect("robfig accepts */2");
        assert_eq!(combine(&cronie), DayCombine::And);
        assert_eq!(combine(&robfig), DayCombine::Or);
        assert_eq!(dom_bits(&cronie), (1u8..=31).step_by(2).collect::<Vec<_>>());
        assert_eq!(dom_bits(&robfig), (1u8..=31).step_by(2).collect::<Vec<_>>());

        let cronie_one = parse_as("0 0 */1 * 1", Dialect::Vixie).expect("cronie accepts */1");
        let robfig_one = parse_as("0 0 */1 * 1", Dialect::K8s).expect("robfig accepts */1");
        assert_eq!(combine(&cronie_one), DayCombine::And);
        assert_eq!(combine(&robfig_one), DayCombine::And);

        let cronie_dow = parse_as("0 0 * * */2", Dialect::Vixie).expect("cronie accepts */2 DOW");
        let robfig_dow = parse_as("0 0 * * */2", Dialect::K8s).expect("robfig accepts */2 DOW");
        assert_eq!(combine(&cronie_dow), DayCombine::And);
        assert_eq!(combine(&robfig_dow), DayCombine::And);
        assert_eq!(dow_bits(&robfig_dow), vec![2, 4, 6, 7]);

        assert!(parse_as("* * * * 7", Dialect::Vixie).is_ok());
        assert_eq!(
            parse_as("* * * * 7", Dialect::K8s)
                .expect_err("robfig rejects DOW 7")
                .0[0]
                .code,
            ErrorCode::OutOfRange.into()
        );
        assert_eq!(
            parse_as("*-5 * * * *", Dialect::Vixie)
                .expect_err("cronie rejects *-5")
                .0[0]
                .code,
            ErrorCode::TrailingGarbage.into()
        );
        assert!(parse_as("*-5 * * * *", Dialect::K8s).is_ok());
    }

    fn parse_runtime(input: &str, runtime: Runtime) -> Result<Schedule, Diagnostics> {
        parse(
            input,
            &ParseOptions {
                dialect: Dialect::K8s,
                runtime: Some(runtime),
                ..ParseOptions::default()
            },
        )
    }

    /// A TZ prefix with no ASCII space makes robfig panic; Chronotary returns E033.
    #[test]
    fn t_04_030_robfig_tz_prefix_without_space_is_e033() {
        let diagnostic = parse_err("TZ=0");
        assert_eq!(diagnostic.code, ErrorCode::TzPrefixMalformed.into());
    }

    /// An empty zone text between = and the first space is read as UTC and marked as a prefix.
    #[test]
    fn t_04_031_robfig_empty_cron_tz_prefix_is_utc() {
        let schedule = parse_ok("CRON_TZ= * * * * *");
        assert_eq!(schedule.zone, Some(ZoneSpec::Utc));
        assert!(schedule.flags.tz_prefix);
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    /// A prefix with no fields and no ASCII space is still the robfig panic case E033.
    #[test]
    fn t_04_032_robfig_tz_prefix_without_fields_is_e033() {
        let diagnostic = parse_err("TZ=Asia/Tokyo");
        assert_eq!(diagnostic.code, ErrorCode::TzPrefixMalformed.into());
    }

    /// A well-formed TZ prefix under k8s keeps the zone and records the CP010 flag.
    #[test]
    fn t_04_033_robfig_tz_prefix_keeps_tokyo_zone() {
        let schedule = parse_ok("TZ=Asia/Tokyo 0 9 * * *");
        assert_eq!(schedule.runtime, Runtime::K8s);
        assert_eq!(
            schedule.zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
        assert!(schedule.flags.tz_prefix);
        assert_eq!(minutes(&schedule), vec![0]);
        assert_eq!(hours(&schedule), vec![9]);
    }

    /// The robfig alias keeps the same parse result and zone but skips the k8s validation layer.
    #[test]
    fn t_04_034_robfig_alias_tz_prefix_has_no_k8s_layer() {
        let schedule = parse_runtime("TZ=Asia/Tokyo 0 9 * * *", Runtime::Robfig)
            .expect("robfig alias accepts the prefix");
        assert_eq!(schedule.runtime, Runtime::Robfig);
        assert_eq!(
            schedule.zone,
            Some(ZoneSpec::Iana("Asia/Tokyo".to_string()))
        );
        assert!(schedule.flags.tz_prefix);
    }

    /// Local means the controller's own zone; it is refused as E101 with the timeZone hint.
    #[test]
    fn t_04_035_robfig_local_prefix_is_e101() {
        let diagnostic = parse_err("TZ=Local 0 9 * * *");
        assert_eq!(diagnostic.code, ErrorCode::ZoneFormUnsupported.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("use `spec.timeZone`"));
    }

    /// A TZ prefix with a path-like zone name is E100; robfig never touches the filesystem here.
    #[test]
    fn t_04_036_robfig_parent_path_zone_is_e100() {
        let diagnostic = parse_err("TZ=../etc/passwd 0 9 * * *");
        assert_eq!(diagnostic.code, ErrorCode::BadZone.into());
    }

    /// robfig resolves a listed IANA link to its target, which is what the schedule stores.
    #[test]
    fn robfig_zone_prefix_is_canonicalised_through_the_bundled_tzdb() {
        let schedule = parse_ok("TZ=US/Eastern 0 9 * * *");
        assert_eq!(
            schedule.zone,
            Some(ZoneSpec::Iana("America/New_York".to_string()))
        );
        assert!(schedule.flags.tz_prefix);
    }

    /// robfig rejects 0 and UTC0 as unknown zones with E100 and never panics.
    #[test]
    fn t_04_076_robfig_numeric_zone_names_are_e100() {
        for input in ["TZ=0 * * * * *", "CRON_TZ=UTC0 * * * * *"] {
            let diagnostic = parse_err(input);
            assert_eq!(diagnostic.code, ErrorCode::BadZone.into(), "{input}");
        }
    }

    /// `@every 1h30m` is an anchored trigger of 5,400 seconds and needs an anchor.
    #[test]
    fn t_04_037_robfig_every_hour_and_a_half_is_anchored() {
        let schedule = parse_ok("@every 1h30m");
        assert_eq!(anchored_period(&schedule), 5_400);
        assert!(schedule.needs_anchor());
        assert!(has_cp020(&schedule));
        assert_eq!(schedule.flags.macro_name, Some("@every"));
    }

    /// A sub-second `@every` interval is clamped to one second.
    #[test]
    fn t_04_038_robfig_every_subsecond_is_clamped_to_one_second() {
        let schedule = parse_ok("@every 500ms");
        assert_eq!(anchored_period(&schedule), 1);
        assert!(has_cp020(&schedule));
    }

    /// A negative `@every` interval is clamped to one second and carries CP020.
    #[test]
    fn t_04_039_robfig_every_negative_interval_is_clamped() {
        let schedule = parse_ok("@every -5m");
        assert_eq!(anchored_period(&schedule), 1);
        assert!(has_cp020(&schedule));
    }

    /// `@every 1.5h` parses its decimal fraction to 5,400 seconds.
    #[test]
    fn t_04_064_robfig_every_decimal_hours_is_anchored() {
        let schedule = parse_ok("@every 1.5h");
        assert_eq!(anchored_period(&schedule), 5_400);
    }

    /// `@every 1h0.5s` keeps the whole seconds and truncates the half second.
    #[test]
    fn t_04_065_robfig_every_truncates_subsecond_remainder() {
        let schedule = parse_ok("@every 1h0.5s");
        assert_eq!(anchored_period(&schedule), 3_600);
    }

    /// A day unit is not part of Go durations; `1d` is E006 with the 24h hint.
    #[test]
    fn t_04_066_robfig_every_day_unit_is_e006_with_hint() {
        let diagnostic = parse_err("@every 1d");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("Go durations have no `d` unit; use `24h`")
        );
    }

    /// A bare number is not a Go duration; E006 asks for a unit.
    #[test]
    fn robfig_every_bare_number_is_e006_with_unit_hint() {
        let diagnostic = parse_err("@every 5");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("add a unit, e.g. `5m`"));
    }

    /// The Go duration grammar does not allow two spaces or a trailing space.
    #[test]
    fn robfig_every_extra_space_in_duration_is_e006() {
        for input in ["@every  5m", "@every 5m "] {
            let diagnostic = parse_err(input);
            assert_eq!(
                diagnostic.code,
                ErrorCode::TrailingGarbage.into(),
                "{input}"
            );
        }
    }

    /// A bare `@every` with no duration is an unrecognised descriptor, not an empty interval.
    #[test]
    fn robfig_every_without_duration_is_e022() {
        let diagnostic = parse_err("@every");
        assert_eq!(diagnostic.code, ErrorCode::UnknownMacro.into());
    }

    /// A zero duration is accepted and clamped to one second like any short interval.
    #[test]
    fn robfig_every_zero_is_clamped_to_one_second() {
        let schedule = parse_ok("@every 0");
        assert_eq!(anchored_period(&schedule), 1);
        assert!(has_cp020(&schedule));
    }

    /// Go durations run out at the i64 nanosecond bound; one hour beyond it is E008.
    #[test]
    fn robfig_every_duration_overflow_is_e008() {
        for input in [
            "@every 2562048h",
            "@every 999999999999999999999999999999999999999999h",
        ] {
            let diagnostic = parse_err(input);
            assert_eq!(diagnostic.code, ErrorCode::NumberOverflow.into(), "{input}");
        }
    }

    /// The largest Go duration is accepted and truncated to whole seconds.
    #[test]
    fn robfig_every_max_duration_is_accepted() {
        let schedule = parse_ok("@every 2562047h47m16.854775807s");
        assert_eq!(anchored_period(&schedule), 9_223_372_036);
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
            (lo..=hi, 1u8..=20).prop_map(|(value, step)| format!("{value}/{step}")),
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

    fn arb_robfig_expression() -> impl Strategy<Value = String> {
        (
            arb_field(0, 59, &[]),
            arb_field(0, 23, &[]),
            arb_field(1, 31, &[]),
            arb_field(1, 12, crate::field::MONTH.names),
            arb_field(0, 6, crate::field::DOW.names),
        )
            .prop_map(|(minute, hour, dom, month, dow)| {
                format!("{minute} {hour} {dom} {month} {dow}")
            })
    }

    proptest! {
        #[test]
        fn t_04_060_robfig_render_round_trips(expr in arb_robfig_expression()) {
            let schedule = parse(&expr, &opts()).expect("generated expression must parse");
            let rendered = crate::to_dialect_text(&schedule, Dialect::K8s)
                .expect("generated schedule must render");
            let reparsed = parse(&rendered, &opts()).expect("rendered expression must parse");
            prop_assert_eq!(reparsed.canonical(), schedule.canonical(), "expr {}", expr);
        }
    }

    fn arb_k8s_piece() -> BoxedStrategy<String> {
        prop_oneof![
            4 => any::<char>().prop_map(|character| character.to_string()),
            1 => Just("\u{00a0}".to_string()),
            1 => Just("\u{2003}".to_string()),
            1 => Just("\u{0085}".to_string()),
            1 => Just("\t".to_string()),
            1 => Just("* * * * *".to_string()),
            1 => Just("0 0 */2 * 1".to_string()),
        ]
        .boxed()
    }

    proptest! {
        #[test]
        fn t_04_062_robfig_arbitrary_text_never_panics(
            pieces in prop::collection::vec(arb_k8s_piece(), 0..30),
        ) {
            let input = pieces.concat();
            let result = parse(&input, &opts());
            if let Err(diagnostics) = result {
                prop_assert!(!diagnostics.0.is_empty());
                let diagnostic = diagnostics.0.first().expect("a diagnostic is present");
                prop_assert!(matches!(
                    diagnostic.code,
                    crate::error::Code::E(_) | crate::error::Code::W(_)
                ));
            }
        }
    }

    fn every_period(input: &str) -> u64 {
        match &parse_ok(input).trigger {
            Trigger::Anchored { period_seconds } => *period_seconds,
            other => panic!("expected anchored trigger, got {other:?}"),
        }
    }

    /// The decimal Go duration 1.5h is 5,400 seconds.
    /// T-04-064
    #[test]
    fn t_04_064_every_decimal_hours_becomes_5400_seconds() {
        assert_eq!(every_period("@every 1.5h"), 5_400);
        assert_eq!(every_period("@every 90m"), 5_400);
    }

    /// The sub-second part of 1h0.5s is truncated to 3,600 seconds.
    /// T-04-065
    #[test]
    fn t_04_065_every_subsecond_part_is_truncated() {
        assert_eq!(every_period("@every 1h0.5s"), 3_600);
        assert_eq!(every_period("@every 500ms"), 1);
        assert_eq!(every_period("@every 0"), 1);
    }

    /// A `d` unit is not a Go duration and points at `24h`.
    /// T-04-066
    #[test]
    fn t_04_066_every_day_unit_is_refused_with_a_hour_hint() {
        let diagnostic = parse_err("@every 1d");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("Go durations have no `d` unit; use `24h`")
        );
        let missing = parse_err("@every 5");
        assert_eq!(missing.hint.as_deref(), Some("add a unit, e.g. `5m`"));
        let negative = parse_ok("@every -5m");
        assert!(
            negative
                .flags
                .notes
                .iter()
                .any(|note| note.lint == LintId::CP020)
        );
    }
}
