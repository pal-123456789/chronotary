//! Byte spans and human/SARIF column mapping.

/// A half-open byte span into the original input.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Span {
    /// Inclusive start byte.
    pub start: u32,
    /// Exclusive end byte.
    pub end: u32,
}

fn snap_down(input: &str, byte: u32) -> usize {
    let mut index = usize::try_from(byte).unwrap_or(usize::MAX);
    index = index.min(input.len());
    while index > 0 && !input.is_char_boundary(index) {
        index = index.saturating_sub(1);
    }
    index
}

/// One-based character column for a byte offset; snaps down to a char boundary.
pub fn char_col(input: &str, byte: u32) -> u32 {
    let index = snap_down(input, byte);
    let chars = input[..index].chars().count();
    u32::try_from(chars).unwrap_or(u32::MAX).saturating_add(1)
}

/// One-based UTF-16 code-unit column for a byte offset (SARIF).
pub fn utf16_col(input: &str, byte: u32) -> u32 {
    let index = snap_down(input, byte);
    let units = input[..index].encode_utf16().count();
    u32::try_from(units).unwrap_or(u32::MAX).saturating_add(1)
}

// Test ids covered here: T-01-062.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_columns_equal_byte_plus_one() {
        let input = "0 * * * *";
        for byte in 0..=input.len() {
            let byte = u32::try_from(byte).unwrap_or(0);
            assert_eq!(char_col(input, byte), byte + 1);
            assert_eq!(utf16_col(input, byte), byte + 1);
        }
    }

    #[test]
    fn non_ascii_columns_snap_to_char_boundary() {
        let input = "a٥b";
        assert_eq!(char_col(input, 2), 2);
        assert_eq!(utf16_col(input, 2), 2);
        assert_eq!(utf16_col(input, 3), 3);
    }

    use proptest::prelude::*;

    proptest! {
        #[test]
        fn columns_are_monotone_and_bounded(
            input in any::<String>(),
            byte in 0usize..=100_000,
            delta in 0usize..=1_000,
        ) {
            let first = u32::try_from(byte).unwrap_or(u32::MAX);
            let second = u32::try_from(byte.saturating_add(delta)).unwrap_or(u32::MAX);
            let len = u32::try_from(input.len()).unwrap_or(u32::MAX);
            let c1 = char_col(&input, first);
            let c2 = char_col(&input, second);
            let u1 = utf16_col(&input, first);
            let u2 = utf16_col(&input, second);
            prop_assert!(c1 >= 1 && u1 >= 1);
            prop_assert!(c1 <= len + 1 && u1 <= len + 1);
            prop_assert!(c1 <= c2 && u1 <= u2);
        }
    }
}
