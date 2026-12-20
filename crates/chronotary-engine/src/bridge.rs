//! The one bridge from core schedules to the independent oracle.
//!
//! It is a dumb field copy; it never re-parses or re-renders the schedule.

use chronotary_core::{
    Certifier, CertifyError, DayCombine, DomItem, DowItem, DstClass, NearestWeekdayBase, Schedule,
    Trigger, YearSpec, ZoneSpec,
};
use chronotary_oracle::{OCombine, ODom, ODow, OZone, OracleError, OracleSchedule, ROWS};

/// The engine's certifier backed by the independent oracle.
#[derive(Debug, Clone, Copy, Default)]
pub struct OracleCertifier;

/// Copies a core schedule into the oracle's plain-data model.
pub fn to_oracle(s: &Schedule) -> Result<OracleSchedule, CertifyError> {
    let Trigger::Calendar(calendar) = &s.trigger else {
        return Err(CertifyError::Unsupported("non-calendar trigger"));
    };
    if calendar.nondeterministic {
        return Err(CertifyError::Unsupported("nondeterministic schedule"));
    }
    let mut dom = Vec::new();
    for item in &calendar.day.dom {
        match item {
            DomItem::Days(bits) => dom.extend(bits.iter().map(ODom::Day)),
            DomItem::Last { offset } => dom.push(ODom::Last(*offset)),
            DomItem::NearestWeekday(NearestWeekdayBase::Day(day)) => {
                dom.push(ODom::NearestWeekday(*day));
            }
            DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(offset)) => {
                dom.push(ODom::NearestWeekdayLastMinus(*offset));
            }
            DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(_)) => {
                // WHY: the oracle has no Spring month-end rule; never certify with Quartz's
                // Friday-backup reading of the same `nW` text.
                return Err(CertifyError::Unsupported(
                    "Spring nearest-weekday month-end rule",
                ));
            }
        }
    }
    let mut dow = Vec::new();
    for item in &calendar.day.dow {
        match item {
            DowItem::Days(bits) => dow.extend(bits.iter().map(ODow::Day)),
            DowItem::Last(weekday) => dow.push(ODow::Last(weekday.number())),
            DowItem::Nth(weekday, nth) => dow.push(ODow::Nth(weekday.number(), *nth)),
        }
    }
    let combine = match calendar.day.combine {
        DayCombine::Or => OCombine::Or,
        DayCombine::And => OCombine::And,
        DayCombine::DomOnly => OCombine::DomOnly,
        DayCombine::DowOnly => OCombine::DowOnly,
    };
    let years = match &calendar.years {
        YearSpec::Any => None,
        YearSpec::Set(years) => Some(years.clone()),
    };
    Ok(OracleSchedule {
        seconds: calendar.seconds.iter().collect(),
        minutes: calendar.minutes.iter().collect(),
        hours: calendar.hours.iter().collect(),
        months: calendar.months.iter().collect(),
        dom,
        dow,
        combine,
        years,
        wildcard_class: matches!(s.flags.dst_class(), DstClass::Wildcard),
    })
}

fn to_oracle_zone(zone: &ZoneSpec) -> OZone {
    match zone {
        ZoneSpec::Utc => OZone::Utc,
        ZoneSpec::Fixed { offset_seconds } => OZone::Fixed(*offset_seconds),
        ZoneSpec::Iana(name) => OZone::Iana(name.clone()),
    }
}

fn static_row_id(row_id: &str) -> &'static str {
    ROWS.iter()
        .find(|row| row.id == row_id)
        .map_or("unknown", |row| row.id)
}

fn to_certify_error(error: OracleError, row_id: &str) -> CertifyError {
    match error {
        OracleError::UnknownZone(zone) => CertifyError::Zone(zone),
        OracleError::UnknownRow(_) => CertifyError::Unsupported("unknown policy row"),
        OracleError::Unsupported(reason) => CertifyError::Unsupported(reason),
        OracleError::ParseRejected(_) => {
            CertifyError::Unsupported("text oracle rejected the schedule")
        }
        OracleError::RuntimeDependent(_) => CertifyError::RuntimeDependent {
            row: static_row_id(row_id),
        },
    }
}

impl Certifier for OracleCertifier {
    fn fires_at(
        &self,
        s: &Schedule,
        zone: &ZoneSpec,
        row_id: &str,
        instant: i64,
    ) -> Result<bool, CertifyError> {
        let oracle_schedule = to_oracle(s)?;
        let oracle_zone = to_oracle_zone(zone);
        chronotary_oracle::fires_at(&oracle_schedule, &oracle_zone, row_id, instant)
            .map_err(|error| to_certify_error(error, row_id))
    }

    fn explain_at(&self, s: &Schedule, zone: &ZoneSpec, row_id: &str, instant: i64) -> String {
        let oracle_schedule = match to_oracle(s) {
            Ok(schedule) => schedule,
            Err(error) => return format!("oracle: {error}"),
        };
        let oracle_zone = to_oracle_zone(zone);
        chronotary_oracle::explain_at(&oracle_schedule, &oracle_zone, row_id, instant)
    }

    fn name(&self) -> &'static str {
        "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
    }
}

#[cfg(test)]
mod tests {
    use super::{OracleCertifier, to_oracle};
    use chronotary_core::{
        Certifier, DayCombine, Dialect, DowItem, Limits, ParseOptions, Runtime, Trigger, Weekday,
        ZoneSpec, parse,
    };
    use chronotary_oracle::ODow;

    /// The bridge must copy Quartz `6#3` into the oracle's ISO fifth weekday, Friday.
    /// EC-ORA-010
    #[test]
    fn t_11_010_bridge_copies_quartz_sixth_third_to_fifth_friday() {
        let mut schedule = parse(
            "0 0 * * *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("vixie parse");
        schedule.dialect = Dialect::Quartz;
        schedule.runtime = Runtime::Quartz;
        let Trigger::Calendar(calendar) = &mut schedule.trigger else {
            panic!("calendar trigger");
        };
        calendar.day.combine = DayCombine::DowOnly;
        calendar.day.dom = Vec::new();
        calendar.day.dow = vec![DowItem::Nth(Weekday::Fri, 3)];
        let oracle = to_oracle(&schedule).expect("bridge");
        assert_eq!(oracle.dow, vec![ODow::Nth(5, 3)]);
        assert!(oracle.dom.is_empty());
        assert_eq!(oracle.minutes, vec![0]);
        assert_eq!(oracle.hours, vec![0]);
        assert_eq!(oracle.months, (1..=12).collect::<Vec<u8>>());
    }

    /// The certifier must carry the oracle's runtime-dependent fold answer as a named row.
    /// EC-ORA-007
    #[test]
    fn t_11_007_certifier_reports_the_runtime_dependent_row() {
        let schedule = parse(
            "30 1 * * *",
            &ParseOptions {
                dialect: Dialect::Vixie,
                runtime: Some(Runtime::Cronie),
                zone: None,
                limits: Limits::default(),
            },
        )
        .expect("vixie parse");
        let zone = ZoneSpec::Iana("America/New_York".to_string());
        let certifier = OracleCertifier;
        assert_eq!(
            certifier.name(),
            "chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)"
        );
        let fold = "2027-11-07T05:30:00Z"
            .parse::<jiff::Timestamp>()
            .expect("fold instant")
            .as_second();
        assert_eq!(
            certifier.fires_at(&schedule, &zone, "gha-tz", fold),
            Err(chronotary_core::CertifyError::RuntimeDependent { row: "gha-tz" })
        );
        let first = "2026-11-01T05:30:00Z"
            .parse::<jiff::Timestamp>()
            .expect("first fold instant")
            .as_second();
        assert_eq!(
            certifier.fires_at(&schedule, &zone, "cronie.sys", first),
            Ok(true)
        );
    }
}
