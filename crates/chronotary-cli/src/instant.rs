//! Parsing of `--now`, `--from`, `--to` and `--anchor` instants.

use chronotary_core::tz::{Classified, TransitionCache, ZoneRef, classify};
use chronotary_core::{Diagnostic, Diagnostics, ErrorCode};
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
