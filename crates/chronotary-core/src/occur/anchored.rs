//! Anchored triggers: `@every` and `rate()`.

use jiff::Timestamp;

use super::{ceil_second, floor_second, strict_before_second};

fn anchor_second(anchor: Timestamp) -> i64 {
    floor_second(anchor)
}

fn period(period_seconds: u64) -> i128 {
    i128::from(period_seconds.max(1))
}

/// The first anchored firing strictly after `after`.
pub(crate) fn next(anchor: Timestamp, period_seconds: u64, after: Timestamp) -> Option<i64> {
    let anchor_secs = i128::from(anchor_second(anchor));
    let after_secs = i128::from(floor_second(after));
    if after_secs < anchor_secs {
        return i64::try_from(anchor_secs).ok();
    }
    let period = period(period_seconds);
    let steps = after_secs
        .saturating_sub(anchor_secs)
        .div_euclid(period)
        .saturating_add(1);
    let instant = anchor_secs.saturating_add(steps.saturating_mul(period));
    i64::try_from(instant).ok()
}

/// The last anchored firing strictly before `before`.
pub(crate) fn prev(anchor: Timestamp, period_seconds: u64, before: Timestamp) -> Option<i64> {
    let anchor_secs = i128::from(anchor_second(anchor));
    let last = i128::from(strict_before_second(before));
    if last < anchor_secs {
        return None;
    }
    let period = period(period_seconds);
    let steps = last.saturating_sub(anchor_secs).div_euclid(period);
    let instant = anchor_secs.saturating_add(steps.saturating_mul(period));
    i64::try_from(instant).ok()
}

/// The number of anchored firings in `[from, to)`.
pub(crate) fn count(anchor: Timestamp, period_seconds: u64, from: Timestamp, to: Timestamp) -> u64 {
    let anchor_secs = i128::from(anchor_second(anchor));
    let start = i128::from(ceil_second(from));
    let end = i128::from(ceil_second(to));
    if end <= start || end <= anchor_secs {
        return 0;
    }
    let period = period(period_seconds);
    let first = if start <= anchor_secs {
        0
    } else {
        ceil_div(start.saturating_sub(anchor_secs), period)
    };
    let beyond = ceil_div(end.saturating_sub(anchor_secs), period);
    let total = beyond.saturating_sub(first).max(0);
    u64::try_from(total).unwrap_or(u64::MAX)
}

fn ceil_div(value: i128, divisor: i128) -> i128 {
    value
        .saturating_add(divisor.saturating_sub(1))
        .div_euclid(divisor)
}

#[cfg(test)]
mod tests {
    use super::{count, next, prev};
    use jiff::Timestamp;

    fn instant(text: &str) -> Timestamp {
        text.parse::<Timestamp>().expect("test instant parses")
    }

    /// The 90-minute anchor advances from 19:00Z to 19:30Z, not to 20:00Z.
    /// T-09-020
    #[test]
    fn t_09_020_anchored_next_advances_from_the_anchor_grid() {
        let anchor = instant("2026-12-18T18:00:00Z");
        let after = instant("2026-12-18T19:00:00Z");
        let next = next(anchor, 90 * 60, after).expect("next exists");
        assert_eq!(next, instant("2026-12-18T19:30:00Z").as_second());
    }

    /// Prev on the same anchor grid lands on the anchor itself before 19:30Z.
    #[test]
    fn anchored_prev_stays_on_the_grid() {
        let anchor = instant("2026-12-18T18:00:00Z");
        let before = instant("2026-12-18T19:30:00Z");
        let previous = prev(anchor, 90 * 60, before).expect("prev exists");
        assert_eq!(previous, instant("2026-12-18T18:00:00Z").as_second());
    }

    /// Counting an anchored trigger divides the half-open window by the period.
    #[test]
    fn anchored_count_matches_the_grid_points() {
        let anchor = instant("2026-12-18T18:00:00Z");
        let from = instant("2026-12-18T18:00:00Z");
        let to = instant("2026-12-18T21:00:00Z");
        assert_eq!(count(anchor, 90 * 60, from, to), 2);
        assert_eq!(count(anchor, 90 * 60, from, from), 0);
    }
}
