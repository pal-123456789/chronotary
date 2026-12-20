# Testing guide

Chronotary's tests are layered by the question they answer. Every expected value
comes from a derivation, an oracle or a specification, never from pasting output.

## The pyramid

| Layer | Where | What it checks |
|---|---|---|
| Unit tests | next to the code in `crates/*/src` | fields, calendars, bit sets, parsers, policies and renderers |
| Edge fixtures | `fixtures/edge/` driven by `crates/*/tests/it/edge_driver.rs` | written inputs and expected values through the public API |
| Hostile suite | `fixtures/edge/hostile.toml`, `crates/chronotary-cli/tests/it/hostile.rs` | 80 hostile inputs plus EC-HOST-001..010; no panic and printable ASCII output |
| Properties and anti-laws | `crates/chronotary-core/tests/it/props.rs`, CLI `anti_laws.rs` | metamorphic rewrites, vacuity counters and the three AM laws |
| Oracle differential | `crates/chronotary-core/tests/it/oracle_differential*.rs` | core vs the independent oracle over committed answers |
| Meta-test | `crates/chronotary-core/tests/it/meta_edge_catalogue.rs` | every shipped edge id has a test and every test names a known id |
| Claims | `tests/claims.toml`, CLI `readme_claims.rs` | each README claim names live tests and unshipped claims are absent |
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
cargo xtask test-all                               # fmt, clippy, release suite, docs-check
```

`selftest` defaults to 60 cases, 20,000 differential checks, 200 witnesses and the
20 audit pairs (20,280 checks). `--checks 200000` is the deep run (200,280 checks).
`--hostile` runs the 90 hostile rows. The debug differential samples 10% of the
lines and one in sixteen small-scope strings; `full_run()` in the test helper makes
the release build run every line.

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
`tz/resolve.rs` and the dialect parsers. The formula is
`caught / (caught + missed + timeout)`, with timeout and unviable counts printed
beside it. The workflow is nightly/manual; no mutation score is claimed until a run
completes and its outcome is recorded. A surviving mutant needs a test or an
explanation in this file of why it is equivalent.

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
