//! Instant and zone parsing for `--now`, `--since` and `--tz`.

use chronotary_core::{Diagnostic, Diagnostics, ErrorCode, ZoneSpec, escape_for_display};
use jiff::Timestamp;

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

/// Resolve `--now`: an explicit instant, `now`, `CHRONOTARY_NOW` or the system clock.
pub(crate) fn resolve_now(
    argument: Option<&str>,
    zone: &ZoneSpec,
) -> Result<Timestamp, Diagnostics> {
    match argument {
        Some("now") | None => clock_or_env(zone),
        Some(text) => parse_instant(text, zone),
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
            parse_instant(text, zone).map_err(|_| {
                instant_error(&format!(
                    "invalid instant in CHRONOTARY_NOW: {}",
                    escape_for_display(text)
                ))
            })
        }
        None => Ok(Timestamp::now()),
    }
}

/// Parse one instant: RFC 3339 with an offset, a local civil time, or a date.
pub(crate) fn parse_instant(text: &str, zone: &ZoneSpec) -> Result<Timestamp, Diagnostics> {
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
        parse_instant(text, zone)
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
        let error = parse_instant("2026-12-18T18:00:60Z", &ZoneSpec::Utc)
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
            let error = parse_instant(text, &ZoneSpec::Utc).expect_err("out of range");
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
            let error = parse_instant(text, &ZoneSpec::Utc).expect_err("invalid");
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
