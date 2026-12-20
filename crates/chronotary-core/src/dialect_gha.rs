//! GitHub Actions parser: five-field grammar and dialect refusals.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::dialect_vixie::{
    bits7, bits12, bits24, bits31, bits60, e006_step, e012, e014, e016, e024, empty_item,
    empty_origin, foreign_quartz, unexpected, whole_span,
};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::field::{DOM, DOW, FieldKind, HOUR, MINUTE, MONTH, STEP, starts_name_candidate};
use crate::ir::{
    CalendarSpec, DayCombine, DayRule, DomItem, DowItem, FieldOrigin, ParseNote, Schedule,
    SyntaxFlags, Trigger, YearSpec,
};
use crate::span::Span;
use crate::tz::{ZoneSpec, lookup};

/// Number shape for GitHub Actions fields.
const GHA_NUM: NumberForm = NumberForm {
    allow_plus: false,
    max_digits: 10,
};

#[derive(Clone, Copy)]
struct Bounds {
    min: u32,
    max: u32,
    kind: FieldKind,
    is_dow: bool,
}

const GHA_MINUTE: Bounds = Bounds {
    min: 0,
    max: 59,
    kind: MINUTE,
    is_dow: false,
};
const GHA_HOUR: Bounds = Bounds {
    min: 0,
    max: 23,
    kind: HOUR,
    is_dow: false,
};
const GHA_DOM: Bounds = Bounds {
    min: 1,
    max: 31,
    kind: DOM,
    is_dow: false,
};
const GHA_MONTH: Bounds = Bounds {
    min: 1,
    max: 12,
    kind: MONTH,
    is_dow: false,
};
const GHA_DOW: Bounds = Bounds {
    min: 0,
    max: 6,
    kind: DOW,
    is_dow: true,
};

#[derive(Clone, Copy)]
struct GhaField {
    start: u32,
    end: u32,
}

struct GhaFive {
    minute: GhaField,
    hour: GhaField,
    dom: GhaField,
    month: GhaField,
    dow: GhaField,
}

struct GhaParsedField {
    values: Vec<u8>,
    origin: FieldOrigin,
}

struct GhaItemResult {
    values: Vec<u8>,
    step_gt1: bool,
}

/// Parse a GitHub Actions schedule expression into the shared IR.
pub(crate) fn parse_gha(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let zone = resolve_zone(input, opts.zone.as_ref())?;
    let trimmed = input.trim_matches(' ');
    if trimmed.starts_with("TZ=") || trimmed.starts_with("CRON_TZ=") {
        return Err(Diagnostics::one(prefix_not_in_dialect(input)));
    }
    if trimmed.starts_with('@') {
        return Err(Diagnostics::one(macro_not_in_dialect(input, trimmed)));
    }
    let fields = split_fields(input)?;
    let (calendar, flags) = parse_five(input, &fields)?;
    let schedule = Schedule {
        dialect: Dialect::Gha,
        runtime: opts.runtime.unwrap_or(Runtime::Gha),
        trigger: Trigger::Calendar(calendar),
        flags,
        zone,
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn resolve_zone(input: &str, zone: Option<&ZoneSpec>) -> Result<Option<ZoneSpec>, Diagnostics> {
    match zone {
        None => Ok(None),
        Some(ZoneSpec::Utc | ZoneSpec::Fixed { .. }) => Ok(zone.cloned()),
        Some(ZoneSpec::Iana(name)) => {
            if name.is_empty()
                || name.eq_ignore_ascii_case("Local")
                || name.eq_ignore_ascii_case("UTC")
            {
                // DIV-GHA-02: mirror actionlint and refuse bare UTC/Local/empty zone names.
                return Err(Diagnostics::one(
                    Diagnostic::new(ErrorCode::ZoneFormUnsupported)
                        .span(whole_span(input))
                        .hint("use `Etc/UTC`")
                        .echo(input),
                ));
            }
            match lookup(name) {
                Ok((resolved, _warnings)) => Ok(Some(resolved.spec().clone())),
                Err(mut diagnostic) => {
                    diagnostic.span = Some(whole_span(input));
                    diagnostic = diagnostic.echo(input);
                    Err(Diagnostics::one(diagnostic))
                }
            }
        }
    }
}

fn prefix_not_in_dialect(input: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::NotInDialect)
        .span(whole_span(input))
        .hint("timezone:")
        .echo(input)
}

fn macro_not_in_dialect(input: &str, trimmed: &str) -> Diagnostic {
    if trimmed.starts_with("@every") {
        return Diagnostic::new(ErrorCode::ForeignToken)
            .span(whole_span(input))
            .hint("--dialect k8s")
            .echo(input);
    }
    Diagnostic::new(ErrorCode::MacroNotInDialect)
        .span(whole_span(input))
        .hint("GitHub Actions has no @macros; write five fields")
        .echo(input)
}

fn split_fields(input: &str) -> Result<GhaFive, Diagnostics> {
    let bytes = input.as_bytes();
    let start = bytes
        .iter()
        .position(|byte| *byte != b' ')
        .unwrap_or(bytes.len());
    let end = bytes
        .iter()
        .rposition(|byte| *byte != b' ')
        .map_or(start, |index| index.saturating_add(1));
    let mut fields = Vec::new();
    let mut index = start;
    while index < end {
        while matches!(bytes.get(index).copied(), Some(b' ')) {
            index = index.saturating_add(1);
        }
        if index >= end {
            break;
        }
        let field_start = index;
        while matches!(bytes.get(index).copied(), Some(byte) if byte != b' ') {
            index = index.saturating_add(1);
        }
        fields.push(GhaField {
            start: u32::try_from(field_start).unwrap_or(u32::MAX),
            end: u32::try_from(index).unwrap_or(u32::MAX),
        });
    }
    if fields.len() != 5 {
        let mut diagnostic = Diagnostic::new(ErrorCode::WrongFieldCount)
            .span(whole_span(input))
            .arg("n", "5")
            .arg("found", fields.len().to_string())
            .echo(input);
        let hint = match fields.len() {
            4 => Some("missing day-of-week?"),
            6 => Some("GitHub Actions cron has five fields"),
            _ => None,
        };
        if let Some(hint) = hint {
            diagnostic = diagnostic.hint(hint);
        }
        return Err(Diagnostics::one(diagnostic));
    }
    let [minute, hour, dom, month, dow] = fields.as_slice() else {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::InternalInvariant,
        )));
    };
    Ok(GhaFive {
        minute: *minute,
        hour: *hour,
        dom: *dom,
        month: *month,
        dow: *dow,
    })
}

fn parse_five(input: &str, fields: &GhaFive) -> Result<(CalendarSpec, SyntaxFlags), Diagnostics> {
    let minute = parse_field(input, fields.minute, &GHA_MINUTE)?;
    let hour = parse_field(input, fields.hour, &GHA_HOUR)?;
    let dom = parse_field(input, fields.dom, &GHA_DOM)?;
    let month = parse_field(input, fields.month, &GHA_MONTH)?;
    let dow = parse_field(input, fields.dow, &GHA_DOW)?;
    let combine = if dom.origin.first_char_star || dow.origin.first_char_star {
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
        notes: Vec::<ParseNote>::new(),
    };
    Ok((calendar, flags))
}

fn parse_field(
    input: &str,
    field: GhaField,
    bounds: &Bounds,
) -> Result<GhaParsedField, Diagnostic> {
    let start = usize::try_from(field.start).unwrap_or(0);
    let end = usize::try_from(field.end).unwrap_or(0);
    let text = input.get(start..end).unwrap_or("");
    let mut cursor = Cursor::new(input, field.start);
    let mut values = Vec::new();
    let mut had_step_gt1 = false;
    let mut first_item = true;
    loop {
        let item_start = cursor.position();
        if !first_item && matches!(cursor.peek(), None | Some(b',' | b' ')) {
            return Err(empty_item(input, &cursor, item_start));
        }
        let item = parse_item(input, &mut cursor, bounds, item_start)?;
        values.extend(item.values);
        had_step_gt1 |= item.step_gt1;
        match cursor.peek() {
            Some(b',') => {
                cursor.eat(b',');
                first_item = false;
            }
            None | Some(b' ') => break,
            _ => return Err(unexpected(input, &cursor, &bounds.kind, item_start)),
        }
    }
    if bounds.is_dow {
        for value in &mut values {
            if *value == 0 {
                *value = 7;
            }
        }
    }
    Ok(GhaParsedField {
        values,
        origin: FieldOrigin {
            first_char_star: text.as_bytes().first() == Some(&b'*'),
            is_exact_star_or_q: text == "*" || text == "?",
            had_step_gt1,
            robfig_star_bit: false,
            text: Span {
                start: field.start,
                end: field.end,
            },
        },
    })
}

fn parse_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
) -> Result<GhaItemResult, Diagnostic> {
    match cursor.peek() {
        Some(b'*') => parse_star_item(input, cursor, bounds, item_start),
        Some(b'W') if starts_name_candidate(input, cursor, &bounds.kind) => {
            parse_range_item(input, cursor, bounds, item_start)
        }
        Some(b'?' | b'#' | b'L' | b'W' | b'H') => Err(foreign_quartz(input, cursor, item_start)),
        Some(b'$') => Err(e024(input, cursor, item_start)),
        Some(b'-' | b'~') => Err(e014(input, cursor, item_start)),
        Some(b',') | None => Err(empty_item(input, cursor, item_start)),
        Some(byte) if byte.is_ascii_digit() || byte.is_ascii_alphabetic() => {
            parse_range_item(input, cursor, bounds, item_start)
        }
        Some(_) => Err(e014(input, cursor, item_start)),
    }
}

fn parse_star_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
) -> Result<GhaItemResult, Diagnostic> {
    cursor.eat(b'*');
    let step = if cursor.eat(b'/') {
        parse_step(input, cursor)?
    } else {
        1
    };
    match cursor.peek() {
        Some(b'/') => Err(e014(input, cursor, item_start)),
        Some(b'?' | b'#' | b'L' | b'W') => Err(foreign_quartz(input, cursor, item_start)),
        Some(b',' | b' ') | None => emit_item(
            input, cursor, bounds, item_start, bounds.min, bounds.max, step,
        ),
        _ => Err(unexpected(input, cursor, &bounds.kind, item_start)),
    }
}

fn parse_range_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
) -> Result<GhaItemResult, Diagnostic> {
    let lo = parse_value(input, cursor, bounds, item_start)?;
    let mut hi = lo;
    let mut has_range = false;
    if cursor.eat(b'-') {
        has_range = true;
        hi = parse_value(input, cursor, bounds, item_start)?;
    }
    if cursor.eat(b'/') {
        let step = parse_step(input, cursor)?;
        if !has_range {
            hi = bounds.max;
        }
        return finish_item(input, cursor, bounds, item_start, lo, hi, step);
    }
    if has_range {
        return finish_item(input, cursor, bounds, item_start, lo, hi, 1);
    }
    match cursor.peek() {
        Some(b',' | b' ') | None => emit_item(input, cursor, bounds, item_start, lo, lo, 1),
        Some(b'?' | b'#' | b'L' | b'W') => Err(foreign_quartz(input, cursor, item_start)),
        Some(b'-') => Err(e014(input, cursor, item_start)),
        _ => Err(unexpected(input, cursor, &bounds.kind, item_start)),
    }
}

fn finish_item(
    input: &str,
    cursor: &Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
    lo: u32,
    hi: u32,
    step: u32,
) -> Result<GhaItemResult, Diagnostic> {
    match cursor.peek() {
        Some(b'/' | b'-') => Err(e014(input, cursor, item_start)),
        Some(b'?' | b'#' | b'L' | b'W') => Err(foreign_quartz(input, cursor, item_start)),
        Some(b',' | b' ') | None => emit_item(input, cursor, bounds, item_start, lo, hi, step),
        _ => Err(unexpected(input, cursor, &bounds.kind, item_start)),
    }
}

fn parse_value(
    input: &str,
    cursor: &mut Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
) -> Result<u32, Diagnostic> {
    match cursor.peek() {
        Some(byte) if byte.is_ascii_digit() => {
            let (value, span) = cursor.read_number(&bounds.kind, GHA_NUM)?;
            if value > bounds.max {
                return Err(out_of_range(input, span, bounds, value));
            }
            Ok(value)
        }
        Some(byte) if byte.is_ascii_alphabetic() => match cursor.read_name(&bounds.kind) {
            Ok(Some((value, span))) => {
                let value = u32::from(value);
                if value > bounds.max {
                    return Err(out_of_range(input, span, bounds, value));
                }
                Ok(value)
            }
            Ok(None) => Err(e014(input, cursor, item_start)),
            Err(error) => Err(error),
        },
        _ => Err(e014(input, cursor, item_start)),
    }
}

fn parse_step(input: &str, cursor: &mut Cursor<'_>) -> Result<u32, Diagnostic> {
    let start = cursor.position();
    match cursor.peek() {
        Some(byte) if byte.is_ascii_alphabetic() => Err(e016(input, start)),
        Some(byte) if byte.is_ascii_digit() => {
            let (step, _) = cursor.read_number(&STEP, GHA_NUM)?;
            if step == 0 {
                return Err(e012(input, cursor, start));
            }
            Ok(step)
        }
        Some(b'/') => Err(e014(input, cursor, start)),
        _ => Err(e006_step(input, cursor, start)),
    }
}

fn emit_item(
    input: &str,
    cursor: &Cursor<'_>,
    bounds: &Bounds,
    item_start: u32,
    lo: u32,
    hi: u32,
    step: u32,
) -> Result<GhaItemResult, Diagnostic> {
    let span = cursor.span_from(item_start);
    if lo < bounds.min || lo > bounds.max || hi < bounds.min || hi > bounds.max {
        let value = if lo < bounds.min || lo > bounds.max {
            lo
        } else {
            hi
        };
        return Err(out_of_range(input, span, bounds, value));
    }
    if lo > hi {
        return Err(Diagnostic::new(ErrorCode::RangeReversed)
            .span(span)
            .echo(input));
    }
    let mut values = Vec::new();
    let mut value = lo;
    loop {
        let Ok(byte) = u8::try_from(value) else {
            return Err(Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "gha field value does not fit a byte"));
        };
        values.push(byte);
        let Some(next) = value.checked_add(step) else {
            break;
        };
        if next > hi {
            break;
        }
        value = next;
    }
    Ok(GhaItemResult {
        values,
        step_gt1: step > 1,
    })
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
        // R-02 G7: GitHub documents 0-6; 7 is the vixie/cronie Sunday extension.
        diagnostic = diagnostic.hint("GitHub documents 0-6; 7 is accepted by cronie");
    }
    diagnostic
}

// Test ids covered here: T-04-001 T-04-002 T-04-003 T-04-004 T-04-005 T-04-006
// T-04-007 T-04-008 T-04-009 T-04-010 T-04-011 T-04-012 T-04-013 T-04-014
// T-04-072 T-04-073 T-04-074 T-04-075.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn opts() -> ParseOptions {
        ParseOptions {
            dialect: Dialect::Gha,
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

    fn parse_zone(input: &str, name: &str) -> Result<Schedule, Diagnostics> {
        parse(
            input,
            &ParseOptions {
                dialect: Dialect::Gha,
                zone: Some(ZoneSpec::Iana(name.to_string())),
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

    fn months(schedule: &Schedule) -> Vec<u8> {
        calendar(schedule).months.iter().collect()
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

    /// GitHub Actions uses the five documented fields and POSIX OR semantics.
    #[test]
    fn t_04_001_gha_weekday_range_is_and_with_star_dom() {
        let schedule = parse_ok("30 5 * * 1-5");
        assert_eq!(schedule.dialect, Dialect::Gha);
        assert_eq!(schedule.runtime, Runtime::Gha);
        assert_eq!(minutes(&schedule), vec![30]);
        assert_eq!(hours(&schedule), vec![5]);
        assert_eq!(dom_bits(&schedule), (1u8..=31).collect::<Vec<_>>());
        assert_eq!(dow_bits(&schedule), vec![1, 2, 3, 4, 5]);
        assert_eq!(combine(&schedule), DayCombine::And);
        assert!(schedule.zone.is_none());
    }

    /// The documented `20/15` example starts at 20 and steps by 15 to the field maximum.
    #[test]
    fn t_04_002_gha_step_from_start_value() {
        let schedule = parse_ok("20/15 * * * *");
        assert_eq!(minutes(&schedule), vec![20, 35, 50]);
        assert!(!schedule.flags.min.first_char_star);
    }

    /// GitHub documents day-of-week 0-6; the cronie 7 extension is refused with a hint.
    #[test]
    fn t_04_003_gha_dow_seven_is_e010_with_hint() {
        let diagnostic = parse_err("0 0 * * 7");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("GitHub documents 0-6; 7 is accepted by cronie")
        );
    }

    /// GitHub Actions defines no @macros, so @daily is a dialect error rather than a macro.
    #[test]
    fn t_04_004_gha_macro_is_e023() {
        let diagnostic = parse_err("@daily");
        assert_eq!(diagnostic.code, ErrorCode::MacroNotInDialect.into());
    }

    /// `?` is Quartz/Kubernetes syntax and is refused by the GitHub Actions grammar.
    #[test]
    fn t_04_005_gha_question_mark_is_e020() {
        let diagnostic = parse_err("0 0 ? * MON");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
    }

    /// `L` is Quartz syntax and is refused by the GitHub Actions grammar.
    #[test]
    fn t_04_006_gha_last_is_e020() {
        let diagnostic = parse_err("0 0 L * *");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
    }

    /// GitHub Actions has exactly five fields, so six fields are E005.
    #[test]
    fn t_04_007_gha_six_fields_is_e005() {
        let diagnostic = parse_err("0 0 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::WrongFieldCount.into());
    }

    /// `timezone:` is the GitHub Actions mechanism; a TZ prefix is refused with that hint.
    #[test]
    fn t_04_008_gha_cron_tz_prefix_is_e021_with_timezone_hint() {
        let diagnostic = parse_err("CRON_TZ=UTC 0 0 * * *");
        assert_eq!(diagnostic.code, ErrorCode::NotInDialect.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("timezone:"));
    }

    /// Lower-case month and weekday names are accepted by the case-insensitive name table.
    #[test]
    fn t_04_009_gha_lowercase_names_are_accepted() {
        let schedule = parse_ok("0 0 * jan mon");
        assert_eq!(months(&schedule), vec![1]);
        assert_eq!(dow_bits(&schedule), vec![1]);
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    /// Upper-case WED must reach the name table, not the Quartz `W` token.
    #[test]
    fn t_04_009_gha_uppercase_wednesday_name_is_accepted() {
        let schedule = parse_ok("0 0 * * WED");
        assert_eq!(dow_bits(&schedule), vec![3]);
        let range = parse_ok("0 0 * * WED-FRI");
        assert_eq!(dow_bits(&range), vec![3, 4, 5]);
    }

    /// `*/1` is accepted; its five-minute lint is a separate rule, not a parse error.
    #[test]
    fn t_04_010_gha_star_step_one_is_accepted() {
        let schedule = parse_ok("*/1 * * * *");
        assert_eq!(minutes(&schedule), (0u8..=59).collect::<Vec<_>>());
        assert!(schedule.flags.min.first_char_star);
        assert!(!schedule.flags.min.had_step_gt1);
    }

    /// A list of minutes is accepted and the day fields combine with And because DOW is `*`.
    #[test]
    fn t_04_011_gha_minute_list_is_accepted() {
        let schedule = parse_ok("0,3 0 1 1 *");
        assert_eq!(minutes(&schedule), vec![0, 3]);
        assert_eq!(hours(&schedule), vec![0]);
        assert_eq!(dom_bits(&schedule), vec![1]);
        assert_eq!(months(&schedule), vec![1]);
        assert_eq!(dow_bits(&schedule), (1u8..=7).collect::<Vec<_>>());
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    /// The actionlint zone refusals are E101 for empty, Local and bare UTC names.
    #[test]
    fn t_04_014_gha_zone_forms_are_e101() {
        for name in ["Local", "local", "", "utc", "UTC"] {
            let error = parse_zone("30 5 * * 1-5", name).expect_err("zone must be refused");
            let diagnostic = error.0.into_iter().next().expect("one diagnostic");
            assert_eq!(
                diagnostic.code,
                ErrorCode::ZoneFormUnsupported.into(),
                "zone {name:?}"
            );
            assert_eq!(diagnostic.hint.as_deref(), Some("use `Etc/UTC`"));
        }
        let accepted = parse_zone("30 5 * * 1-5", "America/New_York")
            .expect("a real IANA name must be accepted");
        assert_eq!(
            accepted.zone,
            Some(ZoneSpec::Iana("America/New_York".to_string()))
        );
    }

    /// A zoned GitHub Actions schedule resolves a spring-forward gap to the transition instant.
    #[test]
    fn t_04_012_gha_timezone_gap_advances_to_the_transition() {
        let schedule =
            parse_zone("30 2 * * *", "America/New_York").expect("a zoned gha schedule parses");
        assert_eq!(
            schedule.zone,
            Some(ZoneSpec::Iana("America/New_York".to_string()))
        );
        let (zone, _) = lookup("America/New_York").expect("the zone is in the bundled tzdb");
        let row = crate::tz::default_row(schedule.runtime, &zone).expect("gha has a row");
        assert_eq!(row.id, "gha-tz");
        let wall = crate::cal::days_from_civil(2027, 3, 14) * 86_400 + 2 * 3_600 + 30 * 60;
        let mut cache = crate::tz::TransitionCache::new(&zone);
        let result = crate::tz::resolve(wall, &zone, row, crate::ir::DstClass::Fixed, &mut cache);
        match result {
            crate::tz::Resolved::One(instant, note) => {
                assert_eq!(
                    instant,
                    "2027-03-14T07:00:00Z"
                        .parse::<jiff::Timestamp>()
                        .expect("the instant parses")
                        .as_second()
                );
                assert_eq!(
                    note,
                    Some(crate::tz::DstNote::AtTransition { row: "gha-tz" })
                );
            }
            other => panic!("expected one instant, got {other:?}"),
        }
    }

    /// A zoned GitHub Actions schedule labels a fall-back fold as runtime-dependent.
    #[test]
    fn t_04_013_gha_timezone_fold_is_runtime_dependent() {
        let schedule =
            parse_zone("30 1 * * *", "America/New_York").expect("a zoned gha schedule parses");
        let (zone, _) = lookup("America/New_York").expect("the zone is in the bundled tzdb");
        let row = crate::tz::default_row(schedule.runtime, &zone).expect("gha has a row");
        assert_eq!(row.id, "gha-tz");
        let wall = crate::cal::days_from_civil(2027, 11, 7) * 86_400 + 3_600 + 30 * 60;
        let mut cache = crate::tz::TransitionCache::new(&zone);
        let result = crate::tz::resolve(wall, &zone, row, crate::ir::DstClass::Fixed, &mut cache);
        assert!(matches!(result, crate::tz::Resolved::RuntimeDependent(_)));
    }

    /// A GHA schedule without a zone stays UTC, so the policy row is `utc`.
    #[test]
    fn gha_without_timezone_uses_the_utc_row() {
        let schedule = parse_ok("30 5 * * 1-5");
        assert!(schedule.zone.is_none());
        let utc = lookup("UTC").expect("UTC is a zone").0;
        assert_eq!(
            crate::tz::default_row(schedule.runtime, &utc)
                .expect("gha has a utc row")
                .id,
            "utc"
        );
    }

    /// `Etc/UTC` is accepted by GHA and resolves to the fixed UTC row, not gha-tz.
    #[test]
    fn gha_etc_utc_is_accepted_as_a_fixed_zone() {
        let schedule = parse_zone("30 5 * * 1-5", "Etc/UTC").expect("Etc/UTC is accepted");
        assert_eq!(schedule.zone, Some(ZoneSpec::Utc));
        let utc = lookup("UTC").expect("UTC is a zone").0;
        assert_eq!(
            crate::tz::default_row(schedule.runtime, &utc)
                .expect("fixed zones use utc")
                .id,
            "utc"
        );
    }

    /// A zone name missing from the bundled tzdb is E100, never silently accepted.
    #[test]
    fn gha_unknown_zone_is_e100() {
        for name in ["Mars/Olympus", "../etc/passwd", "America/New_Yorkk"] {
            let error = parse_zone("30 5 * * 1-5", name).expect_err("unknown zone is refused");
            let diagnostic = error.0.into_iter().next().expect("one diagnostic");
            assert_eq!(diagnostic.code, ErrorCode::BadZone.into(), "zone {name:?}");
        }
    }

    /// `SUN-SAT` is the full documented weekday range 0-6.
    #[test]
    fn t_04_072_gha_dow_name_range_is_full_week() {
        let schedule = parse_ok("0 0 * * SUN-SAT");
        assert_eq!(dow_bits(&schedule), (1u8..=7).collect::<Vec<_>>());
        assert_eq!(combine(&schedule), DayCombine::And);
    }

    /// GitHub Actions YAML strings separate fields with spaces only, so TAB is E003.
    #[test]
    fn t_04_073_gha_tab_is_e003() {
        let diagnostic = parse_err("0\t0\t*\t*\t*");
        assert_eq!(diagnostic.code, ErrorCode::ControlChar.into());
    }

    /// A five-minute step is accepted; the minimum-interval lint belongs to MOD-14.
    #[test]
    fn t_04_074_gha_five_minute_step_is_accepted() {
        let schedule = parse_ok("*/5 * * * *");
        assert_eq!(
            minutes(&schedule),
            (0u8..=59).step_by(5).collect::<Vec<_>>()
        );
        assert!(schedule.flags.min.had_step_gt1);
    }

    /// A four-minute step parses; the CP007 lint is computed later from the firing set.
    #[test]
    fn t_04_075_gha_four_minute_step_is_accepted() {
        let schedule = parse_ok("*/4 * * * *");
        assert_eq!(
            minutes(&schedule),
            (0u8..=59).step_by(4).collect::<Vec<_>>()
        );
    }

    /// `@every` is Kubernetes syntax and gets the k8s hint, not the generic macro error.
    #[test]
    fn gha_every_macro_is_e020_with_k8s_hint() {
        let diagnostic = parse_err("@every 5m");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("--dialect k8s"));
    }
}
