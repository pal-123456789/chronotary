//! Year restrictions for Quartz/AWS-style schedules.

use crate::error::CoreError;

/// The allowed years of a schedule.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum YearSpec {
    /// No year restriction.
    Any,
    /// Sorted, deduplicated years in `1970..=2199`.
    Set(Vec<u16>),
}

impl YearSpec {
    /// Build a validated, sorted and deduplicated year set.
    pub(crate) fn new_set(values: impl IntoIterator<Item = u16>) -> Result<Self, CoreError> {
        let mut values: Vec<u16> = values.into_iter().collect();
        values.sort_unstable();
        values.dedup();
        for value in &values {
            if !(1970..=2199).contains(value) {
                return Err(CoreError::Range {
                    v: (*value).into(),
                    lo: 1970,
                    hi: 2199,
                });
            }
        }
        Ok(Self::Set(values))
    }

    /// The inclusive span of allowed years, or `None` for `Any`/empty.
    pub fn span(&self) -> Option<(u16, u16)> {
        match self {
            Self::Any => None,
            Self::Set(values) => values
                .first()
                .zip(values.last())
                .map(|(first, last)| (*first, *last)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// OD-06 coverage sweep: year sets sort, deduplicate, validate and report their span.
    #[test]
    fn t_06_014_year_sets_validate_and_span_the_ends() {
        let set = YearSpec::new_set([2027, 2026, 2027]).expect("valid years");
        assert_eq!(set, YearSpec::Set(vec![2026, 2027]));
        assert_eq!(set.span(), Some((2026, 2027)));
        assert_eq!(YearSpec::Any.span(), None);
        assert_eq!(YearSpec::Set(Vec::new()).span(), None);
        assert!(YearSpec::new_set([1969]).is_err());
        assert!(YearSpec::new_set([2200]).is_err());
    }
}
