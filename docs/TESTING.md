# Testing guide

Chronotary's tests are layered by the question they answer. Every expected value
comes from a derivation, an oracle or a specification, never from pasting output.

## The pyramid

| Layer | Where | What it checks |
|---|---|---|
| Unit tests | next to the code in `crates/*/src` | fields, calendars, bit sets, parsers, policies and renderers |
| Edge fixtures | `fixtures/edge/` driven by `crates/*/tests/it/edge_driver.rs` | written inputs and expected values through the public API |
| Hostile suite | `fixtures/edge/hostile.toml`, `crates/chronotary-cli/tests/it/hostile.rs` | 80 hostile inputs plus EC-HOST-001..010; no panic and printable ASCII output |
| Properties and anti-laws | `crates/chronotary-core/tests/it/props.rs`, `props_metamorphic.rs`, CLI `anti_laws.rs` | metamorphic rewrites, vacuity counters, MR-03/07/09/10 and the three AM laws |
| Oracle differential | `crates/chronotary-core/tests/it/oracle_differential*.rs` | core vs the independent oracle over committed answers |
| Meta-test | `crates/chronotary-core/tests/it/meta_edge_catalogue.rs` | every shipped edge id has a test and every test names a known id |
| Deferred classification | `tests/deferred_classification.toml`, `crates/chronotary-core/tests/it/deferred_classification.rs` | every deferred P0 id has one reason and a `covered_by` reference that resolves to an existing test prefix or repository path |
| Claims | `tests/claims.toml`, CLI `readme_claims.rs` | each README claim names live tests and unshipped claims are absent |
| Executable README | `crates/chronotary-cli/tests/it/readme_commands.rs` | every annotated README command returns its documented exit code and output, with its evidence class and determinism (T-21-005..008) |
| LSP protocol | `crates/chronotary-lsp/tests/it/protocol.rs` | the in-memory language server over `Connection::memory()`: diagnostics, hover, actions and limits |

## How to run each layer

```text
cargo test --workspace --locked                    # debug; the differential samples 10% of lines
cargo test --workspace --release --locked          # release; every differential line
cargo run --locked -p chronotary-cli -- selftest
cargo run --locked -p chronotary-cli -- selftest --hostile
cargo run --locked -p chronotary-cli -- selftest --checks 200000
cargo test -p chronotary-core --test it meta_edge_catalogue
cargo test -p chronotary-cli --test it readme_claims
cargo test -p chronotary-cli --test it readme_commands
cargo xtask test-all                               # fmt, clippy, release suite, docs-check
```

`selftest` defaults to 60 cases, 20,000 differential checks, 200 witnesses and the
20 audit pairs (20,280 checks). `--checks 200000` is the deep run (200,280 checks).
`--hostile` runs the 90 hostile rows. The debug differential samples 10% of the
lines and one in sixteen small-scope strings; `full_run()` in the test helper makes
the release build run every line.

## Deferred P0 ids and their enforced reasons

`docs/EDGE_CASES.md` keeps a "Deferred fixture wiring" table for P0 ids that are
documented by the plan but are not yet a fixture row or an integration doc link in
this tree. The final tree closes the earlier open-ended list: every remaining id has
exactly one `[[entry]]` in `tests/deferred_classification.toml` with an area, a
category, a prose reason and a `covered_by` value. The meta-test
(`t_18_149_every_deferred_id_has_an_enforced_classification`) reads both files and
fails when a deferred id has no entry, an entry names a shipped or absent id, the
reason is shorter than 30 characters, the category is unknown, or `covered_by`
does not resolve to an existing `t_mm_nnn*` test function prefix or repository
path. `t_18_150` is the negative test for a missing entry, a nonexistent test id
and a nonexistent path. The current snapshot is 669 shipped ids, 561 fixture rows,
224 integration doc-linked ids and 293 classified deferred ids.

The core edge driver also accepts the `tz` op (zone lookup with expected `W004`
warnings) and an optional `anchor` field on `next`/`prev`/`list`/`count`, so the
anchored `@every`, zone-lookup and time-zone error rows run through the same
`fixtures/edge/*.toml` path as every other case.

## Coverage gate (OD-06)

`cargo xtask cov-gate --summary summary.json --lcov lcov.info --out coverage.json`
runs the A-41 all-line thresholds and the harder OD-06 product-line gate: the
trailing `#[cfg(test)] mod tests` block of each core and oracle source file is
masked, both crates must reach 90.00 % product lines (9,000 basis points), each
measured file must reach the 70.00 % floor, and a file with a function body that is
absent from LCOV fails as unmeasured. `.config/coverage.toml` holds the gate numbers
and the exclusion list (empty). `cargo xtask cov-site` renders the line-by-line
static report; CI publishes it under `/coverage/`, and `cargo xtask cov-gate
--check-json docs/coverage.json` is the offline claim test. The committed snapshot,
the per-file table, the masking rule, exclusions and the exact local commands are
generated into `docs/COVERAGE.md` by `cargo xtask docs-check`.

## Measured times on the build machine

The release suite completed in about one minute in the P-035 `test-all` run
(Windows, release profile, warm target directory); the full `test-all` command also
runs clippy, rustfmt and `docs-check --verify`, which dominates wall time. The
debug workspace suite took about 7.8 minutes in the P-033 lane (465.5 s), dominated
by the core oracle/differential binary (319.8 s). The plan's under-five-minute debug
budget is therefore not claimed for this machine; the release profile is the fast
full run. The clean-checkout and release timings belong to CK-18-3 and are recorded
here rather than in the README first block.

## Evidence classes

Every fixture row carries `evidence`:

- `hand` — a derivation cites a source, shows arithmetic, or carries an oracle stamp.
- `oracle` — recomputed by the independent oracle.
- `foreign:<oracle>` — taken from a committed foreign implementation's answers.
- `iana` — derived from the IANA zone data.
- `spec` — stated by a cited specification or plan table.
- `property` — checked by a generated property test.

A `hand` derivation must not be a transcript of a run. The transcript-phrase lint
rejects `chronotary prints`, `the program prints`, `as observed`, `output is`,
`the tool says`, `copied from`, `pasted` and `chronotary output`. The triangulation
check recomputes hand rows for the ops the oracle can evaluate; the area floor
requires an area with five or more rows not to be all hand rows.

## Where expected values come from: pinning a judge row

`chronotary pin EXPR --at T --id EC-JDG-nnn` runs core `why` and the independent
oracle's `fires_at` and prints one TOML `[[case]]` row in the `why` schema only
when they agree. The row records `evidence = "oracle"`, `source =
"oracle:chronotary-oracle"` and a derivation naming the policy row. A disagreement
is E900, exit 7, with both traces and no row; a runtime-dependent instant is E205,
exit 8. The human appends the row to `fixtures/edge/judges.toml`; `pin` never
writes files. A judge row needs only `id`, `op`, the op's inputs and `expect`;
`derivation`, `source` and `evidence` are optional there but are checked when
present.

## Mutation scope

`.cargo/mutants.toml` scopes mutation testing to `cal/`, `decide/`, `occur/`,
`tz/resolve.rs`, the dialect parsers, `precheck.rs` and `cursor.rs`. The formula is
`floor(1000 * caught / (caught + missed + timeout))`, with timeout and unviable
counts printed beside it; timeouts count as not caught and unviable mutants stay
outside the denominator. The workflow is nightly, manual and push-to-main with a
dynamic 8..12-shard matrix, plus a four-shard PR diff job. The gate and report
commands are `mutants-gate`, `mutants-report` and `mutants-rekey`; the generated
report is `docs/MUTANTS.md`. No mutation score is claimed until a full run
completes and its summary is recorded. Every surviving mutant is listed in
`docs/MUTANTS.md`: either killed by a deterministic test or recorded as
equivalent in `tests/mutants-triage.toml` with a human-reviewed argument.
`docs-check` reads the four markers from `docs/mutants/summary.json`.

## small_scope (INN-04)

`crates/chronotary-core/tests/it/small_scope.rs` enumerates every single-field
string of length 1..4 over the documented alphabets (`0123456789*,-/` for numeric
fields, `ABCDEFGJLMNOPRSTUVYabcdefgjlmnoprstuvy` for month names and
`ADEFHIMNORSTUWadefhimnorstuw` for weekday names) in each Tier-A dialect; DOM ×
DOW × month atoms are compared against the oracle over all 146,097 days, and the
equal-day-set census checks `eq` inside classes and between neighbours. Release
runs the exhaustive set in under 20 seconds; debug uses the deterministic 1-in-16
stripe via `full_run()`. The result is `target/chronotary/small_scope.json`:
<!--V:small_scope_strings-->1579682<!--/V--> strings, <!--V:day_rules-->1243<!--/V-->
day rules over 146,097 days and <!--V:census_classes-->1091<!--/V--> census classes;
failures, if any, are written to `target/chronotary/small_scope_failures.txt`.
The `audit_minute_sweep` deep check is still pending. The audit group, hostile
suite, meta-test and claims ledger run by default.

## Differential fuzzing (OD-03)

`fuzz/` is a separate workspace (empty `[workspace]`, `cargo-fuzz` metadata) with
three libFuzzer targets. Each target is five lines over the one shared kit,
`crates/chronotary-engine/tests/support/diffkit.rs`, which the targets include
with `#[path]` and the stable replay test includes with a relative path.

| Target | Compares |
|---|---|
| `diff_parse` | core `parse` against the oracle's clean-room `text::parse_text`; both sides accepting must also make `cross_parse` agree |
| `diff_next` | core `contains`, `next` and `prev` against oracle `fires_at`/`fire_set` on 16 instants: the input, ±1 s, the next four zone transitions ±1 s, and five instants derived from the input bytes |
| `diff_eq` | core `decide_eq` (with `OracleCertifier`) against oracle `audit::relate` and the earliest oracle difference, for UTC and fixed offsets |

The decoder is hand-written and total: byte 0 picks one of the five
oracle-modelled dialects, byte 1 a shipped runtime, byte 2 one of nine zones,
bytes 3-10 the instant in `1970-01-01 ..= 2199-12-31`, and the rest builds 5 or 6
fields of 1-3 items from a token table, with one raw byte per 16 items so invalid
text is produced too. `diff_eq` mutates the text (equivalent rewrites or a
one-token change) so equality is exercised on both equal and unequal pairs.

Every skip is an exact documented reason: `core limit` (E002, E009, E120),
`oracle unmodelled` (the oracle's documented `macro` and `TZ=`/`CRON_TZ=` prefix
gaps), `rd` (an uncited runtime policy cell) and the out-of-scope `year field`,
`eq zone` and `eq other`. A `ParseRejected` outside that list is a mismatch, never
a skip: a blanket skip would hide the parse bugs this target hunts. OD-03.E1
(`quartz 0 0 12 L * ?`) predates P2-7; because P2-7 is merged the honest result
is `Agree`, and the test asserts that instead of the pre-P2-7 skip.

The committed corpus is `fixtures/fuzz-corpus/{diff_parse,diff_next,diff_eq}/`.
It is hand-seeded, not `cargo fuzz cmin` output, and no fuzz run has been recorded
in this lane; the first green `fuzz.yml` run is what turns the workflow badge into
evidence. Regressions are named `regress-<EC id>` and replay in
`cargo test -p chronotary-engine --test it fuzz_replay`; T-18-213 checks every such
name against `docs/EDGE_CASES.md`.

Triage table (empty until a run produces a crash):

| Input | Target | EC id | Cause | Fix commit |
|---|---|---|---|---|
| - | - | - | no finding recorded | - |

CI: `.github/workflows/fuzz.yml`, ubuntu, `timeout-minutes: 30`, three targets at
`-max_total_time=300 -timeout=10 -rss_limit_mb=2048 -max_len=512`,
`--sanitizer none --debug-assertions`, `cargo-fuzz 0.13.2` and the
`nightly-2026-12-15` toolchain. Locally (WSL, 4 GB) add `-workers=1
-rss_limit_mb=1536`. Triage: `cargo fuzz tmin <target> <artifact>`, classify as
panic / mismatch / timeout, add the EC row and the `regress-<EC id>` input in one
commit. The replay test is part of `cargo test --workspace`, so a judge without
nightly Rust still runs every kept input.

## Kani

`crates/chronotary-core/src/proofs.rs` holds the OD-04 bounded proofs. The module is
compiled only under `#[cfg(kani)]`, so an ordinary `cargo test`, clippy or rustdoc
never builds it. The CI job is `.github/workflows/kani.yml` (one matrix group per
harness family, `kani-version` 0.68.0, run from `crates/chronotary-core`). The
registry test `cargo test -p xtask --test kani_registry` fails if a proof is missing
from this table, a table row names no proof, or a harness is matched by zero or two
matrix groups.

| Harness | Property | Domain | Unwind | Solver | Measured |
|---|---|---|---|---:|---|---|
| `kani_civil_anchors` | 1970-01-01 = 0, 2000-03-01 = 11,017, both domain bounds, weekday 4 and 5 | concrete | — | default | not run locally |
| `kani_civil_round_trip_from_date` | `civil_from_days(days_from_civil(y,m,d)) == (y,m,d)` | -9999..=9999, valid month and day | — | kissat | not run locally |
| `kani_civil_round_trip_from_day` | `days_from_civil(civil_from_days(z)) == z` and a valid date | -4,371,587..=2,932,896 | — | kissat | not run locally |
| `kani_civil_successor` | the next calendar date is exactly day `z + 1`, across month and year ends | same date domain, `y < 9999` | — | kissat | not run locally |
| `kani_period_400_years` | `days_from_civil(y+400,m,d) - days_from_civil(y,m,d) == 146,097` | `y <= 9599`, valid month and day | — | kissat | not run locally |
| `kani_year_length` | one year is `365 + is_leap(y)` days | -9999..=9998 | — | kissat | not run locally |
| `kani_leap_rule` | the leap rule and the written-out month table | -9999..=9999, months 1..=12 | — | default | not run locally |
| `kani_weekday_successor` | `weekday_iso(z+1) == weekday_iso(z) % 7 + 1` and 1..=7 | -4,371,587..=2,932,895 | — | default | not run locally |
| `kani_cycle_round_trip` | `unix_day_of(cycle_index(z), cycle_day(z)) == z` and `cycle_day(z) < 146,097` | -4,371,587..=2,932,896 | — | kissat | not run locally |
| `kani_floor_div_mod` | `a == b*floor_div(a,b) + floor_mod(a,b)` and `0 <= floor_mod(a,b) < b` | `\|a\| <= 2^40`, `b` in {7, 400, 86,400, 146,097} | — | kissat | not run locally |
| `kani_bits60_ops` | insert/membership/scan/count agree with the masked raw word | every masked `Bits60` word, every `u8` value | 65 | default | not run locally |
| `kani_bits24_ops` | insert/membership/scan/count agree with the masked raw word | every masked `Bits24` word, every `u8` value | 65 | default | not run locally |
| `kani_bits31_ops` | insert/membership/scan/count agree with the masked raw word, I-02 holds | every masked `Bits31` word, every `u8` value | 65 | default | not run locally |
| `kani_bits12_ops` | insert/membership/scan/count agree with the masked raw word, I-02 holds | every masked `Bits12` word, every `u8` value | 65 | default | not run locally |
| `kani_bits7_ops` | insert/membership/scan/count agree with the masked raw word, I-02 holds | every masked `Bits7` word, every `u8` value | 65 | default | not run locally |
| `kani_tod_next` | `Some(t)` is in range, in the sets and minimal; `None` means no later second is in the sets | symbolic hour/minute/second sets, `sod < 86,400` | 70 | default | not run locally |
| `kani_instant_no_overflow` | `day*86,400 + sod - offset` with `checked_*` is `Some` | day domain, `sod < 86,400`, `\|offset\| <= 93,600` | — | default | not run locally |
| `kani_count_no_overflow` | `days * per_day` is `Some` in `u64` | `days <= 146,097,000`, `per_day <= 86,400` | — | default | not run locally |

The table starts from the OD-04.3 estimates and the design's division-heavy solver
rule. No harness was run on the build machine: Kani and CBMC are not installed, and
`cargo kani setup` takes hours, so the design runs Kani only in CI. The measured
column therefore says `not run locally` until the first green `kani` run replaces it
with the real matrix times; no time or result is fabricated.

The claim row is pending: "The date formulas behind the 400-year proof, the weekday
rule and the five field bitsets (seconds to weekdays; not the 146,097-day `DaySet`)
are proved with the Kani model checker for every date from
<!--V:kani_year_min-->-9999<!--/V--> to <!--V:kani_year_max-->9999<!--/V--> and
every field value, including the absence of overflow." `tests/claims.toml` keeps
C-51 `shipped = false` until the `kani` CI job is green; the byte-identical claim in
`README.md` is added only by that flip. Backing tests: `kani_registry` (T1/T2) and
the E1-E12 unit tests (T3); the deliberate T5 harness is under
`#[cfg(kani_selfcheck)]` and never runs in CI.

Not proved: `DaySet` (146,097 bits in 2,283 words is too large for a symbolic
model). Its word operations stay covered by the small-scope checks and the MOD-07
proptests. If Kani cannot build the core crate on its pinned toolchain, the design's
fallback is `verify/kani-shim/`, a separate workspace that includes the same
`cal/civil.rs`, `cal/cycle.rs` and `ir/bits.rs` source files; that fallback is not
present because it has not been needed yet.

## Metamorphic laws (P2-4, INN-09)

`crates/chronotary-core/tests/it/props_metamorphic.rs` holds T-18-160..163. Each
proptest fixes its seed with `RngSeed::Fixed`; the shared generators
`arb_expr(dialect)` and `arb_window()` live in `tests/common/mod.rs` and emit plain
numeric schedules and half-open windows at or after 2200-01-01 UTC. The laws
rewrite text, never the IR:

- MR-03 (T-18-160): month and weekday names and numbers (including Vixie DOW 7 = SUN
  and Quartz DOW 1-7) give equal schedules; the oracle agrees over the window.
- MR-07 (T-18-161): a schedule's fire set equals its shift by 146,097 days in UTC,
  and in the 15 stable IANA zones for windows at or after 2200.
- MR-09 (T-18-162): plain Vixie text embedded in Quartz (`?` in the spare day field,
  DOW renumbered) and plain Quartz text with second 0 embedded in Vixie keep the same
  fire set, checked by `decide_eq` and independently by the oracle; `translate` is
  not called.
- MR-10 (T-18-163): a robfig/k8s 5-field text equals the Spring 6-field text with a
  leading `0` second and the same DOW numbering, for generated schedules where one
  day field is exactly `*` (robfig star-bit AND = Spring AND), rewriting a DOW `*/n`
  star step to `0-6/n`. Chronotary's k8s/robfig dialect is robfig `ParseStandard`
  (5 fields; 6 fields is EC-K8S-030), so the shipped seconds-first Spring grammar is
  the 6-field side; this product boundary is documented, not hidden.

Each law has a 30% vacuity floor on cases that actually exercise the rewrite. C-36
still names the three AM anti-law rows EC-DEC-029..031; P2-4 adds law tests, not a
new claim.

## Executable README (P2-3, INN-12)

`crates/chronotary-cli/tests/it/readme_commands.rs` holds T-21-005..008
(EC-DOC-005..007). Every fenced block in `README.md` whose first line is
`$ chronotary ...` and that carries a
`<!--run exit=N [evidence=CLASS] [contains="TEXT"] [trimmed]-->` annotation on the
line directly above is run directly, with the double-quote shell-words splitter
and no shell. The test asserts the exit code, the whole stdout (trailing
whitespace trimmed), `contains=` for `trimmed` or `<details>` blocks, and the
`evidence:` class word when `evidence=` is present. T-21-008 runs every annotated
command twice and compares stdout and exit code. A dangling annotation, or an
unannotated `$ chronotary` block outside `<details>`, fails naming the README
line. Executable documentation is prior art (trycmd, cram), never claimed as new.
