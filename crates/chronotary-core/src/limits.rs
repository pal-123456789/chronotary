//! Input and search limits.

/// Hard cap for an expression in bytes.
pub const HARD_MAX_EXPR_BYTES: usize = 4096;
/// Hard cap for list items in one field.
pub const HARD_MAX_ITEMS: usize = 256;
/// Hard cap for digits in one number.
pub const HARD_MAX_DIGITS: u8 = 10;
/// Hard cap for `--count`.
pub const HARD_MAX_COUNT: u64 = 100_000;
/// Hard cap for a library window in years; the CLI lowers it to 100.
pub const HARD_MAX_WINDOW_YEARS: u32 = 400;
/// Hard cap for printed list instants.
pub const HARD_MAX_LIST_INSTANTS: u64 = 100_000;

/// Effective limits for one parse or query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum expression length in bytes.
    pub max_expr_bytes: usize,
    /// Maximum list items per field.
    pub max_items: usize,
    /// Maximum digits per number.
    pub max_digits: u8,
    /// Maximum `--count` value.
    pub max_count: u64,
    /// Maximum window in years.
    pub max_window_years: u32,
    /// Maximum printed list instants.
    pub max_list_instants: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_expr_bytes: HARD_MAX_EXPR_BYTES,
            max_items: HARD_MAX_ITEMS,
            max_digits: HARD_MAX_DIGITS,
            max_count: 1_000,
            max_window_years: HARD_MAX_WINDOW_YEARS,
            max_list_instants: HARD_MAX_LIST_INSTANTS,
        }
    }
}
