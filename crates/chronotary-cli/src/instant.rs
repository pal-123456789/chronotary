//! Parsing of `--now`, `--from`, `--to` and `--anchor` instants, plus the fixed-zone
//! helpers used by the `eq` and `never` decisions.

use chronotary_core::tz::{Classified, TransitionCache, ZoneRef, ZoneSpec, classify};
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, escape_for_display};
use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::args::{CommonOpts, FoldArg};

fn bad_instant(message: &str, hint: Option<&str>) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::BadInstant);
    diagnostic.message = message.to_string();
    diagnostic.hint = hint.map(str::to_string);
    Diagnostics::one(diagnostic)
}

fn ambiguous_local(message: &str, hint: Option<&str>) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::AmbiguousLocalInstant);
    diagnostic.message = message.to_string();
    diagnostic.hint = hint.map(str::to_string);
    Diagnostics::one(diagnostic)
}

fn instant_out_of_range() -> Diagnostics {
    Diagnostics::one(
        Diagnostic::new(ErrorCode::InstantOutOfRange)
            .hint("supported range: 1970-01-01T00:00Z to 9999-12-30T22:00Z"),
    )
}

fn clock_timestamp() -> Result<Timestamp, Diagnostics> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|_| instant_out_of_range())?;
    let seconds = i64::try_from(now.as_secs()).map_err(|_| instant_out_of_range())?;
    Timestamp::from_second(seconds).map_err(|_| instant_out_of_range())
}

fn validate_range(timestamp: Timestamp) -> Result<Timestamp, Diagnostics> {
    if timestamp.as_second() < 0 || timestamp > Timestamp::MAX {
        return Err(instant_out_of_range());
    }
    Ok(timestamp)
}

fn has_seconds_60(text: &str) -> bool {
    let Some((_, time)) = text.split_once('T').or_else(|| text.split_once(' ')) else {
        return false;
    };
    let bytes = time.as_bytes();
    bytes.len() >= 8
        && bytes.get(2) == Some(&b':')
        && bytes.get(5) == Some(&b':')
        && bytes.get(6) == Some(&b'6')
        && bytes.get(7) == Some(&b'0')
}

fn date_out_of_range(text: &str) -> bool {
    let date = text.split(['T', ' ']).next().unwrap_or(text);
    let mut parts = date.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let (Ok(year), Ok(month), Ok(day)) = (
        year.parse::<i32>(),
        month.parse::<u32>(),
        day.parse::<u32>(),
    ) else {
        return false;
    };
    if !(1970..=9999).contains(&year) {
        return true;
    }
    if year == 9999 && month == 12 && day > 30 {
        return true;
    }
    if year == 9999 && month == 12 && day == 30 {
        let Some((_, time)) = text.split_once('T').or_else(|| text.split_once(' ')) else {
            return false;
        };
        let hms = time.split(['Z', '+', '-', '.']).next().unwrap_or("");
        let mut pieces = hms.split(':');
        let hour = pieces
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        let minute = pieces
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        let second = pieces
            .next()
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(0);
        if hour > 22 || (hour == 22 && (minute > 0 || second > 0)) {
            return true;
        }
    }
    false
}

fn civil_to_wall_seconds(datetime: jiff::civil::DateTime) -> Result<i64, Diagnostics> {
    let zoned = datetime
        .to_zoned_datetime(TimeZone::UTC)
        .map_err(|_| instant_out_of_range())?;
    Ok(zoned.timestamp().as_second())
}

fn format_suggestion(wall_seconds: i64, with_seconds: bool) -> Option<String> {
    let timestamp = Timestamp::from_second(wall_seconds).ok()?;
    let zoned = timestamp.to_zoned_datetime(TimeZone::UTC);
    let text = zoned.datetime().to_string();
    if with_seconds {
        Some(text)
    } else {
        Some(text.get(..16).map_or(text.clone(), str::to_string))
    }
}

fn resolve_local(
    datetime: jiff::civil::DateTime,
    zone: Option<&ZoneRef>,
    fold: Option<FoldArg>,
) -> Result<Timestamp, Diagnostics> {
    let Some(zone) = zone else {
        return Err(bad_instant(
            "a local instant needs --tz",
            Some("pass --tz <ZONE> or include an offset"),
        ));
    };
    let wall_seconds = civil_to_wall_seconds(datetime)?;
    let mut cache = TransitionCache::new(zone);
    let instant = match classify(wall_seconds, zone, &mut cache) {
        Classified::Normal { offset } => wall_seconds - i64::from(offset),
        Classified::Gap { t } => {
            let gap_end = t.at + i64::from(t.after);
            let suggestion = format_suggestion(gap_end, false).unwrap_or_default();
            let time = datetime.to_string();
            let hint = format!("try {suggestion}");
            return Err(ambiguous_local(
                &format!("{time} does not exist in {}; try {suggestion}", zone.name()),
                Some(&hint),
            ));
        }
        Classified::Fold { t } => {
            let first = wall_seconds - i64::from(t.before);
            let second = wall_seconds - i64::from(t.after);
            match fold {
                Some(FoldArg::First) => first,
                Some(FoldArg::Second) => second,
                None => {
                    let first_text = format_suggestion(first, true).unwrap_or_default();
                    let second_text = format_suggestion(second, true).unwrap_or_default();
                    let message = format!(
                        "{datetime} happens twice in {}; add --fold first ({first_text}) or --fold second ({second_text})",
                        zone.name()
                    );
                    return Err(ambiguous_local(
                        &message,
                        Some("add --fold first or --fold second"),
                    ));
                }
            }
        }
    };
    validate_range(Timestamp::from_second(instant).map_err(|_| instant_out_of_range())?)
}

/// Parse one instant in the selected zone.
pub(crate) fn parse_instant(
    text: &str,
    zone: Option<&ZoneRef>,
    fold: Option<FoldArg>,
) -> Result<Timestamp, Diagnostics> {
    let text = text.trim();
    if text == "now" {
        return clock_timestamp();
    }
    if has_seconds_60(text) {
        return Err(bad_instant(
            "seconds must be 00-59",
            Some("use RFC 3339, e.g. `2027-03-14T02:30:00-04:00`"),
        ));
    }
    if date_out_of_range(text) {
        return Err(instant_out_of_range());
    }
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return validate_range(timestamp);
    }
    if let Ok(datetime) = text.parse::<jiff::civil::DateTime>() {
        return resolve_local(datetime, zone, fold);
    }
    if let Ok(date) = text.parse::<jiff::civil::Date>() {
        return resolve_local(date.at(0, 0, 0, 0), zone, fold);
    }
    Err(bad_instant(
        "invalid instant",
        Some("use RFC 3339, e.g. `2027-03-14T02:30:00-04:00` or a local time with `--tz`"),
    ))
}

/// Parse an instant that must carry `Z` or an offset, as `why --at` requires.
pub(crate) fn parse_offset_instant(text: &str) -> Result<Timestamp, Diagnostics> {
    let text = text.trim();
    if text == "now" {
        return clock_timestamp();
    }
    if has_seconds_60(text) {
        return Err(bad_instant(
            "seconds must be 00-59",
            Some("use RFC 3339, e.g. `2027-03-14T02:30:00-04:00`"),
        ));
    }
    if date_out_of_range(text) {
        return Err(instant_out_of_range());
    }
    if has_offset(text)
        && let Ok(timestamp) = text.parse::<Timestamp>()
    {
        return validate_range(timestamp);
    }
    if text.parse::<jiff::civil::DateTime>().is_ok() || text.parse::<jiff::civil::Date>().is_ok() {
        return Err(ambiguous_local(
            &format!("local instant without an offset: {text}"),
            Some("add Z or an offset, e.g. 2027-11-07T01:30:00-05:00"),
        ));
    }
    Err(bad_instant(
        "invalid instant",
        Some("use RFC 3339, e.g. `2027-03-14T02:30:00-04:00`"),
    ))
}

fn has_offset(text: &str) -> bool {
    let Some((_, time)) = text.split_once('T').or_else(|| text.split_once(' ')) else {
        return false;
    };
    time.bytes()
        .any(|byte| matches!(byte, b'Z' | b'z' | b'+' | b'-'))
}

fn environment_error(message: &str) -> Diagnostics {
    bad_instant(
        &format!("CHRONOTARY_NOW: {message}"),
        Some("use RFC 3339, e.g. `2027-03-14T02:30:00-04:00`"),
    )
}

/// Resolve the `--now` instant, falling back to `CHRONOTARY_NOW` and then the clock.
pub(crate) fn resolve_now(
    common: &CommonOpts,
    zone: Option<&ZoneRef>,
) -> Result<Timestamp, Diagnostics> {
    if let Some(text) = &common.now {
        return parse_instant(text, zone, common.fold);
    }
    match std::env::var("CHRONOTARY_NOW") {
        Ok(text) => parse_instant(&text, zone, common.fold).map_err(|diagnostics| {
            let message = diagnostics.0.first().map_or_else(
                || "invalid instant".to_string(),
                |item| item.message.clone(),
            );
            environment_error(&message)
        }),
        Err(std::env::VarError::NotUnicode(_)) => Err(environment_error("not valid Unicode")),
        Err(std::env::VarError::NotPresent) => clock_timestamp(),
    }
}

/// Resolve the optional `--anchor` instant.
pub(crate) fn resolve_anchor(
    common: &CommonOpts,
    zone: Option<&ZoneRef>,
) -> Result<Option<Timestamp>, Diagnostics> {
    match &common.anchor {
        Some(text) => parse_instant(text, zone, common.fold).map(Some),
        None => Ok(None),
    }
}

/// Parse a zone name; this build accepts UTC and fixed offsets only.
pub(crate) fn parse_zone(text: &str) -> Result<ZoneSpec, Diagnostics> {
    if matches!(
        text,
        "UTC" | "Etc/UTC" | "Z" | "Etc/Universal" | "Zulu" | "GMT"
    ) {
        return Ok(ZoneSpec::Utc);
    }
    if let Some(offset) = parse_fixed_offset(text) {
        return Ok(ZoneSpec::Fixed {
            offset_seconds: offset,
        });
    }
    let mut diagnostic = Diagnostic::new(ErrorCode::ZoneFormUnsupported);
    diagnostic.message = format!(
        "zone form is not supported: this build decides UTC and fixed offsets only (got {})",
        escape_for_display(text)
    );
    Err(Diagnostics::one(diagnostic))
}

/// Parse a fixed offset of the form `[UTC|GMT](+|-)HH[:MM]`.
fn parse_fixed_offset(text: &str) -> Option<i32> {
    let rest = text
        .strip_prefix("UTC")
        .or_else(|| text.strip_prefix("GMT"))
        .unwrap_or(text);
    let (negative, body) = match rest.as_bytes().first() {
        Some(b'+') => (false, rest.get(1..)?),
        Some(b'-') => (true, rest.get(1..)?),
        _ => return None,
    };
    let (hour_text, minute_text) = match body.split_once(':') {
        Some((hour, minute)) => (hour, Some(minute)),
        None => (body, None),
    };
    if hour_text.is_empty() || hour_text.len() > 2 || !all_digits(hour_text) {
        return None;
    }
    let hour: i32 = hour_text.parse().ok()?;
    let minute: i32 = match minute_text {
        None => 0,
        Some(minute) => {
            if minute.len() != 2 || !all_digits(minute) {
                return None;
            }
            minute.parse().ok()?
        }
    };
    if hour > 25 || minute > 59 {
        return None;
    }
    let seconds = hour
        .checked_mul(3_600)?
        .checked_add(minute.checked_mul(60)?)?;
    Some(if negative { -seconds } else { seconds })
}

fn all_digits(text: &str) -> bool {
    text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Resolve `--now` for the fixed-zone decisions: an explicit instant, `now`,
/// `CHRONOTARY_NOW` or the system clock.
pub(crate) fn resolve_fixed_now(
    argument: Option<&str>,
    zone: &ZoneSpec,
) -> Result<Timestamp, Diagnostics> {
    match argument {
        Some("now") | None => clock_or_env(zone),
        Some(text) => parse_fixed_instant(text, zone),
    }
}

fn clock_or_env(zone: &ZoneSpec) -> Result<Timestamp, Diagnostics> {
    match std::env::var_os("CHRONOTARY_NOW") {
        Some(value) => {
            let Some(text) = value.to_str() else {
                return Err(instant_error(
                    "invalid instant in CHRONOTARY_NOW (not valid Unicode)",
                ));
            };
            if text == "now" {
                return Ok(Timestamp::now());
            }
            parse_fixed_instant(text, zone).map_err(|_| {
                instant_error(&format!(
                    "invalid instant in CHRONOTARY_NOW: {}",
                    escape_for_display(text)
                ))
            })
        }
        None => Ok(Timestamp::now()),
    }
}

/// Parse one fixed-zone instant: RFC 3339 with an offset, a local civil time, or a date.
pub(crate) fn parse_fixed_instant(text: &str, zone: &ZoneSpec) -> Result<Timestamp, Diagnostics> {
    if text == "now" {
        return clock_or_env(zone);
    }
    if has_second_60(text) {
        return Err(instant_error("seconds must be 00-59"));
    }
    if let Ok(timestamp) = text.parse::<Timestamp>() {
        return checked(timestamp);
    }
    if let Some(year) = leading_year(text)
        && year >= 9999
    {
        return Err(range_error());
    }
    if let Some(timestamp) = parse_local(text, zone) {
        return checked(timestamp);
    }
    Err(instant_error(&format!(
        "invalid instant: {}",
        escape_for_display(text)
    )))
}

fn parse_local(text: &str, zone: &ZoneSpec) -> Option<Timestamp> {
    let offset = match zone {
        ZoneSpec::Utc => 0,
        ZoneSpec::Fixed { offset_seconds } => *offset_seconds,
        ZoneSpec::Iana(_) => return None,
    };
    let offset = jiff::tz::Offset::from_seconds(offset).ok()?;
    let time_zone = jiff::tz::TimeZone::fixed(offset);
    let zoned = match text.split_once('T') {
        Some(_) => text
            .parse::<jiff::civil::DateTime>()
            .ok()?
            .to_zoned_datetime(time_zone)
            .ok()?,
        None => text
            .parse::<jiff::civil::Date>()
            .ok()?
            .at(0, 0, 0, 0)
            .to_zoned_datetime(time_zone)
            .ok()?,
    };
    Some(zoned.timestamp())
}

fn checked(timestamp: Timestamp) -> Result<Timestamp, Diagnostics> {
    if timestamp.as_second() < 0 {
        Err(range_error())
    } else {
        Ok(timestamp)
    }
}

fn leading_year(text: &str) -> Option<i32> {
    let (year, rest) = text.split_once('-')?;
    if year.len() < 4 || !all_digits(year) || rest.is_empty() {
        return None;
    }
    year.parse().ok()
}

fn has_second_60(text: &str) -> bool {
    let Some((_, time)) = text.split_once('T') else {
        return false;
    };
    let end = time.find(['Z', '+', '-', '.']).unwrap_or(time.len());
    let Some(time) = time.get(..end) else {
        return false;
    };
    time.split(':').nth(2) == Some("60")
}

fn instant_error(message: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::BadInstant);
    diagnostic.message = message.to_string();
    Diagnostics::one(diagnostic)
}

fn range_error() -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::InstantOutOfRange);
    diagnostic.message =
        "instant is outside the supported range 1970-01-01T00:00:00Z..9999-12-30T22:00:00Z"
            .to_string();
    Diagnostics::one(diagnostic)
}

// Test ids covered here: T-16-003 T-16-018 T-16-019.
#[cfg(test)]
mod tests {
    use super::*;

    fn instant(text: &str, zone: &ZoneSpec) -> i64 {
        parse_fixed_instant(text, zone)
            .expect("instant must parse")
            .as_second()
    }

    #[test]
    fn t_16_003_rfc3339_instants_use_their_written_offset() {
        assert_eq!(
            instant("2026-12-18T18:00:00Z", &ZoneSpec::Utc),
            1_797_616_800
        );
        assert_eq!(
            instant("2027-03-14T02:30:00-04:00", &ZoneSpec::Utc),
            instant("2027-03-14T06:30:00Z", &ZoneSpec::Utc)
        );
    }

    #[test]
    fn t_16_019_local_dates_take_midnight_in_the_fixed_zone() {
        let zone = ZoneSpec::Fixed {
            offset_seconds: -18_000,
        };
        assert_eq!(
            instant("2027-03-14", &zone),
            instant("2027-03-14T05:00:00Z", &ZoneSpec::Utc)
        );
    }

    #[test]
    fn t_16_018_local_civil_times_use_the_fixed_offset() {
        let zone = ZoneSpec::Fixed {
            offset_seconds: 20_700,
        };
        assert_eq!(
            instant("2027-03-14T02:30:00", &zone),
            instant("2027-03-13T20:45:00Z", &ZoneSpec::Utc)
        );
    }

    #[test]
    fn t_16_003_seconds_sixty_are_refused_with_e110() {
        let error = parse_fixed_instant("2026-12-18T18:00:60Z", &ZoneSpec::Utc)
            .expect_err("seconds 60 must be E110");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::BadInstant.into())
        );
    }

    #[test]
    fn t_16_003_pre_1970_and_too_large_instants_are_e111() {
        for text in [
            "1969-12-31T23:59:59Z",
            "10000-01-01T00:00:00Z",
            "9999-12-31T00:00:00Z",
        ] {
            let error = parse_fixed_instant(text, &ZoneSpec::Utc).expect_err("out of range");
            assert_eq!(
                error.0.first().map(|diagnostic| diagnostic.code),
                Some(ErrorCode::InstantOutOfRange.into()),
                "{text}"
            );
        }
    }

    #[test]
    fn t_16_003_invalid_instants_are_e110() {
        for text in ["yesterday", "2027-13-01", "1700000000"] {
            let error = parse_fixed_instant(text, &ZoneSpec::Utc).expect_err("invalid");
            assert_eq!(
                error.0.first().map(|diagnostic| diagnostic.code),
                Some(ErrorCode::BadInstant.into()),
                "{text}"
            );
        }
    }

    #[test]
    fn zone_parser_accepts_utc_and_fixed_offsets_only() {
        assert_eq!(parse_zone("UTC"), Ok(ZoneSpec::Utc));
        assert_eq!(parse_zone("Z"), Ok(ZoneSpec::Utc));
        assert_eq!(
            parse_zone("+05:30"),
            Ok(ZoneSpec::Fixed {
                offset_seconds: 19_800
            })
        );
        assert_eq!(
            parse_zone("UTC-03:00"),
            Ok(ZoneSpec::Fixed {
                offset_seconds: -10_800
            })
        );
        let error = parse_zone("Asia/Kathmandu").expect_err("IANA is P-019");
        assert_eq!(
            error.0.first().map(|diagnostic| diagnostic.code),
            Some(ErrorCode::ZoneFormUnsupported.into())
        );
        assert!(parse_zone("+26:00").is_err());
    }
}
