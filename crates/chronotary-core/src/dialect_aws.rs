//! AWS `EventBridge` scheduled-rule/Scheduler dialect (Tier B, STRETCH ST-3).
//!
//! `cron(...)` is parsed through the Quartz grammar with the AWS feature mask;
//! `rate(...)` and `at(...)` build the shared anchored and once triggers.

use crate::dialect::{Dialect, ParseOptions, Runtime};
use crate::error::{Diagnostic, Diagnostics, ErrorCode};
use crate::ir::{FieldOrigin, Schedule, SyntaxFlags, Trigger};
use crate::span::Span;

const RATE_UNITS: [(&str, u64, &str); 6] = [
    ("minute", 60, "minute"),
    ("minutes", 60, "minutes"),
    ("hour", 3_600, "hour"),
    ("hours", 3_600, "hours"),
    ("day", 86_400, "day"),
    ("days", 86_400, "days"),
];

/// Parse an `EventBridge` expression into the shared IR.
pub(crate) fn parse_aws(input: &str, opts: &ParseOptions) -> Result<Schedule, Diagnostics> {
    let runtime = opts.runtime.unwrap_or(Runtime::EventbridgeScheduler);
    let trimmed = input.trim_matches(' ');
    let trimmed_start = u32::try_from(
        input
            .len()
            .saturating_sub(input.trim_start_matches(' ').len()),
    )
    .unwrap_or(0);
    let Some((head, inner)) = wrapper(trimmed) else {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::AwsWrapper)
                .span(whole_span(input))
                .hint("EventBridge needs `cron(...)`")
                .echo(input),
        ));
    };
    let base =
        trimmed_start.saturating_add(u32::try_from(head.len().saturating_add(1)).unwrap_or(0));
    if runtime == Runtime::EventbridgeRule && !zone_is_utc(opts) {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::AwsRuleUtcOnly)
                .hint("EventBridge rules always run in UTC; use --runtime eventbridge-scheduler for a zone")
                .echo(input),
        ));
    }
    match head {
        "cron" => {
            let schedule =
                crate::dialect_quartz::parse_aws_cron(inner, opts).map_err(|mut diagnostics| {
                    for diagnostic in &mut diagnostics.0 {
                        if let Some(span) = diagnostic.span {
                            diagnostic.span = Some(Span {
                                start: span.start.saturating_add(base),
                                end: span.end.saturating_add(base),
                            });
                        }
                        if diagnostic.echo.is_some() {
                            diagnostic.echo =
                                Some(crate::escape::escape_for_display(input).into_owned());
                        }
                    }
                    diagnostics
                })?;
            Ok(shift_schedule(schedule, input, base))
        }
        "rate" => parse_rate(inner, input, opts, runtime),
        "at" => parse_at(inner, input, opts, runtime),
        _ => Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::AwsWrapper)
                .span(whole_span(input))
                .hint("EventBridge needs `cron(...)`")
                .echo(input),
        )),
    }
}

fn zone_is_utc(opts: &ParseOptions) -> bool {
    match &opts.zone {
        None | Some(crate::tz::ZoneSpec::Utc) => true,
        Some(crate::tz::ZoneSpec::Fixed { offset_seconds }) => *offset_seconds == 0,
        Some(crate::tz::ZoneSpec::Iana(_)) => false,
    }
}

fn whole_span(input: &str) -> Span {
    Span {
        start: 0,
        end: u32::try_from(input.len()).unwrap_or(u32::MAX),
    }
}

/// Split `name(inner)` and reject trailing bytes after the closing parenthesis.
fn wrapper(text: &str) -> Option<(&'static str, &str)> {
    let head = if let Some(inner) = text.strip_prefix("cron(") {
        ("cron", inner)
    } else if let Some(inner) = text.strip_prefix("rate(") {
        ("rate", inner)
    } else {
        ("at", text.strip_prefix("at(")?)
    };
    let inner = head.1.strip_suffix(')')?;
    Some((head.0, inner))
}

fn shift_schedule(mut schedule: Schedule, input: &str, base: u32) -> Schedule {
    let shift = |span: &mut Span| {
        span.start = span.start.saturating_add(base);
        span.end = span.end.saturating_add(base);
    };
    shift(&mut schedule.flags.sec.text);
    shift(&mut schedule.flags.min.text);
    shift(&mut schedule.flags.hour.text);
    shift(&mut schedule.flags.dom.text);
    shift(&mut schedule.flags.month.text);
    shift(&mut schedule.flags.dow.text);
    for note in &mut schedule.flags.notes {
        shift(&mut note.span);
    }
    schedule.source = input.to_string();
    schedule
}

fn empty_origin() -> FieldOrigin {
    FieldOrigin {
        first_char_star: false,
        is_exact_star_or_q: false,
        had_step_gt1: false,
        robfig_star_bit: false,
        text: Span { start: 0, end: 0 },
    }
}

fn empty_flags() -> SyntaxFlags {
    SyntaxFlags {
        sec: empty_origin(),
        min: empty_origin(),
        hour: empty_origin(),
        dom: empty_origin(),
        month: empty_origin(),
        dow: empty_origin(),
        macro_name: None,
        tz_prefix: false,
        notes: Vec::new(),
    }
}

fn parse_rate(
    inner: &str,
    input: &str,
    opts: &ParseOptions,
    runtime: Runtime,
) -> Result<Schedule, Diagnostics> {
    let mut parts = inner.split_ascii_whitespace();
    let (Some(value_text), Some(unit), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(Diagnostics::one(e036(
            input,
            "write `rate(<positive integer> <unit>)` with units minute(s), hour(s) or day(s)",
        )));
    };
    let Ok(value) = value_text.parse::<u64>() else {
        return Err(Diagnostics::one(e036(
            input,
            "the rate value must be a positive integer",
        )));
    };
    if value == 0 || value > 1_000_000 {
        return Err(Diagnostics::one(e036(
            input,
            "the rate value must be a positive integer no larger than 1000000",
        )));
    }
    let Some((seconds, singular, plural)) = RATE_UNITS
        .iter()
        .find(|(name, _, _)| *name == unit)
        .map(|(_, seconds, _)| (*seconds, unit.trim_end_matches('s'), unit))
    else {
        return Err(Diagnostics::one(e036(
            input,
            "unit must be minute(s), hour(s) or day(s)",
        )));
    };
    let plural_ok = value != 1 && unit == plural && unit != singular;
    let singular_ok = value == 1 && unit == singular;
    if !(plural_ok || singular_ok) {
        return Err(Diagnostics::one(e036(
            input,
            if value == 1 {
                "with 1 the unit must be singular: minute, hour or day"
            } else {
                "with a value other than 1 the unit must be plural: minutes, hours or days"
            },
        )));
    }
    let period_seconds = value
        .checked_mul(seconds)
        .ok_or_else(|| Diagnostics::one(e036(input, "the rate period is too large")))?;
    let schedule = Schedule {
        dialect: Dialect::Aws,
        runtime,
        trigger: Trigger::Anchored { period_seconds },
        flags: empty_flags(),
        zone: opts.zone.clone(),
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn parse_at(
    inner: &str,
    input: &str,
    opts: &ParseOptions,
    runtime: Runtime,
) -> Result<Schedule, Diagnostics> {
    if runtime == Runtime::EventbridgeRule {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::AwsAtUnderRule)
                .span(whole_span(input))
                .hint("at() exists only on EventBridge Scheduler; use --runtime eventbridge-scheduler")
                .echo(input),
        ));
    }
    let Some(local) = parse_local(inner) else {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::BadInstant)
                .span(whole_span(input))
                .hint("write `at(yyyy-mm-ddThh:mm:ss)`, for example at(2027-03-14T02:30:00)")
                .echo(input),
        ));
    };
    let schedule = Schedule {
        dialect: Dialect::Aws,
        runtime,
        trigger: Trigger::Once { local },
        flags: empty_flags(),
        zone: opts.zone.clone(),
        source: input.to_string(),
        warnings: Vec::new(),
    };
    schedule.validate()?;
    Ok(schedule)
}

fn parse_local(text: &str) -> Option<jiff::civil::DateTime> {
    let bytes = text.as_bytes();
    if bytes.len() != 19 {
        return None;
    }
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }
    let number = |start: usize, end: usize| -> Option<u32> {
        let part = text.get(start..end)?;
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let year = i16::try_from(number(0, 4)?).ok()?;
    let month = i8::try_from(number(5, 7)?).ok()?;
    let day = i8::try_from(number(8, 10)?).ok()?;
    let hour = i8::try_from(number(11, 13)?).ok()?;
    let minute = i8::try_from(number(14, 16)?).ok()?;
    let second = i8::try_from(number(17, 19)?).ok()?;
    if !(1970..=2199).contains(&year) {
        return None;
    }
    let date = jiff::civil::Date::new(year, month, day).ok()?;
    Some(date.at(hour, minute, second, 0))
}

fn e036(input: &str, hint: &str) -> Diagnostic {
    Diagnostic::new(ErrorCode::AwsRate)
        .span(whole_span(input))
        .hint(hint)
        .echo(input)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Code;
    use crate::error::WarningCode;
    use crate::ir::{DowItem, LintId, Trigger};
    use crate::limits::Limits;
    use crate::tz::{DstNote, ZoneSpec};
    use jiff::Timestamp;

    fn parse_with(
        input: &str,
        runtime: Runtime,
        zone: Option<ZoneSpec>,
    ) -> Result<Schedule, Diagnostics> {
        crate::parse(
            input,
            &ParseOptions {
                dialect: Dialect::Aws,
                runtime: Some(runtime),
                zone,
                limits: Limits::default(),
            },
        )
    }

    fn parse_ok(input: &str) -> Schedule {
        parse_with(input, Runtime::EventbridgeScheduler, None).expect("AWS expression parses")
    }

    fn code(input: &str) -> ErrorCode {
        match parse_with(input, Runtime::EventbridgeScheduler, None)
            .expect_err("AWS expression must fail")
            .0
            .first()
            .expect("a diagnostic")
            .code
        {
            Code::E(code) => code,
            Code::W(_) => panic!("expected an error code"),
        }
    }

    /// `EventBridge` rules run in UTC only: a zero offset counts as UTC, any other does not.
    #[test]
    fn eventbridge_rule_accepts_only_a_utc_zone() {
        let rule = |offset_seconds| {
            parse_with(
                "cron(0 12 * * ? *)",
                Runtime::EventbridgeRule,
                Some(ZoneSpec::Fixed { offset_seconds }),
            )
        };
        assert!(rule(0).is_ok());
        assert!(rule(3_600).is_err());
    }

    /// T-06-003 / EC-EB-003: AWS 1-5 is SUN-THU and CP012 reports the paste error.
    #[test]
    fn t_06_003_aws_weekday_numbering_is_sunday_to_thursday() {
        let schedule = parse_ok("cron(0 9 ? * 1-5 *)");
        let Trigger::Calendar(calendar) = &schedule.trigger else {
            panic!("a calendar trigger");
        };
        let Some(DowItem::Days(days)) = calendar.day.dow.first() else {
            panic!("a plain weekday set");
        };
        assert!(days.contains(7), "Sunday (ISO 7) is included");
        for iso in 1..=4 {
            assert!(days.contains(iso), "ISO weekday {iso} is included");
        }
        assert!(!days.contains(5), "Friday is excluded");
        assert!(!days.contains(6), "Saturday is excluded");
        let now = "2026-12-18T18:00:00Z"
            .parse::<Timestamp>()
            .expect("a test instant");
        let meta = crate::lint::SourceMeta::default();
        let mut ctx = crate::lint::LintCtx::for_schedule(&schedule, None, now, &meta)
            .expect("a lint context");
        let findings = crate::lint::lint(&schedule, &mut ctx).expect("lint succeeds");
        assert!(
            findings.iter().any(|finding| finding.rule == LintId::CP012),
            "CP012 must fire"
        );
    }

    /// EC-EB-009: a star step is accepted with W006, while 0/15 is silent.
    #[test]
    fn t_06_009_aws_star_step_warns_and_leading_step_does_not() {
        assert_eq!(
            parse_ok("cron(*/15 * * * ? *)").warnings,
            vec![WarningCode::AwsSyntaxUndocumented]
        );
        assert!(parse_ok("cron(0/15 * * * ? *)").warnings.is_empty());
        assert_eq!(
            parse_ok("cron(0 0-10/2 * * ? *)").warnings,
            vec![WarningCode::AwsSyntaxUndocumented]
        );
    }

    /// EC-EB-007 and EC-EB-006: the field-count hints name the AWS shape.
    #[test]
    fn t_06_007_aws_field_count_hints_name_seconds_and_six_fields() {
        let error = parse_with("cron(0 0 9 * * ? *)", Runtime::EventbridgeScheduler, None)
            .expect_err("seven fields are refused");
        assert_eq!(error.0[0].code, ErrorCode::WrongFieldCount.into());
        assert!(
            error.0[0]
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("no seconds"))
        );
        let error = parse_with("cron(0 9 * * ?)", Runtime::EventbridgeScheduler, None)
            .expect_err("five fields are refused");
        assert!(
            error.0[0]
                .hint
                .as_deref()
                .is_some_and(|hint| hint.contains("AWS needs 6 fields"))
        );
    }

    /// EC-EB-016..018 and the MOD-06 rate table: units, values and periods.
    #[test]
    fn t_06_016_aws_rate_table_lowers_to_anchored_seconds() {
        for (input, seconds) in [
            ("rate(1 minute)", 60),
            ("rate(5 minutes)", 300),
            ("rate(1 hour)", 3_600),
            ("rate(2 hours)", 7_200),
            ("rate(1 day)", 86_400),
            ("rate(7 days)", 604_800),
        ] {
            assert_eq!(
                parse_ok(input).trigger,
                Trigger::Anchored {
                    period_seconds: seconds
                },
                "{input}"
            );
        }
        for input in [
            "rate(1 minutes)",
            "rate(5 minute)",
            "rate(0 hours)",
            "rate(-1 hours)",
            "rate(1.5 hours)",
            "rate(5 weeks)",
        ] {
            assert_eq!(code(input), ErrorCode::AwsRate, "{input}");
        }
    }

    /// EC-EB-017: an anchored rate needs --anchor before time questions.
    #[test]
    fn t_06_017_aws_rate_requires_an_anchor_and_advances_from_it() {
        let schedule = parse_ok("rate(5 minutes)");
        let Err(error) =
            crate::occur::EvalCtx::for_schedule(&schedule, None, None, Limits::default())
        else {
            panic!("no anchor is refused");
        };
        assert_eq!(error.0[0].code, ErrorCode::AnchorRequired.into());
        let anchor = "2026-12-18T18:00:00Z"
            .parse::<Timestamp>()
            .expect("a test instant");
        let ctx =
            crate::occur::EvalCtx::for_schedule(&schedule, None, Some(anchor), Limits::default())
                .expect("a context");
        let occurrence = crate::occur::next(&schedule, anchor, &ctx)
            .expect("next succeeds")
            .expect("an occurrence");
        assert_eq!(occurrence.instant.to_string(), "2026-12-18T18:05:00Z");
    }

    /// EC-EB-019: `at()` uses a civil date and reports E110 for an impossible day.
    #[test]
    fn t_06_019_aws_at_rejects_an_impossible_date() {
        assert_eq!(code("at(2027-02-30T10:00:00)"), ErrorCode::BadInstant);
        assert_eq!(code("at(2027-01-01T10:00)"), ErrorCode::BadInstant);
        let schedule = parse_ok("at(2027-03-14T04:30:00)");
        assert!(matches!(schedule.trigger, Trigger::Once { .. }));
    }

    /// EC-EB-020: `at()` in a DST gap is runtime-dependent, not a guessed instant.
    #[test]
    fn t_06_020_aws_at_in_a_gap_is_runtime_dependent() {
        let schedule = parse_with(
            "at(2027-03-14T02:30:00)",
            Runtime::EventbridgeScheduler,
            Some(ZoneSpec::Iana("America/New_York".to_string())),
        )
        .expect("the schedule parses");
        let ctx = crate::occur::EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .expect("a context");
        let now = "2027-03-14T00:00:00Z"
            .parse::<Timestamp>()
            .expect("a test instant");
        let occurrence = crate::occur::next(&schedule, now, &ctx)
            .expect("next succeeds")
            .expect("a marker");
        assert!(matches!(
            occurrence.dst_note,
            Some(DstNote::RuntimeDependent { .. })
        ));
    }

    /// EC-EB-021: the eb-scheduler row fires the second fold instance (LA 01:30 PST).
    #[test]
    fn t_06_021_aws_scheduler_fold_fires_the_later_instance() {
        let schedule = parse_with(
            "cron(30 1 * * ? *)",
            Runtime::EventbridgeScheduler,
            Some(ZoneSpec::Iana("America/Los_Angeles".to_string())),
        )
        .expect("the schedule parses");
        let ctx = crate::occur::EvalCtx::for_schedule(&schedule, None, None, Limits::default())
            .expect("a context");
        let now = "2027-11-07T00:00:00Z"
            .parse::<Timestamp>()
            .expect("a test instant");
        let occurrence = crate::occur::next(&schedule, now, &ctx)
            .expect("next succeeds")
            .expect("an occurrence");
        assert_eq!(occurrence.instant.to_string(), "2027-11-07T09:30:00Z");
        assert_eq!(
            occurrence.dst_note,
            Some(DstNote::FoldSecond {
                row: "eb-scheduler"
            })
        );
    }

    /// EC-EB-022: the rule runtime refuses a non-UTC zone with E050 at usage exit 64.
    #[test]
    fn t_06_022_aws_rule_refuses_a_non_utc_zone_with_e050() {
        let error = parse_with(
            "cron(0 9 ? * 2-6 *)",
            Runtime::EventbridgeRule,
            Some(ZoneSpec::Iana("Europe/Paris".to_string())),
        )
        .expect_err("a rule cannot run in Paris");
        assert_eq!(error.0[0].code, ErrorCode::AwsRuleUtcOnly.into());
        assert_eq!(error.exit_class(), crate::error::ExitClass::Usage);
    }

    /// `at()` exists only under the Scheduler runtime (E037).
    #[test]
    fn aws_at_under_the_rule_runtime_is_e037() {
        let error = parse_with("at(2027-03-14T02:30:00)", Runtime::EventbridgeRule, None)
            .expect_err("at() is Scheduler-only");
        assert_eq!(error.0[0].code, ErrorCode::AwsAtUnderRule.into());
    }
}
