# The Chronotary Book

Chronotary is a notary for cron: every answer about when a schedule fires comes
with a proof or a certified counterexample. This book collects the soundness
proofs, the precision material (the edge-case catalogue, the error codes and the
lint rules), the dialect chapters, the DST policy and the command reference into
one navigable site.

## What Chronotary decides

Chronotary parses a schedule in its dialect and runtime, then answers questions
such as `next`, `eq`, `overlap`, `subset`, `never`, `rare`, `translate`, `diff`,
`explain` and `replay`. A `next` answer names the next firing instant. A
decision answer (`eq`, `overlap`, `subset`, `never`) is either a proved verdict
or a refused comparison with a witness.

## Evidence classes

Every verdict line carries an evidence class:

- **exact** — the answer is proved over the full calendar domain or by a period
  proof; no sampled window is involved.
- **checked** — the answer was checked over an explicit bounded window (the
  line names the window); it is not a proof beyond that window.
- **runtime-dependent** — the runtime's documented behaviour does not settle
  the case (for example a DST fold whose outcome the runtime leaves
  undocumented). `--strict` turns such an answer into `E205`.

A witness is re-checked by the independent `chronotary-oracle` before it is
printed. A certifier disagreement is `E900`, never a silently accepted answer.

## How to read a command block

Every command in this book is annotated with `<!--run exit=N ...-->` and is
executed by `cargo xtask readme-check` with the fixed `--now
2026-12-18T18:00:00Z` clock. The block shows the whole stdout that the runner
compares, so a stale example fails the build instead of drifting. The
annotations use the same grammar as the README; `evidence=` is checked by the
CLI test suite.

The prose above each block derives the value (the weekday, the day-of-month
rule, the DST transition) so the answer is evidence rather than a pasted
mystery.

## Reading without JavaScript

The chapters are plain HTML and are readable with JavaScript disabled. Without
JavaScript the mdBook sidebar is not rendered; reach chapters from the links in
the README or from direct URLs. Search is disabled in this build: the full
mdBook output exceeded the 2.5 MB book budget, so the documented fallback
turned `print.html` and search off (OD-10.E8). No page depends on JavaScript to
render its content.
