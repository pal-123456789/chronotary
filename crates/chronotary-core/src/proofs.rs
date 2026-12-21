//! Kani bounded proofs of the calendar, cycle, bitset and time-of-day primitives.
//!
//! WHY: exact answers rest on a few pure formulas; proving them for every input in
//! the stated range, including every arithmetic operation, is stronger evidence than
//! any sample. This module is compiled only by Kani (`#[cfg(kani)]` in `lib.rs`) and
//! never enters an ordinary build, so `cargo test`, clippy and rustdoc stay unchanged.
//!
//! The bounds are the OD-04.3 domain: years -9999..=9999 and unix days
//! -4,371,587..=2,932,896 (see docs/DECISIONS.md for the lower-bound correction). Every harness says why its property matters; the table in
//! `docs/TESTING.md` section "Kani" and the matrix in `.github/workflows/kani.yml`
//! are checked against the proof names by `xtask/tests/kani_registry.rs`.

use crate::cal::{
    CYCLE_DAYS, CYCLE_ORIGIN_UNIX_DAY, civil_from_days, cycle_day, cycle_index, days_from_civil,
    floor_div, floor_mod, is_leap, month_len, unix_day_of, weekday_iso,
};
use crate::ir::{Bits7, Bits12, Bits24, Bits31, Bits60};
use crate::occur::TimeSet;

/// Lower year bound of the proved domain.
const Y_MIN: i32 = -9999;
/// Upper year bound of the proved domain.
const Y_MAX: i32 = 9999;
/// Unix day of -9999-01-01, the lower day bound.
const Z_MIN: i64 = -4_371_587;
/// Unix day of 9999-12-31, the upper day bound.
const Z_MAX: i64 = 2_932_896;

/// OD-04.T1: the anchors every later proof and every fixture calendar stands on.
#[kani::proof]
fn kani_civil_anchors() {
    kani::assert(days_from_civil(1970, 1, 1) == 0, "1970-01-01 must be day 0");
    kani::assert(
        days_from_civil(2000, 3, 1) == CYCLE_ORIGIN_UNIX_DAY,
        "the cycle origin must be 2000-03-01",
    );
    kani::assert(
        days_from_civil(Y_MIN, 1, 1) == Z_MIN,
        "the lower year bound must convert to the stated lower day",
    );
    kani::assert(
        days_from_civil(Y_MAX, 12, 31) == Z_MAX,
        "the upper year bound must convert to the stated upper day",
    );
    kani::assert(weekday_iso(0) == 4, "1970-01-01 was a Thursday");
    kani::assert(weekday_iso(20_805) == 5, "2026-12-18 is a Friday");
}

/// OD-04.T1: every valid date must survive a day round trip, or every calendar answer drifts.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_civil_round_trip_from_date() {
    let y: i32 = kani::any();
    let m: u8 = kani::any();
    let d: u8 = kani::any();
    kani::assume(Y_MIN <= y && y <= Y_MAX);
    kani::assume(1 <= m && m <= 12);
    kani::assume(1 <= d && d <= month_len(y, m));
    let unix_day = days_from_civil(y, m, d);
    kani::assert(
        civil_from_days(unix_day) == (y, m, d),
        "a valid date must convert to its day and back unchanged",
    );
}

/// OD-04.T1: every day in the domain must convert to a valid date and back.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_civil_round_trip_from_day() {
    let z: i64 = kani::any();
    kani::assume(Z_MIN <= z && z <= Z_MAX);
    let (y, m, d) = civil_from_days(z);
    kani::assert(
        days_from_civil(y, m, d) == z,
        "a day in the domain must round trip through its civil date",
    );
    kani::assert(Y_MIN <= y && y <= Y_MAX, "the year must stay in the domain");
    kani::assert(1 <= m && m <= 12, "the month must be valid");
    kani::assert(
        1 <= d && d <= month_len(y, m),
        "the day must be valid for that month",
    );
}

/// OD-04.T1: the successor date must be exactly one day later, across every month end.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_civil_successor() {
    let y: i32 = kani::any();
    let m: u8 = kani::any();
    let d: u8 = kani::any();
    kani::assume(Y_MIN <= y && y < Y_MAX);
    kani::assume(1 <= m && m <= 12);
    kani::assume(1 <= d && d <= month_len(y, m));
    let z = days_from_civil(y, m, d);
    let len = month_len(y, m);
    let (next_y, next_m, next_d) = if d < len {
        (y, m, d + 1)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    };
    kani::assert(
        days_from_civil(next_y, next_m, next_d) == z + 1,
        "the next calendar date must be exactly one unix day later",
    );
    kani::assert(
        civil_from_days(z + 1) == (next_y, next_m, next_d),
        "the next unix day must convert back to that date",
    );
}

/// OD-04.T1: Theorem 1's premise, a 400-year step is exactly 146,097 days.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_period_400_years() {
    let y: i32 = kani::any();
    let m: u8 = kani::any();
    let d: u8 = kani::any();
    kani::assume(Y_MIN <= y && y <= Y_MAX - 400);
    kani::assume(1 <= m && m <= 12);
    kani::assume(1 <= d && d <= month_len(y, m));
    let before = days_from_civil(y, m, d);
    let after = days_from_civil(y + 400, m, d);
    kani::assert(
        after - before == i64::from(CYCLE_DAYS),
        "a 400-year Gregorian step must be exactly one cycle",
    );
}

/// OD-04.T1: a year is 365 days plus its leap day, so `YearSpec` spans never drift.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_year_length() {
    let y: i32 = kani::any();
    kani::assume(Y_MIN <= y && y < Y_MAX);
    let before = days_from_civil(y, 1, 1);
    let after = days_from_civil(y + 1, 1, 1);
    let leap = i64::from(u8::from(is_leap(y)));
    kani::assert(
        after - before == 365 + leap,
        "the year length must be 365 days plus the leap day",
    );
}

/// OD-04.T1: the leap rule and the month table must match their written-out definitions.
#[kani::proof]
fn kani_leap_rule() {
    let y: i32 = kani::any();
    let m: u8 = kani::any();
    kani::assume(Y_MIN <= y && y <= Y_MAX);
    kani::assume(1 <= m && m <= 12);
    let rule = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    kani::assert(
        is_leap(y) == rule,
        "the leap rule must be the Gregorian rule",
    );
    let table: [u8; 12] = [
        31,
        28 + u8::from(is_leap(y)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    kani::assert(
        month_len(y, m) == table[usize::from(m - 1)],
        "the month table must agree with the written-out lengths",
    );
}

/// OD-04.T1: ISO weekdays must advance by one and stay in 1..=7.
#[kani::proof]
fn kani_weekday_successor() {
    let z: i64 = kani::any();
    kani::assume(Z_MIN <= z && z < Z_MAX);
    let weekday = weekday_iso(z);
    kani::assert(1 <= weekday && weekday <= 7, "ISO weekdays are 1..=7");
    kani::assert(
        weekday_iso(z + 1) == weekday % 7 + 1,
        "the next day is the next ISO weekday, wrapping Sunday to Monday",
    );
}

/// OD-04.T1: cycle indexing must round trip every day in the domain.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_cycle_round_trip() {
    let z: i64 = kani::any();
    kani::assume(Z_MIN <= z && z <= Z_MAX);
    let day = cycle_day(z);
    let index = cycle_index(z);
    kani::assert(day < CYCLE_DAYS, "a cycle day is 0..146,097");
    kani::assert(
        unix_day_of(index, day) == z,
        "the cycle index and day must reconstruct the unix day",
    );
}

/// OD-04.T1: floor division and modulus must reconstruct the dividend and stay in 0..b.
#[kani::proof]
#[kani::solver(kissat)]
fn kani_floor_div_mod() {
    let a: i64 = kani::any();
    let choice: u8 = kani::any();
    kani::assume(-(1_i64 << 40) <= a && a <= (1_i64 << 40));
    kani::assume(choice < 4);
    let b: i64 = match choice {
        0 => 7,
        1 => 400,
        2 => 86_400,
        _ => 146_097,
    };
    let q = floor_div(a, b);
    let r = floor_mod(a, b);
    kani::assert(
        a == b * q + r,
        "floor division must reconstruct the dividend",
    );
    kani::assert(0 <= r && r < b, "the floor modulus must be in 0..b");
}

macro_rules! kani_bits_ops {
    ($name:ident, $ty:ident, $repr:ty, $lo:expr, $hi:expr) => {
        /// OD-04.T1: insert, membership, scan and count must agree with the masked word.
        #[kani::proof]
        #[kani::unwind(65)]
        fn $name() {
            let word: $repr = kani::any();
            let set = $ty::from_word(word);

            let value: u8 = kani::any();
            let mut once = set;
            let inserted = once.insert(value);
            let in_range = u32::from(value) >= $lo && u32::from(value) <= $hi;
            kani::assert(
                inserted.is_ok() == in_range,
                "insert succeeds exactly for a value in the field range",
            );
            if in_range {
                kani::assert(once.contains(value), "an inserted value must be contained");
            }

            let second: u8 = kani::any();
            let _ = once.insert(second);
            let probe: u8 = kani::any();
            if u32::from(probe) < $lo || u32::from(probe) > $hi {
                kani::assert(
                    !once.contains(probe),
                    "I-02: unused bits stay zero after any two inserts",
                );
            }

            let contains_probe: u8 = kani::any();
            if u32::from(contains_probe) >= $lo && u32::from(contains_probe) <= $hi {
                let bit = ((word >> u32::from(contains_probe)) & 1) == 1;
                kani::assert(
                    set.contains(contains_probe) == bit,
                    "contains must agree with the raw bit",
                );
            } else {
                kani::assert(
                    !set.contains(contains_probe),
                    "a value outside the range is never contained",
                );
            }

            let mut expected_count: u32 = 0;
            let mut index: u32 = $lo;
            while index <= $hi {
                if ((word >> index) & 1) == 1 {
                    expected_count += 1;
                }
                index += 1;
            }
            kani::assert(
                set.count() == expected_count,
                "count must equal the reference count",
            );

            let start: u8 = kani::any();
            let mut expected_next: Option<u8> = None;
            let mut index: u32 = u32::from(start);
            while index <= $hi {
                if index >= $lo && ((word >> index) & 1) == 1 {
                    expected_next = Some(index as u8);
                    break;
                }
                index += 1;
            }
            kani::assert(
                set.next_at_or_after(start) == expected_next,
                "next_at_or_after must equal the reference scan",
            );

            let mut expected_prev: Option<u8> = None;
            let mut index: u32 = u32::from(start).min($hi);
            loop {
                if index <= $hi && index >= $lo && ((word >> index) & 1) == 1 {
                    expected_prev = Some(index as u8);
                    break;
                }
                if index == 0 {
                    break;
                }
                index -= 1;
            }
            kani::assert(
                set.prev_at_or_before(start) == expected_prev,
                "prev_at_or_before must equal the reference scan",
            );
        }
    };
}

kani_bits_ops!(kani_bits60_ops, Bits60, u64, 0u32, 59u32);
kani_bits_ops!(kani_bits24_ops, Bits24, u32, 0u32, 23u32);
kani_bits_ops!(kani_bits31_ops, Bits31, u32, 1u32, 31u32);
kani_bits_ops!(kani_bits12_ops, Bits12, u16, 1u32, 12u32);
kani_bits_ops!(kani_bits7_ops, Bits7, u8, 1u32, 7u32);

/// OD-04.T1: the field-jumping search must be sound, minimal and complete for a day.
#[kani::proof]
#[kani::unwind(70)]
fn kani_tod_next() {
    let hword: u32 = kani::any();
    let mword: u64 = kani::any();
    let sword: u64 = kani::any();
    let times = TimeSet {
        hours: Bits24::from_word(hword),
        minutes: Bits60::from_word(mword),
        seconds: Bits60::from_word(sword),
    };
    let sod: u32 = kani::any();
    kani::assume(sod < 86_400);
    match times.next_tod_at_or_after(sod) {
        Some(found) => {
            kani::assert(found >= sod, "the result must be at or after the start");
            kani::assert(found < 86_400, "the result must be inside the day");
            kani::assert(times.contains_tod(found), "the result must be in the sets");
            let earlier: u32 = kani::any();
            kani::assume(sod <= earlier && earlier < found);
            kani::assert(
                !times.contains_tod(earlier),
                "no earlier second may be in the sets",
            );
        }
        None => {
            let candidate: u32 = kani::any();
            kani::assume(sod <= candidate && candidate < 86_400);
            kani::assert(
                !times.contains_tod(candidate),
                "None means no later second of the day is in the sets",
            );
        }
    }
}

/// OD-04.T1: `day * 86,400 + sod - offset` must never overflow for the stated domain.
#[kani::proof]
fn kani_instant_no_overflow() {
    let day: i64 = kani::any();
    let sod: i64 = kani::any();
    let offset: i32 = kani::any();
    kani::assume(Z_MIN <= day && day <= Z_MAX);
    kani::assume(0 <= sod && sod < 86_400);
    kani::assume(-93_600 <= offset && offset <= 93_600);
    let scaled = day.checked_mul(86_400);
    kani::assert(scaled.is_some(), "day * 86,400 must fit in i64");
    let with_time = scaled.and_then(|value| value.checked_add(sod));
    kani::assert(
        with_time.is_some(),
        "adding the second of day must fit in i64",
    );
    let instant = with_time.and_then(|value| value.checked_sub(i64::from(offset)));
    kani::assert(instant.is_some(), "subtracting the offset must fit in i64");
}

/// OD-04.T1: the middle term of an occurrence count must fit in u64.
#[kani::proof]
fn kani_count_no_overflow() {
    let days: u64 = kani::any();
    let per_day: u64 = kani::any();
    kani::assume(days <= 146_097 * 1_000);
    kani::assume(per_day <= 86_400);
    kani::assert(
        days.checked_mul(per_day).is_some(),
        "days * per_day must fit in u64",
    );
}

/// OD-04.T5: deliberately wrong harness; run once by hand with `--cfg kani_selfcheck`, never in CI.
#[cfg(kani_selfcheck)]
#[kani::proof]
fn kani_selfcheck_weekday_is_wrong() {
    kani::assert(
        weekday_iso(0) == 3,
        "deliberate failure: 1970-01-01 is a Thursday",
    );
}
