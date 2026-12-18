//! UTC-stepping oracle: walk real instants, read the local wall clock, match.
//!
//! Slow on purpose: it checks one witness, and obviousness beats speed here.

use std::collections::BTreeSet;

use crate::adapter::{
    effective_gap_policy, fold_at, fold_keeps, gap_instant, gap_minutes, split_wall,
};
use crate::matcher::matches;
use crate::model::{OZone, OracleError, OracleSchedule};
use crate::rows::{PolicyRow, row};
use crate::zone::{ZoneCache, find_transition, offset_at};

const DAY_SECONDS: i64 = 86_400;
const HOUR_SECONDS: i64 = 3_600;
const MINUTE_SECONDS: i64 = 60;

struct Stepper<'a> {
    schedule: &'a OracleSchedule,
    zone: &'a OZone,
    policy: &'a PolicyRow,
    cache: ZoneCache,
}

impl<'a> Stepper<'a> {
    fn new(schedule: &'a OracleSchedule, zone: &'a OZone, policy: &'a PolicyRow) -> Self {
        Self {
            schedule,
            zone,
            policy,
            cache: ZoneCache::new(),
        }
    }

    fn fire_set(&mut self, t0: i64, t1: i64) -> Result<BTreeSet<i64>, OracleError> {
        let is_minute_schedule =
            self.schedule.seconds.len() == 1 && self.schedule.seconds.first() == Some(&0);
        let step = if is_minute_schedule {
            MINUTE_SECONDS
        } else {
            1
        };
        let mut out = BTreeSet::new();
        self.walk(t0, t1, step, &mut out)?;
        self.add_gaps(t0, t1, step, &mut out)?;
        out.retain(|instant| *instant >= t0 && *instant < t1);
        Ok(out)
    }

    fn walk(
        &mut self,
        t0: i64,
        t1: i64,
        step: i64,
        out: &mut BTreeSet<i64>,
    ) -> Result<(), OracleError> {
        let mut t = align_up(t0, step)?;
        while t < t1 {
            if let Some(instant) = self.instant_fires(t)? {
                out.insert(instant);
            }
            t = t.checked_add(step).ok_or_else(out_of_range)?;
        }
        Ok(())
    }

    fn instant_fires(&mut self, t: i64) -> Result<Option<i64>, OracleError> {
        let offset = offset_at(self.zone, &mut self.cache, t)?;
        let wall = t.checked_add(i64::from(offset)).ok_or_else(out_of_range)?;
        let (year, month, dom, hour, minute, second) = split_wall(wall)?;
        if !matches(self.schedule, year, month, dom, hour, minute, second) {
            return Ok(None);
        }
        match fold_at(self.zone, &mut self.cache, t, offset)? {
            None => Ok(Some(t)),
            Some(fold) => fold_keeps(self.schedule, self.policy, t, &fold),
        }
    }

    fn add_gaps(
        &mut self,
        t0: i64,
        t1: i64,
        step: i64,
        out: &mut BTreeSet<i64>,
    ) -> Result<(), OracleError> {
        if matches!(self.zone, OZone::Utc | OZone::Fixed(_)) {
            return Ok(());
        }
        let Some(scan_from) = t0.checked_sub(HOUR_SECONDS) else {
            return Ok(());
        };
        let mut cursor = scan_from;
        let mut before = offset_at(self.zone, &mut self.cache, cursor)?;
        while cursor < t1 {
            let next = cursor
                .checked_add(HOUR_SECONDS)
                .map_or(t1, |candidate| candidate.min(t1));
            let after = offset_at(self.zone, &mut self.cache, next)?;
            if after != before {
                let transition = find_transition(self.zone, &mut self.cache, cursor, next, before)?;
                let at_offset = offset_at(self.zone, &mut self.cache, transition)?;
                if at_offset > before && transition >= t0 && transition < t1 {
                    self.add_gap(transition, before, at_offset, step, out)?;
                }
                before = after;
            }
            cursor = next;
        }
        Ok(())
    }

    fn add_gap(
        &mut self,
        transition: i64,
        before: i32,
        after: i32,
        step: i64,
        out: &mut BTreeSet<i64>,
    ) -> Result<(), OracleError> {
        let policy = effective_gap_policy(self.policy, self.schedule, gap_minutes(before, after));
        let start_wall = transition
            .checked_add(i64::from(before))
            .ok_or_else(out_of_range)?;
        let end_wall = transition
            .checked_add(i64::from(after))
            .ok_or_else(out_of_range)?;
        let mut wall = align_up(start_wall, step)?;
        while wall < end_wall {
            let (year, month, dom, hour, minute, second) = split_wall(wall)?;
            if matches(self.schedule, year, month, dom, hour, minute, second) {
                let Some(policy) = policy else {
                    return Err(OracleError::RuntimeDependent(
                        "gap policy is runtime-dependent",
                    ));
                };
                if let Some(instant) = gap_instant(policy, transition, wall, before, after)? {
                    out.insert(instant);
                }
            }
            wall = wall.checked_add(step).ok_or_else(out_of_range)?;
        }
        Ok(())
    }
}

fn out_of_range() -> OracleError {
    OracleError::Unsupported("instant out of range")
}

fn align_up(value: i64, step: i64) -> Result<i64, OracleError> {
    let remainder = value.rem_euclid(step);
    if remainder == 0 {
        Ok(value)
    } else {
        value.checked_add(step - remainder).ok_or_else(out_of_range)
    }
}

/// Returns every instant in `[t0, t1)` at which `s` fires under `row_id`.
pub fn fire_set(
    s: &OracleSchedule,
    z: &OZone,
    row_id: &str,
    t0: i64,
    t1: i64,
) -> Result<BTreeSet<i64>, OracleError> {
    let policy = row(row_id).ok_or_else(|| OracleError::UnknownRow(row_id.to_string()))?;
    let mut stepper = Stepper::new(s, z, policy);
    stepper.fire_set(t0, t1)
}

/// Returns whether `s` fires at exactly `t` under `row_id`.
pub fn fires_at(s: &OracleSchedule, z: &OZone, row_id: &str, t: i64) -> Result<bool, OracleError> {
    let start = t.checked_sub(2 * DAY_SECONDS).ok_or_else(out_of_range)?;
    let end = t.checked_add(2 * DAY_SECONDS).ok_or_else(out_of_range)?;
    let set = fire_set(s, z, row_id, start, end)?;
    Ok(set.contains(&t))
}

#[cfg(test)]
mod tests {
    use super::{fire_set, fires_at};
    use crate::model::{OCombine, ODom, OZone, OracleError, OracleSchedule};

    fn schedule(minutes: &[u8], hours: &[u8]) -> OracleSchedule {
        OracleSchedule {
            seconds: vec![0],
            minutes: minutes.to_vec(),
            hours: hours.to_vec(),
            months: (1..=12).collect(),
            dom: (1..=31).map(ODom::Day).collect(),
            dow: Vec::new(),
            combine: OCombine::DomOnly,
            years: None,
            wildcard_class: false,
        }
    }

    fn daily(minute: u8, hour: u8) -> OracleSchedule {
        schedule(&[minute], &[hour])
    }

    fn ny() -> OZone {
        OZone::Iana("America/New_York".to_string())
    }

    fn instant(y: i64, m: u8, d: u8, hh: i64, mm: i64) -> i64 {
        crate::civil::unix_day(y, m, d) * 86_400 + hh * 3_600 + mm * 60
    }

    /// A fixed cronie job on the fall-back fold runs only its first occurrence.
    /// EC-ORA-002
    #[test]
    fn t_11_002_fixed_cronie_job_fires_at_the_first_fold_occurrence() {
        let s = daily(30, 1);
        let at = instant(2026, 11, 1, 5, 30);
        assert_eq!(fires_at(&s, &ny(), "cronie.sys", at), Ok(true));
    }

    /// The second occurrence of a fixed cronie job on the fall-back fold is not a run.
    /// EC-ORA-003
    #[test]
    fn t_11_003_fixed_cronie_job_skips_the_second_fold_occurrence() {
        let s = daily(30, 1);
        let at = instant(2026, 11, 1, 6, 30);
        assert_eq!(fires_at(&s, &ny(), "cronie.sys", at), Ok(false));
    }

    /// A cronie wildcard job runs at both occurrences of the fall-back fold.
    /// EC-ORA-004
    #[test]
    fn t_11_004_wildcard_cronie_job_runs_at_both_fold_occurrences() {
        let mut s = schedule(&[30], &(0..=23).collect::<Vec<_>>());
        s.wildcard_class = true;
        let at = instant(2026, 11, 1, 6, 30);
        assert_eq!(fires_at(&s, &ny(), "cronie.sys", at), Ok(true));
    }

    /// Kubernetes skips a 02:30 job whose wall time falls in the spring gap.
    /// EC-ORA-005
    #[test]
    fn t_11_005_k8s_skips_a_job_in_the_spring_gap() {
        let s = daily(30, 2);
        let at = instant(2026, 3, 8, 7, 30);
        assert_eq!(fires_at(&s, &ny(), "k8s", at), Ok(false));
    }

    /// Cronie starts a fixed 02:30 job at the spring transition instant.
    /// EC-ORA-006
    #[test]
    fn t_11_006_cronie_fires_at_the_spring_transition() {
        let s = daily(30, 2);
        let at = instant(2026, 3, 8, 7, 0);
        assert_eq!(fires_at(&s, &ny(), "cronie.sys", at), Ok(true));
    }

    /// GitHub Actions leaves a fold unresolved, so the oracle reports runtime-dependence.
    /// EC-ORA-007
    #[test]
    fn t_11_007_gha_fold_is_runtime_dependent() {
        let s = daily(30, 1);
        let at = instant(2027, 11, 7, 5, 30);
        let result = fires_at(&s, &ny(), "gha-tz", at);
        assert!(matches!(result, Err(OracleError::RuntimeDependent(_))));
    }

    /// A 30-minute Lord Howe fold keeps both occurrences under the k8s row.
    /// EC-ORA-008
    #[test]
    fn t_11_008_lord_howe_half_hour_fold_fires_both_occurrences() {
        let s = daily(45, 1);
        let zone = OZone::Iana("Australia/Lord_Howe".to_string());
        let first = instant(2026, 4, 4, 14, 45);
        let second = instant(2026, 4, 4, 15, 15);
        assert_eq!(fires_at(&s, &zone, "k8s", first), Ok(true));
        assert_eq!(fires_at(&s, &zone, "k8s", second), Ok(true));
    }

    /// Apia's skipped 2011-12-30 must contain no firing at local noon.
    /// EC-ORA-009
    #[test]
    fn t_11_009_apia_skipped_day_has_no_local_noon_firing() {
        let s = daily(0, 12);
        let zone = OZone::Iana("Pacific/Apia".to_string());
        let t0 = instant(2011, 12, 29, 0, 0);
        let t1 = instant(2011, 12, 31, 0, 0);
        let set = fire_set(&s, &zone, "k8s", t0, t1).expect("fire set");
        let expected = [instant(2011, 12, 29, 22, 0), instant(2011, 12, 30, 22, 0)]
            .into_iter()
            .collect();
        assert_eq!(set, expected);
    }

    /// A zero-delta Vancouver transition must not duplicate a daily 01:30 firing.
    /// EC-ORA-014
    #[test]
    fn t_11_014_vancouver_zero_delta_has_one_firing() {
        let s = daily(30, 1);
        let zone = OZone::Iana("America/Vancouver".to_string());
        let firing = instant(2026, 11, 1, 8, 30);
        let set = fire_set(
            &s,
            &zone,
            "k8s",
            instant(2026, 11, 1, 8, 0),
            instant(2026, 11, 1, 10, 0),
        )
        .expect("fire set");
        assert!(set.contains(&firing));
        assert_eq!(set.len(), 1);
    }

    /// O1: a cronie wildcard job fires at the second occurrence of the 2027 fold.
    /// EC-ORA-029
    #[test]
    fn t_11_044_cronie_wildcard_fires_at_the_second_fold_occurrence() {
        let mut wildcard = schedule(&[0], &(0..=23).collect::<Vec<_>>());
        wildcard.wildcard_class = true;
        let fixed = schedule(&[0], &(0..=23).collect::<Vec<_>>());
        let at = instant(2027, 11, 7, 6, 0);
        assert_eq!(fires_at(&wildcard, &ny(), "cronie.sys", at), Ok(true));
        assert_eq!(fires_at(&fixed, &ny(), "cronie.sys", at), Ok(false));
    }

    /// O3/O4: a spring-gap 02:30 job runs at the transition for gha-tz, not for k8s.
    /// EC-ORA-030
    #[test]
    fn t_11_045_gha_runs_at_the_gap_transition_and_k8s_skips() {
        let s = daily(30, 2);
        let at = instant(2027, 3, 14, 7, 0);
        assert_eq!(fires_at(&s, &ny(), "gha-tz", at), Ok(true));
        assert_eq!(fires_at(&s, &ny(), "k8s", at), Ok(false));
    }

    /// A seven-hour Vostok fold crosses cronie's 182-minute threshold, so both occurrences
    /// fire under the large-fold cell while gha-tz still reports runtime-dependence.
    /// EC-ORA-028
    #[test]
    fn wide_fold_uses_the_large_fold_cell_for_cronie() {
        let s = daily(0, 18);
        let zone = OZone::Iana("Antarctica/Vostok".to_string());
        let first = instant(1994, 1, 31, 11, 0);
        let second = instant(1994, 1, 31, 18, 0);
        assert_eq!(fires_at(&s, &zone, "cronie.sys", first), Ok(true));
        assert_eq!(fires_at(&s, &zone, "cronie.sys", second), Ok(true));
        assert!(matches!(
            fires_at(&s, &zone, "gha-tz", first),
            Err(OracleError::RuntimeDependent(_))
        ));
    }

    /// A three-hour Casey fold stays below cronie's 182-minute threshold, so only the first
    /// occurrence fires; the widened probe must still find that fold.
    /// EC-ORA-028
    #[test]
    fn three_hour_fold_uses_the_small_fold_cell_for_cronie() {
        let s = daily(30, 23);
        let zone = OZone::Iana("Antarctica/Casey".to_string());
        let first = instant(2010, 3, 4, 12, 30);
        let second = instant(2010, 3, 4, 15, 30);
        assert_eq!(fires_at(&s, &zone, "cronie.sys", first), Ok(true));
        assert_eq!(fires_at(&s, &zone, "cronie.sys", second), Ok(false));
        assert!(matches!(
            fires_at(&s, &zone, "gha-tz", first),
            Err(OracleError::RuntimeDependent(_))
        ));
    }

    /// The explanation must name the fold and the matched fields at a witness instant.
    #[test]
    fn explain_at_names_the_fold_at_a_witness_instant() {
        let s = daily(30, 1);
        let at = instant(2026, 11, 1, 5, 30);
        let text = crate::explain::explain_at(&s, &ny(), "cronie.sys", at);
        assert!(text.contains("fold: yes"), "{text}");
        assert!(text.contains("row=cronie.sys"), "{text}");
    }
}
