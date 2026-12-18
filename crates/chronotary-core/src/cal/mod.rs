//! Calendar math: civil days, the 400-year cycle and the `DaySet` bitset.
//!
//! Theorem 1: the proleptic Gregorian calendar repeats every 400 years, which is
//! 146,097 days = 20,871 weeks. Weekdays repeat with it, so every day rule depends
//! only on the cycle day (`cycle_day`); a schedule's whole calendar future is one
//! 146,097-bit `DaySet`, with the 15 spare bits kept zero.

pub(crate) mod civil;
pub(crate) mod cycle;
pub(crate) mod dayrule;
pub(crate) mod dayset;

pub(crate) use civil::{
    civil_from_days, days_from_civil, floor_div, floor_mod, is_leap, month_len, weekday_iso,
};
pub(crate) use cycle::{
    CYCLE_DAYS, CYCLE_MONTHS, CYCLE_ORIGIN_UNIX_DAY, CYCLE_WEEKS, MonthInfo, cycle_day,
    cycle_index, months, unix_day_of,
};
pub(crate) use dayrule::month_mask;
pub(crate) use dayset::{DaySet, DaySetCache, days_in_span};
