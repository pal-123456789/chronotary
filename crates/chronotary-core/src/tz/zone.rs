//! Zone specifications shared by the IR and the decider.

/// A time zone supplied by a schedule or a caller.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ZoneSpec {
    /// UTC.
    Utc,
    /// A fixed offset from UTC in seconds.
    Fixed {
        /// Offset east of UTC in seconds.
        offset_seconds: i32,
    },
    /// An IANA zone name, canonicalized on lookup.
    Iana(String),
}
