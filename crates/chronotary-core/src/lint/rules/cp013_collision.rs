//! CP013: two schedules in one file fire at the same instant.

use crate::decide::{Certification, DecideCtx, Pair, Witness, decide_overlap};
use crate::error::Diagnostics;
use crate::ir::{LintId, Schedule};
use crate::limits::Limits;
use crate::lint::{LintCtx, LintFinding, ScheduleRef, calendar, time_set, whole_span};

const MAX_STARTS_PER_DAY: u32 = 24;

/// Check CP013 against the earlier schedules of the same file.
pub(crate) fn check(
    schedule: &Schedule,
    cx: &mut LintCtx<'_>,
) -> Result<Vec<LintFinding>, Diagnostics> {
    if starts_per_day(schedule) >= MAX_STARTS_PER_DAY {
        return Ok(Vec::new());
    }
    let peers = cx.peers();
    if peers.is_empty() {
        return Ok(Vec::new());
    }
    let Some((index, witness, more)) = first_overlap(schedule, cx, peers)? else {
        return Ok(Vec::new());
    };
    let Some(peer) = peers.get(index) else {
        return Ok(Vec::new());
    };
    let message = collision_message(peer, &witness, more);
    Ok(vec![LintFinding {
        rule: LintId::CP013,
        severity: crate::error::Severity::Note,
        confidence: crate::lint::Confidence::Certain,
        span: whole_span(schedule),
        message,
        help: None,
        evidence: Some(crate::decide::Evidence::ExactPeriodProof {
            tzdata: crate::tz::TZDATA,
            from: cx.now(),
        }),
    }])
}

fn first_overlap(
    schedule: &Schedule,
    cx: &LintCtx<'_>,
    peers: &[ScheduleRef<'_>],
) -> Result<Option<(usize, Witness, usize)>, Diagnostics> {
    let certifier = cx.certifier();
    let left_row = cx.row();
    let now = cx.now();
    let mut first: Option<(usize, Witness)> = None;
    let mut more = 0usize;
    for (index, peer) in peers.iter().enumerate() {
        if starts_per_day(peer.schedule) >= MAX_STARTS_PER_DAY {
            continue;
        }
        if calendar(peer.schedule).is_none() {
            continue;
        }
        let ctx = DecideCtx {
            from: now,
            certifier,
            limits: Limits::default(),
            policies: Pair {
                left: Some(left_row),
                right: peer.policy,
            },
            anchor: None,
        };
        let verdict = decide_overlap(schedule, peer.schedule, &ctx)?;
        if !verdict.overlap {
            continue;
        }
        let Some(witness) = verdict.first_common else {
            continue;
        };
        if first.is_none() {
            first = Some((index, witness));
        } else {
            more = more.saturating_add(1);
        }
    }
    Ok(first.map(|(index, witness)| (index, witness, more)))
}

fn collision_message(peer: &ScheduleRef<'_>, witness: &Witness, more: usize) -> String {
    let more_text = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    let cert_note = match witness.certified {
        Certification::Certified { oracle } => format!(" (certified by {oracle})"),
        Certification::NotCertified => String::new(),
    };
    format!(
        "collides with {} at {}{more_text}{cert_note}.",
        peer_label(peer),
        witness.instant
    )
}

fn starts_per_day(schedule: &Schedule) -> u32 {
    calendar(schedule).map_or(0, |calendar| time_set(calendar).count_per_day())
}

fn peer_label(peer: &ScheduleRef<'_>) -> String {
    if let Some(name) = peer.name
        && !name.is_empty()
    {
        return format!("\"{}\"", crate::escape::escape_for_display(name));
    }
    match peer.line {
        Some(line) => format!("line {line}"),
        None => "another schedule".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use crate::dialect::{Dialect, Runtime};
    use crate::lint::test_support::{NOW, schedule};
    use crate::lint::{LintCtx, LintFinding, ScheduleRef, SourceMeta, lint};
    use crate::tz::ZoneSpec;

    fn lint_with_peers(
        current: &crate::ir::Schedule,
        peers: &[ScheduleRef<'_>],
    ) -> Vec<LintFinding> {
        let meta = SourceMeta::default();
        let now = NOW.parse().expect("test clock");
        let mut cx = LintCtx::for_schedule(current, None, now, &meta)
            .expect("context builds")
            .with_peers(peers);
        lint(current, &mut cx).expect("lint succeeds")
    }

    fn london_pair() -> (crate::ir::Schedule, crate::ir::Schedule) {
        let utc = schedule(
            "0 3 * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some(ZoneSpec::Utc),
        );
        let london = schedule(
            "0 4 * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some(ZoneSpec::Iana("Europe/London".to_string())),
        );
        (utc, london)
    }

    /// T-14-013: the UTC/London pair overlaps in summer; 03:00 and 03:30 do not.
    #[test]
    fn t_14_013_cp013_fires_on_the_london_overlap_and_is_silent_when_times_differ() {
        let (utc, london) = london_pair();
        let peer = [ScheduleRef {
            schedule: &utc,
            name: None,
            line: Some(1),
            policy: None,
        }];
        let found = lint_with_peers(&london, &peer);
        assert_eq!(
            found.iter().map(|f| f.rule.to_string()).collect::<Vec<_>>(),
            vec!["CP013"]
        );
        assert!(found[0].message.contains("line 1"));
        let early = schedule(
            "0 3 * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some(ZoneSpec::Utc),
        );
        let late = schedule(
            "30 3 * * *",
            Dialect::Vixie,
            Runtime::Cronie,
            Some(ZoneSpec::Utc),
        );
        let peer = [ScheduleRef {
            schedule: &early,
            name: None,
            line: Some(1),
            policy: None,
        }];
        assert!(lint_with_peers(&late, &peer).is_empty());
    }

    /// T-14-035: the first common instant of the UTC/London pair is 2027-03-28T03:00:00Z.
    #[test]
    fn t_14_035_cp013_reports_the_first_common_london_summer_instant() {
        let (utc, london) = london_pair();
        let peer = [ScheduleRef {
            schedule: &utc,
            name: None,
            line: Some(1),
            policy: None,
        }];
        let found = lint_with_peers(&london, &peer);
        assert_eq!(found.len(), 1);
        assert_eq!(
            found[0].message,
            "collides with line 1 at 2027-03-28T03:00:00Z. Offset one job if they compete for resources."
        );
    }

    /// T-14-045: jobs that start 24 or more times a day never produce CP013.
    #[test]
    fn t_14_045_cp013_is_silent_for_jobs_that_start_24_or_more_times_a_day() {
        let high = schedule("*/5 * * * *", Dialect::Vixie, Runtime::Cronie, None);
        let hourly = schedule("0 * * * *", Dialect::Vixie, Runtime::Cronie, None);
        let peers = [ScheduleRef {
            schedule: &high,
            name: None,
            line: Some(1),
            policy: None,
        }];
        assert!(lint_with_peers(&high, &peers).is_empty());
        let peers = [ScheduleRef {
            schedule: &hourly,
            name: None,
            line: Some(2),
            policy: None,
        }];
        assert!(lint_with_peers(&hourly, &peers).is_empty());
    }

    /// T-14-046: three identical jobs give findings on lines 2 and 3, both naming line 1.
    #[test]
    fn t_14_046_cp013_reports_one_finding_per_later_schedule() {
        let first = schedule("0 4 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let second = schedule("0 4 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let third = schedule("0 4 * * *", Dialect::Vixie, Runtime::Cronie, None);
        let peers = [ScheduleRef {
            schedule: &first,
            name: None,
            line: Some(1),
            policy: None,
        }];
        let second_found = lint_with_peers(&second, &peers);
        assert_eq!(second_found.len(), 1);
        assert!(second_found[0].message.contains("line 1"));
        assert!(!second_found[0].message.contains("more"));
        let peers = [
            ScheduleRef {
                schedule: &first,
                name: None,
                line: Some(1),
                policy: None,
            },
            ScheduleRef {
                schedule: &second,
                name: None,
                line: Some(2),
                policy: None,
            },
        ];
        let third_found = lint_with_peers(&third, &peers);
        assert_eq!(third_found.len(), 1);
        assert!(third_found[0].message.contains("line 1"));
        assert!(third_found[0].message.contains("and 1 more"));
    }
}
