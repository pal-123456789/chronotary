//! Proof gate for `chronotary lint --fix` (OD-01).
//!
//! The engine is the one place that joins core and the independent oracle. A
//! candidate rewrite is accepted only after both sides are cross-parsed, the
//! equality decision returns a period proof, the 146,097-day audit agrees when
//! it applies, and re-linting shows the rewrite neither adds findings nor hides
//! a warning/error other than the rule it fixes.

use chronotary_core::{
    DecideCtx, Diagnostic, Diagnostics, Dialect, EqVerdict, ErrorCode, Evidence, Limits, LintCtx,
    LintId, Pair, ParseOptions, Runtime, Schedule, SourceMeta, Witness, decide_eq, lint, parse,
    tz::{ZoneRef, default_row},
};
use chronotary_oracle::{AuditRelation, OracleSchedule, relate};
use jiff::Timestamp;

use crate::ask::oracle_dialect;
use crate::bridge::{OracleCertifier, to_oracle};
use crate::textcheck::{CrossParse, cross_parse};

/// One proof request: the text and IR of the original, one candidate, the
/// runtimes whose reading must agree, the clock and the lint metadata.
pub struct ProveReq<'a> {
    /// The original expression text.
    pub original_text: &'a str,
    /// The parsed original schedule.
    pub original: &'a Schedule,
    /// The candidate rewrite.
    pub candidate: &'a chronotary_core::FixCandidate,
    /// The (dialect, runtime) pairs the candidate must mean the same under.
    pub runtimes: &'a [(Dialect, Runtime)],
    /// The domain start of every decision and the lint clock.
    pub now: Timestamp,
    /// The file metadata used by the re-lint.
    pub meta: &'a SourceMeta,
}

/// The proof gate's verdict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProofOutcome {
    /// Every required reading is equal by a period proof and the audit agreed.
    Proved {
        /// One proof per required runtime, in request order.
        proofs: Vec<RuntimeProof>,
        /// The 146,097-day audit relation, when it applies.
        audit: Option<AuditRelation>,
        /// Earlier findings that the rewrite clears without hiding a warning or error.
        also_cleared: Vec<LintId>,
    },
    /// The candidate describes a different firing set.
    NotEqual {
        /// The runtime under which the first difference was found.
        runtime: Runtime,
        /// The first differing instant, certified when the decider certified it.
        witness: Witness,
    },
    /// The candidate is equal, but not by a period proof.
    NotExact {
        /// The runtime under which equality was not a period proof.
        runtime: Runtime,
        /// The evidence class that stopped the proof.
        evidence: Evidence,
    },
    /// The candidate text does not parse (or does not render).
    NoCandidate {
        /// A short reason, such as `candidate does not parse`.
        reason: &'static str,
    },
    /// The rewrite would add a finding or hide a warning or error.
    ChangesFindings {
        /// Rule ids that appear only after the rewrite.
        added: Vec<LintId>,
        /// Original warning/error rule ids that the rewrite would hide.
        hidden: Vec<LintId>,
    },
    /// A Suggestion candidate was proved EQUAL: reported, never applied.
    SuggestionEqual {
        /// The proofs, in request order.
        proofs: Vec<RuntimeProof>,
    },
}

/// One runtime's successful proof.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuntimeProof {
    /// The dialect the candidate was read in.
    pub dialect: Dialect,
    /// The runtime the candidate was read under.
    pub runtime: Runtime,
    /// The default DST policy row id for that runtime.
    pub policy_row: &'static str,
    /// The evidence class of the equality verdict.
    pub evidence: Evidence,
}

/// Prove one candidate against the original under every required runtime.
///
/// `Err` means E900/E902/E903: the proof machinery itself disagreed, and the
/// caller must abort the run without writing any file.
pub fn prove_fix(req: &ProveReq<'_>) -> Result<ProofOutcome, Diagnostics> {
    prove_fix_with(req, &|left, right| relate(left, right, req.now.as_second()))
}

/// The test seam: like [`prove_fix`], but with an injected full-cycle audit.
#[expect(
    clippy::too_many_lines,
    reason = "INVARIANT: the gate keeps its steps (cross-parse, decide, evidence, audit, re-lint) in one auditable order"
)]
pub(crate) fn prove_fix_with(
    req: &ProveReq<'_>,
    audit: &dyn Fn(&OracleSchedule, &OracleSchedule) -> AuditRelation,
) -> Result<ProofOutcome, Diagnostics> {
    let original_dialect = oracle_dialect(req.original.dialect, req.original.runtime);
    let original_text_ok = match original_dialect {
        Some(odialect) => match cross_parse(req.original_text, odialect, req.original) {
            CrossParse::Agree => true,
            CrossParse::OracleRejected(_) => false,
            CrossParse::Mismatch { bridge, text } => {
                return Err(parse_mismatch(&format!(
                    "original `{}` (bridge IR {bridge:?} != text IR {text:?})",
                    req.original_text
                )));
            }
        },
        None => false,
    };

    let mut proofs = Vec::new();
    let mut audit_relation = None;
    for &(dialect, runtime) in req.runtimes {
        let Ok(candidate_ir) = parse(
            &req.candidate.text,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone: req.original.zone.clone(),
                limits: Limits::default(),
            },
        ) else {
            return Ok(ProofOutcome::NoCandidate {
                reason: "candidate does not parse",
            });
        };
        if let Some(odialect) = oracle_dialect(dialect, runtime) {
            match cross_parse(&req.candidate.text, odialect, &candidate_ir) {
                CrossParse::Agree | CrossParse::OracleRejected(_) => {}
                CrossParse::Mismatch { bridge, text } => {
                    return Err(parse_mismatch(&format!(
                        "candidate `{}` (bridge IR {bridge:?} != text IR {text:?})",
                        req.candidate.text
                    )));
                }
            }
        }
        let ctx = DecideCtx {
            from: req.now,
            certifier: Some(&OracleCertifier),
            limits: Limits::default(),
            policies: Pair {
                left: None,
                right: None,
            },
            anchor: None,
        };
        let verdict = decide_eq(req.original, &candidate_ir, &ctx)?;
        if !verdict.equal {
            let Some(witness) = verdict.witness else {
                return Err(invariant("a non-equal fix decision has no witness"));
            };
            return Ok(ProofOutcome::NotEqual { runtime, witness });
        }
        if let Err(outcome) = gate_evidence_for(&verdict, runtime) {
            return Ok(outcome);
        }
        if audit_applies(req.original.zone.as_ref(), candidate_ir.zone.as_ref()) {
            let left = to_oracle(req.original).map_err(|error| {
                audit_mismatch(&format!("audit bridge failed for original: {error}"))
            })?;
            let right = to_oracle(&candidate_ir).map_err(|error| {
                audit_mismatch(&format!("audit bridge failed for candidate: {error}"))
            })?;
            let relation = audit(&left, &right);
            if !relation.equal {
                return Err(audit_mismatch(&format!(
                    "core verdict equal, oracle relation not_equal; firings left {}, right {}",
                    relation.firings_per_400y.0, relation.firings_per_400y.1
                )));
            }
            audit_relation = Some(relation);
        }
        proofs.push(RuntimeProof {
            dialect,
            runtime,
            policy_row: policy_row(runtime, req.original),
            evidence: verdict.evidence,
        });
    }

    let _ = original_text_ok;
    if req.candidate.kind == chronotary_core::FixKind::Suggestion {
        return Ok(ProofOutcome::SuggestionEqual { proofs });
    }

    let original_findings = lint_schedule(req.original, req.now, req.meta)?;
    let Ok(candidate_schedule) = parse(
        &req.candidate.text,
        &ParseOptions {
            dialect: req.original.dialect,
            runtime: Some(req.original.runtime),
            zone: req.original.zone.clone(),
            limits: Limits::default(),
        },
    ) else {
        return Ok(ProofOutcome::NoCandidate {
            reason: "candidate does not parse",
        });
    };
    let candidate_findings = lint_schedule(&candidate_schedule, req.now, req.meta)?;

    let original_rules = rule_ids(&original_findings);
    let candidate_rules = rule_ids(&candidate_findings);
    let added: Vec<LintId> = candidate_rules
        .iter()
        .copied()
        .filter(|rule| !original_rules.contains(rule))
        .collect();
    let hidden: Vec<LintId> = original_findings
        .iter()
        .filter(|finding| {
            finding.rule != req.candidate.rule
                && finding.severity != chronotary_core::Severity::Note
                && !candidate_rules.contains(&finding.rule)
        })
        .map(|finding| finding.rule)
        .fold(Vec::new(), |mut rules, rule| {
            if !rules.contains(&rule) {
                rules.push(rule);
            }
            rules
        });
    if !added.is_empty() || !hidden.is_empty() {
        return Ok(ProofOutcome::ChangesFindings { added, hidden });
    }
    let also_cleared: Vec<LintId> = original_rules
        .iter()
        .copied()
        .filter(|rule| *rule != req.candidate.rule && !candidate_rules.contains(rule))
        .collect();
    Ok(ProofOutcome::Proved {
        proofs,
        audit: audit_relation,
        also_cleared,
    })
}

/// The pure evidence gate: only a period proof passes. This one-argument seam
/// is for the unit test; the real gate also records the runtime.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn gate_evidence(verdict: &EqVerdict) -> Result<(), ProofOutcome> {
    gate_evidence_for(verdict, Runtime::Cronie)
}

fn gate_evidence_for(verdict: &EqVerdict, runtime: Runtime) -> Result<(), ProofOutcome> {
    if !verdict.equal {
        return Ok(());
    }
    match &verdict.evidence {
        Evidence::ExactPeriodProof { .. } => Ok(()),
        other => Err(ProofOutcome::NotExact {
            runtime,
            evidence: other.clone(),
        }),
    }
}

fn lint_schedule(
    schedule: &Schedule,
    now: Timestamp,
    meta: &SourceMeta,
) -> Result<Vec<chronotary_core::LintFinding>, Diagnostics> {
    let mut ctx = LintCtx::for_schedule(schedule, None, now, meta)?;
    lint(schedule, &mut ctx)
}

fn rule_ids(findings: &[chronotary_core::LintFinding]) -> Vec<LintId> {
    let mut rules = Vec::new();
    for finding in findings {
        if !rules.contains(&finding.rule) {
            rules.push(finding.rule);
        }
    }
    rules
}

fn policy_row(runtime: Runtime, schedule: &Schedule) -> &'static str {
    let zone = match &schedule.zone {
        Some(chronotary_core::ZoneSpec::Iana(name)) => {
            chronotary_core::lookup(name).ok().map(|(zone, _)| zone)
        }
        _ => Some(ZoneRef::utc()),
    };
    zone.and_then(|zone| default_row(runtime, &zone).ok())
        .map_or("utc", |row| row.id)
}

fn audit_applies(
    left: Option<&chronotary_core::ZoneSpec>,
    right: Option<&chronotary_core::ZoneSpec>,
) -> bool {
    use chronotary_core::ZoneSpec;
    let left = left.cloned().unwrap_or(ZoneSpec::Utc);
    let right = right.cloned().unwrap_or(ZoneSpec::Utc);
    match (&left, &right) {
        (ZoneSpec::Utc, ZoneSpec::Utc) => true,
        (ZoneSpec::Fixed { offset_seconds: a }, ZoneSpec::Fixed { offset_seconds: b }) => a == b,
        _ => false,
    }
}

fn parse_mismatch(detail: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::ParseModelMismatch);
    diagnostic.message = format!("parse model mismatch: {detail}");
    diagnostic.hint = Some("please report: both field sets are printed above".to_string());
    Diagnostics::one(diagnostic)
}

fn audit_mismatch(detail: &str) -> Diagnostics {
    let mut diagnostic = Diagnostic::new(ErrorCode::AuditMismatch);
    diagnostic.message = format!("audit mismatch: {detail}");
    diagnostic.hint = Some(
        "please report: both relations and the first differing day are printed above".to_string(),
    );
    Diagnostics::one(diagnostic)
}

fn invariant(why: &str) -> Diagnostics {
    Diagnostics::one(Diagnostic::new(ErrorCode::InternalInvariant).arg("why", why))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronotary_core::{FixCandidate, FixKind, LintId, ZoneSpec};

    fn schedule(
        expr: &str,
        dialect: Dialect,
        runtime: Runtime,
        zone: Option<ZoneSpec>,
    ) -> Schedule {
        parse(
            expr,
            &ParseOptions {
                dialect,
                runtime: Some(runtime),
                zone,
                limits: Limits::default(),
            },
        )
        .expect("test expression parses")
    }

    fn request<'a>(
        original_text: &'a str,
        original: &'a Schedule,
        candidate: &'a FixCandidate,
        runtimes: &'a [(Dialect, Runtime)],
        meta: &'a SourceMeta,
    ) -> ProveReq<'a> {
        ProveReq {
            original_text,
            original,
            candidate,
            runtimes,
            now: "2026-12-18T18:00:00Z".parse().expect("test clock"),
            meta,
        }
    }

    #[test]
    fn t_01_010_gate_evidence_only_passes_a_period_proof() {
        let from = "2026-12-18T18:00:00Z".parse::<Timestamp>().expect("clock");
        let verdict = |evidence| EqVerdict {
            equal: true,
            evidence,
            witness: None,
            notes: Vec::new(),
        };
        let finite = gate_evidence(&verdict(Evidence::ExactFiniteSpan {
            first_year: 2027,
            last_year: 2027,
            tzdata: "2026f",
        }));
        assert!(matches!(
            finite,
            Err(ProofOutcome::NotExact {
                evidence: Evidence::ExactFiniteSpan { .. },
                ..
            })
        ));
        let checked = gate_evidence(&verdict(Evidence::Checked {
            window_start: from,
            window_end: from,
            tzdata: "2026f",
        }));
        assert!(matches!(
            checked,
            Err(ProofOutcome::NotExact {
                evidence: Evidence::Checked { .. },
                ..
            })
        ));
        let runtime = gate_evidence(&verdict(Evidence::RuntimeDependent {
            reason: "undocumented cell".to_string(),
            policy_row: None,
        }));
        assert!(matches!(
            runtime,
            Err(ProofOutcome::NotExact {
                evidence: Evidence::RuntimeDependent { .. },
                ..
            })
        ));
        assert!(
            gate_evidence(&verdict(Evidence::ExactPeriodProof {
                tzdata: "2026f",
                from,
            }))
            .is_ok()
        );
    }

    #[test]
    fn t_01_011_prove_fix_with_an_injected_audit_disagreement_is_e903() {
        let original_text = "*-5 * * * *";
        let original = schedule(original_text, Dialect::K8s, Runtime::K8s, None);
        let candidate = FixCandidate {
            rule: LintId::CP016,
            text: "* * * * *".to_string(),
            kind: FixKind::Portable,
        };
        let runtimes = [(Dialect::K8s, Runtime::K8s)];
        let meta = SourceMeta::default();
        let req = request(original_text, &original, &candidate, &runtimes, &meta);
        let diagnostics = prove_fix_with(&req, &|_left, _right| AuditRelation {
            equal: false,
            a_subset_b: false,
            b_subset_a: false,
            overlap: false,
            firings_per_400y: (0, 0),
            differing_days: 0,
            first_differing_day: None,
        })
        .expect_err("a disagreeing audit must be E903");
        assert!(
            diagnostics
                .0
                .iter()
                .any(|d| d.code == chronotary_core::Code::E(ErrorCode::AuditMismatch))
        );
    }

    #[test]
    fn t_01_011_a_suggestion_proved_equal_is_never_applied() {
        let original_text = "0 0 * * 1";
        let original = schedule(original_text, Dialect::Vixie, Runtime::Cronie, None);
        let candidate = FixCandidate {
            rule: LintId::CP003,
            text: original_text.to_string(),
            kind: FixKind::Suggestion,
        };
        let runtimes = [(Dialect::Vixie, Runtime::Cronie)];
        let meta = SourceMeta::default();
        let req = request(original_text, &original, &candidate, &runtimes, &meta);
        let outcome = prove_fix(&req).expect("proof completes");
        assert!(matches!(outcome, ProofOutcome::SuggestionEqual { .. }));
    }

    #[test]
    fn t_01_010_cp016_candidate_is_proved_equal_with_audit() {
        let original_text = "*-5 * * * *";
        let original = schedule(original_text, Dialect::K8s, Runtime::K8s, None);
        let candidate = FixCandidate {
            rule: LintId::CP016,
            text: "* * * * *".to_string(),
            kind: FixKind::Portable,
        };
        let runtimes = [(Dialect::K8s, Runtime::K8s)];
        let meta = SourceMeta::default();
        let req = request(original_text, &original, &candidate, &runtimes, &meta);
        let outcome = prove_fix(&req).expect("proof completes");
        match outcome {
            ProofOutcome::Proved {
                proofs,
                audit,
                also_cleared,
            } => {
                assert_eq!(proofs.len(), 1);
                assert_eq!(proofs[0].runtime, Runtime::K8s);
                assert!(matches!(
                    proofs[0].evidence,
                    Evidence::ExactPeriodProof { .. }
                ));
                assert!(audit.is_some_and(|relation| relation.equal));
                assert!(also_cleared.is_empty());
            }
            other => panic!("expected Proved, got {other:?}"),
        }
    }

    #[test]
    fn t_01_010_cp026_suggestion_is_not_equal_with_a_witness() {
        let original_text = "* 3 * * *";
        let original = schedule(original_text, Dialect::Vixie, Runtime::Cronie, None);
        let candidate = FixCandidate {
            rule: LintId::CP026,
            text: "0 3 * * *".to_string(),
            kind: FixKind::Suggestion,
        };
        let runtimes = [(Dialect::Vixie, Runtime::Cronie)];
        let meta = SourceMeta::default();
        let req = request(original_text, &original, &candidate, &runtimes, &meta);
        let outcome = prove_fix(&req).expect("proof completes");
        match outcome {
            ProofOutcome::NotEqual { runtime, witness } => {
                assert_eq!(runtime, Runtime::Cronie);
                assert_eq!(witness.instant.to_string(), "2026-12-19T03:01:00Z");
            }
            other => panic!("expected NotEqual, got {other:?}"),
        }
    }

    #[test]
    fn t_01_010_cp004_portable_proves_three_runtimes() {
        let original_text = "0 0 */2 * 1";
        let original = schedule(original_text, Dialect::K8s, Runtime::K8s, None);
        let candidate = FixCandidate {
            rule: LintId::CP004,
            text: "0 0 1-31/2 * 1".to_string(),
            kind: FixKind::Portable,
        };
        let runtimes = [
            (Dialect::K8s, Runtime::K8s),
            (Dialect::K8s, Runtime::Robfig),
            (Dialect::Vixie, Runtime::Cronie),
        ];
        let meta = SourceMeta::default();
        let req = request(original_text, &original, &candidate, &runtimes, &meta);
        let outcome = prove_fix(&req).expect("proof completes");
        match outcome {
            ProofOutcome::Proved {
                proofs,
                also_cleared,
                ..
            } => {
                assert_eq!(proofs.len(), 3);
                assert_eq!(also_cleared, vec![LintId::CP027]);
            }
            other => panic!("expected Proved, got {other:?}"),
        }
    }
}
