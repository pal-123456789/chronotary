# Soundness

This file explains why Chronotary's decisions are exact for what the current tree
claims, where each claim's proof or test lives, what the independent oracle does and
does not prove, and what is deliberately out of scope. It is a prose argument over the
executable test suite, not a machine-checked proof of the implementation. This draft
is limited to the tree in lane 19 at `ee7b134` plus the INN-05, INN-06, INN-09 and
SOUNDNESS changes; it does not claim items that are still only queued in the plan.

## What we decide

Chronotary answers questions about the **nominal** firing set of a cron schedule: the
set of UTC instants at which the documented (or source-cited) semantics of a dialect
and runtime would fire. Observed runs are not the subject of a decision. For example,
GitHub may delay or drop a scheduled run and Kubernetes may create two Jobs or none;
those are operational observations, not the nominal schedule (R-02 G12, K28; cronie's
catch-up is modelled as the transition instant).

In this tree the CLI decides UTC and fixed-offset `eq` and `never`; the core library
also exposes UTC/fixed `overlap` and `subset`. Decisions that need an IANA zone, a
finite span, or `rare` are not available yet. The current `eq`/`never` path parses both
sides, cross-checks the text parser, and certifies a witness before printing it.

## The decision argument

1. **Theorem 1 (calendar period).** Four hundred Gregorian years are 146,097 days and
   20,871 whole weeks. Leap status, month lengths and weekdays therefore repeat after
   400 years. Every supported day construct is a function of `(year mod 400, month,
   day)`, so its day set is one 146,097-bit valueset. Executable form: `T-07-031`,
   `T-07-006`, `T-07-013`, `T-07-028`.
2. **Lemma P (products).** A calendar schedule fires when the day is in the day set
   and the second of the day is in the product of the second/minute/hour sets. Two
   products are equal when both factors are equal, or when both products are empty.
   Executable form: `T-10-030` (UTC property against a minute stepper), plus the
   `lemma_p_*` unit tests. `T-10-007` and `T-10-042` cover an expanded list and empty
   products as fixtures.
3. **Fixed offsets.** For a fixed offset, the UTC-day signature of a `DaySet` is
   determined by two adjacent day bits and the signature sequence is periodic with the
   400-year period. Executable form: `T-10-031` (property against a minute stepper) and
   the fixed-offset unit tests in `decide/fixed.rs`.
4. **Zones (Theorem 2).** The plan's zoned argument composes periodic offsets, the
   calendar predicate and bounded-neighbourhood policies after a zone's last explicit
   transition. **The zoned decider is not merged in this lane (P-019).** The current
   core returns `E101` for an IANA zone on `eq`, `overlap`, `subset` and `never`; the
   executable guards are `a_zoned_schedule_is_refused_until_the_zoned_decider_exists`
   and `zoned_eq_is_refused_with_e101_until_the_zoned_decider_lands`. Do not cite this
   paragraph as evidence for a zoned verdict in this tree.
5. **Policies are functions.** A policy row maps `(wall time, covering transition,
   wildcard class)` to a firing rule, with no hidden state. Core and oracle each keep
   an independent table written from the cited research; `T-11-030` compares the two
   tables field by field. A cell with no citation returns runtime-dependent evidence
   (exit 9) instead of a verdict. The independent evidence for the cells themselves is
   the foreign harnesses listed in `docs/DIVERGENCES.md`, not the in-repo oracle.
6. **Set semantics.** Firings are sets of instants; duplicates collapse before
   comparison. A witness is in exactly one fire set, and its flags are swapped when the
   sides are swapped (`t_10_041_*`).
7. **Runtime-dependent soundness.** Days touched by an uncited cell are never used to
   claim equality and never yield a witness; they produce `Evidence::RuntimeDependent`
   with the row id. The oracle returns `CertifyError::RuntimeDependent` for the same
   case instead of inventing a certified answer.
8. **Independent check.** The oracle shares no code, date algorithm or time-zone
   library with core. `T-11-001` and `xtask check-deps` guard independence;
   `T-11-039` guards the clean-room text parser's source vocabulary. A certifier that
   disagrees with a witness turns the answer into `E900` (exit 7), never a printed
   verdict (`t_10_026_*` and the witness unit tests).
9. **What we do not claim.** We do not claim observed execution, delivery, catch-up
   timing, or behaviour outside the documented/source-cited nominal semantics. The
   current tree does not claim zoned, finite-span or rare decisions (P-019/P-041).

## Semantic difference (diff, P2-2)

**Lemma D (set difference of products).** For product schedules `A = D_A × T_A` and
`B = D_B × T_B` in the same UTC or fixed offset:

`A \ B = ((D_A \ D_B) × T_A) ⊔ ((D_A ∩ D_B) × (T_A \ T_B))` (a disjoint union).

*Proof.* `(d, t) ∈ A \ B` ⇔ `d ∈ D_A ∧ t ∈ T_A ∧ ¬(d ∈ D_B ∧ t ∈ T_B)` ⇔
`d ∈ D_A ∧ t ∈ T_A ∧ (d ∉ D_B ∨ (d ∈ D_B ∧ t ∉ T_B))`. The two cases are disjoint by
`d ∈ D_B`. ∎

`diff` drops pieces whose day set or time set is empty, so each side has at most two
products. Every `Expressed` piece is re-parsed and its day set and time set are
compared bit for bit with the piece before it is printed; a piece that is not a single
line is reported as `NotSingleLine`, and a non-product time set carries its three-point
rectangle (`TimeNotProduct`). The command works only in UTC or one shared fixed offset:
a zoned side or two different fixed offsets is E206. Executable form: `T-12-040`
(the union of the left pieces with `A ∩ B` equals `A` over the full cycle through the
oracle audit, and symmetrically for `B`), `T-12-041` (every `Expressed` line re-parses
to the piece), `T-12-042`..`T-12-046` and the EC-DEC-032..037 rows.

## What certification trusts (INN-02, DM-13)

The plan's certification paragraph, carried here as required by the oracle module:

> Until the text-level parser (INN-02) is merged, the oracle receives the parsed
> schedule; DST policy rows are shared by construction (T-11-030); independent evidence
> for the policy itself is the foreign harnesses listed in DIVERGENCES.md.

In this merged tree the text-level parser **is** present (P-016T): the oracle crate
contains the clean-room parser written from R-01/R-02/R-03, and `engine::ask`
cross-parses each side before the decider runs. An agreeing text parse makes the
witness `certified_from: "text"`. The Quartz day specials (`L`, `L-n`, `LW`,
`L-nW`, `nW` in day-of-month; `L`, `dL`, `d#k` in day-of-week) are read by the text
parser (P2-7). When the oracle does not model a construct (for example `@reboot` or
a zone prefix), the engine emits `W010` and certifies through the bridge IR with
`certified_from: "ir"`; that fallback is labelled, not hidden. A text/bridge
mismatch is `E902` with exit 7, not a certified witness. The executable checks are
`T-11-034`, `T-11-035`, `T-11-036`, `T-11-037` and `T-11-058`..`T-11-060`.

Certification still has two shared inputs, and this file must not overstate its reach:

- The oracle receives the parsed schedule. When the text parser accepts, the text
  reading is independently checked; when it rejects, the oracle sees only the bridge
  IR and the `W010`/`certified_from: "ir"` label says so.
- The DST policy rows are equal by construction after `T-11-030` compares the two
  independent tables. The oracle therefore checks the application of a row, not whether
  the row was read correctly from research. Independent evidence for the policy cells
  is the foreign harnesses recorded in `docs/DIVERGENCES.md`; an evidence label
  `foreign:<id>` is accepted only when that oracle is in the manifest with committed
  answers (the INN-05 lint checks this). The P-015 comparator runs the committed
  acceptance and UTC-membership answers; the deeper `next`/list comparison is still
  waiting for P-018 and is not claimed here.

## Evidence and divergence checks (INN-05/06/09)

- **INN-05.** Every non-judge edge row must declare `evidence` in
  {`hand`, `oracle`, `foreign:<id>`, `iana`, `spec`, `property`}, carry a derivation of
  at least 20 characters and a source; `spec` requires non-empty `cites`. A `hand`
  derivation must cite a source id (or show arithmetic, or carry an oracle stamp) and
  must not contain a transcript phrase. These checks are exercised on the real fixture
  set and on temporary bad TOML (`T-18-140`, `T-18-141`). Hand rows whose op is a
  decision (`eq`, `never` in this tree) are recomputed by the oracle: a not-equal row
  must differ at its witness and an equal row must have equal oracle fire sets over a
  bounded 400-day window; a mismatch prints both values and the derivation
  (`T-18-142`). The area floor fails an EC area with five or more all-hand rows
  (`T-18-143`). The evidence profile is computed by the test module and printed by
  `T-18-144`; the `evidence_profile` marker and the generated docs numbers are
  **P-034 docs-check's** job and are not claimed by this lane.
- **Pin (P2-5).** `chronotary pin` builds a judge row only after core `why` and the
  oracle's `fires_at` return the same boolean; the row carries `evidence = "oracle"`,
  `source = "oracle:chronotary-oracle"` and the policy row id. A disagreement is E900
  with both traces, and an oracle that cannot answer refuses instead of printing a
  row, so a pinned row is never just the core's own output.
- **INN-06.** The comparator's used-ruling set must cover every ruling in
  `fixtures/oracle/divergences.toml` (`T-17-024`); a mismatch matched by two selectors
  is a named double excuse (`T-17-025`); every `links.ec` must name an existing edge
  fixture id and every linked test id in `docs/DIVERGENCES.md` must exist in the
  sources (`T-17-026`); a `runtime-dependent` ruling must link a shipped policy row
  that actually prints runtime-dependent, and a `chronotary-bug-fixed` ruling needs a
  non-empty `links.ec` (`T-17-027`). An EC id may not be expected accepted in one row
  and refused in another. Each check has a synthetic bad-input test, and the real
  fixture/divergence/docs set passes.
- **INN-09.** `EC-DEC-029..031` are three `evidence = "spec"`, cited anti-law rows with
  the fixed demo `now`, and `T-18-125..127` check each one. AM-01 and AM-03 run through
  the CLI `eq` command and print a certified witness. AM-02 (cronie wildcard fold in
  `America/New_York`) is checked through the independent oracle witness and the core
  parse class now; its end-to-end CLI `eq` execution is blocked on P-019's zoned
  decider and is not claimed as a green CLI path in this lane.

## Refusals are named

The complete error-code registry is `docs/ERROR_CODES.md`, generated from the `codes!`
table. The decision-relevant refusals in this tree are:

| Situation | Named outcome | Executable guard |
|---|---|---|
| IANA-zone `eq`/`never` (and core `overlap`/`subset`) | `E101`, exit 4, until P-019 | `a_zoned_schedule_is_refused_until_the_zoned_decider_exists`; `zoned_eq_is_refused_with_e101_until_the_zoned_decider_lands` |
| `@reboot` in a time decision | `E201`, exit 8, with the side and echo | `t_10_024_*` |
| Spring's month-end `nW` rule | bridge certification unavailable (`CertifyError::Unsupported`); the text oracle has no Spring dialect | `dialect_spring` next/day tests; `to_oracle` returns unsupported for `DayNoGuard` |
| A runtime outside the selected dialect (for example `--dialect vixie --runtime k8s`) | `E204` | `EC-VIX-042`; all shipped runtimes are accepted by their dialect |
| Text oracle does not model a construct | `W010`, `certified_from: "ir"`, still certified through the bridge | `T-11-037` |
| Text/bridge disagreement | `E902`, exit 7, both field sets printed | `T-11-036`; `t_11_036_*` |
| Oracle disagrees with a core witness | `E900`, exit 7, both traces printed | `t_10_026_*`; witness unit tests |
| A policy cell is uncited | runtime-dependent evidence, exit 9; no witness | policy/evidence tests; `docs/DST_POLICY.md` later |
| Input/range/budget refusal | the stable `E0nn` code named in `docs/ERROR_CODES.md` (for example `E002` size, `E010` range, `E111` instant range, `E120` budget) | code-table and hostile tests owned by the modules that ship them |

`next`, `prev`, `list`, `count`, `translate`, `why`, `lint`, `scan`, `overlap` and
`subset` are not CLI commands in this tree (P-018/P-020/P-021/P-030/P-032). The absence
is a planned surface, not a verdict; no code or output is claimed for it here.

## Out of scope in this tree

The following plan items are **not merged in lane 19** and are not claimed as done by
this file: P-018 (occurrence engine and next/prev/list/count CLI), P-019 (zoned decider,
finite spans and the remaining contexts), P-020 (translator), P-021 (explain/why and
first lints), P-030 (full lint rules and silence matrix), P-031's scanner crate is
present but its CLI `scan` wiring and Recheck path are P-032; P-032/P-033 (full edge
driver, hostile suite, claims ledger, support matrix), P-034 (`check-history`,
`docs-check` markers, generated docs and CI wiring), P-035 (freeze sweep), P-040/P-042
(site, facts and deploy checks), P-041 (audit/rare), and P-045a/P-045 (final docs,
agreement command and release). The post-G-09 P2/STRETCH/OVERDRIVE queue is not open
here; its surfaces are absent, not silently approximated.

This lane adds no production parser/decider change. It adds test-only checks, the
three anti-law fixture rows, the cited evidence metadata on four existing parse rows,
two citation refinements on existing hand derivations, the T-11-030 policy-table
comparison, this document, and the decision log entry.

## What the audit proves and what it trusts (INN-03)

The audit is a second evaluation of a schedule's 400-year firing set, not a proof of
the parser or of the policy rows. `oracle::audit::cycle_days` walks all 146,097 days
with the oracle's own month lengths and month-scanning matcher, `time_set` builds the
second-of-day product, and `relate` compares the per-day products, counts and the
first differing day. `engine::ask::decide` compares that relation with the core
verdict and fails with `E903` (exit 7) on a disagreement. `selftest` re-derives 20
fixed pairs over the cycle with the same path.

The executable checks are `T-11-040`, `T-11-041`, `T-16-100`..`T-16-105`,
`T-16-108`, `T-16-125` and `T-16-126`; the hand counts on the oracle side are 97
February 29ths, 688 Friday the 13ths and 104,355 weekdays per cycle, and the
first-differing-day search is pinned by the `0 9` vs `0 10` and `0 0 1,15 * 5` vs
`0 0 1,15 * *` cases. The scope is UTC or one shared fixed offset with no year field
and no anchor; zoned, mixed-offset, year-field and anchored questions get registered
W008 (`AUDIT_NOT_APPLICABLE`) and keep their verdict and exit code.

The audit still trusts, and this file must not overstate:

- **The parsed schedule.** The audit receives the bridge `OracleSchedule` from core's
  parse. The text cross-parse has already run: when it agrees, the text and bridge
  readings are identical; when the text oracle rejects a construct (for example
  `@reboot` or a zone prefix), the engine has already emitted `W010` and the witness
  is labelled `certified_from: "ir"`. The audit therefore re-derives the evaluation of
  that schedule, not the reading of the text. `T-16-125` and `T-16-126` now pin the
  text certification of the Quartz `MON#1` input, and `T-16-100` pins the Quartz
  `L`/`W` audit pairs with no W010.
- **The shared calendar assumption.** Both sides use the 400-year Gregorian period
  (Theorem 1); the audit JSON states `shared_assumptions: ["400-year Gregorian
  period"]`.
- **No DST policy for the audited scope.** UTC and fixed offsets do not consult a
  policy row, so the audit does not re-check any DST cell; zoned questions are out of
  scope and labelled `zoned: not audited`.
- **`rare`.** The audit re-derives `firings_per_400y` and compares it with the core
  count. It also checks that an oracle count below 12 is not reported as `not_rare`.
  The longest-gap criterion remains core's computation (`RareVerdict.longest_gap_days`)
  and is not re-derived by the audit, so a core `RARE` with a count of 12 or more is
  allowed even when the oracle's count criterion alone would say `not_rare`; the
  `relation_oracle` label for `rare` is the count criterion. `T-11-041` and the
  selftest audit pairs check the counts 1,697 and 97.
- **Not a machine-checked proof.** The audit is an independent executable recomputation
  and a comparison; the claim is limited to the scope above, as C-29 words it.

If the audit disagrees, the engine returns `E903` with both relation labels, both
counts and the first differing day, and exits 7; it never prints the disagreeing
verdict. The first-differing-day check for `eq` not-equal also compares the cycle day
with the certified witness's day, so the audit and the witness cannot silently name
different days.
