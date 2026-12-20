//! Quartz 2.5.2 strict parser: numeric fields with wrap ranges, L/W/# day rules and years.

use crate::cursor::{Cursor, NumberForm};
use crate::dialect::{Dialect, ParseOptions};
use crate::error::{Code, Diagnostic, Diagnostics, ErrorCode, WarningCode};
use crate::field::{DOM, FieldKind, HOUR, MINUTE, MONTH, STEP};
use crate::ir::{
    Bits7, Bits31, CalendarSpec, DayCombine, DayRule, DomItem, DowItem, FieldOrigin, LintId,
    NearestWeekdayBase, ParseNote, Schedule, SyntaxFlags, Trigger, Weekday, YearSpec,
    weekday_from_dialect,
};
use crate::span::Span;

/// Quartz numbers are digits only, with no sign.
const QUARTZ_NUM: NumberForm = NumberForm {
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

/// Quartz weekdays are SUN=1..SAT=7; the L-suffixed names follow so `read_name`
/// can read `dL` without a hand-written name reader.
const QUARTZ_DOW: FieldKind = FieldKind {
    name: "day-of-week",
    lo: 1,
    hi: 7,
    names: &[
        "sun", "mon", "tue", "wed", "thu", "fri", "sat", "sunl", "monl", "tuel", "wedl", "thul",
        "fril", "satl",
    ],
    name_base: 1,
    below_lo: ErrorCode::WeekdayZero,
};

const YEAR: FieldKind = FieldKind {
    name: "year",
    lo: 1970,
    hi: 2199,
    names: &[],
    name_base: 0,
    below_lo: ErrorCode::YearOutOfRange,
};

/// Whether the dialect's year field is optional or required.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum YearField {
    /// Quartz accepts 6 fields and an optional 7th.
    Optional,
    /// `EventBridge` always needs the year field.
    Required,
}

/// How a step (`*/n`, `a-b/n`) is treated.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepPolicy {
    /// Accepted silently.
    Allow,
    /// Accepted with W006 because AWS does not document it.
    Warn,
}

/// The feature mask that turns the Quartz grammar into the AWS cron profile.
#[derive(Clone, Copy, Debug)]
pub(crate) struct QuartzProfile {
    /// Whether the first field is seconds.
    pub seconds_field: bool,
    /// Whether the year field is optional.
    pub year_field: YearField,
    /// How step syntax is treated.
    pub step: StepPolicy,
    /// Whether `L-n` is allowed in day-of-month.
    pub dom_l_minus: bool,
    /// Whether `LW` is allowed in day-of-month.
    pub dom_lw: bool,
    /// Whether `nW` may appear in a day-of-month list or range.
    pub w_in_list: bool,
    /// Whether `/` is allowed in day-of-week.
    pub dow_step: bool,
    /// Whether `#` may appear in a day-of-week list.
    pub hash_in_list: bool,
}

/// Quartz 2.5.2 keeps every feature permissive.
pub(crate) const QUARTZ: QuartzProfile = QuartzProfile {
    seconds_field: true,
    year_field: YearField::Optional,
    step: StepPolicy::Allow,
    dom_l_minus: true,
    dom_lw: true,
    w_in_list: true,
    dow_step: true,
    hash_in_list: false,
};

/// AWS `EventBridge` cron is a restricted Quartz profile (MOD-06 §18.1).
pub(crate) const AWS: QuartzProfile = QuartzProfile {
    seconds_field: false,
    year_field: YearField::Required,
    step: StepPolicy::Warn,
    dom_l_minus: false,
    dom_lw: false,
    w_in_list: false,
    dow_step: false,
    hash_in_list: false,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum QuartzField {
    Second,
    Minute,
    Hour,
    Dom,
    Month,
    Dow,
}

impl QuartzField {
    fn kind(self) -> &'static FieldKind {
        match self {
            Self::Second => &SECOND,
            Self::Minute => &MINUTE,
            Self::Hour => &HOUR,
            Self::Dom => &DOM,
            Self::Month => &MONTH,
            Self::Dow => &QUARTZ_DOW,
        }
    }

    fn step_limit(self) -> u32 {
        match self {
            Self::Second | Self::Minute => 59,
            Self::Hour => 23,
            Self::Dom => 31,
            Self::Month => 12,
            Self::Dow => 7,
        }
    }

    fn modulus(self) -> u32 {
        match self {
            Self::Second | Self::Minute => 60,
            Self::Hour => 24,
            Self::Dom => 31,
            Self::Month => 12,
            Self::Dow => 7,
        }
    }

    fn is_one_based(self) -> bool {
        matches!(self, Self::Dom | Self::Month | Self::Dow)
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
    is_name: bool,
    span: Span,
}

struct NumericItem {
    values: Vec<u8>,
    step_gt1: bool,
    notes: Vec<ParseNote>,
}

enum DomOutcome {
    Plain(NumericItem),
    Special(DomItem),
}

enum DowOutcome {
    Plain(NumericItem),
    Special(DowItem),
    LAlone,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DayFieldKind {
    Question,
    Star,
    Restricted,
}

struct ParsedPlain {
    values: Vec<u8>,
    origin: FieldOrigin,
    notes: Vec<ParseNote>,
}

struct ParsedDom {
    kind: DayFieldKind,
    items: Vec<DomItem>,
    origin: FieldOrigin,
    notes: Vec<ParseNote>,
}

struct ParsedDow {
    kind: DayFieldKind,
    items: Vec<DowItem>,
    origin: FieldOrigin,
    notes: Vec<ParseNote>,
}

struct ParsedYear {
    years: YearSpec,
    notes: Vec<ParseNote>,
}

/// Parse a Quartz expression into the shared IR.
pub(crate) fn parse_quartz(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let upper = input.to_ascii_uppercase();
    let result = parse_profile_upper(input, &upper, opts, QUARTZ, Dialect::Quartz);
    result.map_err(|mut diagnostics| {
        for diagnostic in &mut diagnostics.0 {
            if diagnostic.code == Code::E(ErrorCode::WeekdayZero) && diagnostic.hint.is_none() {
                diagnostic.hint = Some("Quartz SUN=1; 0 is Vixie/Spring numbering".to_owned());
            }
            if diagnostic.echo.is_some() {
                diagnostic.echo = Some(crate::escape::escape_for_display(input).into_owned());
            }
        }
        diagnostics
    })
}

/// Parse the body of an `EventBridge` `cron(...)` wrapper through the AWS profile.
pub(crate) fn parse_aws_cron(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let upper = input.to_ascii_uppercase();
    let result = parse_profile_upper(input, &upper, opts, AWS, Dialect::Aws);
    result.map_err(|mut diagnostics| {
        for diagnostic in &mut diagnostics.0 {
            if diagnostic.code == Code::E(ErrorCode::WeekdayZero) && diagnostic.hint.is_none() {
                diagnostic.hint = Some("AWS SUN=1; 0 is Vixie/Spring numbering".to_owned());
            }
            if diagnostic.echo.is_some() {
                diagnostic.echo = Some(crate::escape::escape_for_display(input).into_owned());
            }
        }
        diagnostics
    })
}

/// The W003 year-horizon warning for a parsed Quartz schedule.
///
/// Real Quartz stops at its JVM load year + 100, which core cannot read; the
/// caller supplies the load year so the warning stays a pure function.
pub(crate) fn year_horizon_warning(schedule: &Schedule, load_year: u16) -> Option<Diagnostic> {
    let Trigger::Calendar(calendar) = &schedule.trigger else {
        return None;
    };
    let horizon = load_year.saturating_add(100);
    let reached = match &calendar.years {
        YearSpec::Any => true,
        YearSpec::Set(years) => years.iter().any(|year| *year > horizon),
    };
    if reached {
        Some(w003_diagnostic(schedule.flags.dow.text))
    } else {
        None
    }
}

fn w003_diagnostic(span: Span) -> Diagnostic {
    Diagnostic::new(WarningCode::QuartzMaxYear)
        .span(span)
        .hint("Quartz stops at its own start year + 100, so this would never run there")
}

fn w003_note(span: Span) -> ParseNote {
    ParseNote {
        lint: LintId::CP017,
        span,
        fact: "Quartz stops at its own start year + 100, so this would never run there".to_owned(),
    }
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

fn at_field_end(cursor: &Cursor<'_>, token: Token) -> bool {
    cursor.position() >= token.end
}

fn peek_is(cursor: &Cursor<'_>, token: Token, byte: u8) -> bool {
    !at_field_end(cursor, token) && cursor.peek() == Some(byte)
}

fn internal_diagnostic(why: &'static str) -> Diagnostic {
    Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why)
}

fn e005(input: &str, found: usize, profile: QuartzProfile) -> Diagnostic {
    let hint = if profile.seconds_field {
        if found == 5 {
            "looks like Vixie; Quartz needs seconds and `?`"
        } else {
            "Quartz needs 6 or 7 fields: second minute hour day-of-month month day-of-week [year]"
        }
    } else if found == 7 {
        "AWS has no seconds field"
    } else {
        "AWS needs 6 fields: minute hour day-of-month month day-of-week year"
    };
    Diagnostic::new(ErrorCode::WrongFieldCount)
        .span(whole_span(input))
        .arg("n", "6")
        .arg("found", found.to_string())
        .hint(hint)
        .echo(input)
}

fn tokenize(input: &str, profile: QuartzProfile) -> Result<Vec<Token>, Diagnostics> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let start = bytes
        .iter()
        .position(|byte| *byte != b' ' && *byte != b'\t')
        .unwrap_or(len);
    let end = bytes
        .iter()
        .rposition(|byte| *byte != b' ' && *byte != b'\t')
        .map_or(start, |index| index.saturating_add(1));
    if bytes.get(start) == Some(&b'@') {
        let span = Span {
            start: u32::try_from(start).unwrap_or(0),
            end: u32::try_from(end).unwrap_or(0),
        };
        let diagnostic = Diagnostic::new(ErrorCode::MacroNotInDialect)
            .span(span)
            .hint("Quartz has no macros; use `0 0 0 * * ?`")
            .echo(input);
        return Err(Diagnostics::one(diagnostic));
    }
    let mut tokens = Vec::new();
    let mut index = start;
    while index < end {
        while index < end && matches!(bytes.get(index), Some(b' ' | b'\t')) {
            index = index.saturating_add(1);
        }
        if index >= end {
            break;
        }
        let field_start = index;
        while index < end && !matches!(bytes.get(index), Some(b' ' | b'\t')) {
            index = index.saturating_add(1);
        }
        tokens.push(Token {
            start: u32::try_from(field_start).unwrap_or(u32::MAX),
            end: u32::try_from(index).unwrap_or(u32::MAX),
        });
    }
    if profile.seconds_field {
        if tokens.len() != 6 && tokens.len() != 7 {
            return Err(Diagnostics::one(e005(input, tokens.len(), profile)));
        }
    } else if tokens.len() != 6 {
        return Err(Diagnostics::one(e005(input, tokens.len(), profile)));
    }
    Ok(tokens)
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one parser body serves both the Quartz and AWS profiles; §18.1 requires one grammar"
)]
fn parse_profile_upper(
    original: &str,
    upper: &str,
    opts: &ParseOptions,
    profile: QuartzProfile,
    dialect: Dialect,
) -> Result<Schedule, Diagnostics> {
    let tokens = tokenize(upper, profile)?;
    let mut errors = Vec::new();
    if profile.year_field == YearField::Optional {
        let (head, year_token) = match tokens.as_slice() {
            [first, second, third, fourth, fifth, sixth] => {
                ([*first, *second, *third, *fourth, *fifth, *sixth], None)
            }
            [first, second, third, fourth, fifth, sixth, seventh] => (
                [*first, *second, *third, *fourth, *fifth, *sixth],
                Some(*seventh),
            ),
            _ => return Err(Diagnostics::one(e005(upper, tokens.len(), profile))),
        };
        let [
            seconds_token,
            minutes_token,
            hours_token,
            day_of_month_token,
            month_token,
            weekday_token,
        ] = head;
        let second = collect(
            parse_plain_field(upper, seconds_token, QuartzField::Second, profile),
            &mut errors,
        );
        let minute = collect(
            parse_plain_field(upper, minutes_token, QuartzField::Minute, profile),
            &mut errors,
        );
        let hour = collect(
            parse_plain_field(upper, hours_token, QuartzField::Hour, profile),
            &mut errors,
        );
        let dom = collect(
            parse_dom_field(upper, day_of_month_token, profile),
            &mut errors,
        );
        let month = collect(
            parse_plain_field(upper, month_token, QuartzField::Month, profile),
            &mut errors,
        );
        let dow = collect(parse_dow_field(upper, weekday_token, profile), &mut errors);
        let year = match year_token {
            Some(token) => collect(parse_year_field(upper, token), &mut errors),
            None => Some(ParsedYear {
                years: YearSpec::Any,
                notes: vec![w003_note(whole_span(upper))],
            }),
        };
        if !errors.is_empty() {
            return Err(Diagnostics(errors));
        }
        let (Some(second), Some(minute), Some(hour), Some(dom), Some(month), Some(dow), Some(year)) =
            (second, minute, hour, dom, month, dow, year)
        else {
            return Err(Diagnostics::one(internal_diagnostic(
                "missing field result",
            )));
        };
        build_schedule(
            original, upper, opts, profile, dialect, second, minute, hour, dom, month, dow, year,
        )
    } else {
        let [
            minutes_token,
            hours_token,
            day_of_month_token,
            month_token,
            weekday_token,
            year_token,
        ] = match tokens.as_slice() {
            [first, second, third, fourth, fifth, sixth] => {
                [*first, *second, *third, *fourth, *fifth, *sixth]
            }
            _ => return Err(Diagnostics::one(e005(upper, tokens.len(), profile))),
        };
        let minute = collect(
            parse_plain_field(upper, minutes_token, QuartzField::Minute, profile),
            &mut errors,
        );
        let hour = collect(
            parse_plain_field(upper, hours_token, QuartzField::Hour, profile),
            &mut errors,
        );
        let dom = collect(
            parse_dom_field(upper, day_of_month_token, profile),
            &mut errors,
        );
        let month = collect(
            parse_plain_field(upper, month_token, QuartzField::Month, profile),
            &mut errors,
        );
        let dow = collect(parse_dow_field(upper, weekday_token, profile), &mut errors);
        let year = collect(parse_year_field(upper, year_token), &mut errors);
        if !errors.is_empty() {
            return Err(Diagnostics(errors));
        }
        let (Some(minute), Some(hour), Some(dom), Some(month), Some(dow), Some(year)) =
            (minute, hour, dom, month, dow, year)
        else {
            return Err(Diagnostics::one(internal_diagnostic(
                "missing field result",
            )));
        };
        let zero = FieldOrigin {
            first_char_star: false,
            is_exact_star_or_q: false,
            had_step_gt1: false,
            robfig_star_bit: false,
            text: Span { start: 0, end: 0 },
        };
        let second = ParsedPlain {
            values: vec![0],
            origin: zero,
            notes: Vec::new(),
        };
        build_schedule(
            original, upper, opts, profile, dialect, second, minute, hour, dom, month, dow, year,
        )
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "INVARIANT: one argument per parsed field keeps the constructor explicit"
)]
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: one schedule builder serves both the Quartz and AWS profiles; §18.1 requires one grammar"
)]
fn build_schedule(
    original: &str,
    upper: &str,
    opts: &ParseOptions,
    profile: QuartzProfile,
    dialect: Dialect,
    second: ParsedPlain,
    minute: ParsedPlain,
    hour: ParsedPlain,
    dom: ParsedDom,
    month: ParsedPlain,
    dow: ParsedDow,
    year: ParsedYear,
) -> Result<Schedule, Diagnostics> {
    let combine = combine(original, dom.kind, dow.kind).map_err(Diagnostics::one)?;
    let ParsedDom {
        kind: _,
        items: month_day_items,
        origin: month_day_origin,
        notes: month_day_notes,
    } = dom;
    let ParsedDow {
        kind: _,
        items: weekday_items,
        origin: weekday_origin,
        notes: weekday_notes,
    } = dow;
    let (dom_side, weekday_side) = day_sides(combine, month_day_items, weekday_items)?;
    let day = DayRule {
        combine,
        dom: dom_side,
        dow: weekday_side,
    };
    let mut notes = Vec::new();
    notes.extend(second.notes);
    notes.extend(minute.notes);
    notes.extend(hour.notes);
    notes.extend(month_day_notes);
    notes.extend(month.notes);
    notes.extend(weekday_notes);
    notes.extend(year.notes);
    if dialect == Dialect::Aws {
        // AWS has no Quartz JVM horizon note; every AWS schedule ends after 2199.
        notes.retain(|note| note.lint != LintId::CP017);
    }
    let mut warnings = Vec::new();
    if profile.step == StepPolicy::Warn
        && upper
            .split_ascii_whitespace()
            .any(|field| field.contains('/') && (field.contains('*') || field.contains('-')))
    {
        warnings.push(WarningCode::AwsSyntaxUndocumented);
    }
    let flags = SyntaxFlags {
        sec: second.origin,
        min: minute.origin,
        hour: hour.origin,
        dom: month_day_origin,
        month: month.origin,
        dow: weekday_origin,
        macro_name: None,
        tz_prefix: false,
        notes,
    };
    let years = if dialect == Dialect::Aws {
        match year.years {
            YearSpec::Any => YearSpec::new_set(1970..=2199).map_err(Diagnostic::from)?,
            specified @ YearSpec::Set(_) => specified,
        }
    } else {
        year.years
    };
    let calendar = CalendarSpec {
        seconds: crate::dialect_vixie::bits60(&second.values).map_err(Diagnostics::one)?,
        minutes: crate::dialect_vixie::bits60(&minute.values).map_err(Diagnostics::one)?,
        hours: crate::dialect_vixie::bits24(&hour.values).map_err(Diagnostics::one)?,
        day,
        months: crate::dialect_vixie::bits12(&month.values).map_err(Diagnostics::one)?,
        years,
        nondeterministic: false,
    };
    let schedule = Schedule {
        dialect,
        runtime: opts.runtime.unwrap_or_else(|| dialect.default_runtime()),
        trigger: Trigger::Calendar(calendar),
        flags,
        zone: opts.zone.clone(),
        source: original.to_string(),
        warnings,
    };
    schedule.validate()?;
    Ok(schedule)
}

fn day_sides(
    combine: DayCombine,
    month_day_items: Vec<DomItem>,
    weekday_items: Vec<DowItem>,
) -> Result<(Vec<DomItem>, Vec<DowItem>), Diagnostics> {
    match combine {
        DayCombine::DomOnly => Ok((month_day_items, Vec::new())),
        DayCombine::DowOnly => Ok((Vec::new(), weekday_items)),
        DayCombine::Or | DayCombine::And => Err(Diagnostics::one(internal_diagnostic(
            "quartz never combines day fields with OR or AND",
        ))),
    }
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

fn combine(input: &str, dom: DayFieldKind, dow: DayFieldKind) -> Result<DayCombine, Diagnostic> {
    // EC-QZ-044: Quartz cannot express DOM AND DOW; the hint points to Spring.
    let span = whole_span(input);
    match (dom, dow) {
        (DayFieldKind::Question, DayFieldKind::Question) => Err(Diagnostic::new(
            ErrorCode::DayFieldsBothQmark,
        )
        .span(span)
        .hint("exactly one of day-of-month and day-of-week must be `?`")
        .echo(input)),
        (DayFieldKind::Question, _) => Ok(DayCombine::DowOnly),
        (_, DayFieldKind::Question) => Ok(DayCombine::DomOnly),
        (DayFieldKind::Star | DayFieldKind::Restricted, _) => {
            Err(Diagnostic::new(ErrorCode::DayFieldsBothSet)
                .span(span)
                .hint(
                    "put `?` in day-of-month; in Spring, `0 0 0 13 * FRI` means Friday the 13th; Quartz cannot express AND, use `--dialect spring`",
                )
                .echo(input))
        }
    }
}

fn day_kind(text: &str) -> DayFieldKind {
    if text == "?" {
        DayFieldKind::Question
    } else if text == "*" {
        DayFieldKind::Star
    } else {
        DayFieldKind::Restricted
    }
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

fn e012(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::StepZero).span(span).echo(input)
}

fn e020_c(input: &str, span: Span) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::ForeignToken)
        .span(span)
        .echo(input);
    "unsupported construct C".clone_into(&mut diagnostic.message);
    diagnostic
}

fn e028(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::SpecialNotSole)
        .span(span)
        .hint("`#` and `L` must be the only day-of-week item")
        .echo(input)
}

fn e029(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::NthOutOfRange)
        .span(span)
        .hint("k must be 1-5")
        .echo(input)
}

fn e030(input: &str, span: Span, hint: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::LastOffsetOutOfRange)
        .span(span)
        .hint(hint)
        .echo(input)
}

fn e031(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::WBaseOutOfRange)
        .span(span)
        .hint("n must be 1-31")
        .echo(input)
}

fn e032(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::YearOutOfRange)
        .span(span)
        .hint("years 1970-2199")
        .echo(input)
}

fn e038(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::AwsUndocumented)
        .span(span)
        .hint("AWS documents only `*/n`, `a-b/n` and single `L`/`nW`/`dL`/`d#k`; see MOD-06")
        .echo(input)
}

fn e042(input: &str, span: Span, limit: u32) -> Diagnostic {
    Diagnostic::new(ErrorCode::StepExceedsSpan)
        .span(span)
        .hint(format!("step must not exceed the field span ({limit})"))
        .echo(input)
}

fn e043(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::QuestionPosition)
        .span(span)
        .hint("`?` must be the whole day-of-month or day-of-week field")
        .echo(input)
}

fn e044(input: &str, span: Span) -> Diagnostic {
    Diagnostic::new(ErrorCode::SpecialPosition)
        .span(span)
        .hint("`L`/`W`/`#` cannot follow a range or appear in this field")
        .echo(input)
}

fn e045(input: &str, span: Span, hint: String, weekday_range: bool) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::QuartzNameForm)
        .span(span)
        .hint(hint)
        .echo(input);
    if weekday_range {
        "Quartz ignores the step after a name: this would run every weekday"
            .clone_into(&mut diagnostic.message);
    }
    diagnostic
}

fn trailing_error(input: &str, cursor: &Cursor<'_>, token: Token) -> Diagnostic {
    // DIV-QZ-04: Quartz silently ignores trailing bytes; we point at the junk column.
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
    let first = bytes
        .get(usize::try_from(position).unwrap_or(usize::MAX))
        .copied();
    let single = Span {
        start: position,
        end: position.saturating_add(1),
    };
    match first {
        Some(b'C') => e020_c(input, nonempty(input, position, junk_end)),
        Some(b'L' | b'W' | b'#') => e044(input, single),
        Some(b'?') => e043(input, single),
        _ => {
            let text = input
                .get(usize::try_from(position).unwrap_or(0)..usize::try_from(junk_end).unwrap_or(0))
                .unwrap_or("");
            e006(input, nonempty(input, position, junk_end), text)
        }
    }
}

fn question_or_junk(input: &str, cursor: &mut Cursor<'_>, token: Token, start: u32) -> Diagnostic {
    let question_span = nonempty(input, start, start.saturating_add(1));
    cursor.eat(b'?');
    if at_field_end(cursor, token) || cursor.peek() == Some(b',') {
        e043(input, question_span)
    } else {
        trailing_error(input, cursor, token)
    }
}

fn read_raw_step(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
) -> Result<(u32, Span), Diagnostic> {
    let start = cursor.position();
    if at_field_end(cursor, token) || !matches!(cursor.peek(), Some(byte) if byte.is_ascii_digit())
    {
        let span = nonempty(input, start, start.saturating_add(1));
        return Err(e006(input, span, "expected a step"));
    }
    let (step, span) = cursor.read_number(&STEP, QUARTZ_NUM)?;
    Ok((step, span))
}

fn validate_step(input: &str, field: QuartzField, step: u32, span: Span) -> Result<(), Diagnostic> {
    // DIV-QZ-03: the per-field limit applies to the a-b/s form too.
    if step == 0 {
        return Err(e012(input, span));
    }
    let limit = field.step_limit();
    if step > limit {
        return Err(e042(input, span, limit));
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
            let (value, span) = cursor.read_number(kind, QUARTZ_NUM)?;
            Ok(Operand {
                value,
                is_name: false,
                span,
            })
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            if let Some((value, span)) = cursor.read_name(kind)? {
                Ok(Operand {
                    value: u32::from(value),
                    is_name: true,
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

fn fill_values(field: QuartzField, start: Option<u32>, end: Option<u32>, step: u32) -> Vec<u8> {
    let kind = field.kind();
    let start_value = start.unwrap_or(kind.lo);
    let end_value = end.unwrap_or(kind.hi);
    let mut values = Vec::new();
    if end_value < start_value {
        let modulus = field.modulus();
        let wrapped_end = end_value.checked_add(modulus).unwrap_or(end_value);
        let mut value = start_value;
        loop {
            let raw = value.checked_rem(modulus).unwrap_or(0);
            let mapped = if raw == 0 && field.is_one_based() {
                modulus
            } else {
                raw
            };
            values.push(u8::try_from(mapped).unwrap_or(0));
            match value.checked_add(step) {
                Some(next) if next <= wrapped_end => value = next,
                _ => break,
            }
        }
    } else {
        let mut value = start_value;
        loop {
            values.push(u8::try_from(value).unwrap_or(0));
            match value.checked_add(step) {
                Some(next) if next <= end_value => value = next,
                _ => break,
            }
        }
    }
    values
}

fn fire_note(field: QuartzField, step: u32, values: &[u8], span: Span) -> Option<ParseNote> {
    if values.len() != 1 {
        return None;
    }
    let limit = field.step_limit();
    let fact = if step == limit {
        if field == QuartzField::Dow {
            "step equals the span: fires once a week"
        } else {
            "step equals the span: fires once"
        }
    } else {
        "step larger than the remaining span: fires once"
    };
    Some(ParseNote {
        lint: LintId::CP014,
        span,
        fact: fact.to_owned(),
    })
}

fn finish_fill(
    field: QuartzField,
    start: Option<u32>,
    end: Option<u32>,
    step: u32,
    had_step: bool,
    item_span: Span,
) -> NumericItem {
    let values = fill_values(field, start, end, step);
    let notes = if had_step {
        fire_note(field, step, &values, item_span)
            .into_iter()
            .collect()
    } else {
        Vec::new()
    };
    NumericItem {
        values,
        step_gt1: had_step && step > 1,
        notes,
    }
}

fn item_span(input: &str, start: u32, end: u32) -> Span {
    nonempty(input, start, end)
}

fn parse_star_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: QuartzField,
    start: u32,
    profile: QuartzProfile,
) -> Result<NumericItem, Diagnostic> {
    cursor.eat(b'*');
    let mut step = 1;
    let mut had_step = false;
    let mut step_span = None;
    if peek_is(cursor, token, b'/') {
        if field == QuartzField::Dow && !profile.dow_step {
            return Err(e038(
                input,
                nonempty(input, start, cursor.position().saturating_add(1)),
            ));
        }
        cursor.eat(b'/');
        let (value, span) = read_raw_step(input, cursor, token)?;
        step = value;
        had_step = true;
        step_span = Some(span);
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    if let Some(span) = step_span {
        validate_step(input, field, step, span)?;
    }
    let span = item_span(input, start, cursor.position());
    Ok(finish_fill(field, None, None, step, had_step, span))
}

fn parse_leading_step_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: QuartzField,
    profile: QuartzProfile,
) -> Result<NumericItem, Diagnostic> {
    let start = cursor.position();
    if field == QuartzField::Dow && !profile.dow_step {
        return Err(e038(input, nonempty(input, start, start.saturating_add(1))));
    }
    cursor.eat(b'/');
    let (step, step_span) = read_raw_step(input, cursor, token)?;
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    validate_step(input, field, step, step_span)?;
    let span = item_span(input, start, cursor.position());
    Ok(finish_fill(field, None, None, step, true, span))
}

fn e045_hint(left: Operand, right: Option<Operand>, step: Option<u32>) -> String {
    let mut hint = left.value.to_string();
    if let Some(right) = right {
        hint.push('-');
        hint.push_str(&right.value.to_string());
    }
    if let Some(step) = step {
        hint.push('/');
        hint.push_str(&step.to_string());
    }
    hint
}

fn parse_range_end(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    kind: &FieldKind,
) -> Result<Option<Operand>, Diagnostic> {
    if !peek_is(cursor, token, b'-') {
        return Ok(None);
    }
    cursor.eat(b'-');
    let operand = read_operand(input, cursor, kind)?;
    if operand.value > kind.hi {
        let name = field_text(
            input,
            Token {
                start: operand.span.start,
                end: operand.span.end,
            },
        );
        return Err(Diagnostic::new(ErrorCode::BadName)
            .span(operand.span)
            .arg("name", name)
            .arg("field", kind.name)
            .echo(input));
    }
    Ok(Some(operand))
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
    let (value, span) = read_raw_step(input, cursor, token)?;
    Ok((Some(value), Some(span)))
}

fn finish_numeric(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: QuartzField,
    left: Operand,
    item_start: u32,
    profile: QuartzProfile,
) -> Result<NumericItem, Diagnostic> {
    // DIV-QZ-14: Quartz drops a step that follows a name; we refuse it instead.
    let right = parse_range_end(input, cursor, token, field.kind())?;
    let has_range = right.is_some();
    let (step, step_span) = parse_step_part(input, cursor, token)?;
    if field == QuartzField::Dow && step.is_some() && !profile.dow_step {
        return Err(e038(input, item_span(input, item_start, cursor.position())));
    }
    if field == QuartzField::Dom && !profile.w_in_list && peek_is(cursor, token, b'W') {
        return Err(e038(
            input,
            item_span(input, item_start, cursor.position().saturating_add(1)),
        ));
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    let right_is_name = right.is_some_and(|operand| operand.is_name);
    let mixed_range = has_range && (left.is_name != right_is_name);
    let name_form = left.is_name || right_is_name;
    let needs_e045 = if has_range {
        step.is_some() && name_form || mixed_range
    } else {
        step.is_some() && name_form
    };
    if needs_e045 {
        let weekday_range = field == QuartzField::Dow
            && has_range
            && left.is_name
            && right.is_some_and(|operand| operand.is_name && operand.value == 6)
            && left.value == 2;
        let hint = e045_hint(left, right, step);
        let span = item_span(input, item_start, cursor.position());
        return Err(e045(input, span, hint, weekday_range));
    }
    if let Some(value) = step {
        validate_step(input, field, value, step_span.unwrap_or(left.span))?;
    }
    let span = item_span(input, item_start, cursor.position());
    let (start, end) = if let Some(right) = right {
        (Some(left.value), Some(right.value))
    } else if step.is_some() {
        (Some(left.value), None)
    } else {
        (Some(left.value), Some(left.value))
    };
    Ok(finish_fill(
        field,
        start,
        end,
        step.unwrap_or(1),
        step.is_some(),
        span,
    ))
}

fn parse_plain_field(
    input: &str,
    token: Token,
    field: QuartzField,
    profile: QuartzProfile,
) -> Result<ParsedPlain, Diagnostic> {
    // DIV-QZ-01: 99 and 98 are Quartz-internal sentinels; read_number refuses them.
    let text = field_text(input, token);
    let mut cursor = Cursor::new(input, token.start);
    let mut values = Vec::new();
    let mut notes = Vec::new();
    let mut had_step_gt1 = false;
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        let item = parse_plain_item(input, &mut cursor, token, field, start, profile)?;
        values.extend(item.values);
        notes.extend(item.notes);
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
        notes,
    })
}

fn parse_plain_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    field: QuartzField,
    start: u32,
    profile: QuartzProfile,
) -> Result<NumericItem, Diagnostic> {
    match cursor.peek() {
        Some(b'*') => parse_star_item(input, cursor, token, field, start, profile),
        Some(b'/') => parse_leading_step_item(input, cursor, token, field, profile),
        Some(b'?') => Err(question_or_junk(input, cursor, token, start)),
        Some(b'L' | b'W' | b'#') => {
            Err(e044(input, nonempty(input, start, start.saturating_add(1))))
        }
        Some(b'C') => Err(e020_c(
            input,
            nonempty(input, start, start.saturating_add(1)),
        )),
        Some(b',') | None => Err(e007(input, start, token)),
        Some(byte) if byte.is_ascii_digit() || byte.is_ascii_alphabetic() => {
            let left = read_operand(input, cursor, field.kind())?;
            finish_numeric(input, cursor, token, field, left, start, profile)
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "unexpected character",
        )),
    }
}

fn parse_dom_l(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
    profile: QuartzProfile,
) -> Result<DomItem, Diagnostic> {
    // DIV-QZ-10: Quartz reads L-W as LW; we ask for the offset with the LW hint.
    cursor.eat(b'L');
    let mut offset = 0u32;
    if peek_is(cursor, token, b'-') {
        if !profile.dom_l_minus {
            return Err(e038(
                input,
                item_span(input, start, cursor.position().saturating_add(1)),
            ));
        }
        cursor.eat(b'-');
        if peek_is(cursor, token, b'W') {
            if !profile.dom_lw {
                return Err(e038(
                    input,
                    item_span(input, start, cursor.position().saturating_add(1)),
                ));
            }
            let w_end = cursor.position().saturating_add(1);
            return Err(e030(input, item_span(input, start, w_end), "LW"));
        }
        let (value, span) = cursor.read_number(&STEP, QUARTZ_NUM)?;
        if value > 30 {
            return Err(e030(input, span, "n must be 0-30"));
        }
        offset = value;
    }
    if peek_is(cursor, token, b'W') {
        if !profile.dom_lw {
            return Err(e038(
                input,
                item_span(input, start, cursor.position().saturating_add(1)),
            ));
        }
        cursor.eat(b'W');
        return Ok(DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(
            u8::try_from(offset).unwrap_or(0),
        )));
    }
    Ok(DomItem::Last {
        offset: u8::try_from(offset).unwrap_or(0),
    })
}

fn parse_dom_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    profile: QuartzProfile,
) -> Result<DomOutcome, Diagnostic> {
    let start = cursor.position();
    match cursor.peek() {
        Some(b'*') => Ok(DomOutcome::Plain(parse_star_item(
            input,
            cursor,
            token,
            QuartzField::Dom,
            start,
            profile,
        )?)),
        Some(b'/') => Ok(DomOutcome::Plain(parse_leading_step_item(
            input,
            cursor,
            token,
            QuartzField::Dom,
            profile,
        )?)),
        Some(b'?') => Err(question_or_junk(input, cursor, token, start)),
        Some(b'L') => Ok(DomOutcome::Special(parse_dom_l(
            input, cursor, token, start, profile,
        )?)),
        Some(b'W' | b'#') => Err(e044(input, nonempty(input, start, start.saturating_add(1)))),
        Some(b'C') => Err(e020_c(
            input,
            nonempty(input, start, start.saturating_add(1)),
        )),
        Some(b',') | None => Err(e007(input, start, token)),
        Some(byte) if byte.is_ascii_digit() => {
            parse_dom_number(input, cursor, token, start, profile)
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            cursor.read_name(&DOM)?;
            Err(e006(
                input,
                nonempty(input, start, start.saturating_add(1)),
                "unexpected character",
            ))
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "unexpected character",
        )),
    }
}

fn parse_dom_number(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
    profile: QuartzProfile,
) -> Result<DomOutcome, Diagnostic> {
    let (raw, span) = cursor.read_number(&STEP, QUARTZ_NUM)?;
    if peek_is(cursor, token, b'W') {
        if !(1..=31).contains(&raw) {
            return Err(e031(input, span));
        }
        cursor.eat(b'W');
        return Ok(DomOutcome::Special(DomItem::NearestWeekday(
            NearestWeekdayBase::Day(u8::try_from(raw).unwrap_or(0)),
        )));
    }
    if !(1..=31).contains(&raw) {
        let mut fresh = Cursor::new(input, start);
        let _ = fresh.read_number(&DOM, QUARTZ_NUM)?;
        return Err(internal_diagnostic(
            "out-of-range DOM value was not refused",
        ));
    }
    let left = Operand {
        value: raw,
        is_name: false,
        span,
    };
    Ok(DomOutcome::Plain(finish_numeric(
        input,
        cursor,
        token,
        QuartzField::Dom,
        left,
        start,
        profile,
    )?))
}

fn push_dom_values(
    items: &mut Vec<DomItem>,
    slot: &mut Option<usize>,
    values: &[u8],
    span: Span,
) -> Result<(), Diagnostic> {
    if slot.is_none() {
        *slot = Some(items.len());
        items.push(DomItem::Days(Bits31::empty()));
    }
    if let Some(index) = *slot
        && let Some(DomItem::Days(bits)) = items.get_mut(index)
    {
        for value in values {
            bits.insert(*value).map_err(|_| {
                Diagnostic::new(ErrorCode::InternalInvariant)
                    .arg("why", "day-of-month value outside the bitset")
                    .span(span)
            })?;
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the day-of-month grammar keeps its list and special checks together for both profiles"
)]
fn parse_dom_field(
    input: &str,
    token: Token,
    profile: QuartzProfile,
) -> Result<ParsedDom, Diagnostic> {
    let text = field_text(input, token);
    let kind = day_kind(text);
    if kind == DayFieldKind::Question {
        return Ok(ParsedDom {
            kind,
            items: Vec::new(),
            origin: make_origin(text, token, false),
            notes: Vec::new(),
        });
    }
    let mut cursor = Cursor::new(input, token.start);
    let mut items = Vec::new();
    let mut slot = None;
    let mut notes = Vec::new();
    let mut had_step_gt1 = false;
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        match parse_dom_item(input, &mut cursor, token, profile)? {
            DomOutcome::Plain(item) => {
                let span = item_span(input, start, cursor.position());
                push_dom_values(&mut items, &mut slot, &item.values, span)?;
                notes.extend(item.notes);
                had_step_gt1 |= item.step_gt1;
            }
            DomOutcome::Special(item) => items.push(item),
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
    if !profile.w_in_list
        && items.len() > 1
        && items
            .iter()
            .any(|item| matches!(item, DomItem::NearestWeekday(_)))
    {
        return Err(e038(input, token_span(token)));
    }
    if items.len() > 1 && items.iter().any(|item| !matches!(item, DomItem::Days(_))) {
        notes.push(ParseNote {
            lint: LintId::CP012,
            span: token_span(token),
            fact: "requires Quartz >= 2.5.0".to_owned(),
        });
    }
    Ok(ParsedDom {
        kind,
        items,
        origin: make_origin(text, token, had_step_gt1),
        notes,
    })
}

fn quartz_weekday(q: u32) -> Option<Weekday> {
    // EC-QZ-046: Quartz numbers SUN=1..SAT=7; the IR is ISO MON=1..SUN=7.
    let value = u8::try_from(q).ok()?;
    weekday_from_dialect(Dialect::Quartz, value)
}

fn iso_from_quartz(input: &str, q: u32, span: Span) -> Result<u8, Diagnostic> {
    quartz_weekday(q).map(Weekday::number).ok_or_else(|| {
        internal_diagnostic("quartz weekday outside 1-7")
            .span(span)
            .echo(input)
    })
}

fn dow_paste_note(text: &str, span: Span) -> Option<ParseNote> {
    let fact = match text {
        "1-5" => "in Vixie/Spring this means MON-FRI",
        "2-6" => "in Vixie/Spring this means TUE-SAT",
        "1-7" => "in Vixie/Spring this means MON-SUN",
        "*/2" => "in Spring this means MON, WED, FRI, SUN",
        "5L" => "in Spring this is the last Friday",
        "6L" => "in Spring this is the last Saturday",
        "5#1" => "in Spring this is the 1st Friday",
        "5#2" => "in Spring this is the 2nd Friday",
        "5#3" => "in Spring this is the 3rd Friday",
        "5#4" => "in Spring this is the 4th Friday",
        "5#5" => "in Spring this is the 5th Friday",
        "6#1" => "in Spring this is the 1st Saturday",
        "6#2" => "in Spring this is the 2nd Saturday",
        "6#3" => "in Spring this is the 3rd Saturday",
        "6#4" => "in Spring this is the 4th Saturday",
        "6#5" => "in Spring this is the 5th Saturday",
        _ => return None,
    };
    Some(ParseNote {
        lint: LintId::CP012,
        span,
        fact: fact.to_owned(),
    })
}

fn push_dow_values(
    items: &mut Vec<DowItem>,
    slot: &mut Option<usize>,
    input: &str,
    values: &[u8],
    span: Span,
) -> Result<(), Diagnostic> {
    if slot.is_none() {
        *slot = Some(items.len());
        items.push(DowItem::Days(Bits7::empty()));
    }
    let Some(index) = *slot else {
        return Ok(());
    };
    let Some(DowItem::Days(bits)) = items.get_mut(index) else {
        return Ok(());
    };
    for value in values {
        let iso = iso_from_quartz(input, u32::from(*value), span)?;
        bits.insert(iso).map_err(|_| {
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "day-of-week value outside the bitset")
                .span(span)
        })?;
    }
    Ok(())
}

fn parse_dow_l(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
) -> Result<DowOutcome, Diagnostic> {
    cursor.eat(b'L');
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    Ok(DowOutcome::LAlone)
}

fn parse_dow_special(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    q: u32,
) -> Result<DowOutcome, Diagnostic> {
    let span = item_span(
        input,
        cursor.position().saturating_sub(1),
        cursor.position(),
    );
    let iso = iso_from_quartz(input, q, span)?;
    if peek_is(cursor, token, b'L') {
        cursor.eat(b'L');
        return Ok(DowOutcome::Special(DowItem::Last(
            Weekday::from_iso(iso).unwrap_or(Weekday::Sun),
        )));
    }
    if peek_is(cursor, token, b'#') {
        cursor.eat(b'#');
        let (k, k_span) = cursor.read_number(&STEP, QUARTZ_NUM)?;
        if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
            return Err(trailing_error(input, cursor, token));
        }
        if !(1..=5).contains(&k) {
            return Err(e029(input, k_span));
        }
        return Ok(DowOutcome::Special(DowItem::Nth(
            Weekday::from_iso(iso).unwrap_or(Weekday::Sun),
            u8::try_from(k).unwrap_or(1),
        )));
    }
    Err(internal_diagnostic(
        "special day-of-week parse without L or #",
    ))
}

fn next_is_alpha(input: &str, position: u32) -> bool {
    input
        .as_bytes()
        .get(usize::try_from(position.saturating_add(1)).unwrap_or(usize::MAX))
        .is_some_and(u8::is_ascii_alphabetic)
}

fn parse_dow_operand(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
    profile: QuartzProfile,
) -> Result<DowOutcome, Diagnostic> {
    let left = read_operand(input, cursor, &QUARTZ_DOW)?;
    if left.is_name && left.value > 7 {
        let q = left.value.saturating_sub(7);
        let iso = iso_from_quartz(input, q, left.span)?;
        if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
            return Err(trailing_error(input, cursor, token));
        }
        return Ok(DowOutcome::Special(DowItem::Last(
            Weekday::from_iso(iso).unwrap_or(Weekday::Sun),
        )));
    }
    if peek_is(cursor, token, b'L') || peek_is(cursor, token, b'#') {
        return parse_dow_special(input, cursor, token, left.value);
    }
    Ok(DowOutcome::Plain(finish_numeric(
        input,
        cursor,
        token,
        QuartzField::Dow,
        left,
        start,
        profile,
    )?))
}

fn parse_dow_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    profile: QuartzProfile,
) -> Result<DowOutcome, Diagnostic> {
    let start = cursor.position();
    match cursor.peek() {
        Some(b'*') => Ok(DowOutcome::Plain(parse_star_item(
            input,
            cursor,
            token,
            QuartzField::Dow,
            start,
            profile,
        )?)),
        Some(b'/') => Ok(DowOutcome::Plain(parse_leading_step_item(
            input,
            cursor,
            token,
            QuartzField::Dow,
            profile,
        )?)),
        Some(b'?') => Err(question_or_junk(input, cursor, token, start)),
        Some(b'L') => parse_dow_l(input, cursor, token),
        Some(b'W') => {
            if next_is_alpha(input, start) {
                parse_dow_operand(input, cursor, token, start, profile)
            } else {
                Err(e044(input, nonempty(input, start, start.saturating_add(1))))
            }
        }
        Some(b'#') => Err(e044(input, nonempty(input, start, start.saturating_add(1)))),
        Some(b'C') => Err(e020_c(
            input,
            nonempty(input, start, start.saturating_add(1)),
        )),
        Some(b',') | None => Err(e007(input, start, token)),
        Some(byte) if byte.is_ascii_digit() || byte.is_ascii_alphabetic() => {
            parse_dow_operand(input, cursor, token, start, profile)
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "unexpected character",
        )),
    }
}

fn dow_after_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    span: Span,
    notes: &mut Vec<ParseNote>,
) -> Result<bool, Diagnostic> {
    let item_text = field_text(
        input,
        Token {
            start: span.start,
            end: span.end,
        },
    );
    if let Some(note) = dow_paste_note(item_text, span) {
        notes.push(note);
    }
    if at_field_end(cursor, token) {
        return Ok(false);
    }
    if cursor.eat(b',') {
        if at_field_end(cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        return Ok(true);
    }
    Err(trailing_error(input, cursor, token))
}

fn parse_dow_field(
    input: &str,
    token: Token,
    profile: QuartzProfile,
) -> Result<ParsedDow, Diagnostic> {
    let text = field_text(input, token);
    let kind = day_kind(text);
    if kind == DayFieldKind::Question {
        return Ok(ParsedDow {
            kind,
            items: Vec::new(),
            origin: make_origin(text, token, false),
            notes: Vec::new(),
        });
    }
    let mut cursor = Cursor::new(input, token.start);
    let mut items = Vec::new();
    let mut slot = None;
    let mut notes = Vec::new();
    let mut had_step_gt1 = false;
    let mut item_count = 0usize;
    let mut has_special = false;
    let mut has_l_alone = false;
    loop {
        if at_field_end(&cursor, token) || cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        item_count = item_count.saturating_add(1);
        let outcome = parse_dow_item(input, &mut cursor, token, profile)?;
        let span = item_span(input, start, cursor.position());
        match outcome {
            DowOutcome::Plain(item) => {
                push_dow_values(&mut items, &mut slot, input, &item.values, span)?;
                notes.extend(item.notes);
                had_step_gt1 |= item.step_gt1;
            }
            DowOutcome::Special(item) => {
                has_special = true;
                items.push(item);
            }
            DowOutcome::LAlone => {
                has_l_alone = true;
                push_dow_values(&mut items, &mut slot, input, &[7], span)?;
                notes.push(ParseNote {
                    lint: LintId::CP012,
                    span,
                    fact: "L alone means Saturday".to_owned(),
                });
            }
        }
        if !dow_after_item(input, &mut cursor, token, span, &mut notes)? {
            break;
        }
    }
    if (has_special || has_l_alone) && item_count > 1 && !profile.hash_in_list {
        return Err(e028(input, token_span(token)));
    }
    Ok(ParsedDow {
        kind,
        items,
        origin: make_origin(text, token, had_step_gt1),
        notes,
    })
}

fn read_year(input: &str, cursor: &mut Cursor<'_>) -> Result<(u32, Span), Diagnostic> {
    // DIV-QZ-13: Quartz accepts 1969 and never fires; the year field is 1970-2199.
    let (value, span) = cursor.read_number(&STEP, QUARTZ_NUM)?;
    if !(1970..=2199).contains(&value) {
        return Err(e032(input, span));
    }
    Ok((value, span))
}

fn fill_year(start: u32, end: u32, step: u32, values: &mut Vec<u16>) {
    let mut value = start;
    loop {
        values.push(u16::try_from(value).unwrap_or(0));
        match value.checked_add(step) {
            Some(next) if next <= end => value = next,
            _ => break,
        }
    }
}

fn parse_year_range(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    first: u32,
    values: &mut Vec<u16>,
) -> Result<(), Diagnostic> {
    cursor.eat(b'-');
    let (second, second_span) = read_year(input, cursor)?;
    let mut step = 1;
    let mut had_step = false;
    let mut step_span = None;
    if peek_is(cursor, token, b'/') {
        cursor.eat(b'/');
        let (value, span) = read_raw_step(input, cursor, token)?;
        step = value;
        had_step = true;
        step_span = Some(span);
    }
    if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
        return Err(trailing_error(input, cursor, token));
    }
    if had_step && step == 0 {
        return Err(e012(input, step_span.unwrap_or(second_span)));
    }
    if second < first {
        return Err(e032(input, second_span));
    }
    fill_year(first, second, step, values);
    Ok(())
}

fn parse_year_single(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    first: u32,
    values: &mut Vec<u16>,
) -> Result<(), Diagnostic> {
    if peek_is(cursor, token, b'/') {
        cursor.eat(b'/');
        let (step, step_span) = read_raw_step(input, cursor, token)?;
        if !at_field_end(cursor, token) && cursor.peek() != Some(b',') {
            return Err(trailing_error(input, cursor, token));
        }
        if step == 0 {
            return Err(e012(input, step_span));
        }
        fill_year(first, 2199, step, values);
    } else {
        values.push(u16::try_from(first).unwrap_or(0));
    }
    Ok(())
}

fn parse_year_item(
    input: &str,
    cursor: &mut Cursor<'_>,
    token: Token,
    start: u32,
    values: &mut Vec<u16>,
) -> Result<(), Diagnostic> {
    match cursor.peek() {
        Some(b'?') => Err(question_or_junk(input, cursor, token, start)),
        Some(b'L' | b'W' | b'#') => {
            Err(e044(input, nonempty(input, start, start.saturating_add(1))))
        }
        Some(b'C') => Err(e020_c(
            input,
            nonempty(input, start, start.saturating_add(1)),
        )),
        Some(byte) if byte.is_ascii_digit() => {
            let (first, _) = read_year(input, cursor)?;
            if peek_is(cursor, token, b'-') {
                parse_year_range(input, cursor, token, first, values)
            } else {
                parse_year_single(input, cursor, token, first, values)
            }
        }
        Some(byte) if byte.is_ascii_alphabetic() => {
            cursor.read_name(&YEAR)?;
            Err(e006(
                input,
                nonempty(input, start, start.saturating_add(1)),
                "unexpected character",
            ))
        }
        Some(_) => Err(e006(
            input,
            nonempty(input, start, start.saturating_add(1)),
            "unexpected character",
        )),
        None => Err(e007(input, start, token)),
    }
}

fn parse_year_field(input: &str, token: Token) -> Result<ParsedYear, Diagnostic> {
    let text = field_text(input, token);
    if text == "*" {
        return Ok(ParsedYear {
            years: YearSpec::Any,
            notes: vec![w003_note(token_span(token))],
        });
    }
    let mut cursor = Cursor::new(input, token.start);
    let mut values = Vec::new();
    loop {
        if at_field_end(&cursor, token) {
            return Err(e007(input, cursor.position(), token));
        }
        if cursor.peek() == Some(b',') {
            return Err(e007(input, cursor.position(), token));
        }
        let start = cursor.position();
        parse_year_item(input, &mut cursor, token, start, &mut values)?;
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
    values.sort_unstable();
    values.dedup();
    let years = YearSpec::new_set(values).map_err(Diagnostic::from)?;
    Ok(ParsedYear {
        years,
        notes: Vec::new(),
    })
}

// Test ids covered here: T-02-006 T-05-001 T-05-002 T-05-003 T-05-004 T-05-005
// T-05-006 T-05-007 T-05-008 T-05-009 T-05-010 T-05-011 T-05-012 T-05-013
// T-05-014 T-05-015 T-05-016 T-05-017 T-05-018 T-05-019 T-05-020 T-05-021
// T-05-022 T-05-023 T-05-024 T-05-025 T-05-026 T-05-028 T-05-029 T-05-031
// T-05-033 T-05-034 T-05-035 T-05-041 T-05-042 T-05-043 T-05-044 T-05-045
// T-05-046 T-05-055 T-05-056 T-05-060 T-05-070 T-05-071 T-05-072 T-05-090
// T-05-092 T-05-093 T-05-094 T-05-095 T-05-096 T-05-097 T-05-098 T-05-099
// T-05-101 T-05-102 T-05-103 T-05-104 T-05-105 T-05-106 T-05-107 T-05-108
// T-05-109.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::ParseOptions;
    use crate::ir::{DayCombine, DomItem, DowItem, NearestWeekdayBase};
    use crate::parse;
    use proptest::prelude::*;

    fn options() -> ParseOptions {
        ParseOptions {
            dialect: Dialect::Quartz,
            ..ParseOptions::default()
        }
    }

    fn parse_ok(input: &str) -> Schedule {
        parse(input, &options())
            .unwrap_or_else(|error| panic!("expected success for {input}: {error}"))
    }

    fn parse_err(input: &str) -> Diagnostic {
        parse(input, &options())
            .expect_err("expected a diagnostic")
            .0
            .into_iter()
            .next()
            .expect("one diagnostic")
    }

    fn calendar(schedule: &Schedule) -> &CalendarSpec {
        match &schedule.trigger {
            Trigger::Calendar(calendar) => calendar,
            Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => {
                panic!("expected a calendar trigger")
            }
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

    fn dom_items(schedule: &Schedule) -> &[DomItem] {
        &calendar(schedule).day.dom
    }

    fn dow_items(schedule: &Schedule) -> &[DowItem] {
        &calendar(schedule).day.dow
    }

    fn dom_days(schedule: &Schedule) -> Vec<u8> {
        let item = dom_items(schedule).first().copied().expect("one dom item");
        let DomItem::Days(bits) = item else {
            panic!("expected a plain dom days item");
        };
        bits.iter().collect()
    }

    fn dow_days(schedule: &Schedule) -> Vec<u8> {
        let item = dow_items(schedule).first().copied().expect("one dow item");
        let DowItem::Days(bits) = item else {
            panic!("expected a plain dow days item");
        };
        bits.iter().collect()
    }

    fn has_note(schedule: &Schedule, lint: LintId, fact_part: &str) -> bool {
        schedule
            .flags
            .notes
            .iter()
            .any(|note| note.lint == lint && note.fact.contains(fact_part))
    }

    #[test]
    fn t_05_001_literal_99_is_e010() {
        let diagnostic = parse_err("0 99 * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
        assert_eq!(diagnostic.span.map(|span| span.start), Some(2));
    }

    #[test]
    fn t_05_002_literal_98_is_e010() {
        let diagnostic = parse_err("0 0 0 98 * MON");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    #[test]
    fn t_05_003_sentinel_in_range_start_is_e010() {
        let diagnostic = parse_err("0 99-5 * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::OutOfRange.into());
    }

    #[test]
    fn t_05_004_star_zero_step_is_e012() {
        assert_eq!(parse_err("0 */0 * * * ?").code, ErrorCode::StepZero.into());
    }

    #[test]
    fn t_05_005_value_zero_step_is_e012() {
        assert_eq!(parse_err("0 5/0 * * * ?").code, ErrorCode::StepZero.into());
    }

    #[test]
    fn t_05_006_range_zero_step_is_e012() {
        assert_eq!(
            parse_err("0 1-5/0 * * * ?").code,
            ErrorCode::StepZero.into()
        );
    }

    #[test]
    fn t_05_007_range_step_over_limit_is_e042() {
        let diagnostic = parse_err("0 0-59/120 * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::StepExceedsSpan.into());
    }

    #[test]
    fn t_05_008_number_trailing_junk_is_e006_at_junk() {
        let diagnostic = parse_err("0 5X * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.span.map(|span| span.start), Some(3));
    }

    #[test]
    fn t_05_009_star_trailing_junk_is_e006_at_junk() {
        let diagnostic = parse_err("0 *X * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.span.map(|span| span.start), Some(3));
    }

    #[test]
    fn t_05_010_question_trailing_junk_is_e006_at_junk() {
        let diagnostic = parse_err("0 0 0 ?X * MON");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.span.map(|span| span.start), Some(7));
    }

    #[test]
    fn t_05_011_step_trailing_junk_is_e006_at_junk() {
        let diagnostic = parse_err("0 0/5X * * * ?");
        assert_eq!(diagnostic.code, ErrorCode::TrailingGarbage.into());
        assert_eq!(diagnostic.span.map(|span| span.start), Some(5));
    }

    #[test]
    fn t_05_012_full_weekday_name_is_e015_with_mon_hint() {
        let diagnostic = parse_err("0 0 0 ? * MONDAY");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("MON"));
    }

    #[test]
    fn t_05_013_full_month_name_is_e015_with_jan_hint() {
        let diagnostic = parse_err("0 0 0 1 JANUARY ?");
        assert_eq!(diagnostic.code, ErrorCode::BadName.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("JAN"));
    }

    #[test]
    fn t_05_014_question_in_dom_list_is_e043() {
        assert_eq!(
            parse_err("0 0 0 ?,5 * MON").code,
            ErrorCode::QuestionPosition.into()
        );
    }

    #[test]
    fn t_05_015_dow_l_alone_is_saturday_with_note() {
        let schedule = parse_ok("0 0 0 ? * L");
        assert_eq!(
            dow_items(&schedule),
            &[DowItem::Days({
                let mut bits = Bits7::empty();
                bits.insert(6).expect("Saturday is a weekday");
                bits
            })]
        );
        assert_eq!(calendar(&schedule).day.combine, DayCombine::DowOnly);
        assert!(has_note(&schedule, LintId::CP012, "L alone means Saturday"));
    }

    #[test]
    fn t_05_016_nth_with_other_dow_items_is_e028() {
        assert_eq!(
            parse_err("0 0 0 ? * 6#3,2").code,
            ErrorCode::SpecialNotSole.into()
        );
    }

    #[test]
    fn t_05_017_l_after_dow_range_is_e044() {
        assert_eq!(
            parse_err("0 0 0 ? * 2-6L").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    #[test]
    fn t_05_018_nth_after_dow_range_is_e044() {
        assert_eq!(
            parse_err("0 0 0 ? * 1-5#2").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    #[test]
    fn t_05_019_last_dow_with_other_item_is_e028() {
        assert_eq!(
            parse_err("0 0 0 ? * 5L,MON").code,
            ErrorCode::SpecialNotSole.into()
        );
    }

    #[test]
    fn t_05_020_l_in_month_is_e044() {
        assert_eq!(
            parse_err("0 0 0 ? L MON").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    #[test]
    fn t_05_021_l_dash_w_is_e030_with_lw_hint() {
        let diagnostic = parse_err("0 0 0 L-W * ?");
        assert_eq!(diagnostic.code, ErrorCode::LastOffsetOutOfRange.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("LW"));
    }

    #[test]
    fn t_05_022_w_after_dom_range_is_e044() {
        assert_eq!(
            parse_err("0 0 0 1-5W * ?").code,
            ErrorCode::SpecialPosition.into()
        );
    }

    #[test]
    fn t_05_023_dom_reverse_range_ending_zero_is_e010() {
        assert_eq!(
            parse_err("0 0 0 5-0 * ?").code,
            ErrorCode::OutOfRange.into()
        );
    }

    #[test]
    fn t_05_024_year_1969_is_e032() {
        let diagnostic = parse_err("0 0 0 1 1 ? 1969");
        assert_eq!(diagnostic.code, ErrorCode::YearOutOfRange.into());
    }

    #[test]
    fn t_05_025_star_year_is_any_with_quartz_horizon_note() {
        let schedule = parse_ok("0 0 0 1 1 ? *");
        assert_eq!(calendar(&schedule).years, YearSpec::Any);
        assert!(has_note(&schedule, LintId::CP017, "start year + 100"));
        let warning = year_horizon_warning(&schedule, 2026).expect("W003 for an unbounded year");
        assert_eq!(warning.code, WarningCode::QuartzMaxYear.into());
    }

    #[test]
    fn t_05_026_w_base_is_nearest_weekday_day() {
        let schedule = parse_ok("0 0 12 14W * ?");
        assert_eq!(
            dom_items(&schedule),
            &[DomItem::NearestWeekday(NearestWeekdayBase::Day(14))]
        );
        assert_eq!(calendar(&schedule).day.combine, DayCombine::DomOnly);
    }

    #[test]
    fn t_05_028_w_base_31_is_nearest_weekday_day() {
        let schedule = parse_ok("0 0 0 31W * ?");
        assert_eq!(
            dom_items(&schedule),
            &[DomItem::NearestWeekday(NearestWeekdayBase::Day(31))]
        );
    }

    #[test]
    fn t_05_029_l_minus_30_is_last_offset_30() {
        let schedule = parse_ok("0 0 0 L-30 * ?");
        assert_eq!(dom_items(&schedule), &[DomItem::Last { offset: 30 }]);
    }

    #[test]
    fn t_05_031_nth_fifth_monday_is_accepted() {
        let schedule = parse_ok("0 0 0 ? * 2#5");
        assert_eq!(dow_items(&schedule), &[DowItem::Nth(Weekday::Mon, 5)]);
    }

    #[test]
    fn t_05_033_month_step_equal_to_limit_notes_fires_once() {
        let schedule = parse_ok("0 0 0 1 */12 ?");
        assert_eq!(months(&schedule), vec![1]);
        assert!(has_note(&schedule, LintId::CP014, "fires once"));
    }

    #[test]
    fn t_05_034_macro_is_e023_with_hint() {
        let diagnostic = parse_err("@daily");
        assert_eq!(diagnostic.code, ErrorCode::MacroNotInDialect.into());
        assert!(
            diagnostic
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("no macros"))
        );
    }

    #[test]
    fn t_05_035_letter_c_is_e020() {
        let diagnostic = parse_err("0 0 0 5C * ?");
        assert_eq!(diagnostic.code, ErrorCode::ForeignToken.into());
        assert!(diagnostic.message.contains("unsupported construct C"));
    }

    #[test]
    fn t_05_041_dom_range_wraps_modulo_31() {
        let schedule = parse_ok("0 0 0 28-3 * ?");
        assert_eq!(dom_days(&schedule), vec![1, 2, 3, 28, 29, 30, 31]);
    }

    #[test]
    fn t_05_042_month_start_step_fires_once() {
        let schedule = parse_ok("0 0 0 1 7/6 ?");
        assert_eq!(months(&schedule), vec![7]);
        assert!(has_note(&schedule, LintId::CP014, "fires once"));
    }

    #[test]
    fn t_05_043_five_fields_is_e005_with_vixie_hint() {
        let diagnostic = parse_err("0 * * * *");
        assert_eq!(diagnostic.code, ErrorCode::WrongFieldCount.into());
        assert!(
            diagnostic
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("Vixie"))
        );
    }

    #[test]
    fn t_05_044_both_day_fields_restricted_is_e025() {
        let diagnostic = parse_err("0 0 12 * * MON");
        assert_eq!(diagnostic.code, ErrorCode::DayFieldsBothSet.into());
        assert!(
            diagnostic
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("--dialect spring"))
        );
    }

    #[test]
    fn t_05_045_both_day_fields_question_is_e026() {
        let diagnostic = parse_err("0 0 12 ? * ?");
        assert_eq!(diagnostic.code, ErrorCode::DayFieldsBothQmark.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("exactly one of day-of-month and day-of-week must be `?`")
        );
    }

    #[test]
    fn t_05_046_dow_zero_is_e027_with_numbering_hint() {
        let diagnostic = parse_err("0 0 12 ? * 0");
        assert_eq!(diagnostic.code, ErrorCode::WeekdayZero.into());
        assert_eq!(
            diagnostic.hint.as_deref(),
            Some("Quartz SUN=1; 0 is Vixie/Spring numbering")
        );
    }

    #[test]
    fn t_05_055_hour_wrap_range_is_five_hours() {
        let schedule = parse_ok("0 0 22-2 ? * *");
        assert_eq!(hours(&schedule), vec![0, 1, 2, 22, 23]);
    }

    #[test]
    fn t_05_056_month_name_wrap_range_is_nov_to_feb() {
        let schedule = parse_ok("0 0 0 ? NOV-FEB MON");
        assert_eq!(months(&schedule), vec![1, 2, 11, 12]);
        assert_eq!(dow_days(&schedule), vec![1]);
    }

    #[test]
    fn t_05_060_finite_year_span_is_a_year_set() {
        let schedule = parse_ok("* * * * * ? 2010");
        assert_eq!(calendar(&schedule).years, YearSpec::Set(vec![2010]));
    }

    #[test]
    fn t_05_070_weekday_range_has_paste_note() {
        let schedule = parse_ok("0 0 9 ? * 1-5");
        assert_eq!(dow_days(&schedule), vec![1, 2, 3, 4, 7]);
        assert!(has_note(&schedule, LintId::CP012, "MON-FRI"));
    }

    #[test]
    fn t_05_071_nth_has_spring_paste_note() {
        let schedule = parse_ok("0 0 9 ? * 6#3");
        assert_eq!(dow_items(&schedule), &[DowItem::Nth(Weekday::Fri, 3)]);
        assert!(has_note(&schedule, LintId::CP012, "3rd Saturday"));
    }

    #[test]
    fn t_05_072_both_days_restricted_mentions_spring() {
        let diagnostic = parse_err("0 0 0 13 * FRI");
        assert_eq!(diagnostic.code, ErrorCode::DayFieldsBothSet.into());
        assert!(
            diagnostic
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("--dialect spring"))
        );
    }

    #[test]
    fn t_05_093_minute_step_sixty_is_e042() {
        assert_eq!(
            parse_err("0 */60 * * * ?").code,
            ErrorCode::StepExceedsSpan.into()
        );
    }

    #[test]
    fn t_05_094_dow_star_step_seven_is_sunday_with_note() {
        let schedule = parse_ok("0 0 0 ? * */7");
        assert_eq!(dow_days(&schedule), vec![7]);
        assert!(has_note(&schedule, LintId::CP014, "fires once a week"));
    }

    #[test]
    fn t_05_095_friday_to_monday_wraps() {
        let schedule = parse_ok("0 0 0 ? * FRI-MON");
        assert_eq!(dow_days(&schedule), vec![1, 5, 6, 7]);
    }

    #[test]
    fn t_05_096_year_start_step_stops_at_2198() {
        let schedule = parse_ok("0 0 0 1 1 ? 2027/3");
        let YearSpec::Set(years) = &calendar(&schedule).years else {
            panic!("expected a year set");
        };
        assert_eq!(years.len(), 58);
        assert_eq!(years.first().copied(), Some(2027));
        assert_eq!(years.last().copied(), Some(2198));
    }

    #[test]
    fn t_05_097_w_base_fourteen_parses_in_june() {
        let schedule = parse_ok("0 0 12 14W * ?");
        assert_eq!(hours(&schedule), vec![12]);
        assert_eq!(
            dom_items(&schedule),
            &[DomItem::NearestWeekday(NearestWeekdayBase::Day(14))]
        );
    }

    #[test]
    fn t_05_098_w_base_thirty_one_parses_in_may() {
        let schedule = parse_ok("0 0 0 31W * ?");
        assert_eq!(
            dom_items(&schedule),
            &[DomItem::NearestWeekday(NearestWeekdayBase::Day(31))]
        );
    }

    #[test]
    fn t_05_099_last_minus_five_w_parses_with_year() {
        let schedule = parse_ok("0 15 10 L-5W * ? 2010");
        assert_eq!(
            dom_items(&schedule),
            &[DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(5))]
        );
        assert_eq!(calendar(&schedule).years, YearSpec::Set(vec![2010]));
        assert_eq!(minutes(&schedule), vec![15]);
        assert_eq!(hours(&schedule), vec![10]);
    }

    #[test]
    fn t_05_101_sixth_weekday_third_has_paste_note() {
        let schedule = parse_ok("0 0 0 ? * 6#3");
        assert_eq!(dow_items(&schedule), &[DowItem::Nth(Weekday::Fri, 3)]);
        assert!(has_note(&schedule, LintId::CP012, "3rd Saturday"));
    }

    #[test]
    fn t_05_102_lower_case_l_is_uppercased_first() {
        let schedule = parse_ok("0 0 0 l * ?");
        assert_eq!(dom_items(&schedule), &[DomItem::Last { offset: 0 }]);
    }

    #[test]
    fn t_05_103_name_range_step_is_e045_with_numeric_hint() {
        let diagnostic = parse_err("0 0 9 ? * MON-FRI/2");
        assert_eq!(diagnostic.code, ErrorCode::QuartzNameForm.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("2-6/2"));
        assert_eq!(
            diagnostic.message,
            "Quartz ignores the step after a name: this would run every weekday"
        );
    }

    #[test]
    fn t_05_104_name_single_step_is_e045_with_numeric_hint() {
        let diagnostic = parse_err("0 0 9 ? * MON/2");
        assert_eq!(diagnostic.code, ErrorCode::QuartzNameForm.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("2/2"));
    }

    #[test]
    fn t_05_105_month_name_step_is_e045_with_numeric_hint() {
        let diagnostic = parse_err("0 0 9 1 JAN/3 ?");
        assert_eq!(diagnostic.code, ErrorCode::QuartzNameForm.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("1/3"));
    }

    #[test]
    fn t_05_106_number_to_name_range_is_e045_with_numeric_hint() {
        let diagnostic = parse_err("0 0 9 ? * 2-FRI");
        assert_eq!(diagnostic.code, ErrorCode::QuartzNameForm.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("2-6"));
    }

    #[test]
    fn t_05_107_numeric_dow_range_step_is_mon_wed_fri() {
        let schedule = parse_ok("0 0 9 ? * 2-6/2");
        assert_eq!(dow_days(&schedule), vec![1, 3, 5]);
        assert_eq!(hours(&schedule), vec![9]);
    }

    #[test]
    fn t_05_108_name_list_parses_without_step() {
        let schedule = parse_ok("0 0 9 ? * MON,WED-FRI");
        assert_eq!(dow_days(&schedule), vec![1, 3, 4, 5]);
        assert_eq!(calendar(&schedule).day.combine, DayCombine::DowOnly);
    }

    #[test]
    fn t_05_109_year_2190_is_set_with_horizon_warning() {
        let schedule = parse_ok("0 0 9 1 1 ? 2190");
        assert_eq!(calendar(&schedule).years, YearSpec::Set(vec![2190]));
        let warning = year_horizon_warning(&schedule, 2026).expect("2190 is past 2026+100");
        assert_eq!(warning.code, WarningCode::QuartzMaxYear.into());
        assert!(year_horizon_warning(&schedule, 2100).is_none());
    }

    #[test]
    fn t_02_006_quartz_year_1969_is_e032() {
        let diagnostic = parse_err("0 0 0 1 1 ? 1969");
        assert_eq!(diagnostic.code, ErrorCode::YearOutOfRange.into());
        assert_eq!(diagnostic.hint.as_deref(), Some("years 1970-2199"));
    }

    /// Every Quartz parse refusal points at a non-empty span.
    #[test]
    fn quartz_parse_errors_all_name_a_nonempty_span() {
        let inputs = [
            "0 99 * * * ?",
            "0 0 0 98 * MON",
            "0 99-5 * * * ?",
            "0 */0 * * * ?",
            "0 5/0 * * * ?",
            "0 1-5/0 * * * ?",
            "0 0-59/120 * * * ?",
            "0 5X * * * ?",
            "0 *X * * * ?",
            "0 0 0 ?X * MON",
            "0 0/5X * * * ?",
            "0 0 0 ? * MONDAY",
            "0 0 0 1 JANUARY ?",
            "0 0 0 ?,5 * MON",
            "0 0 0 ? * 6#3,2",
            "0 0 0 ? * 2-6L",
            "0 0 0 ? * 1-5#2",
            "0 0 0 ? * 5L,MON",
            "0 0 0 ? L MON",
            "0 0 0 L-W * ?",
            "0 0 0 1-5W * ?",
            "0 0 0 5-0 * ?",
            "0 0 0 1 1 ? 1969",
            "0 0 0 5C * ?",
            "0 0 12 * * MON",
            "0 0 12 ? * ?",
            "0 0 12 ? * 0",
            "0 0 9 ? * MON-FRI/2",
            "0 0 9 ? * MON/2",
            "0 0 9 1 JAN/3 ?",
            "0 0 9 ? * 2-FRI",
            "0 * * * *",
            "@daily",
        ];
        for input in inputs {
            let diagnostic = parse_err(input);
            let span = diagnostic.span.expect("every parse error names a span");
            assert!(span.end > span.start, "{input}");
        }
    }

    /// ST-6: the router sends `--dialect spring` to the Spring parser, not E034.
    #[test]
    fn spring_dialect_routes_to_the_spring_parser() {
        let options = ParseOptions {
            dialect: Dialect::Spring,
            ..ParseOptions::default()
        };
        let schedule = parse("0 0 0 * * *", &options).expect("spring is enabled");
        assert_eq!(schedule.dialect, Dialect::Spring);
        assert_eq!(schedule.runtime, crate::Runtime::Spring);
    }

    fn arb_numeric_field(lo: u8, hi: u8, limit: u8) -> BoxedStrategy<String> {
        let scalar = (lo..=hi).prop_map(|value| value.to_string());
        let range = (lo..=hi, lo..=hi).prop_map(move |(left, right)| format!("{left}-{right}"));
        let step_star = (1u8..=limit).prop_map(move |step| format!("*/{step}"));
        let step_leading = (1u8..=limit).prop_map(move |step| format!("/{step}"));
        let step_value =
            (lo..=hi, 1u8..=limit).prop_map(move |(value, step)| format!("{value}/{step}"));
        let step_range = (lo..=hi, lo..=hi, 1u8..=limit)
            .prop_map(move |(left, right, step)| format!("{left}-{right}/{step}"));
        let list = prop::collection::vec(scalar.clone(), 2..4).prop_map(|items| items.join(","));
        prop_oneof![
            20 => Just("*".to_string()),
            20 => scalar,
            15 => range,
            10 => step_star,
            10 => step_leading,
            10 => step_value,
            10 => step_range,
            5 => list,
        ]
        .boxed()
    }

    fn arb_year_field() -> BoxedStrategy<Option<String>> {
        let single = (1970u16..=2199).prop_map(|year| Some(year.to_string()));
        let range = (1970u16..=2199, 1970u16..=2199).prop_map(|(left, right)| {
            let (low, high) = if left <= right {
                (left, right)
            } else {
                (right, left)
            };
            Some(format!("{low}-{high}"))
        });
        let step = (1u16..=120).prop_map(|step| Some(format!("2027/{step}")));
        prop_oneof![
            30 => Just(None),
            20 => Just(Some("*".to_string())),
            25 => single,
            15 => range,
            10 => step,
        ]
        .boxed()
    }

    fn arb_star_field(limit: u8) -> BoxedStrategy<String> {
        prop_oneof![
            30 => Just("*".to_string()),
            70 => (1u8..=limit).prop_map(move |step| format!("*/{step}")),
        ]
        .boxed()
    }

    // Minute and hour stay star-headed: the Quartz renderer writes a full set as
    // `*`, and the canonical key carries the cronie DST class, so a non-star full
    // field would change that flag on the round trip.
    fn arb_quartz_expression() -> impl Strategy<Value = String> {
        (
            arb_numeric_field(0, 59, 59),
            arb_star_field(59),
            arb_star_field(23),
            arb_numeric_field(1, 31, 31),
            arb_numeric_field(1, 12, 12),
            arb_numeric_field(1, 7, 7),
            any::<bool>(),
            arb_year_field(),
        )
            .prop_map(
                |(second, minute, hour, dom, month, dow, dom_question, year)| {
                    let (dom, dow) = if dom_question {
                        ("?".to_string(), dow)
                    } else {
                        (dom, "?".to_string())
                    };
                    let head = format!("{second} {minute} {hour} {dom} {month} {dow}");
                    match year {
                        Some(year) => format!("{head} {year}"),
                        None => head,
                    }
                },
            )
    }

    proptest! {
        /// Generated accepted expressions survive a render-and-reparse round trip.
        #[test]
        fn t_05_090_quartz_grammar_round_trips(expr in arb_quartz_expression()) {
            let schedule = parse_ok(&expr);
            let text = crate::to_dialect_text(&schedule, Dialect::Quartz)
                .unwrap_or_else(|error| panic!("expected quartz rendering for {expr}: {error}"));
            let reparsed = parse_ok(&text);
            prop_assert_eq!(reparsed.canonical(), schedule.canonical());
        }

        /// Arbitrary bytes never panic and only produce named parse codes.
        #[test]
        fn t_05_092_arbitrary_bytes_never_panic(
            bytes in prop::collection::vec(any::<u8>(), 0..300),
        ) {
            let input = String::from_utf8_lossy(&bytes);
            if let Err(diagnostics) = parse(&input, &options()) {
                prop_assert!(!diagnostics.0.is_empty());
                let diagnostic = diagnostics.0.first().expect("a diagnostic is present");
                let allowed = matches!(
                    diagnostic.code,
                    Code::E(code) if matches!(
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
                            | ErrorCode::StepZero
                            | ErrorCode::BadName
                            | ErrorCode::MacroNotInDialect
                            | ErrorCode::DayFieldsBothSet
                            | ErrorCode::DayFieldsBothQmark
                            | ErrorCode::WeekdayZero
                            | ErrorCode::SpecialNotSole
                            | ErrorCode::NthOutOfRange
                            | ErrorCode::LastOffsetOutOfRange
                            | ErrorCode::WBaseOutOfRange
                            | ErrorCode::YearOutOfRange
                            | ErrorCode::StepExceedsSpan
                            | ErrorCode::QuestionPosition
                            | ErrorCode::SpecialPosition
                            | ErrorCode::QuartzNameForm
                    )
                );
                prop_assert!(allowed, "unexpected code {:?} for {input:?}", diagnostic.code);
            }
        }
    }
}
