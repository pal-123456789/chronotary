//! Right-to-left byte splicing for `lint --fix` (OD-01).
//!
//! Edits are sorted by span and applied from the end, so an edit never moves
//! the offsets of an earlier one. Every byte outside the edited ranges is kept.

use chronotary_scan::RawSpan;

/// Why a splice could not be applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SpliceError {
    /// An edit range is reversed, outside the buffer or not on UTF-8 boundaries.
    BadRange {
        /// The rejected edit's start offset.
        start: usize,
        /// The rejected edit's end offset.
        end: usize,
    },
    /// Two edits overlap.
    Overlap {
        /// The first edit's end offset.
        first_end: usize,
        /// The second edit's start offset.
        second_start: usize,
    },
}

impl std::fmt::Display for SpliceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BadRange { start, end } => {
                write!(formatter, "splice range {start}..{end} is not valid")
            }
            Self::Overlap {
                first_end,
                second_start,
            } => write!(
                formatter,
                "splice ranges overlap: {first_end} > {second_start}"
            ),
        }
    }
}

impl std::error::Error for SpliceError {}

/// Apply all edits to `bytes`, sorted and right to left.
///
/// The order of the input slice does not matter; overlapping ranges, ranges
/// outside the buffer and ranges that cut a UTF-8 character are errors.
pub(crate) fn splice(bytes: &[u8], edits: &[(RawSpan, String)]) -> Result<Vec<u8>, SpliceError> {
    let text = std::str::from_utf8(bytes).ok();
    let mut sorted: Vec<&(RawSpan, String)> = edits.iter().collect();
    sorted.sort_by_key(|(span, _)| (span.start, span.end));
    for (span, _) in &sorted {
        let valid = span.start <= span.end
            && span.end <= bytes.len()
            && text.is_some_and(|text| {
                text.is_char_boundary(span.start) && text.is_char_boundary(span.end)
            });
        if !valid {
            return Err(SpliceError::BadRange {
                start: span.start,
                end: span.end,
            });
        }
    }
    for pair in sorted.windows(2) {
        if let [first, second] = pair
            && first.0.end > second.0.start
        {
            return Err(SpliceError::Overlap {
                first_end: first.0.end,
                second_start: second.0.start,
            });
        }
    }
    let mut output = bytes.to_vec();
    for (span, replacement) in sorted.iter().rev() {
        output.splice(span.start..span.end, replacement.bytes());
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronotary_scan::QuoteStyle;

    fn span(start: usize, end: usize) -> RawSpan {
        RawSpan {
            start,
            end,
            style: QuoteStyle::CrontabFields,
            fields: Vec::new(),
        }
    }

    #[test]
    fn t_01_006_splice_unit_case_keeps_tabs_and_crlf() {
        let bytes = b"0\t0\t*/2\t*\t1\t/b\r\n";
        let result =
            splice(bytes, &[(span(4, 7), "1-31/2".to_string())]).expect("one edit splices");
        assert_eq!(result, b"0\t0\t1-31/2\t*\t1\t/b\r\n");
    }

    #[test]
    fn t_01_006_splice_is_order_independent() {
        let bytes = b"abc def ghi";
        let first = (span(0, 3), "A".to_string());
        let second = (span(8, 11), "I".to_string());
        let plain = splice(bytes, &[first.clone(), second.clone()]).expect("splice");
        let shuffled = splice(bytes, &[second, first]).expect("splice");
        assert_eq!(plain, b"A def I");
        assert_eq!(plain, shuffled);
    }

    #[test]
    fn t_01_006_overlapping_ranges_are_a_splice_error() {
        let bytes = b"abcdef";
        let result = splice(
            bytes,
            &[(span(0, 3), "X".to_string()), (span(2, 5), "Y".to_string())],
        );
        assert!(matches!(result, Err(SpliceError::Overlap { .. })));
    }

    #[test]
    fn t_01_006_out_of_bounds_and_char_boundaries_are_errors() {
        assert!(matches!(
            splice(b"ab", &[(span(0, 3), "x".to_string())]),
            Err(SpliceError::BadRange { .. })
        ));
        let bytes = "\u{e9}".as_bytes();
        assert!(matches!(
            splice(bytes, &[(span(0, 1), "e".to_string())]),
            Err(SpliceError::BadRange { .. })
        ));
    }
}
