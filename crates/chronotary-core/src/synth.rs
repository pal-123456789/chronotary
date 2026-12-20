//! Synthesise one cron line from a day set and a time set, or prove that none exists.
//!
//! Lemmas E and F decide whether any line exists; a "yes" is always re-parsed
//! and proved by the caller, never trusted from this module alone.

use crate::Span;
use crate::cal::{
    CYCLE_DAYS, DaySet, civil_from_days, cycle_day, months, unix_day_of, weekday_iso,
};
use crate::dialect::{Dialect, Runtime};
use crate::ir::{
    Bits7, Bits12, Bits31, Bits60, DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase,
    Schedule, SyntaxFlags, Trigger, Weekday, YearSpec, to_dialect_text,
};
use crate::occur::SodSet;

/// One reason a day set cannot be written as a single target line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoLine {
    /// No day rule in the target can cover exactly this set of days.
    Days {
        /// One part per day-rule form the target allows.
        parts: Vec<NoLinePart>,
    },
    /// The time set is not a product of hours, minutes and seconds.
    Times {
        /// First firing instant in the difference.
        a: i64,
        /// Second firing instant in the difference.
        b: i64,
        /// The third corner that does not fire.
        missing: i64,
    },
}

/// One day-rule form the target allows and why it cannot express the set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoLinePart {
    /// Form name: `union`, `quartz-day`, `quartz-weekday` or `cronie-and`.
    pub form: &'static str,
    /// A unix day on which the schedule runs.
    pub runs_on: i64,
    /// Every atom of this form that reaches `runs_on` and why it fails.
    pub blocked: Vec<(String, Blocked)>,
}

/// How an atom that reaches the day at hand fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The atom would also run on this unix day, which the source does not.
    Adds(i64),
    /// The atom would miss this unix day of the source.
    Misses(i64),
}

/// One thing a day field can say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Atom {
    /// A day number.
    Day(u8),
    /// `L-n`, with `0` meaning `L`.
    FromEnd(u8),
    /// A canonical ISO weekday.
    Weekday(u8),
    /// `nW`.
    NearestWeekday(u8),
    /// `LW`.
    LastWeekday,
    /// `L-nW`.
    FromEndWeekday(u8),
    /// `D#k`.
    Nth(u8, u8),
    /// `DL`.
    LastDow(u8),
}

/// One rendered line and the notes attached to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    /// The rendered text.
    pub(crate) text: String,
    /// Notes for the caller, such as cronie's step-size log line.
    pub(crate) notes: Vec<String>,
}

struct NamedAtom {
    atom: Atom,
    set: DaySet,
    name: String,
}

fn single31(value: u8) -> Bits31 {
    let mut bits = Bits31::empty();
    let _ = bits.insert(value);
    bits
}

fn single7(value: u8) -> Bits7 {
    let mut bits = Bits7::empty();
    let _ = bits.insert(value);
    bits
}

fn weekday_long(weekday: u8) -> &'static str {
    match weekday {
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        6 => "Saturday",
        _ => "Sunday",
    }
}

fn weekday_abbr(weekday: u8) -> &'static str {
    match weekday {
        1 => "MON",
        2 => "TUE",
        3 => "WED",
        4 => "THU",
        5 => "FRI",
        6 => "SAT",
        _ => "SUN",
    }
}

fn weekday_from_number(number: u8) -> Weekday {
    Weekday::from_iso(number).unwrap_or(Weekday::Sun)
}

fn empty_flags() -> SyntaxFlags {
    let origin = crate::ir::FieldOrigin {
        first_char_star: false,
        is_exact_star_or_q: false,
        had_step_gt1: false,
        robfig_star_bit: false,
        text: Span { start: 0, end: 0 },
    };
    SyntaxFlags {
        sec: origin,
        min: origin,
        hour: origin,
        dom: origin,
        month: origin,
        dow: origin,
        macro_name: None,
        tz_prefix: false,
        notes: Vec::new(),
    }
}

fn months_with_days(days: &DaySet) -> Bits12 {
    let mut selected = Bits12::empty();
    for info in months() {
        let end = info.start.saturating_add(u32::from(info.len));
        if days.count_range(info.start, end) > 0 {
            let _ = selected.insert(info.month);
        }
    }
    selected
}

fn full_day_rule() -> DayRule {
    DayRule {
        combine: DayCombine::DomOnly,
        dom: vec![DomItem::Days(Bits31::full())],
        dow: Vec::new(),
    }
}

fn every_day(month_set: Bits12) -> DaySet {
    DaySet::build(&full_day_rule(), month_set)
}

fn same_set(left: &DaySet, right: &DaySet) -> bool {
    left.first_difference(right, 0).is_none()
}

fn first_day_at_or_after(set: &DaySet, from_day: i64) -> Option<i64> {
    let base = cycle_day(from_day);
    let found = set.next_set_at_or_after(base)?;
    let delta = found
        .checked_add(CYCLE_DAYS)?
        .checked_sub(base)?
        .checked_rem(CYCLE_DAYS)?;
    from_day.checked_add(i64::from(delta))
}

fn first_firing_day(set: &DaySet, time_set: &crate::occur::TimeSet, from: i64) -> Option<i64> {
    let from_day = from.div_euclid(86_400);
    let from_sod = u32::try_from(from.rem_euclid(86_400)).unwrap_or(0);
    let mut day = first_day_at_or_after(set, from_day)?;
    if day == from_day && time_set.next_tod_at_or_after(from_sod).is_none() {
        day = first_day_at_or_after(set, day.checked_add(1)?)?;
    }
    Some(day)
}

fn first_day_with_any_time(set: &DaySet, times: &SodSet, from: i64) -> Option<i64> {
    let from_day = from.div_euclid(86_400);
    let from_sod = u32::try_from(from.rem_euclid(86_400)).unwrap_or(0);
    let mut day = first_day_at_or_after(set, from_day)?;
    if day == from_day && times.first_at_or_after(from_sod).is_none() {
        day = first_day_at_or_after(set, day.checked_add(1)?)?;
    }
    Some(day)
}

fn atom_rule(atom: Atom) -> DayRule {
    match atom {
        Atom::Day(day) => DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::Days(single31(day))],
            dow: Vec::new(),
        },
        Atom::FromEnd(offset) => DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::Last { offset }],
            dow: Vec::new(),
        },
        Atom::NearestWeekday(day) => DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::NearestWeekday(NearestWeekdayBase::Day(day))],
            dow: Vec::new(),
        },
        Atom::LastWeekday => DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0))],
            dow: Vec::new(),
        },
        Atom::FromEndWeekday(offset) => DayRule {
            combine: DayCombine::DomOnly,
            dom: vec![DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(
                offset,
            ))],
            dow: Vec::new(),
        },
        Atom::Weekday(weekday) => DayRule {
            combine: DayCombine::DowOnly,
            dom: Vec::new(),
            dow: vec![DowItem::Days(single7(weekday))],
        },
        Atom::Nth(weekday, nth) => DayRule {
            combine: DayCombine::DowOnly,
            dom: Vec::new(),
            dow: vec![DowItem::Nth(weekday_from_number(weekday), nth)],
        },
        Atom::LastDow(weekday) => DayRule {
            combine: DayCombine::DowOnly,
            dom: Vec::new(),
            dow: vec![DowItem::Last(weekday_from_number(weekday))],
        },
    }
}

fn named(atom: Atom, name: String, month_set: Bits12) -> NamedAtom {
    let rule = atom_rule(atom);
    NamedAtom {
        atom,
        set: DaySet::build(&rule, month_set),
        name,
    }
}

fn union_atoms(month_set: Bits12) -> Vec<NamedAtom> {
    let mut atoms = Vec::new();
    for day in 1..=31u8 {
        atoms.push(named(Atom::Day(day), format!("day {day}"), month_set));
    }
    for weekday in 1..=7u8 {
        atoms.push(named(
            Atom::Weekday(weekday),
            weekday_long(weekday).to_string(),
            month_set,
        ));
    }
    atoms
}

fn quartz_day_atoms(month_set: Bits12) -> Vec<NamedAtom> {
    let mut atoms = Vec::new();
    for day in 1..=31u8 {
        atoms.push(named(Atom::Day(day), day.to_string(), month_set));
    }
    for offset in 0..=30u8 {
        let name = if offset == 0 {
            "L".to_string()
        } else {
            format!("L-{offset}")
        };
        atoms.push(named(Atom::FromEnd(offset), name, month_set));
    }
    for day in 1..=31u8 {
        atoms.push(named(
            Atom::NearestWeekday(day),
            format!("{day}W"),
            month_set,
        ));
    }
    atoms.push(named(Atom::LastWeekday, "LW".to_string(), month_set));
    for offset in 1..=30u8 {
        atoms.push(named(
            Atom::FromEndWeekday(offset),
            format!("L-{offset}W"),
            month_set,
        ));
    }
    atoms
}

fn quartz_weekday_atoms(month_set: Bits12) -> Vec<NamedAtom> {
    let mut atoms = Vec::new();
    for weekday in 1..=7u8 {
        atoms.push(named(
            Atom::Weekday(weekday),
            weekday_long(weekday).to_string(),
            month_set,
        ));
    }
    for weekday in 1..=7u8 {
        for nth in 1..=5u8 {
            atoms.push(named(
                Atom::Nth(weekday, nth),
                format!("{}#{nth}", weekday_abbr(weekday)),
                month_set,
            ));
        }
    }
    for weekday in 1..=7u8 {
        atoms.push(named(
            Atom::LastDow(weekday),
            format!("{}L", weekday_abbr(weekday)),
            month_set,
        ));
    }
    atoms
}

fn union_of<'a>(atoms: impl IntoIterator<Item = &'a NamedAtom>) -> DaySet {
    let mut iter = atoms.into_iter();
    let Some(first) = iter.next() else {
        return DaySet::build(
            &DayRule {
                combine: DayCombine::DomOnly,
                dom: Vec::new(),
                dow: Vec::new(),
            },
            Bits12::full(),
        );
    };
    let mut set = first.set.clone();
    for atom in iter {
        set = set.or(&atom.set);
    }
    set
}

fn atom_is_good(atom: &NamedAtom, days: &DaySet) -> bool {
    atom.set.and_not(days).is_empty()
}

fn drop_order(atom: Atom) -> (u8, u8) {
    match atom {
        Atom::NearestWeekday(day) => (0, u8::MAX.saturating_sub(day)),
        Atom::LastWeekday => (0, 0),
        Atom::FromEndWeekday(offset) => (0, u8::MAX.saturating_sub(offset)),
        Atom::FromEnd(offset) => (1, u8::MAX.saturating_sub(offset)),
        Atom::Day(day) => (2, u8::MAX.saturating_sub(day)),
        Atom::Weekday(day) => (3, u8::MAX.saturating_sub(day)),
        Atom::Nth(weekday, nth) => (4, weekday.saturating_mul(10).saturating_add(nth)),
        Atom::LastDow(weekday) => (5, weekday),
    }
}

fn shorten_atoms(atoms: &[&NamedAtom], days: &DaySet) -> Vec<NamedAtom> {
    let mut kept: Vec<&NamedAtom> = atoms.to_vec();
    let mut order: Vec<usize> = (0..kept.len()).collect();
    order.sort_by_key(|index| kept.get(*index).map(|atom| drop_order(atom.atom)));
    for index in order {
        if index >= kept.len() {
            continue;
        }
        let trial: Vec<&NamedAtom> = kept
            .iter()
            .enumerate()
            .filter(|(position, _)| *position != index)
            .map(|(_, atom)| *atom)
            .collect();
        if same_set(&union_of(trial.iter().copied()), days) && !trial.is_empty() {
            kept = trial;
        }
    }
    kept.into_iter()
        .map(|atom| NamedAtom {
            atom: atom.atom,
            set: atom.set.clone(),
            name: atom.name.clone(),
        })
        .collect()
}

fn render_line(
    to: Dialect,
    to_rt: Runtime,
    rule: DayRule,
    month_set: Bits12,
    time_set: &crate::occur::TimeSet,
    mut notes: Vec<String>,
) -> Result<Line, NoLine> {
    let schedule = Schedule {
        dialect: to,
        runtime: to_rt,
        trigger: Trigger::Calendar(crate::ir::CalendarSpec {
            seconds: time_set.seconds,
            minutes: time_set.minutes,
            hours: time_set.hours,
            day: rule,
            months: month_set,
            years: YearSpec::Any,
            nondeterministic: false,
        }),
        flags: empty_flags(),
        zone: None,
        source: String::new(),
        warnings: Vec::new(),
    };
    let Ok(text) = to_dialect_text(&schedule, to) else {
        return Err(NoLine::Days { parts: Vec::new() });
    };
    if to == Dialect::Vixie
        && to_rt == Runtime::Cronie
        && text
            .split_ascii_whitespace()
            .nth(2)
            .is_some_and(|field| field.starts_with("*/31"))
    {
        notes.push(
            "cronie reads */31 as day 1 and logs \"Step size 31 higher than possible maximum of 30\""
                .to_string(),
        );
    }
    Ok(Line { text, notes })
}

fn dom_items(atoms: &[NamedAtom]) -> Vec<DomItem> {
    let mut items = Vec::new();
    for atom in atoms {
        match atom.atom {
            Atom::Day(day) => items.push(DomItem::Days(single31(day))),
            Atom::FromEnd(offset) => items.push(DomItem::Last { offset }),
            Atom::NearestWeekday(day) => {
                items.push(DomItem::NearestWeekday(NearestWeekdayBase::Day(day)));
            }
            Atom::LastWeekday => {
                items.push(DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(0)));
            }
            Atom::FromEndWeekday(offset) => {
                items.push(DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(
                    offset,
                )));
            }
            Atom::Weekday(_) | Atom::Nth(_, _) | Atom::LastDow(_) => {}
        }
    }
    items
}

fn dow_items(atoms: &[NamedAtom]) -> Vec<DowItem> {
    let mut bits = Bits7::empty();
    let mut special = None;
    for atom in atoms {
        match atom.atom {
            Atom::Weekday(weekday) => bits = bits.union(single7(weekday)),
            Atom::Nth(weekday, nth) => {
                special = Some(DowItem::Nth(weekday_from_number(weekday), nth));
            }
            Atom::LastDow(weekday) => {
                special = Some(DowItem::Last(weekday_from_number(weekday)));
            }
            Atom::Day(_)
            | Atom::FromEnd(_)
            | Atom::NearestWeekday(_)
            | Atom::LastWeekday
            | Atom::FromEndWeekday(_) => {}
        }
    }
    if let Some(item) = special {
        return vec![item];
    }
    vec![DowItem::Days(bits)]
}

fn day_bits(atoms: &[NamedAtom]) -> Bits31 {
    let mut bits = Bits31::empty();
    for atom in atoms {
        if let Atom::Day(day) = atom.atom {
            bits = bits.union(single31(day));
        }
    }
    bits
}

fn weekday_bits(atoms: &[NamedAtom]) -> Bits7 {
    let mut bits = Bits7::empty();
    for atom in atoms {
        if let Atom::Weekday(weekday) = atom.atom {
            bits = bits.union(single7(weekday));
        }
    }
    bits
}

fn union_rule(day_atoms: &[NamedAtom], week_atoms: &[NamedAtom], combine: DayCombine) -> DayRule {
    let dom = if day_atoms.is_empty() {
        Vec::new()
    } else {
        vec![DomItem::Days(day_bits(day_atoms))]
    };
    let dow = if week_atoms.is_empty() {
        Vec::new()
    } else {
        vec![DowItem::Days(weekday_bits(week_atoms))]
    };
    DayRule { combine, dom, dow }
}

fn additions_to(atom: &NamedAtom, days: &DaySet, from: i64) -> Option<(String, Blocked)> {
    let bad = atom.set.and_not(days);
    if let Some(day) = first_day_at_or_after(&bad, from.div_euclid(86_400)) {
        return Some((atom.name.clone(), Blocked::Adds(day)));
    }
    let missing = days.and_not(&atom.set);
    first_day_at_or_after(&missing, from.div_euclid(86_400))
        .map(|day| (atom.name.clone(), Blocked::Misses(day)))
}

fn blocked_sort_key(blocked: &Blocked) -> i64 {
    match blocked {
        Blocked::Adds(day) | Blocked::Misses(day) => *day,
    }
}

fn atom_sort_rank(atom: Atom, quartz: bool) -> u8 {
    if !quartz {
        return 0;
    }
    match atom {
        Atom::Day(_) | Atom::Weekday(_) => 0,
        Atom::FromEnd(_) | Atom::Nth(_, _) => 1,
        Atom::NearestWeekday(_) | Atom::LastDow(_) => 2,
        Atom::LastWeekday => 3,
        Atom::FromEndWeekday(_) => 4,
    }
}

fn atom_hits(atom: &NamedAtom, day: i64) -> bool {
    atom.set.contains(cycle_day(day))
}

fn blocked_hitting(
    atoms: &[NamedAtom],
    day: i64,
    days: &DaySet,
    from: i64,
) -> Vec<(String, Blocked)> {
    let mut entries: Vec<(Atom, String, Blocked)> = Vec::new();
    for atom in atoms {
        if !atom_hits(atom, day) {
            continue;
        }
        if let Some((name, blocked)) = additions_to(atom, days, from) {
            entries.push((atom.atom, name, blocked));
        }
    }
    entries
        .sort_by_key(|(atom, _, blocked)| (blocked_sort_key(blocked), atom_sort_rank(*atom, true)));
    entries
        .into_iter()
        .map(|(_, name, blocked)| (name, blocked))
        .collect()
}

fn find_union_line(
    days: &DaySet,
    time_set: &crate::occur::TimeSet,
    month_set: Bits12,
    to: Dialect,
    to_rt: Runtime,
    from: i64,
    atoms: &[NamedAtom],
) -> Result<Line, NoLine> {
    let day_atoms: Vec<&NamedAtom> = atoms
        .iter()
        .filter(|atom| matches!(atom.atom, Atom::Day(_)) && atom_is_good(atom, days))
        .collect();
    let week_atoms: Vec<&NamedAtom> = atoms
        .iter()
        .filter(|atom| matches!(atom.atom, Atom::Weekday(_)) && atom_is_good(atom, days))
        .collect();
    if !week_atoms.is_empty() && same_set(&union_of(week_atoms.iter().copied()), days) {
        let rule = union_rule(&[], &owned(&week_atoms), DayCombine::DowOnly);
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    if !day_atoms.is_empty() && same_set(&union_of(day_atoms.iter().copied()), days) {
        let kept = shorten_atoms(&day_atoms, days);
        let rule = union_rule(&kept, &[], DayCombine::DomOnly);
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    let mut both: Vec<&NamedAtom> = day_atoms.clone();
    both.extend(week_atoms.iter().copied());
    if !both.is_empty() && same_set(&union_of(both.iter().copied()), days) {
        let kept_days = shorten_atoms(&day_atoms, days);
        let rule = union_rule(&kept_days, &owned(&week_atoms), DayCombine::Or);
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    if to == Dialect::Vixie
        && to_rt == Runtime::Cronie
        && let Some(rule) = cronie_and_rule(days, month_set)
    {
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    Err(no_union_line(days, time_set, from, atoms, to))
}

fn owned(atoms: &[&NamedAtom]) -> Vec<NamedAtom> {
    atoms
        .iter()
        .map(|atom| NamedAtom {
            atom: atom.atom,
            set: atom.set.clone(),
            name: atom.name.clone(),
        })
        .collect()
}

fn cronie_and_rule(days: &DaySet, month_set: Bits12) -> Option<DayRule> {
    let (day_numbers, weekdays) = projections(days, month_set);
    let rule = DayRule {
        combine: DayCombine::And,
        dom: vec![DomItem::Days(day_numbers)],
        dow: vec![DowItem::Days(weekdays)],
    };
    let and_set = DaySet::build(&rule, month_set);
    if !same_set(&and_set, days) {
        return None;
    }
    if day_numbers.contains(1) || weekdays.contains(7) {
        Some(rule)
    } else {
        None
    }
}

fn projections(days: &DaySet, month_set: Bits12) -> (Bits31, Bits7) {
    let mut day_numbers = Bits31::empty();
    let mut weekdays = Bits7::empty();
    for info in months() {
        if !month_set.contains(info.month) {
            continue;
        }
        for offset in 0..info.len {
            let cycle = info.start.saturating_add(u32::from(offset));
            if !days.contains(cycle) {
                continue;
            }
            let unix_day = unix_day_of(0, cycle);
            let (_, _, day) = civil_from_days(unix_day);
            let _ = day_numbers.insert(day);
            let _ = weekdays.insert(weekday_iso(unix_day));
        }
    }
    (day_numbers, weekdays)
}

fn no_union_line(
    days: &DaySet,
    time_set: &crate::occur::TimeSet,
    from: i64,
    atoms: &[NamedAtom],
    to: Dialect,
) -> NoLine {
    let good: Vec<&NamedAtom> = atoms
        .iter()
        .filter(|atom| atom_is_good(atom, days))
        .collect();
    let covered = union_of(good);
    let uncovered = days.and_not(&covered);
    let day = first_firing_day(&uncovered, time_set, from)
        .or_else(|| first_firing_day(days, time_set, from))
        .unwrap_or(0);
    let (_, _, day_number) = civil_from_days(day);
    let weekday = weekday_iso(day);
    let mut blocked = Vec::new();
    for atom in atoms {
        let hit = match atom.atom {
            Atom::Day(number) => number == day_number,
            Atom::Weekday(number) => number == weekday,
            _ => false,
        };
        if !hit || atom_is_good(atom, days) {
            continue;
        }
        if let Some(entry) = additions_to(atom, days, from) {
            blocked.push(entry);
        }
    }
    let mut parts = vec![NoLinePart {
        form: "union",
        runs_on: day,
        blocked,
    }];
    if to == Dialect::Vixie
        && let Some(part) = cronie_and_part(days, time_set, from)
    {
        parts.push(part);
    }
    NoLine::Days { parts }
}

fn cronie_and_part(
    days: &DaySet,
    time_set: &crate::occur::TimeSet,
    from: i64,
) -> Option<NoLinePart> {
    let month_set = months_with_days(days);
    let (day_numbers, weekdays) = projections(days, month_set);
    let runs_on = first_firing_day(days, time_set, from)?;
    let base = DayRule {
        combine: DayCombine::And,
        dom: vec![DomItem::Days(day_numbers)],
        dow: vec![DowItem::Days(weekdays)],
    };
    let base_set = DaySet::build(&base, month_set);
    let from_day = from.div_euclid(86_400);
    if !same_set(&base_set, days) {
        let extra = base_set.and_not(days);
        let day = first_day_at_or_after(&extra, from_day)?;
        return Some(NoLinePart {
            form: "cronie-and",
            runs_on,
            blocked: vec![(
                "the day-of-month and weekday projections".to_string(),
                Blocked::Adds(day),
            )],
        });
    }
    let mut blocked = Vec::new();
    let mut with_day_one = day_numbers;
    let _ = with_day_one.insert(1);
    let one_rule = DayRule {
        combine: DayCombine::And,
        dom: vec![DomItem::Days(with_day_one)],
        dow: vec![DowItem::Days(weekdays)],
    };
    let one_set = DaySet::build(&one_rule, month_set);
    let one_extra = one_set.and_not(days);
    if let Some(day) = first_day_at_or_after(&one_extra, from_day) {
        blocked.push(("with day 1".to_string(), Blocked::Adds(day)));
    }
    let mut with_sunday = weekdays;
    let _ = with_sunday.insert(7);
    let sunday_rule = DayRule {
        combine: DayCombine::And,
        dom: vec![DomItem::Days(day_numbers)],
        dow: vec![DowItem::Days(with_sunday)],
    };
    let sunday_set = DaySet::build(&sunday_rule, month_set);
    let sunday_extra = sunday_set.and_not(days);
    if let Some(day) = first_day_at_or_after(&sunday_extra, from_day) {
        blocked.push(("with Sunday".to_string(), Blocked::Adds(day)));
    }
    Some(NoLinePart {
        form: "cronie-and",
        runs_on,
        blocked,
    })
}

fn find_quartz_line(
    days: &DaySet,
    time_set: &crate::occur::TimeSet,
    month_set: Bits12,
    to: Dialect,
    to_rt: Runtime,
    from: i64,
) -> Result<Line, NoLine> {
    let week_atoms = quartz_weekday_atoms(month_set);
    let day_atoms = quartz_day_atoms(month_set);
    let plain_week: Vec<&NamedAtom> = week_atoms
        .iter()
        .filter(|atom| matches!(atom.atom, Atom::Weekday(_)) && atom_is_good(atom, days))
        .collect();
    if !plain_week.is_empty() && same_set(&union_of(plain_week.iter().copied()), days) {
        let rule = DayRule {
            combine: DayCombine::DowOnly,
            dom: Vec::new(),
            dow: dow_items(&owned(&plain_week)),
        };
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    for atom in &week_atoms {
        if !matches!(atom.atom, Atom::Nth(_, _) | Atom::LastDow(_)) {
            continue;
        }
        if same_set(&atom.set, days) {
            let rule = DayRule {
                combine: DayCombine::DowOnly,
                dom: Vec::new(),
                dow: dow_items(std::slice::from_ref(atom)),
            };
            return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
        }
    }
    let good_day: Vec<&NamedAtom> = day_atoms
        .iter()
        .filter(|atom| atom_is_good(atom, days))
        .collect();
    if !good_day.is_empty() && same_set(&union_of(good_day.iter().copied()), days) {
        let kept = shorten_atoms(&good_day, days);
        let rule = DayRule {
            combine: DayCombine::DomOnly,
            dom: dom_items(&kept),
            dow: Vec::new(),
        };
        return render_line(to, to_rt, rule, month_set, time_set, Vec::new());
    }
    Err(no_quartz_line(
        days,
        time_set,
        from,
        &week_atoms,
        &day_atoms,
        &plain_week,
    ))
}

fn no_quartz_line(
    days: &DaySet,
    time_set: &crate::occur::TimeSet,
    from: i64,
    week_atoms: &[NamedAtom],
    day_atoms: &[NamedAtom],
    plain_week: &[&NamedAtom],
) -> NoLine {
    let week_covered = union_of(plain_week.iter().copied());
    let week_day = first_firing_day(&days.and_not(&week_covered), time_set, from).unwrap_or(0);
    let week_blocked = blocked_hitting(week_atoms, week_day, days, from);
    let good_day: Vec<&NamedAtom> = day_atoms
        .iter()
        .filter(|atom| atom_is_good(atom, days))
        .collect();
    let day_covered = union_of(good_day);
    let day = first_firing_day(&days.and_not(&day_covered), time_set, from).unwrap_or(0);
    let day_blocked = blocked_hitting(day_atoms, day, days, from);
    NoLine::Days {
        parts: vec![
            NoLinePart {
                form: "quartz-weekday",
                runs_on: week_day,
                blocked: week_blocked,
            },
            NoLinePart {
                form: "quartz-day",
                runs_on: day,
                blocked: day_blocked,
            },
        ],
    }
}

fn time_points(times: &SodSet) -> Vec<u32> {
    let mut points = Vec::new();
    let mut cursor = 0u32;
    while cursor < 86_400 {
        let Some(found) = times.first_at_or_after(cursor) else {
            break;
        };
        points.push(found);
        match found.checked_add(1) {
            Some(next) => cursor = next,
            None => break,
        }
    }
    points
}

fn time_projections(points: &[u32]) -> (Bits60, Bits60, Bits60) {
    let mut hours = Bits60::empty();
    let mut minutes = Bits60::empty();
    let mut seconds = Bits60::empty();
    for &sod in points {
        let (hour, minute, second) = sod_parts(sod);
        let _ = hours.insert(hour);
        let _ = minutes.insert(minute);
        let _ = seconds.insert(second);
    }
    (hours, minutes, seconds)
}

fn time_present(points: &[u32], hour: u8, minute: u8, second: u8) -> bool {
    let Some(sod) = sod_of(hour, minute, second) else {
        return false;
    };
    points.binary_search(&sod).is_ok()
}

fn hour_slices(points: &[u32], hour: u8) -> (Bits60, Bits60) {
    let mut minutes = Bits60::empty();
    let mut seconds = Bits60::empty();
    for &sod in points {
        let (h, minute, second) = sod_parts(sod);
        if h == hour {
            let _ = minutes.insert(minute);
            let _ = seconds.insert(second);
        }
    }
    (minutes, seconds)
}

fn missing_in_hour(
    points: &[u32],
    hour: u8,
    minutes: Bits60,
    seconds: Bits60,
) -> Option<(u32, u32, u32)> {
    for minute in minutes.iter() {
        for second in seconds.iter() {
            if time_present(points, hour, minute, second) {
                continue;
            }
            let first = points.iter().copied().find(|sod| {
                let (h, m, _) = sod_parts(*sod);
                h == hour && m == minute
            });
            let second_point = points.iter().copied().find(|sod| {
                let (h, _, s) = sod_parts(*sod);
                h == hour && s == second
            });
            if let (Some(a), Some(b)) = (first, second_point) {
                return Some((a, b, sod_of(hour, minute, second).unwrap_or(0)));
            }
        }
    }
    None
}

fn missing_across_hours(
    points: &[u32],
    hours: Bits60,
    minutes: Bits60,
    seconds: Bits60,
) -> Option<(u32, u32, u32)> {
    for hour in hours.iter() {
        for minute in minutes.iter() {
            for second in seconds.iter() {
                if time_present(points, hour, minute, second) {
                    continue;
                }
                let a = points
                    .iter()
                    .copied()
                    .find(|sod| sod_parts(*sod).0 == hour)?;
                let minute_b = points
                    .iter()
                    .copied()
                    .find(|sod| sod_parts(*sod).1 == minute)?;
                let second_b = points
                    .iter()
                    .copied()
                    .find(|sod| sod_parts(*sod).2 == second)?;
                let (_, a_minute, a_second) = sod_parts(a);
                let hour_minutes = points.iter().any(|sod| {
                    let (h, m, _) = sod_parts(*sod);
                    h == hour && m == minute
                });
                let hour_seconds = points.iter().any(|sod| {
                    let (h, _, s) = sod_parts(*sod);
                    h == hour && s == second
                });
                if !hour_minutes && let Some(missing) = sod_of(hour, minute, a_second) {
                    return Some((a, minute_b, missing));
                }
                if hour_minutes
                    && !hour_seconds
                    && let Some(missing) = sod_of(hour, a_minute, second)
                {
                    return Some((a, second_b, missing));
                }
            }
        }
    }
    None
}

fn missing_corner(times: &SodSet) -> (u32, u32, u32) {
    let points = time_points(times);
    let (hours, minutes, seconds) = time_projections(&points);
    for hour in hours.iter() {
        let (hour_minutes, hour_seconds) = hour_slices(&points, hour);
        if let Some(found) = missing_in_hour(&points, hour, hour_minutes, hour_seconds) {
            return found;
        }
    }
    missing_across_hours(&points, hours, minutes, seconds).unwrap_or((0, 0, 0))
}

fn sod_parts(sod: u32) -> (u8, u8, u8) {
    let hour = sod.checked_div(3600).unwrap_or(0);
    let minute = sod
        .checked_div(60)
        .and_then(|value| value.checked_rem(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    (
        u8::try_from(hour).unwrap_or(0),
        u8::try_from(minute).unwrap_or(0),
        u8::try_from(second).unwrap_or(0),
    )
}

fn sod_of(hour: u8, minute: u8, second: u8) -> Option<u32> {
    u32::from(hour)
        .checked_mul(3600)?
        .checked_add(u32::from(minute).checked_mul(60)?)?
        .checked_add(u32::from(second))
}

fn time_triangle(days: &DaySet, times: &SodSet, from: i64) -> Option<(i64, i64, i64)> {
    let (a_sod, b_sod, missing_sod) = missing_corner(times);
    let mut day = first_day_with_any_time(days, times, from)?;
    let from_day = from.div_euclid(86_400);
    let from_sod = u32::try_from(from.rem_euclid(86_400)).unwrap_or(0);
    if day == from_day && (a_sod < from_sod || b_sod < from_sod) {
        day = first_day_at_or_after(days, day.checked_add(1)?)?;
    }
    let base = day.checked_mul(86_400)?;
    Some((
        base.checked_add(i64::from(a_sod))?,
        base.checked_add(i64::from(b_sod))?,
        base.checked_add(i64::from(missing_sod))?,
    ))
}

/// Two firing instants and the missing corner of a non-product time set.
pub(crate) fn time_rectangle(days: &DaySet, times: &SodSet, from: i64) -> Option<(i64, i64, i64)> {
    time_triangle(days, times, from)
}

/// Find one target line for `days` and `times`, or prove that none exists.
pub(crate) fn find_line(
    days: &DaySet,
    times: &SodSet,
    to: Dialect,
    to_rt: Runtime,
    from: i64,
) -> Result<Line, NoLine> {
    let Some(time_set) = times.as_product() else {
        let (a, b, missing) = time_triangle(days, times, from).unwrap_or((0, 0, 0));
        return Err(NoLine::Times { a, b, missing });
    };
    if days.is_empty() {
        return Err(NoLine::Days { parts: Vec::new() });
    }
    let month_set = months_with_days(days);
    if same_set(days, &every_day(month_set)) {
        let rule = DayRule {
            combine: DayCombine::And,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Days(Bits7::full())],
        };
        return render_line(to, to_rt, rule, month_set, &time_set, Vec::new());
    }
    if to == Dialect::Quartz {
        find_quartz_line(days, &time_set, month_set, to, to_rt, from)
    } else {
        let atoms = union_atoms(month_set);
        find_union_line(days, &time_set, month_set, to, to_rt, from, &atoms)
    }
}
