//! Masked bitset newtypes for the shared IR.
//!
//! The macro is one of the two named declarative macros MOD-00 §10 allows.

#![expect(
    unused_comparisons,
    dead_code,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects,
    reason = "INVARIANT: v <= hi < width; unused bitset helpers are consumed by the parsers in P-005"
)]

use crate::error::CoreError;

macro_rules! bits_type {
    ($name:ident, $repr:ty, $lo:expr, $hi:expr) => {
        /// A masked bitset of field values.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        pub struct $name($repr);

        impl $name {
            const MASK: $repr = {
                let mut mask: $repr = 0;
                let mut value = $lo;
                while value <= $hi {
                    mask |= 1 << value;
                    value += 1;
                }
                mask
            };

            /// An empty set.
            pub const fn empty() -> Self {
                Self(0)
            }

            /// Every valid value.
            pub const fn full() -> Self {
                Self(Self::MASK)
            }

            /// A set built from the masked bits of `raw`.
            ///
            /// WHY: the Kani harnesses quantify over every masked word (I-02) without
            /// joining up to 60 `insert` calls; this item exists only under `cfg(kani)`.
            #[cfg(kani)]
            pub(crate) const fn from_word(raw: $repr) -> Self {
                Self(raw & Self::MASK)
            }

            /// The raw representation for canonical-key encoding.
            pub(crate) const fn bits(self) -> $repr {
                self.0
            }

            /// The union of two sets.
            pub(crate) fn union(self, other: Self) -> Self {
                Self(self.0 | other.0)
            }

            /// Insert one value, rejecting values outside this field's range.
            pub(crate) fn insert(&mut self, value: u8) -> Result<(), CoreError> {
                if (value as u32) < $lo || (value as u32) > $hi {
                    return Err(CoreError::Range {
                        v: value.into(),
                        lo: $lo,
                        hi: $hi,
                    });
                }
                self.0 |= 1 << value;
                Ok(())
            }

            /// Whether the set contains `value`.
            pub const fn contains(self, value: u8) -> bool {
                (value as u32) <= $hi && (self.0 >> value) & 1 == 1
            }

            /// The smallest value at or after `value`.
            pub fn next_at_or_after(self, value: u8) -> Option<u8> {
                if (value as u32) > $hi {
                    return None;
                }
                let x = self.0 & (Self::MASK & !((1 << value) - 1));
                if x == 0 {
                    None
                } else {
                    Some(x.trailing_zeros() as u8)
                }
            }

            /// The largest value at or before `value`.
            pub fn prev_at_or_before(self, value: u8) -> Option<u8> {
                if (value as u32) < $lo {
                    return None;
                }
                let x = if (value as u32) >= <$repr>::BITS - 1 {
                    self.0 & Self::MASK
                } else {
                    self.0 & Self::MASK & ((1 << (value + 1)) - 1)
                };
                if x == 0 {
                    None
                } else {
                    Some((<$repr>::BITS - 1 - x.leading_zeros()) as u8)
                }
            }

            /// The number of values in the set.
            pub const fn count(self) -> u32 {
                self.0.count_ones()
            }

            /// Whether the set is empty.
            pub const fn is_empty(self) -> bool {
                self.0 == 0
            }

            /// Every value in ascending order.
            pub fn iter(self) -> impl Iterator<Item = u8> {
                (0u8..=255).filter(move |value| self.contains(*value))
            }
        }
    };
}

bits_type!(Bits60, u64, 0, 59);
bits_type!(Bits24, u32, 0, 23);
bits_type!(Bits31, u32, 1, 31);
bits_type!(Bits12, u16, 1, 12);
bits_type!(Bits7, u8, 1, 7);

// Test ids covered here: T-02-001 T-02-002 T-02-003 T-02-004 T-02-005 T-02-031 T-02-034.
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn t_02_001_full_masks_have_the_valid_count() {
        assert_eq!(Bits60::full().count(), 60);
        assert_eq!(Bits24::full().count(), 24);
        assert_eq!(Bits31::full().count(), 31);
        assert_eq!(Bits12::full().count(), 12);
        assert_eq!(Bits7::full().count(), 7);
    }

    #[test]
    fn t_02_002_insert_rejects_out_of_range_values() {
        let mut bits = Bits60::empty();
        assert!(bits.insert(5).is_ok());
        assert!(bits.contains(5));
        assert!(bits.insert(60).is_err());
        let mut dom = Bits31::empty();
        assert!(dom.insert(0).is_err());
        let mut dow = Bits7::empty();
        assert!(dow.insert(0).is_err());
    }

    #[test]
    fn t_02_003_next_and_previous_are_inclusive() {
        let mut bits = Bits31::empty();
        for value in [5, 10, 31] {
            bits.insert(value).expect("value fits");
        }
        assert_eq!(bits.next_at_or_after(0), Some(5));
        assert_eq!(bits.next_at_or_after(5), Some(5));
        assert_eq!(bits.next_at_or_after(6), Some(10));
        assert_eq!(bits.prev_at_or_before(31), Some(31));
        assert_eq!(bits.prev_at_or_before(9), Some(5));
        assert_eq!(bits.prev_at_or_before(0), None);
        assert_eq!(bits.next_at_or_after(32), None);
    }

    #[test]
    fn t_02_004_count_and_iter_agree() {
        let mut bits = Bits60::empty();
        for value in [1, 3, 59] {
            bits.insert(value).expect("value fits");
        }
        assert_eq!(bits.count(), 3);
        assert_eq!(bits.iter().collect::<Vec<_>>(), vec![1, 3, 59]);
        assert!(Bits60::empty().is_empty());
    }

    #[test]
    fn t_02_005_bit_zero_is_never_set_for_dom_and_dow() {
        assert!(!Bits31::full().contains(0));
        assert!(!Bits7::full().contains(0));
        assert!(Bits31::full().contains(1));
        assert!(Bits7::full().contains(7));
    }

    #[test]
    fn t_02_034_next_from_zero_skips_bit_zero() {
        let mut bits = Bits31::empty();
        bits.insert(5).expect("value fits");
        assert_eq!(bits.next_at_or_after(0), Some(5));
    }

    proptest! {
        #[test]
        fn t_02_031_next_matches_a_linear_scan(
            values in prop::collection::vec(0u8..=59, 0..20),
            start in 0u8..=59,
        ) {
            let mut bits = Bits60::empty();
            for value in &values {
                bits.insert(*value).expect("value fits");
            }
            let expected = values.iter().copied().filter(|value| *value >= start).min();
            prop_assert_eq!(bits.next_at_or_after(start), expected);
        }
    }

    /// OD-04.E8: bit 0 of the day-of-month set is out of range and must stay clear.
    #[test]
    fn t_04_108_kani_edge_bits31_rejects_bit_zero_with_range_error() {
        let mut bits = Bits31::empty();
        match bits.insert(0) {
            Err(CoreError::Range { v, lo, hi }) => assert_eq!((v, lo, hi), (0, 1, 31)),
            other => panic!("expected the range error, got {other:?}"),
        }
        assert!(!bits.contains(0));
        assert_eq!(bits.count(), 0);
    }

    /// OD-04.E9: a set holding only 59 must return 59 at 59 and nothing at 60.
    #[test]
    fn t_04_109_kani_edge_bits60_only_59_scans_to_none_at_60() {
        let mut bits = Bits60::empty();
        bits.insert(59).expect("59 is the last second");
        assert_eq!(bits.next_at_or_after(59), Some(59));
        assert_eq!(bits.next_at_or_after(60), None);
    }

    /// OD-04.E10: the weekday set uses bits 1 through 7, so its full count is seven.
    #[test]
    fn t_04_110_kani_edge_bits7_full_counts_seven_weekdays() {
        assert_eq!(Bits7::full().count(), 7);
        assert!(!Bits7::full().contains(0));
    }
}
