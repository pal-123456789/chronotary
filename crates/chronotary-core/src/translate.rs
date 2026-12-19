//! Translate a schedule to another dialect by rendering, re-parsing and proving.
//!
//! A translation is printed only after `decide_eq` proved it equal to the source.

use crate::decide::{DecideCtx, Evidence, Witness, decide_eq};
use crate::dialect::{Dialect, ParseOptions, Runtime, parse};
use crate::error::{Diagnostic, Diagnostics, ErrorCode, Side};
use crate::ir::{RenderError, Schedule, Trigger, YearSpec, to_dialect_text};
use crate::synth::NoLine;
use crate::tz::ZoneSpec;

/// Why a translation was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefusalReason {
    /// The target dialect is not shipped (a STRETCH target).
    TargetNotEnabled,
    /// No single line in the target can express the set.
    NoLine(NoLine),
    /// The target has no syntax for a construct.
    Unsupported {
        /// The construct name, such as `L`, `W`, `#`, `seconds` or `years`.
        construct: String,
    },
    /// The target cannot express the IR's day-combine rule exactly.
    Inexpressible {
        /// A short stable reason.
        reason: String,
    },
    /// A rendered candidate was parsed and proved different from the source.
    NotEqual {
        /// Whether the text is the same and only the runtime behaviour differs.
        rows_differ: bool,
    },
}

/// The result of a translation request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranslateOutcome {
    /// A line that `decide_eq` proved equal to the source.
    Translated {
        /// The rendered target line.
        text: String,
        /// The evidence of the equality proof.
        evidence: Evidence,
        /// Notes about runtime quirks in the rendered line.
        notes: Vec<String>,
    },
    /// No proved translation exists; the witness is the first difference.
    Refused {
        /// Why no translation was produced.
        reason: RefusalReason,
        /// The first certified difference, when one exists.
        witness: Option<Witness>,
    },
}

/// One candidate schedule to render and prove.
pub(crate) struct Candidate {
    /// The schedule to render directly, when there is one.
    pub(crate) ir: Option<Schedule>,
    /// The already rendered text, when the candidate came from synthesis.
    pub(crate) text: Option<String>,
    /// Notes about the rendered line.
    pub(crate) notes: Vec<String>,
}

/// One tried candidate and why it did not prove the translation.
pub(crate) enum Tried {
    /// The candidate was rendered, parsed and proved equal.
    Proved {
        /// The rendered text.
        text: String,
        /// The evidence of the equality proof.
        evidence: Evidence,
        /// Notes about the rendered line.
        notes: Vec<String>,
    },
    /// The candidate rendered and parsed, but the decider found a difference.
    NotEqual {
        /// The first difference.
        witness: Witness,
        /// Whether the text is identical and only the runtime behaviour differs.
        rows_differ: bool,
    },
    /// The decider could not decide for this candidate.
    RuntimeDependent,
    /// The target has no syntax for a construct.
    Unsupported {
        /// The construct name.
        construct: &'static str,
    },
    /// The target cannot express the day-combine rule.
    Inexpressible {
        /// A short stable reason.
        reason: &'static str,
    },
}

fn target_shipped(to: Dialect) -> bool {
    matches!(
        to,
        Dialect::Vixie | Dialect::Posix | Dialect::Gha | Dialect::K8s | Dialect::Quartz
    )
}

fn source_zone(schedule: &Schedule) -> ZoneSpec {
    schedule.zone.clone().unwrap_or(ZoneSpec::Utc)
}

fn target_zone(schedule: &Schedule, to: Dialect, to_zone: Option<&ZoneSpec>) -> ZoneSpec {
    match to_zone {
        Some(zone) => zone.clone(),
        None if to == Dialect::Gha => ZoneSpec::Utc,
        None => source_zone(schedule),
    }
}

fn identity_evidence(schedule: &Schedule, q: &DecideCtx<'_>) -> Evidence {
    if let Trigger::Calendar(calendar) = &schedule.trigger
        && let YearSpec::Set(_) = &calendar.years
        && let Some((first_year, last_year)) = calendar.years.span()
    {
        return Evidence::ExactFiniteSpan {
            first_year,
            last_year,
            tzdata: jiff_tzdb::VERSION,
        };
    }
    Evidence::ExactPeriodProof {
        tzdata: jiff_tzdb::VERSION,
        from: q.from,
    }
}

fn parse_error(source: &Schedule, text: &str, target: Dialect, runtime: Runtime) -> Diagnostics {
    let why = format!(
        "rendered {target:?}/{runtime:?} translation {text:?} of {:?} did not parse",
        source.source
    );
    Diagnostics::one(
        Diagnostic::new(ErrorCode::InternalInvariant)
            .arg("why", why)
            .side(Side::Right),
    )
}

fn try_candidate(
    src: &Schedule,
    candidate: &Candidate,
    to: Dialect,
    to_rt: Runtime,
    to_zone: &ZoneSpec,
    q: &DecideCtx<'_>,
) -> Result<Tried, Diagnostics> {
    let text = match (&candidate.text, &candidate.ir) {
        (Some(text), _) => text.clone(),
        (None, Some(ir)) => match to_dialect_text(ir, to) {
            Ok(text) => text,
            Err(RenderError::Unsupported { construct }) => {
                return Ok(Tried::Unsupported { construct });
            }
            Err(RenderError::Inexpressible { reason }) => {
                return Ok(Tried::Inexpressible { reason });
            }
        },
        (None, None) => {
            return Ok(Tried::Inexpressible {
                reason: "empty candidate",
            });
        }
    };
    let Ok(parsed) = parse(
        &text,
        &ParseOptions {
            dialect: to,
            runtime: Some(to_rt),
            zone: Some(to_zone.clone()),
            limits: q.limits,
        },
    ) else {
        return Err(parse_error(src, &text, to, to_rt));
    };
    let verdict = decide_eq(src, &parsed, q)?;
    if matches!(verdict.evidence, Evidence::RuntimeDependent { .. }) {
        return Ok(Tried::RuntimeDependent);
    }
    if verdict.equal {
        return Ok(Tried::Proved {
            text,
            evidence: verdict.evidence,
            notes: candidate.notes.clone(),
        });
    }
    let Some(witness) = verdict.witness else {
        return Err(Diagnostics::one(
            Diagnostic::new(ErrorCode::InternalInvariant)
                .arg("why", "a non-equal translation has no witness"),
        ));
    };
    let source_text = to_dialect_text(src, to).ok();
    let rows_differ =
        source_text.as_deref() == Some(text.as_str()) && src.runtime != parsed.runtime;
    Ok(Tried::NotEqual {
        witness,
        rows_differ,
    })
}

fn render_error_reason(error: RenderError) -> RefusalReason {
    match error {
        RenderError::Unsupported { construct } => RefusalReason::Unsupported {
            construct: construct.to_string(),
        },
        RenderError::Inexpressible { reason } => RefusalReason::Inexpressible {
            reason: reason.to_string(),
        },
    }
}

/// Translate `s` to `to`, trying direct rendering first and then synthesis.
pub fn translate(
    s: &Schedule,
    to: Dialect,
    to_runtime: Option<Runtime>,
    to_zone: Option<&ZoneSpec>,
    q: &DecideCtx<'_>,
) -> Result<TranslateOutcome, Diagnostics> {
    if !target_shipped(to) {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::DialectPairUnsupported,
        )));
    }
    let to_rt = to_runtime.unwrap_or_else(|| to.default_runtime());
    if !to.allowed_runtimes().contains(&to_rt) {
        return Err(Diagnostics::one(Diagnostic::new(
            ErrorCode::RuntimeNotAllowed,
        )));
    }
    let to_zone = target_zone(s, to, to_zone);
    if s.dialect == to && s.runtime == to_rt && source_zone(s) == to_zone {
        let text = match to_dialect_text(s, to) {
            Ok(text) => text,
            Err(error) => {
                return Ok(TranslateOutcome::Refused {
                    reason: render_error_reason(error),
                    witness: None,
                });
            }
        };
        return Ok(TranslateOutcome::Translated {
            text,
            evidence: identity_evidence(s, q),
            notes: Vec::new(),
        });
    }
    let candidates = [Candidate {
        ir: Some(s.clone()),
        text: None,
        notes: Vec::new(),
    }];
    let mut tried = Vec::new();
    for candidate in &candidates {
        match try_candidate(s, candidate, to, to_rt, &to_zone, q)? {
            Tried::Proved {
                text,
                evidence,
                notes,
            } => {
                return Ok(TranslateOutcome::Translated {
                    text,
                    evidence,
                    notes,
                });
            }
            other => tried.push(other),
        }
    }
    Ok(TranslateOutcome::Refused {
        reason: best_reason(&tried),
        witness: first_witness(&tried),
    })
}

fn best_reason(tried: &[Tried]) -> RefusalReason {
    if let Some(construct) = tried.iter().find_map(|value| match value {
        Tried::Unsupported { construct } => Some(*construct),
        _ => None,
    }) {
        return RefusalReason::Unsupported {
            construct: construct.to_string(),
        };
    }
    if let Some(reason) = tried.iter().find_map(|value| match value {
        Tried::Inexpressible { reason } => Some(*reason),
        _ => None,
    }) {
        return RefusalReason::Inexpressible {
            reason: reason.to_string(),
        };
    }
    let rows_differ = tried.iter().any(|value| {
        matches!(
            value,
            Tried::NotEqual {
                rows_differ: true,
                ..
            }
        )
    });
    RefusalReason::NotEqual { rows_differ }
}

fn first_witness(tried: &[Tried]) -> Option<Witness> {
    tried.iter().find_map(|value| match value {
        Tried::NotEqual { witness, .. } => Some(witness.clone()),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialect::parse;
    use crate::tz::ZoneSpec;

    const NOW: &str = "2026-12-18T18:00:00Z";

    fn source(expr: &str, dialect: Dialect, runtime: Runtime) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: None,
                limits: crate::limits::Limits::default(),
            },
        )
        .expect("test expression must parse")
    }

    fn run(expr: &str, from: Dialect, to: Dialect) -> TranslateOutcome {
        let schedule = source(expr, from, from.default_runtime());
        let now = NOW.parse::<jiff::Timestamp>().expect("demo clock");
        let ctx = DecideCtx {
            from: now,
            certifier: None,
            limits: crate::limits::Limits::default(),
            anchor: None,
        };
        translate(
            &schedule,
            to,
            Some(to.default_runtime()),
            Some(&ZoneSpec::Utc),
            &ctx,
        )
        .expect("translation must not be an internal error")
    }

    fn translated_text(outcome: &TranslateOutcome) -> &str {
        match outcome {
            TranslateOutcome::Translated { text, .. } => text,
            TranslateOutcome::Refused { .. } => panic!("expected a translation"),
        }
    }

    /// EC-TR-001
    /// A weekday vixie line must survive a round trip into Kubernetes unchanged.
    #[test]
    fn t_12_001_vixie_to_k8s_keeps_the_weekday_range() {
        let outcome = run("0 9 * * 1-5", Dialect::Vixie, Dialect::K8s);
        assert_eq!(translated_text(&outcome), "0 9 * * 1-5");
    }

    /// EC-TR-003
    /// A k8s step in the day field is an OR, so vixie must use the non-star form.
    #[test]
    fn t_12_003_k8s_or_to_vixie_uses_the_non_star_form() {
        let outcome = run("0 0 */2 * 1", Dialect::K8s, Dialect::Vixie);
        assert_eq!(translated_text(&outcome), "0 0 1-31/2 * 1");
    }

    /// EC-TR-004
    /// Quartz needs a question mark and Sunday-based weekday numbers.
    #[test]
    fn t_12_004_vixie_to_quartz_renumbers_weekdays() {
        let outcome = run("0 9 * * 1-5", Dialect::Vixie, Dialect::Quartz);
        assert_eq!(translated_text(&outcome), "0 0 9 ? * 2-6");
    }

    /// EC-TR-009
    /// A vixie macro is expanded before it reaches the target.
    #[test]
    fn t_12_009_vixie_daily_macro_expands_for_gha() {
        let outcome = run("@daily", Dialect::Vixie, Dialect::Gha);
        assert_eq!(translated_text(&outcome), "0 0 * * *");
    }

    /// EC-TR-016
    /// Kubernetes accepts a quirky star-step range that means every minute.
    #[test]
    fn t_12_016_k8s_star_dash_quirk_becomes_plain_star() {
        let outcome = run("*-5 * * * *", Dialect::K8s, Dialect::Vixie);
        assert_eq!(translated_text(&outcome), "* * * * *");
    }

    /// EC-TR-017
    /// Vixie weekday seven is Sunday and Kubernetes spells it zero.
    #[test]
    fn t_12_017_vixie_sunday_seven_to_k8s_zero() {
        let outcome = run("* * * * 7", Dialect::Vixie, Dialect::K8s);
        assert_eq!(translated_text(&outcome), "* * * * 0");
    }

    /// EC-TR-020
    /// A daily vixie schedule is a Quartz DOM-star line with a question mark.
    #[test]
    fn t_12_020_vixie_daily_to_quartz_uses_question_mark() {
        let outcome = run("0 9 * * *", Dialect::Vixie, Dialect::Quartz);
        assert_eq!(translated_text(&outcome), "0 0 9 * * ?");
    }

    /// EC-TR-021
    /// A Sunday gha line is already valid Kubernetes text.
    #[test]
    fn t_12_021_gha_sunday_to_k8s_keeps_the_zero() {
        let outcome = run("0 0 * * 0", Dialect::Gha, Dialect::K8s);
        assert_eq!(translated_text(&outcome), "0 0 * * 0");
    }

    /// EC-TR-022
    /// Vixie seven and gha zero name the same Sunday.
    #[test]
    fn t_12_022_vixie_sunday_seven_to_gha_zero() {
        let outcome = run("0 0 * * 7", Dialect::Vixie, Dialect::Gha);
        assert_eq!(translated_text(&outcome), "0 0 * * 0");
    }
}
