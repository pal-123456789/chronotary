//! Evidence classes and their exact rendered strings.

use jiff::Timestamp;

use crate::cal::{civil_from_days, floor_div};

/// Seconds in one UTC day.
const DAY_SECONDS: i64 = 86_400;

/// Why a decision is exact, checked or undecided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Evidence {
    /// A 400-year period proof over UTC or fixed offsets.
    ExactPeriodProof {
        /// The tzdata release the proof names.
        tzdata: &'static str,
        /// The domain start.
        from: Timestamp,
    },
    /// A finite year span.
    ExactFiniteSpan {
        /// First year of the span.
        first_year: u16,
        /// Last year of the span.
        last_year: u16,
        /// The tzdata release the proof names.
        tzdata: &'static str,
    },
    /// A bounded fallback check.
    Checked {
        /// Inclusive window start.
        window_start: Timestamp,
        /// Exclusive window end.
        window_end: Timestamp,
        /// The tzdata release the check names.
        tzdata: &'static str,
    },
    /// The answer depends on a runtime policy cell that no source cites.
    RuntimeDependent {
        /// Why the answer is undecided.
        reason: String,
        /// The policy row that leaves the cell open.
        policy_row: Option<&'static str>,
    },
}

impl Evidence {
    /// The stable JSON `kind` string.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ExactPeriodProof { .. } => "exact-period-proof",
            Self::ExactFiniteSpan { .. } => "exact-finite-span",
            Self::Checked { .. } => "checked",
            Self::RuntimeDependent { .. } => "runtime-dependent",
        }
    }

    /// The exact rendered string used in text output and tests.
    pub fn text(&self) -> String {
        match self {
            Self::ExactPeriodProof { tzdata, from } => format!(
                "exact (period proof; tzdata {tzdata}; from {})",
                format_evidence_from(*from)
            ),
            Self::ExactFiniteSpan {
                first_year,
                last_year,
                tzdata,
            } => format!("exact (finite span {first_year}-{last_year}; tzdata {tzdata})"),
            Self::Checked {
                window_start,
                window_end,
                tzdata,
            } => format!(
                "checked ({}..{}; tzdata {tzdata})",
                format_date(*window_start),
                format_date(*window_end)
            ),
            Self::RuntimeDependent { reason, policy_row } => match policy_row {
                Some(row) => format!("runtime-dependent ({reason}; row {row})"),
                None => format!("runtime-dependent ({reason})"),
            },
        }
    }
}

/// Render a timestamp the way evidence names its domain start (`2026-12-18T18:00Z`).
pub(crate) fn format_evidence_from(ts: Timestamp) -> String {
    let seconds = ts.as_second();
    let day = floor_div(seconds, DAY_SECONDS);
    let sod = seconds.saturating_sub(day.saturating_mul(DAY_SECONDS));
    let (year, month, day_of_month) = civil_from_days(day);
    let hour = sod.checked_div(3_600).unwrap_or(0);
    let minute = sod
        .checked_rem(3_600)
        .and_then(|rest| rest.checked_div(60))
        .unwrap_or(0);
    let second = sod.checked_rem(60).unwrap_or(0);
    let nanos = ts.subsec_nanosecond();
    let base = format!("{year:04}-{month:02}-{day_of_month:02}T{hour:02}:{minute:02}");
    if second == 0 && nanos == 0 {
        format!("{base}Z")
    } else if nanos == 0 {
        format!("{base}:{second:02}Z")
    } else {
        let fraction = format!("{nanos:09}");
        format!("{base}:{second:02}.{}Z", fraction.trim_end_matches('0'))
    }
}

/// Render the UTC date of a timestamp as `YYYY-MM-DD`.
pub(crate) fn format_date(ts: Timestamp) -> String {
    let day = floor_div(ts.as_second(), DAY_SECONDS);
    let (year, month, day_of_month) = civil_from_days(day);
    format!("{year:04}-{month:02}-{day_of_month:02}")
}

// Test ids covered here: T-10-044.
#[cfg(test)]
mod tests {
    use super::*;

    fn instant(text: &str) -> Timestamp {
        text.parse::<Timestamp>().expect("test instant")
    }

    #[test]
    fn evidence_period_proof_renders_the_contract_string() {
        let evidence = Evidence::ExactPeriodProof {
            tzdata: "2026f",
            from: instant("2026-12-18T18:00:00Z"),
        };
        assert_eq!(
            evidence.text(),
            "exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)"
        );
        assert_eq!(evidence.kind(), "exact-period-proof");
    }

    #[test]
    fn evidence_period_proof_keeps_nonzero_seconds_and_fractions() {
        assert!(
            Evidence::ExactPeriodProof {
                tzdata: "2026f",
                from: instant("2026-12-18T18:00:30Z"),
            }
            .text()
            .ends_with("from 2026-12-18T18:00:30Z)")
        );
        assert!(
            Evidence::ExactPeriodProof {
                tzdata: "2026f",
                from: instant("2026-12-18T18:00:00.5Z"),
            }
            .text()
            .ends_with("from 2026-12-18T18:00:00.5Z)")
        );
    }

    #[test]
    fn evidence_finite_span_and_checked_render_their_contract_strings() {
        let span = Evidence::ExactFiniteSpan {
            first_year: 1970,
            last_year: 2199,
            tzdata: "2026f",
        };
        assert_eq!(span.text(), "exact (finite span 1970-2199; tzdata 2026f)");
        assert_eq!(span.kind(), "exact-finite-span");
        let checked = Evidence::Checked {
            window_start: instant("1970-01-01T00:00:00Z"),
            window_end: instant("2100-01-01T00:00:00Z"),
            tzdata: "2026f",
        };
        assert_eq!(
            checked.text(),
            "checked (1970-01-01..2100-01-01; tzdata 2026f)"
        );
        assert_eq!(checked.kind(), "checked");
    }

    #[test]
    fn evidence_runtime_dependent_names_the_row_when_known() {
        let with_row = Evidence::RuntimeDependent {
            reason: "fold cell is uncited".to_string(),
            policy_row: Some("gha-tz"),
        };
        assert_eq!(
            with_row.text(),
            "runtime-dependent (fold cell is uncited; row gha-tz)"
        );
        assert_eq!(with_row.kind(), "runtime-dependent");
        let without_row = Evidence::RuntimeDependent {
            reason: "fold cell is uncited".to_string(),
            policy_row: None,
        };
        assert_eq!(
            without_row.text(),
            "runtime-dependent (fold cell is uncited)"
        );
    }
}
