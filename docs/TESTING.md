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

## Mutation scope

`.cargo/mutants.toml` scopes mutation testing to `cal/`, `decide/`, `occur/`,
`tz/resolve.rs` and the dialect parsers. The formula is
`caught / (caught + missed + timeout)`, with timeout and unviable counts printed
beside it. The workflow is nightly/manual; no mutation score is claimed until a run
completes and its outcome is recorded. A surviving mutant needs a test or an
explanation in this file of why it is equivalent.

## Not in this tree

INN-04's bounded-exhaustive `small_scope` test and the `audit_minute_sweep` deep
check are not built; the deep job names them as pending. `cargo xtask test-all`
still checks the complete current suite. The audit group, hostile suite, meta-test
and claims ledger are built and run by default.
