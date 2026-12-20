//! UTC membership in the schedule IR under the profile's DST row: the answer
//! instant must be a firing from a local wall time in `DaySet` x `TimeSet`.

use chronotary_core::{
    DayCombine, DomItem, DowItem, DstClass, GapPolicy, NearestWeekdayBase, PolicyRow, Resolved,
    Schedule, Transition, TransitionCache, Trigger, YearSpec, ZoneRef, resolve,
};
use chronotary_oracle::civil::civil;
use chronotary_oracle::matcher::matches;
use chronotary_oracle::model::{OCombine, ODom, ODow, OracleSchedule};
use jiff::Timestamp;

/// A parsed core schedule prepared for UTC membership checks.
pub(crate) struct Membership {
    schedule: OracleSchedule,
    zone: ZoneRef,
    row: &'static PolicyRow,
    class: DstClass,
    cache: TransitionCache,
}

impl Membership {
    /// Build the membership checker for a parsed calendar schedule and policy row.
    pub(crate) fn from_schedule(
        schedule: &Schedule,
        zone: ZoneRef,
        row: &'static PolicyRow,
    ) -> Option<Self> {
        let calendar = match &schedule.trigger {
            Trigger::Calendar(calendar) => calendar,
            Trigger::Reboot | Trigger::Anchored { .. } | Trigger::Once { .. } => return None,
        };
        let dom = calendar
            .day
            .dom
            .iter()
            .flat_map(|item| dom_items(*item))
            .collect();
        let dow = calendar
            .day
            .dow
            .iter()
            .flat_map(|item| dow_items(*item))
            .collect();
        let years = match &calendar.years {
            YearSpec::Any => None,
            YearSpec::Set(years) => Some(years.clone()),
        };
        let oracle_schedule = OracleSchedule {
            seconds: calendar.seconds.iter().collect(),
            minutes: calendar.minutes.iter().collect(),
            hours: calendar.hours.iter().collect(),
            months: calendar.months.iter().collect(),
            dom,
            dow,
            combine: match calendar.day.combine {
                DayCombine::Or => OCombine::Or,
                DayCombine::And => OCombine::And,
                DayCombine::DomOnly => OCombine::DomOnly,
                DayCombine::DowOnly => OCombine::DowOnly,
            },
            years,
            wildcard_class: schedule.flags.dst_class() == DstClass::Wildcard,
        };
        let cache = TransitionCache::new(&zone);
        Some(Self {
            schedule: oracle_schedule,
            zone,
            row,
            class: schedule.flags.dst_class(),
            cache,
        })
    }

    /// Whether the schedule fires at the UTC instant `instant` under its profile row.
    pub(crate) fn fires_at(&mut self, instant: i64) -> bool {
        let Ok(timestamp) = Timestamp::from_second(instant) else {
            return false;
        };
        let offset = self.zone.offset_at(timestamp);
        if let Some(wall) = instant.checked_add(i64::from(offset))
            && self.wall_matches(wall)
            && self.resolves_to(wall, instant)
        {
            return true;
        }
        self.gap_fires_at(instant)
    }

    fn wall_matches(&self, wall_secs: i64) -> bool {
        let unix_day = wall_secs.div_euclid(86_400);
        let seconds_of_day = wall_secs.rem_euclid(86_400);
        let (year, month, day) = civil(unix_day);
        let hour = u8::try_from(seconds_of_day / 3_600).unwrap_or(24);
        let minute = u8::try_from((seconds_of_day % 3_600) / 60).unwrap_or(60);
        let second = u8::try_from(seconds_of_day % 60).unwrap_or(60);
        matches(&self.schedule, year, month, day, hour, minute, second)
    }

    fn resolves_to(&mut self, wall: i64, instant: i64) -> bool {
        match resolve(wall, &self.zone, self.row, self.class, &mut self.cache) {
            Resolved::One(produced, _) => produced == instant,
            Resolved::Two(first, second) => instant == first || instant == second,
            Resolved::None | Resolved::RuntimeDependent(_) => false,
        }
    }

    fn gap_fires_at(&mut self, instant: i64) -> bool {
        let from = instant.saturating_sub(2 * 86_400);
        let to = instant.saturating_add(2 * 86_400);
        if self.cache.ensure(&self.zone, from, to).is_err() {
            return false;
        }
        let transitions: Vec<Transition> = self.cache.in_range(from, to).to_vec();
        for transition in transitions {
            if transition.delta() <= 0 {
                continue;
            }
            if self.gap_candidate_fires(instant, transition) {
                return true;
            }
        }
        false
    }

    fn gap_candidate_fires(&mut self, instant: i64, transition: Transition) -> bool {
        let gap_start = transition.wall_before();
        let gap_end = transition
            .wall_before()
            .saturating_add(i64::from(transition.delta()));
        for candidate in [
            instant.saturating_add(i64::from(transition.before)),
            instant.saturating_add(i64::from(transition.after)),
        ] {
            if gap_start <= candidate
                && candidate < gap_end
                && self.wall_matches(candidate)
                && self.resolves_to(candidate, instant)
            {
                return true;
            }
        }
        if instant != transition.at || !self.gap_is_at_transition(transition) {
            return false;
        }
        let mut wall = gap_start;
        while wall < gap_end {
            if self.wall_matches(wall) && self.resolves_to(wall, instant) {
                return true;
            }
            match wall.checked_add(1) {
                Some(next) if next > wall => wall = next,
                _ => break,
            }
        }
        false
    }

    fn gap_is_at_transition(&self, transition: Transition) -> bool {
        let minutes = u32::try_from(transition.delta() / 60).unwrap_or(u32::MAX);
        let policy = if self.class == DstClass::Wildcard && self.row.gap_wildcard.is_some() {
            self.row.gap_wildcard
        } else {
            match self.row.threshold_minutes {
                Some(threshold) if minutes > threshold => self.row.gap_large,
                _ => self.row.gap_small,
            }
        };
        policy == Some(GapPolicy::AtTransition)
    }
}

fn dom_items(item: DomItem) -> Vec<ODom> {
    match item {
        DomItem::Days(bits) => bits.iter().map(ODom::Day).collect(),
        DomItem::Last { offset } => vec![ODom::Last(offset)],
        DomItem::NearestWeekday(base) => vec![match base {
            NearestWeekdayBase::Day(day) | NearestWeekdayBase::DayNoGuard(day) => {
                ODom::NearestWeekday(day)
            }
            NearestWeekdayBase::LastMinus(offset) => ODom::NearestWeekdayLastMinus(offset),
        }],
    }
}

fn dow_items(item: DowItem) -> Vec<ODow> {
    match item {
        DowItem::Days(bits) => bits.iter().map(ODow::Day).collect(),
        DowItem::Last(weekday) => vec![ODow::Last(weekday.number())],
        DowItem::Nth(weekday, nth) => vec![ODow::Nth(weekday.number(), nth)],
    }
}
