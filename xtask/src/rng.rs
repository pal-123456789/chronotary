//! Deterministic `SplitMix64` for seeded oracle query generation.

/// `SplitMix64` state; `seed = 20261218` has a pinned first-three-output vector.
pub(crate) struct SplitMix64(u64);

impl SplitMix64 {
    /// Create a generator at `seed`.
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Advance and return one 64-bit output.
    pub(crate) fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Return a value in `0..n`; the caller guarantees `n > 0`.
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        debug_assert!(n > 0);
        self.next_u64() % n
    }
}

#[cfg(test)]
mod tests {
    use super::SplitMix64;

    #[test]
    fn splitmix64_first_three_outputs_match_the_pinned_vector() {
        let mut generator = SplitMix64::new(2026_1218);
        assert_eq!(generator.next_u64(), 0xF43C_31EE_46C2_9A99);
        assert_eq!(generator.next_u64(), 0x42E3_5223_EF35_FFEC);
        assert_eq!(generator.next_u64(), 0x1645_4B80_1061_BD47);
    }
}
