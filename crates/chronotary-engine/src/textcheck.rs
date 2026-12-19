//! Cross-check of core's parsed schedule against the clean-room text parser.
//!
//! The bridge copies core's IR into the oracle's model. The text parser reads
//! the original string again; agreement means the oracle evaluates the user's text.

use chronotary_core::Schedule;
use chronotary_oracle::text::{ODialect, parse_text};
use chronotary_oracle::{OCombine, ODom, ODow, OracleError, OracleSchedule};

use crate::bridge::to_oracle;

/// Result of comparing the bridge's oracle schedule with the text parser's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrossParse {
    /// Both reads agree field by field.
    Agree,
    /// The text parser does not model this input; the answer falls back to the core IR.
    OracleRejected(&'static str),
    /// Both read a schedule but disagree; this is E902.
    Mismatch {
        /// The bridge copy of core's schedule.
        bridge: OracleSchedule,
        /// The schedule read from the original text.
        text: OracleSchedule,
    },
}

/// Re-reads `text` with the clean-room parser and compares it with core's schedule.
pub fn cross_parse(text: &str, dialect: ODialect, schedule: &Schedule) -> CrossParse {
    let text_schedule = match parse_text(dialect, text) {
        Ok(parsed) => parsed,
        Err(error) => {
            let reason = match error {
                OracleError::ParseRejected(reason)
                | OracleError::Unsupported(reason)
                | OracleError::RuntimeDependent(reason) => reason,
                OracleError::UnknownZone(_) => "unknown zone",
                OracleError::UnknownRow(_) => "unknown row",
            };
            return CrossParse::OracleRejected(reason);
        }
    };
    let Ok(bridge) = to_oracle(schedule) else {
        return CrossParse::OracleRejected("bridge cannot model the schedule");
    };
    if agrees(&bridge, &text_schedule) {
        CrossParse::Agree
    } else {
        CrossParse::Mismatch {
            bridge,
            text: text_schedule,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EffectiveCombine {
    Empty,
    All,
    DomOnly,
    DowOnly,
    Or,
    And,
}

fn is_full_dom(dom: &[ODom]) -> bool {
    dom.len() == 31 && dom.iter().copied().eq((1..=31).map(ODom::Day))
}

fn is_full_dow(dow: &[ODow]) -> bool {
    dow.len() == 7 && dow.iter().copied().eq((1..=7).map(ODow::Day))
}

fn effective_combine(schedule: &OracleSchedule) -> EffectiveCombine {
    let day_complete = is_full_dom(&schedule.dom);
    let week_complete = is_full_dow(&schedule.dow);
    let day_missing = schedule.dom.is_empty();
    let week_missing = schedule.dow.is_empty();
    match schedule.combine {
        OCombine::DomOnly => {
            if day_missing {
                EffectiveCombine::Empty
            } else if day_complete {
                EffectiveCombine::All
            } else {
                EffectiveCombine::DomOnly
            }
        }
        OCombine::DowOnly => {
            if week_missing {
                EffectiveCombine::Empty
            } else if week_complete {
                EffectiveCombine::All
            } else {
                EffectiveCombine::DowOnly
            }
        }
        OCombine::And => {
            if day_missing || week_missing {
                EffectiveCombine::Empty
            } else if day_complete && week_complete {
                EffectiveCombine::All
            } else if day_complete {
                EffectiveCombine::DowOnly
            } else if week_complete {
                EffectiveCombine::DomOnly
            } else {
                EffectiveCombine::And
            }
        }
        OCombine::Or => {
            if day_complete || week_complete {
                EffectiveCombine::All
            } else if day_missing && week_missing {
                EffectiveCombine::Empty
            } else if day_missing {
                EffectiveCombine::DowOnly
            } else if week_missing {
                EffectiveCombine::DomOnly
            } else {
                EffectiveCombine::Or
            }
        }
    }
}

fn agrees(bridge: &OracleSchedule, text: &OracleSchedule) -> bool {
    bridge.seconds == text.seconds
        && bridge.minutes == text.minutes
        && bridge.hours == text.hours
        && bridge.months == text.months
        && bridge.dom == text.dom
        && bridge.dow == text.dow
        && bridge.years == text.years
        && bridge.wildcard_class == text.wildcard_class
        && effective_combine(bridge) == effective_combine(text)
}
