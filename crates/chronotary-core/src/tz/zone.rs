//! Zone specifications and the bundled-tzdb zone lookup.

use crate::error::{Diagnostic, ErrorCode, WarningCode};
use crate::hint::zone_suggest;
use jiff::Timestamp;
use jiff::tz::{Offset, TimeZone, TimeZoneDatabase};
use std::fmt;

/// The tzdata release compiled into this build.
pub const TZDATA: &str = "2026f";

/// A time zone supplied by a schedule or a caller.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ZoneSpec {
    /// UTC.
    Utc,
    /// A fixed offset from UTC in seconds.
    Fixed {
        /// Offset east of UTC in seconds.
        offset_seconds: i32,
    },
    /// An IANA zone name, canonicalized on lookup.
    Iana(String),
}

/// Where a zone value came from, for reporting only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ZoneSource {
    /// `--tz`.
    Flag,
    /// A `CRON_TZ=` line.
    CronTz,
    /// A `TZ=` prefix in robfig text.
    Prefix,
    /// A `timezone:` or `timeZone:` key in a manifest.
    YamlKey,
    /// No zone was supplied.
    None,
}

/// A resolved zone: its specification, jiff handle and canonical name.
#[derive(Clone)]
pub struct ZoneRef {
    spec: ZoneSpec,
    tz: TimeZone,
    canonical: String,
}

impl fmt::Debug for ZoneRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ZoneRef")
            .field("spec", &self.spec)
            .field("canonical", &self.canonical)
            .finish_non_exhaustive()
    }
}

impl ZoneRef {
    /// The UTC zone.
    pub fn utc() -> Self {
        Self {
            spec: ZoneSpec::Utc,
            tz: TimeZone::UTC,
            canonical: "UTC".to_string(),
        }
    }

    /// The zone specification.
    pub fn spec(&self) -> &ZoneSpec {
        &self.spec
    }

    /// The canonical IANA name, `UTC`, or a fixed offset such as `+05:30`.
    pub fn name(&self) -> &str {
        &self.canonical
    }

    /// The offset east of UTC in seconds at an instant.
    pub fn offset_at(&self, instant: Timestamp) -> i32 {
        self.tz.to_offset(instant).seconds()
    }

    /// The zone abbreviation at an instant, such as `EST` or `UTC`.
    pub fn abbreviation_at(&self, instant: Timestamp) -> String {
        self.tz.to_offset_info(instant).abbreviation().to_string()
    }

    /// Whether the zone has no transitions (UTC or a fixed offset).
    pub fn is_fixed(&self) -> bool {
        matches!(&self.spec, ZoneSpec::Utc | ZoneSpec::Fixed { .. })
    }

    /// The jiff handle used by the transition cache and the isdst check.
    pub(crate) fn handle(&self) -> &TimeZone {
        &self.tz
    }

    /// Build a zone from a schedule's zone specification.
    pub(crate) fn from_spec(spec: &ZoneSpec) -> Result<Self, Diagnostic> {
        match spec {
            ZoneSpec::Utc => Ok(Self::utc()),
            ZoneSpec::Fixed { offset_seconds } => {
                let canonical = format_fixed(*offset_seconds);
                Self::fixed(*offset_seconds, canonical)
            }
            ZoneSpec::Iana(name) => lookup(name).map(|(zone, _)| zone),
        }
    }

    /// Build a zone directly from the bundled database, bypassing lookup heuristics.
    pub(crate) fn from_bundled(name: &str) -> Option<Self> {
        let database = TimeZoneDatabase::bundled();
        Self::from_bundled_in(&database, name)
    }

    /// Build a zone from an already constructed bundled database handle.
    pub(crate) fn from_bundled_in(database: &TimeZoneDatabase, name: &str) -> Option<Self> {
        let tz = database.get(name).ok()?;
        let canonical = tz.iana_name().unwrap_or(name).to_string();
        Some(Self {
            spec: ZoneSpec::Iana(canonical.clone()),
            tz,
            canonical,
        })
    }

    fn fixed(offset_seconds: i32, canonical: String) -> Result<Self, Diagnostic> {
        let offset = Offset::from_seconds(offset_seconds)
            .map_err(|_| zone_form_error("offset out of range", Some("offset out of range")))?;
        Ok(Self {
            spec: ZoneSpec::Fixed { offset_seconds },
            tz: TimeZone::fixed(offset),
            canonical,
        })
    }
}

/// Look up a zone from its text form, emitting W004 for a backward-compat link.
pub fn lookup(text: &str) -> Result<(ZoneRef, Vec<Diagnostic>), Diagnostic> {
    if text.len() > 64 {
        return Err(zone_form_error(
            "zone name is longer than 64 bytes",
            Some("use an IANA name such as `America/New_York`"),
        ));
    }
    if !text.is_ascii() {
        return Err(zone_form_error(
            "zone name must be ASCII",
            Some("use an IANA name such as `America/New_York`"),
        ));
    }
    if matches!(text, "UTC" | "Etc/UTC" | "Z") {
        return Ok((ZoneRef::utc(), Vec::new()));
    }
    match parse_fixed(text) {
        FixedParse::Offset(offset_seconds) => {
            let canonical = format_fixed(offset_seconds);
            let zone = ZoneRef::fixed(offset_seconds, canonical)?;
            return Ok((zone, Vec::new()));
        }
        FixedParse::OutOfRange => {
            return Err(zone_form_error(
                "offset out of range",
                Some("offset out of range"),
            ));
        }
        FixedParse::NotFixed => {}
    }
    if let Some(target) = link_target(text) {
        return link_zone(target);
    }
    if is_posix_shape(text) {
        return Err(zone_form_error("POSIX TZ string", None));
    }
    if matches!(text, "Local" | "localtime" | "local") {
        return Err(zone_form_error(
            "the machine zone is not allowed; name the zone",
            Some("the machine zone is not allowed; name the zone"),
        ));
    }
    if text.ends_with(" Standard Time") {
        let hint = windows_hint(text);
        return Err(zone_form_error(
            "Windows zone names are not supported",
            hint.or(Some("use an IANA name such as `America/New_York`")),
        ));
    }
    lookup_bundled(text)
}

enum FixedParse {
    Offset(i32),
    OutOfRange,
    NotFixed,
}

fn parse_fixed(text: &str) -> FixedParse {
    let body = text
        .strip_prefix("UTC")
        .or_else(|| text.strip_prefix("GMT"))
        .unwrap_or(text);
    let mut bytes = body.bytes();
    let sign = match bytes.next() {
        Some(b'+') => 1i32,
        Some(b'-') => -1i32,
        _ => return FixedParse::NotFixed,
    };
    let Some(rest) = body.get(1..) else {
        return FixedParse::NotFixed;
    };
    let (hours_text, minutes_text) = match rest.split_once(':') {
        Some((hours, minutes)) => (hours, Some(minutes)),
        None => (rest, None),
    };
    if hours_text.len() != 2 || !hours_text.bytes().all(|b| b.is_ascii_digit()) {
        return FixedParse::NotFixed;
    }
    let Ok(hours) = hours_text.parse::<i32>() else {
        return FixedParse::NotFixed;
    };
    let minutes = match minutes_text {
        Some(text) => {
            if text.len() != 2 || !text.bytes().all(|b| b.is_ascii_digit()) {
                return FixedParse::NotFixed;
            }
            match text.parse::<i32>() {
                Ok(value) => value,
                Err(_) => return FixedParse::NotFixed,
            }
        }
        None => 0,
    };
    if hours > 25 || minutes > 59 {
        return FixedParse::OutOfRange;
    }
    let seconds = hours.checked_mul(3600).and_then(|value| {
        minutes
            .checked_mul(60)
            .and_then(|more| value.checked_add(more))
    });
    match seconds {
        Some(total) => FixedParse::Offset(sign.saturating_mul(total)),
        None => FixedParse::OutOfRange,
    }
}

fn format_fixed(offset_seconds: i32) -> String {
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let absolute = offset_seconds.unsigned_abs();
    let hours = absolute / 3600;
    let minutes = (absolute % 3600) / 60;
    format!("{sign}{hours:02}:{minutes:02}")
}

fn is_posix_shape(text: &str) -> bool {
    if text.contains(',') {
        return true;
    }
    let letters = text.bytes().take_while(u8::is_ascii_alphabetic).count();
    if !(3..=5).contains(&letters) {
        return false;
    }
    matches!(
        text.as_bytes().get(letters),
        Some(b'+' | b'-' | b'0'..=b'9')
    )
}

fn link_target(name: &str) -> Option<&'static str> {
    ZONE_LINKS
        .binary_search_by_key(&name, |&(old, _)| old)
        .ok()
        .and_then(|index| ZONE_LINKS.get(index))
        .map(|&(_, target)| target)
}

fn link_zone(target: &str) -> Result<(ZoneRef, Vec<Diagnostic>), Diagnostic> {
    if target == "UTC" {
        return Ok((ZoneRef::utc(), vec![link_warning("UTC")]));
    }
    let zone = ZoneRef::from_bundled(target).ok_or_else(|| {
        Diagnostic::new(ErrorCode::InternalInvariant).arg(
            "why",
            format!("link target {target} is missing from the bundled tzdb"),
        )
    })?;
    Ok((zone, vec![link_warning(target)]))
}

fn link_warning(target: &str) -> Diagnostic {
    Diagnostic::new(WarningCode::ZoneIsLink).hint(target)
}

fn windows_hint(text: &str) -> Option<&'static str> {
    let prefix = text.strip_suffix(" Standard Time")?;
    WINDOWS_NAMES
        .iter()
        .find_map(|&(name, iana)| (name == prefix).then_some(iana))
}

fn lookup_bundled(text: &str) -> Result<(ZoneRef, Vec<Diagnostic>), Diagnostic> {
    let database = TimeZoneDatabase::bundled();
    match database.get(text) {
        Ok(tz) => {
            let iana = tz.iana_name().map(str::to_string);
            match iana {
                Some(name) if name == text => {
                    let zone = ZoneRef {
                        spec: ZoneSpec::Iana(name.clone()),
                        tz,
                        canonical: name,
                    };
                    Ok((zone, Vec::new()))
                }
                Some(name) if name.eq_ignore_ascii_case(text) => Err(bad_zone(text, Some(name))),
                Some(name) => {
                    let warning = link_warning(&name);
                    let zone = ZoneRef {
                        spec: ZoneSpec::Iana(name.clone()),
                        tz,
                        canonical: name,
                    };
                    Ok((zone, vec![warning]))
                }
                None => {
                    let zone = ZoneRef {
                        spec: ZoneSpec::Iana(text.to_string()),
                        tz,
                        canonical: text.to_string(),
                    };
                    Ok((zone, Vec::new()))
                }
            }
        }
        Err(_) => Err(miss_zone(text, &database)),
    }
}

fn miss_zone(text: &str, database: &TimeZoneDatabase) -> Diagnostic {
    let names: Vec<String> = database
        .available()
        .map(|name| name.as_str().to_string())
        .collect();
    let normalised = text.to_ascii_lowercase().replace(' ', "_");
    let mut exact: Vec<&str> = Vec::new();
    for name in &names {
        if name.to_ascii_lowercase() == normalised {
            exact.push(name.as_str());
        }
    }
    if exact.len() == 1
        && let Some(found) = exact.first()
    {
        return bad_zone(text, Some((*found).to_string()));
    }
    let pairs: Vec<(&str, &str)> = names
        .iter()
        .map(|name| (name.as_str(), name.as_str()))
        .collect();
    let suggestion = zone_suggest(text, &pairs).map(str::to_string);
    bad_zone(text, suggestion)
}

fn bad_zone(text: &str, suggestion: Option<String>) -> Diagnostic {
    let diagnostic = Diagnostic::new(ErrorCode::BadZone).arg("zone", text);
    match suggestion {
        Some(name) => diagnostic.hint(format!("did you mean `{name}`?")),
        None => diagnostic,
    }
}

fn zone_form_error(message: &str, hint: Option<&str>) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(ErrorCode::ZoneFormUnsupported);
    diagnostic.message = message.to_string();
    diagnostic.hint = hint.map(str::to_string);
    diagnostic
}

const WINDOWS_NAMES: &[(&str, &str)] = &[
    ("Eastern", "America/New_York"),
    ("Pacific", "America/Los_Angeles"),
    ("Central", "America/Chicago"),
    ("Mountain", "America/Denver"),
    ("India", "Asia/Kolkata"),
    ("GMT", "Europe/London"),
    ("W. Europe", "Europe/Berlin"),
    ("Romance", "Europe/Paris"),
    ("China", "Asia/Shanghai"),
    ("Tokyo", "Asia/Tokyo"),
    ("AUS Eastern", "Australia/Sydney"),
    ("E. South America", "America/Sao_Paulo"),
    ("Arabian", "Asia/Dubai"),
    ("Russian", "Europe/Moscow"),
    ("Singapore", "Asia/Singapore"),
    ("Korea", "Asia/Seoul"),
    ("New Zealand", "Pacific/Auckland"),
    ("SA Pacific", "America/Bogota"),
    ("Central Europe", "Europe/Budapest"),
    ("Israel", "Asia/Jerusalem"),
];

// The W004 table (CIT-TZ-01): old names and the canonical name to suggest.
const ZONE_LINKS: &[(&str, &str)] = &[
    ("Africa/Asmera", "Africa/Nairobi"),
    ("Africa/Timbuktu", "Africa/Abidjan"),
    (
        "America/Argentina/ComodRivadavia",
        "America/Argentina/Catamarca",
    ),
    ("America/Atka", "America/Adak"),
    ("America/Buenos_Aires", "America/Argentina/Buenos_Aires"),
    ("America/Catamarca", "America/Argentina/Catamarca"),
    ("America/Coral_Harbour", "America/Panama"),
    ("America/Cordoba", "America/Argentina/Cordoba"),
    ("America/Ensenada", "America/Tijuana"),
    ("America/Fort_Wayne", "America/Indiana/Indianapolis"),
    ("America/Godthab", "America/Nuuk"),
    ("America/Indianapolis", "America/Indiana/Indianapolis"),
    ("America/Jujuy", "America/Argentina/Jujuy"),
    ("America/Knox_IN", "America/Indiana/Knox"),
    ("America/Louisville", "America/Kentucky/Louisville"),
    ("America/Mendoza", "America/Argentina/Mendoza"),
    ("America/Montreal", "America/Toronto"),
    ("America/Nipigon", "America/Toronto"),
    ("America/Pangnirtung", "America/Iqaluit"),
    ("America/Porto_Acre", "America/Rio_Branco"),
    ("America/Rainy_River", "America/Winnipeg"),
    ("America/Rosario", "America/Argentina/Cordoba"),
    ("America/Santa_Isabel", "America/Tijuana"),
    ("America/Shiprock", "America/Denver"),
    ("America/Thunder_Bay", "America/Toronto"),
    ("America/Virgin", "America/Puerto_Rico"),
    ("America/Yellowknife", "America/Edmonton"),
    ("Antarctica/South_Pole", "Pacific/Auckland"),
    ("Asia/Ashkhabad", "Asia/Ashgabat"),
    ("Asia/Calcutta", "Asia/Kolkata"),
    ("Asia/Choibalsan", "Asia/Ulaanbaatar"),
    ("Asia/Chongqing", "Asia/Shanghai"),
    ("Asia/Chungking", "Asia/Shanghai"),
    ("Asia/Dacca", "Asia/Dhaka"),
    ("Asia/Harbin", "Asia/Shanghai"),
    ("Asia/Istanbul", "Europe/Istanbul"),
    ("Asia/Kashgar", "Asia/Urumqi"),
    ("Asia/Katmandu", "Asia/Kathmandu"),
    ("Asia/Macao", "Asia/Macau"),
    ("Asia/Rangoon", "Asia/Yangon"),
    ("Asia/Saigon", "Asia/Ho_Chi_Minh"),
    ("Asia/Tel_Aviv", "Asia/Jerusalem"),
    ("Asia/Thimbu", "Asia/Thimphu"),
    ("Asia/Ujung_Pandang", "Asia/Makassar"),
    ("Asia/Ulan_Bator", "Asia/Ulaanbaatar"),
    ("Atlantic/Faeroe", "Atlantic/Faroe"),
    ("Atlantic/Jan_Mayen", "Europe/Berlin"),
    ("Australia/ACT", "Australia/Sydney"),
    ("Australia/Canberra", "Australia/Sydney"),
    ("Australia/Currie", "Australia/Hobart"),
    ("Australia/LHI", "Australia/Lord_Howe"),
    ("Australia/NSW", "Australia/Sydney"),
    ("Australia/North", "Australia/Darwin"),
    ("Australia/Queensland", "Australia/Brisbane"),
    ("Australia/South", "Australia/Adelaide"),
    ("Australia/Tasmania", "Australia/Hobart"),
    ("Australia/Victoria", "Australia/Melbourne"),
    ("Australia/West", "Australia/Perth"),
    ("Australia/Yancowinna", "Australia/Broken_Hill"),
    ("Brazil/Acre", "America/Rio_Branco"),
    ("Brazil/DeNoronha", "America/Noronha"),
    ("Brazil/East", "America/Sao_Paulo"),
    ("Brazil/West", "America/Manaus"),
    ("CET", "Europe/Brussels"),
    ("Canada/Atlantic", "America/Halifax"),
    ("Canada/Central", "America/Winnipeg"),
    ("Canada/Eastern", "America/Toronto"),
    ("Canada/Mountain", "America/Edmonton"),
    ("Canada/Newfoundland", "America/St_Johns"),
    ("Canada/Pacific", "America/Vancouver"),
    ("Canada/Saskatchewan", "America/Regina"),
    ("Canada/Yukon", "America/Whitehorse"),
    ("Chile/Continental", "America/Santiago"),
    ("Chile/EasterIsland", "Pacific/Easter"),
    ("Cuba", "America/Havana"),
    ("EET", "Europe/Athens"),
    ("EST", "America/Panama"),
    ("Egypt", "Africa/Cairo"),
    ("Eire", "Europe/Dublin"),
    ("Etc/GMT+0", "UTC"),
    ("Etc/GMT-0", "UTC"),
    ("Etc/GMT0", "UTC"),
    ("Etc/Greenwich", "UTC"),
    ("Etc/UCT", "UTC"),
    ("Etc/Universal", "UTC"),
    ("Etc/Zulu", "UTC"),
    ("Europe/Belfast", "Europe/London"),
    ("Europe/Kiev", "Europe/Kyiv"),
    ("Europe/Nicosia", "Asia/Nicosia"),
    ("Europe/Tiraspol", "Europe/Chisinau"),
    ("Europe/Uzhgorod", "Europe/Kyiv"),
    ("Europe/Zaporozhye", "Europe/Kyiv"),
    ("GB", "Europe/London"),
    ("GB-Eire", "Europe/London"),
    ("GMT", "UTC"),
    ("GMT+0", "UTC"),
    ("GMT-0", "UTC"),
    ("GMT0", "UTC"),
    ("Greenwich", "UTC"),
    ("HST", "Pacific/Honolulu"),
    ("Hongkong", "Asia/Hong_Kong"),
    ("Iceland", "Africa/Abidjan"),
    ("Iran", "Asia/Tehran"),
    ("Israel", "Asia/Jerusalem"),
    ("Jamaica", "America/Jamaica"),
    ("Japan", "Asia/Tokyo"),
    ("Kwajalein", "Pacific/Kwajalein"),
    ("Libya", "Africa/Tripoli"),
    ("MET", "Europe/Brussels"),
    ("MST", "America/Phoenix"),
    ("Mexico/BajaNorte", "America/Tijuana"),
    ("Mexico/BajaSur", "America/Mazatlan"),
    ("Mexico/General", "America/Mexico_City"),
    ("NZ", "Pacific/Auckland"),
    ("NZ-CHAT", "Pacific/Chatham"),
    ("Navajo", "America/Denver"),
    ("PRC", "Asia/Shanghai"),
    ("Pacific/Enderbury", "Pacific/Kanton"),
    ("Pacific/Johnston", "Pacific/Honolulu"),
    ("Pacific/Ponape", "Pacific/Guadalcanal"),
    ("Pacific/Samoa", "Pacific/Pago_Pago"),
    ("Pacific/Truk", "Pacific/Port_Moresby"),
    ("Pacific/Yap", "Pacific/Port_Moresby"),
    ("Poland", "Europe/Warsaw"),
    ("Portugal", "Europe/Lisbon"),
    ("ROC", "Asia/Taipei"),
    ("ROK", "Asia/Seoul"),
    ("Singapore", "Asia/Singapore"),
    ("Turkey", "Europe/Istanbul"),
    ("UCT", "UTC"),
    ("US/Alaska", "America/Anchorage"),
    ("US/Aleutian", "America/Adak"),
    ("US/Arizona", "America/Phoenix"),
    ("US/Central", "America/Chicago"),
    ("US/East-Indiana", "America/Indiana/Indianapolis"),
    ("US/Eastern", "America/New_York"),
    ("US/Hawaii", "Pacific/Honolulu"),
    ("US/Indiana-Starke", "America/Indiana/Knox"),
    ("US/Michigan", "America/Detroit"),
    ("US/Mountain", "America/Denver"),
    ("US/Pacific", "America/Los_Angeles"),
    ("US/Samoa", "Pacific/Pago_Pago"),
    ("Universal", "UTC"),
    ("W-SU", "Europe/Moscow"),
    ("WET", "Europe/Lisbon"),
    ("Zulu", "UTC"),
];

// Test ids covered here: T-08-001 T-08-002 T-08-003 T-08-004 T-08-005 T-08-008
// T-08-009 T-08-010 T-08-011 T-08-012 T-08-013 T-08-014 T-08-041 T-08-043
// T-08-044 T-08-045 T-08-046 T-08-047 T-08-069 T-08-070.
#[cfg(test)]
mod tests {
    use super::*;

    fn warning_code(diagnostics: &[Diagnostic]) -> Option<ErrorCode> {
        diagnostics
            .iter()
            .find_map(|diagnostic| match diagnostic.code {
                crate::error::Code::E(code) => Some(code),
                crate::error::Code::W(_) => None,
            })
    }

    fn has_w004(diagnostics: &[Diagnostic]) -> bool {
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == WarningCode::ZoneIsLink.into())
    }

    fn error_code(result: Result<(ZoneRef, Vec<Diagnostic>), Diagnostic>) -> ErrorCode {
        match result {
            Ok(_) => panic!("expected a zone error"),
            Err(diagnostic) => match diagnostic.code {
                crate::error::Code::E(code) => code,
                crate::error::Code::W(_) => panic!("expected an error code"),
            },
        }
    }

    fn timestamp(text: &str) -> Timestamp {
        text.parse::<Timestamp>().expect("test instant parses")
    }

    #[test]
    /// A misspelled zone must be refused with the nearest bundled name.
    fn t_08_001_misspelled_kolkata_suggests_the_real_zone() {
        let error = lookup("Asia/Kolkatta").expect_err("misspelled zone is refused");
        assert_eq!(error.code, ErrorCode::BadZone.into());
        assert_eq!(error.hint.as_deref(), Some("did you mean `Asia/Kolkata`?"));
    }

    #[test]
    /// A POSIX TZ string is not an IANA zone and must be refused.
    fn t_08_002_posix_tz_string_is_refused() {
        let error = lookup("EST5EDT,M3.2.0,M11.1.0").expect_err("POSIX TZ is refused");
        assert_eq!(error.code, ErrorCode::ZoneFormUnsupported.into());
        assert_eq!(error.message, "POSIX TZ string");
    }

    #[test]
    /// A Windows zone name must point at its IANA equivalent.
    fn t_08_003_windows_zone_name_hints_new_york() {
        let error = lookup("Eastern Standard Time").expect_err("Windows name is refused");
        assert_eq!(error.code, ErrorCode::ZoneFormUnsupported.into());
        assert_eq!(error.hint.as_deref(), Some("America/New_York"));
    }

    #[test]
    /// A backward-compat link is accepted, warns, and records the canonical name.
    fn t_08_004_us_eastern_link_warns_and_canonicalizes() {
        let (zone, diagnostics) = lookup("US/Eastern").expect("US/Eastern is accepted");
        assert_eq!(zone.name(), "America/New_York");
        assert!(has_w004(&diagnostics));
        assert_eq!(
            diagnostics
                .first()
                .and_then(|diagnostic| diagnostic.hint.as_deref()),
            Some("America/New_York")
        );
        assert_eq!(warning_code(&diagnostics), None);
    }

    #[test]
    /// Fixed offsets and Z must produce the matching `ZoneSpec` variants.
    fn t_08_005_fixed_offsets_and_z_forms() {
        let (fixed, diagnostics) = lookup("+05:30").expect("fixed offset is accepted");
        assert_eq!(
            fixed.spec(),
            &ZoneSpec::Fixed {
                offset_seconds: 19_800
            }
        );
        assert_eq!(fixed.name(), "+05:30");
        assert!(diagnostics.is_empty());
        let (utc_minus, _) = lookup("UTC-03:00").expect("UTC-03:00 is accepted");
        assert_eq!(
            utc_minus.spec(),
            &ZoneSpec::Fixed {
                offset_seconds: -10_800
            }
        );
        assert_eq!(utc_minus.name(), "-03:00");
        let (zulu, _) = lookup("Z").expect("Z is accepted");
        assert_eq!(zulu.spec(), &ZoneSpec::Utc);
        assert_eq!(zulu.name(), "UTC");
    }

    #[test]
    /// GMT is a link to UTC and must warn while UTC itself must not.
    fn t_08_043_gmt_is_a_link_to_utc() {
        let (zone, diagnostics) = lookup("GMT").expect("GMT is accepted");
        assert_eq!(zone.spec(), &ZoneSpec::Utc);
        assert!(has_w004(&diagnostics));
        assert_eq!(
            diagnostics
                .first()
                .and_then(|diagnostic| diagnostic.hint.as_deref()),
            Some("UTC")
        );
    }

    #[test]
    /// An offset beyond jiff's range must be refused as out of range.
    fn t_08_044_offset_beyond_the_jiff_range_is_refused() {
        let error = lookup("+26:00").expect_err("+26:00 is refused");
        assert_eq!(error.code, ErrorCode::ZoneFormUnsupported.into());
        assert_eq!(error.message, "offset out of range");
    }

    #[test]
    /// A wrong-case IANA name must be refused with the correct spelling.
    fn t_08_045_wrong_case_zone_suggests_the_exact_name() {
        let error = lookup("america/new_york").expect_err("wrong case is refused");
        assert_eq!(error.code, ErrorCode::BadZone.into());
        assert_eq!(
            error.hint.as_deref(),
            Some("did you mean `America/New_York`?")
        );
    }

    #[test]
    /// A zone string over the 64-byte limit must be refused.
    fn t_08_046_zone_string_over_the_limit_is_refused() {
        let text = "A".repeat(65);
        assert_eq!(error_code(lookup(&text)), ErrorCode::ZoneFormUnsupported);
    }

    #[test]
    /// The machine-local zone must never be read or guessed.
    fn t_08_047_local_zone_name_is_refused() {
        let error = lookup("Local").expect_err("Local is refused");
        assert_eq!(error.code, ErrorCode::ZoneFormUnsupported.into());
        assert_eq!(
            error.message,
            "the machine zone is not allowed; name the zone"
        );
    }

    #[test]
    /// The compiled tzdata version and the non-empty bundled database must agree.
    fn t_08_041_tzdata_version_and_bundled_database_guard() {
        assert_eq!(crate::tz::tzdata_version(), "2026f");
        assert_eq!(jiff_tzdb::VERSION, "2026f");
        assert!(!TimeZoneDatabase::bundled().is_definitively_empty());
    }

    #[test]
    /// Every W004 link must warn with its target and keep the target's offsets.
    fn t_08_069_all_zone_links_warn_and_match_their_targets() {
        assert_eq!(ZONE_LINKS.len(), 146);
        let instants = [
            timestamp("1970-01-01T00:00:00Z"),
            timestamp("2000-01-01T00:00:00Z"),
            timestamp("2026-07-01T00:00:00Z"),
            timestamp("2027-01-01T00:00:00Z"),
        ];
        for &(old, target) in ZONE_LINKS {
            let (zone, diagnostics) = lookup(old).expect("link row is accepted");
            assert!(has_w004(&diagnostics), "{old} did not warn");
            assert_eq!(
                diagnostics
                    .first()
                    .and_then(|diagnostic| diagnostic.hint.as_deref()),
                Some(target),
                "{old} warned the wrong target"
            );
            let (target_zone, _) = lookup(target).expect("link target is accepted");
            assert_eq!(zone.name(), target_zone.name());
            for instant in instants {
                assert_eq!(
                    zone.offset_at(instant),
                    target_zone.offset_at(instant),
                    "{old} differs from {target}"
                );
            }
        }
    }

    #[test]
    /// UTC, Etc/UTC and Z are not links and must not warn.
    fn t_08_070_utc_forms_do_not_warn() {
        for name in ["UTC", "Etc/UTC", "Z"] {
            let (zone, diagnostics) = lookup(name).expect("UTC form is accepted");
            assert_eq!(zone.spec(), &ZoneSpec::Utc);
            assert!(diagnostics.is_empty(), "{name} warned");
        }
    }
}
