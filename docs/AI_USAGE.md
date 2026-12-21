# How AI was used

## Tools

A coding agent built the implementation from the plan in this repository's window.
The planning assistant prepared the module specifications before kickoff; the plan
contains no code to paste (R1).

## Before kickoff (planning only; no code, R1)

The planning assistant drafted the module specifications, the edge-case tables and
the judge-panel amendments. It did not write or paste production code before the
window opened.

## During the window (who typed what)

The builder agent typed the Rust implementations against the module specifications,
drafted tests from the edge-case tables, and drafted the documentation and commit
messages. The human directed the work and relayed plan questions and answers.
The plan and the pre-kickoff research were written with Claude. On the last day
Claude (Claude Code) audited the tree, fixed the defects it found (see the 1.4.1
entry in CHANGELOG.md) and prepared the release and the video.

## What the human decided and checked

The human chose the lane and the product, made the plan decisions and the release
and submission decisions. No fixture `expect` is changed without a `revised` reason.

## Why correctness does not depend on trusting the AI

The core is checked against an independent oracle crate and against committed
foreign implementations; every fixture row carries a derivation and an evidence
class; the meta-test checks the catalogue in both directions; the anti-laws and the
differential tests fail when the two implementations disagree. The audit mode
recomputes the 146,097-day cycle independently, and the claims ledger binds each
README claim to exact tests. Mutation testing is configured as a separate workflow;
no mutation score is claimed until a run completes and is recorded.

## Explainability

The judge Q&A material in the plan drills the DaySet, Theorem 2, the policy rows and
the certifier; every module has a Judge Q&A section. The human can explain the
design without reading generated prose.
