//! Zone lists for seeded queries and the oracle comparator.

/// Stable 2026f zones for 2024-2030 transition queries.
pub(crate) const STABLE_ZONES: [&str; 16] = [
    "UTC",
    "Etc/GMT-14",
    "Asia/Kolkata",
    "Asia/Kathmandu",
    "America/New_York",
    "Europe/London",
    "Europe/Berlin",
    "Europe/Riga",
    "Europe/Dublin",
    "Australia/Lord_Howe",
    "Australia/Sydney",
    "Pacific/Chatham",
    "America/St_Johns",
    "America/Santiago",
    "Antarctica/Troll",
    "America/Nuuk",
];

/// The one zone added to the DST set for 2011 only.
pub(crate) const APIA_2011: &str = "Pacific/Apia";

/// Zones whose post-2025 data changed; a comparator skips them only when tzdata differs.
pub(crate) const DENY_ZONES: [&str; 15] = [
    "Europe/Chisinau",
    "America/Vancouver",
    "America/Edmonton",
    "America/Inuvik",
    "America/Yellowknife",
    "America/Winnipeg",
    "America/Havana",
    "Africa/Casablanca",
    "Africa/El_Aaiun",
    "Asia/Gaza",
    "Asia/Hebron",
    "America/Bogota",
    "Asia/Tehran",
    "Europe/Dublin",
    "America/Sao_Paulo",
];
