//! The canonical key for the shared IR.

use super::bits::{Bits7, Bits12, Bits31};
use super::day::{DayCombine, DayRule, DomItem, DowItem, NearestWeekdayBase};
use super::origin::DstClass;
use super::{Schedule, Trigger, YearSpec};

/// A compact byte key equal for schedules with the same firing set for one runtime and zone.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CanonicalKey(Vec<u8>);

impl CanonicalKey {
    /// The key bytes.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

impl AsRef<[u8]> for CanonicalKey {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

fn combine_byte(combine: DayCombine) -> u8 {
    match combine {
        DayCombine::Or => 0,
        DayCombine::And => 1,
        DayCombine::DomOnly => 2,
        DayCombine::DowOnly => 3,
    }
}

fn dst_byte(class: DstClass) -> u8 {
    match class {
        DstClass::Fixed => 0,
        DstClass::Wildcard => 1,
    }
}

fn encode_dom(item: DomItem) -> Vec<u8> {
    match item {
        DomItem::Days(bits) => {
            let mut bytes = vec![0];
            bytes.extend(bits.bits().to_le_bytes());
            bytes
        }
        DomItem::Last { offset } => vec![1, offset],
        DomItem::NearestWeekday(NearestWeekdayBase::Day(day)) => vec![2, day],
        DomItem::NearestWeekday(NearestWeekdayBase::LastMinus(offset)) => vec![3, offset],
        DomItem::NearestWeekday(NearestWeekdayBase::DayNoGuard(day)) => vec![4, day],
    }
}

fn encode_dow(item: DowItem) -> Vec<u8> {
    match item {
        DowItem::Days(bits) => vec![0, bits.bits()],
        DowItem::Last(day) => vec![4, day.number()],
        DowItem::Nth(day, n) => vec![5, day.number(), n],
    }
}

fn normalise_dom(items: &[DomItem]) -> Vec<DomItem> {
    let mut merged = Bits31::empty();
    let mut has_days = false;
    let mut other = Vec::new();
    for item in items {
        match item {
            DomItem::Days(bits) => {
                merged = merged.union(*bits);
                has_days = true;
            }
            other_item => other.push(*other_item),
        }
    }
    if has_days {
        other.push(DomItem::Days(merged));
    }
    other
}

fn normalise_dow(items: &[DowItem]) -> Vec<DowItem> {
    let mut merged = Bits7::empty();
    let mut has_days = false;
    let mut other = Vec::new();
    for item in items {
        match item {
            DowItem::Days(bits) => {
                merged = merged.union(*bits);
                has_days = true;
            }
            other_item => other.push(*other_item),
        }
    }
    if has_days {
        other.push(DowItem::Days(merged));
    }
    other
}

fn encoded_dom(items: &[DomItem]) -> Vec<Vec<u8>> {
    let mut encoded: Vec<Vec<u8>> = normalise_dom(items).into_iter().map(encode_dom).collect();
    encoded.sort();
    encoded
}

fn encoded_dow(items: &[DowItem]) -> Vec<Vec<u8>> {
    let mut encoded: Vec<Vec<u8>> = normalise_dow(items).into_iter().map(encode_dow).collect();
    encoded.sort();
    encoded
}

fn push_count(out: &mut Vec<u8>, count: usize) {
    out.extend(u16::try_from(count).unwrap_or(u16::MAX).to_le_bytes());
}

/// A canonical byte key for one day rule restricted to a month set.
///
/// It reuses the IR canonical encoding of the day fields, so item order and split `Days` items
/// normalise away and equal keys mean equal `DaySet`s. Years are not part of a cycle `DaySet`;
/// year-restricted schedules use finite spans instead.
pub(crate) fn day_key(rule: &DayRule, months: Bits12) -> CanonicalKey {
    let mut out = vec![0x02];
    out.extend(months.bits().to_le_bytes());
    out.push(combine_byte(rule.combine));
    let dom = encoded_dom(&rule.dom);
    push_count(&mut out, dom.len());
    for item in dom {
        out.extend(item);
    }
    let dow = encoded_dow(&rule.dow);
    push_count(&mut out, dow.len());
    for item in dow {
        out.extend(item);
    }
    CanonicalKey(out)
}

impl Schedule {
    /// Encode this schedule into its canonical key.
    pub fn canonical(&self) -> CanonicalKey {
        let mut out = vec![0x01];
        match &self.trigger {
            Trigger::Calendar(calendar) => {
                out.push(0);
                out.extend(calendar.seconds.bits().to_le_bytes());
                out.extend(calendar.minutes.bits().to_le_bytes());
                out.extend(calendar.hours.bits().to_le_bytes());
                out.extend(calendar.months.bits().to_le_bytes());
                out.push(combine_byte(calendar.day.combine));
                out.push(dst_byte(self.flags.dst_class()));
                let dom = encoded_dom(&calendar.day.dom);
                push_count(&mut out, dom.len());
                for item in dom {
                    out.extend(item);
                }
                let dow = encoded_dow(&calendar.day.dow);
                push_count(&mut out, dow.len());
                for item in dow {
                    out.extend(item);
                }
                match &calendar.years {
                    YearSpec::Any => out.extend(0xFFFFu16.to_le_bytes()),
                    YearSpec::Set(years) => {
                        push_count(&mut out, years.len());
                        for year in years {
                            out.extend(year.to_le_bytes());
                        }
                    }
                }
            }
            Trigger::Reboot => out.push(1),
            Trigger::Anchored { period_seconds } => {
                out.push(2);
                out.extend(period_seconds.to_le_bytes());
            }
            Trigger::Once { .. } => out.push(3),
        }
        CanonicalKey(out)
    }
}

// Test ids covered here: T-02-015 T-02-016 T-02-032 T-02-036 T-02-041 T-02-043.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::{Dialect, Runtime};
    use crate::ir::bits::{Bits12, Bits24, Bits60};
    use crate::ir::day::DayRule;
    use crate::ir::origin::{FieldOrigin, SyntaxFlags};
    use crate::ir::{CalendarSpec, Trigger};
    use crate::span::Span;
    use proptest::prelude::*;

    fn field(star: bool) -> FieldOrigin {
        FieldOrigin {
            first_char_star: star,
            is_exact_star_or_q: star,
            had_step_gt1: false,
            robfig_star_bit: star,
            text: Span { start: 0, end: 1 },
        }
    }

    fn flags(min_star: bool, hour_star: bool) -> SyntaxFlags {
        SyntaxFlags {
            sec: field(false),
            min: field(min_star),
            hour: field(hour_star),
            dom: field(false),
            month: field(false),
            dow: field(false),
            macro_name: None,
            tz_prefix: false,
            notes: Vec::new(),
        }
    }

    fn bits60(values: &[u8]) -> Bits60 {
        let mut bits = Bits60::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits24(values: &[u8]) -> Bits24 {
        let mut bits = Bits24::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits31(values: &[u8]) -> Bits31 {
        let mut bits = Bits31::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn bits7(values: &[u8]) -> Bits7 {
        let mut bits = Bits7::empty();
        for value in values {
            bits.insert(*value).expect("value fits");
        }
        bits
    }

    fn schedule(
        seconds: Bits60,
        minutes: Bits60,
        hours: Bits24,
        day: DayRule,
        min_star: bool,
        hour_star: bool,
    ) -> Schedule {
        Schedule {
            dialect: Dialect::Vixie,
            runtime: Runtime::Cronie,
            trigger: Trigger::Calendar(CalendarSpec {
                seconds,
                minutes,
                hours,
                day,
                months: Bits12::full(),
                years: YearSpec::Any,
                nondeterministic: false,
            }),
            flags: flags(min_star, hour_star),
            zone: None,
            source: String::new(),
            warnings: Vec::new(),
        }
    }

    fn full_day() -> DayRule {
        DayRule {
            combine: DayCombine::And,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Days(Bits7::full())],
        }
    }

    #[test]
    fn t_02_015_ranges_and_names_have_the_same_key() {
        let mut left = schedule(
            bits60(&[0]),
            bits60(&[0]),
            bits24(&[9]),
            DayRule {
                combine: DayCombine::And,
                dom: vec![DomItem::Days(Bits31::full())],
                dow: vec![DowItem::Days(bits7(&[1, 2, 3, 4, 5]))],
            },
            false,
            false,
        );
        let mut right = left.clone();
        right.source = "0 9 * * MON-FRI".to_string();
        assert_eq!(left.canonical(), right.canonical());
        left.source = "0 9 * * 1-5".to_string();
    }

    #[test]
    fn t_02_016_new_pair_is_different() {
        let left = schedule(
            bits60(&[0]),
            bits60(&[0]),
            Bits24::full(),
            DayRule {
                combine: DayCombine::And,
                dom: vec![DomItem::Days(Bits31::full())],
                dow: vec![DowItem::Days(Bits7::full())],
            },
            false,
            true,
        );
        let right = schedule(
            bits60(&[0]),
            bits60(&[0]),
            Bits24::full(),
            DayRule {
                combine: DayCombine::And,
                dom: vec![DomItem::Days(Bits31::full())],
                dow: vec![DowItem::Days(Bits7::full())],
            },
            false,
            false,
        );
        assert_ne!(left.canonical(), right.canonical());
    }

    #[test]
    fn t_02_036_range_and_list_have_the_same_key() {
        let day_a = DayRule {
            combine: DayCombine::And,
            dom: vec![DomItem::Days(Bits31::full())],
            dow: vec![DowItem::Days(bits7(&[1, 2, 3, 4, 5]))],
        };
        let day_b = day_a.clone();
        let a = schedule(
            bits60(&[0]),
            bits60(&[0]),
            bits24(&[0]),
            day_a,
            false,
            false,
        );
        let b = schedule(
            bits60(&[0]),
            bits60(&[0]),
            bits24(&[0]),
            day_b,
            false,
            false,
        );
        assert_eq!(a.canonical(), b.canonical());
    }

    #[test]
    fn t_02_041_five_star_key_is_thirty_nine_bytes() {
        let schedule = schedule(
            bits60(&[0]),
            Bits60::full(),
            Bits24::full(),
            full_day(),
            true,
            true,
        );
        assert_eq!(schedule.canonical().as_bytes().len(), 39);
    }

    #[test]
    fn t_02_043_old_pair_is_equal() {
        let left = schedule(
            bits60(&[0]),
            Bits60::full(),
            Bits24::full(),
            full_day(),
            true,
            true,
        );
        let right = schedule(
            bits60(&[0]),
            Bits60::full(),
            Bits24::full(),
            full_day(),
            false,
            true,
        );
        assert_eq!(left.canonical(), right.canonical());
    }

    proptest! {
        #[test]
        fn t_02_032_item_order_does_not_change_the_key(
            dom in prop::collection::vec(1u8..=31, 0..8),
            dow in prop::collection::vec(1u8..=7, 0..8),
        ) {
            let dom_split = dom.len() / 2;
            let dow_split = dow.len() / 2;
            let dom_a = vec![
                DomItem::Days(bits31(&dom[..dom_split])),
                DomItem::Days(bits31(&dom[dom_split..])),
            ];
            let dow_a = vec![
                DowItem::Days(bits7(&dow[..dow_split])),
                DowItem::Days(bits7(&dow[dow_split..])),
            ];
            let mut dom_b = dom_a.clone();
            dom_b.reverse();
            let mut dow_b = dow_a.clone();
            dow_b.reverse();
            let day_a = DayRule {
                combine: DayCombine::Or,
                dom: dom_a,
                dow: dow_a,
            };
            let day_b = DayRule {
                combine: DayCombine::Or,
                dom: dom_b,
                dow: dow_b,
            };
            let a = schedule(
                bits60(&[0]),
                bits60(&[0]),
                bits24(&[0]),
                day_a,
                false,
                false,
            );
            let b = schedule(
                bits60(&[0]),
                bits60(&[0]),
                bits24(&[0]),
                day_b,
                false,
                false,
            );
            prop_assert_eq!(a.canonical(), b.canonical());
        }
    }
}
