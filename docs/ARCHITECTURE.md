# Chronotary architecture

Chronotary is a notary for cron: it answers exact questions about when schedules fire,
with a proof or a certified counterexample. It is a pure function from
`(text, dialect, runtime, zone, instant)` to answers; only the CLI and scanner do I/O.

## Crates (P-000 skeleton)

| Crate | Role | I/O |
|---|---|---|
| `chronotary-core` | parsers, IR, calendar, zones/DST, occurrences, decider, translate, explain, lint | none |
| `chronotary-oracle` | independent naive oracle; no core, jiff, chrono or chrono-tz | none |
| `chronotary-engine` | the one place that joins core and oracle | none |
| `chronotary-scan` | repository walk, extraction and text/JSON/SARIF reporters | yes |
| `chronotary-cli` | `chronotary` binary; arguments, rendering, exits, selftest, demo | yes |
| `xtask` | repository automation | yes |

The dependency arrows are enforced by `cargo xtask check-deps` in a later prompt.
The oracle never depends on core, jiff or chrono; the engine depends on core, oracle and
jiff only to name `jiff::Timestamp`; scan and cli never depend on each other.

## P-000 file map and R-5 extras

The file map follows `MOD-00 §4` plus the R-5 extension in A-52. Extra files added at
P-000, outside the literal MOD-00 §4 list, are:

- `.gitignore` — ignores `/target/`, `/out/`, `/web/pkg/` and editor backups.
- `crates/chronotary-core/src/dialect.rs` — the public `Dialect`/`Runtime` enums and
  `default_runtime`/`allowed_runtimes` from MOD-00 §5.1 (needed before P-001/P-003).
- `crates/chronotary-core/src/tz/mod.rs` — module wiring for `ZoneSpec`.
- `crates/chronotary-core/src/tz/zone.rs` — `ZoneSpec` from MOD-00 §5.4 (needed by P-003).
- `fixtures/oracle/civil40.csv` — the 40 hand-derived civil dates read by the oracle's
  T-11-011 (P-002, R-5).

`AGENTS.md` is a verbatim copy of `kickoff/AGENTS.md`; it is not project code.
The repository contains no generated site output; `out/` and `web/pkg/` are ignored.

## P-004B file map additions

The CLI shell files are the MOD-00 §4 entries `crates/chronotary-cli/src/{main.rs,
args.rs, render.rs, exit.rs, commands/mod.rs, commands/parse.rs, commands/version.rs}`.
The integration test files `crates/chronotary-cli/tests/it/{main.rs,cli_exit_codes.rs,
edge_driver.rs}` are R-5 test files. `edge_driver.rs` is the CLI-side counterpart of the
core `edge_driver.rs` named by MOD-18.
`fixtures/edge/parse.toml` is an R-5 fixture file with 46 parse rows: the 40 P-005 rows
(30 EC-VIX, 5 EC-MAC, 5 EC-LEX) plus the six P-010 rows (EC-VIX-042 and
EC-POSIX-001..005). Every row carries `evidence` and a checkable `derivation`.

## P-006 file map additions

- `crates/chronotary-core/src/certify.rs` — `Certifier` and `CertifyError` (MOD-00 §4, §6).
- `crates/chronotary-oracle/src/{zone.rs, step.rs, adapter.rs, rows.rs, explain.rs}` —
  the UTC-stepping oracle, its own policy rows and its trace (MOD-00 §4, MOD-11 §18).
- `crates/chronotary-engine/src/bridge.rs` — `OracleCertifier` and `to_oracle`.
- `xtask/src/{check_deps.rs, smells.rs}` — the dependency check and the warn-only smell sweep.
- `docs/CONTRIBUTING.md` — the CQ-11 convention block copied verbatim from MOD-00 §10.

## P-007 file map additions

- `crates/chronotary-core/src/cal/{mod.rs,civil.rs,cycle.rs,dayrule.rs,dayset.rs}` —
  Hinnant civil-date arithmetic, 400-year cycle constants, day-rule masks, the 146,097-bit
  DaySet and finite-span lists (MOD-00 §4, MOD-07).
- `crates/chronotary-core/src/ir/canon.rs` — adds the crate-internal `day_key` used by the
  DaySet cache; the IR canonical encoding stays the single day-rule source.

## P-012 file map additions

- `xtask/src/gen_queries.rs` — `cargo xtask gen-queries [--seed <u64>]`: writes the six
  `fixtures/oracle/queries/*.jsonl` files, assigns `Q-<set>-nnnnnn` qids and prints each
  file's row count and SHA-256. The default seed is `20261218`; a usage error exits 64.
- `xtask/src/rng.rs` — SplitMix64 (MOD-17 §18.1) and its pinned T-17-033 vector.
- `xtask/src/zones.rs` — the stable and DENY zone lists used by query generation and,
  later, by the comparator.
- `fixtures/oracle/queries/{vixie,k8s,quartz,dst,accept,rare}.jsonl` — the generated
  query records. Each record is the MOD-00 §8.3 query shape plus the provenance keys
  `evidence`, `derivation` and (optional) `cites`; witness rows carry `witness:<name>`
  tags, and EC rows carry `ec:<id>` tags. Every file is byte-identical on a rerun with
  the same seed. At seed `20261218` the generator prints 3,000 vixie, 2,000 k8s,
  2,500 quartz, 4,112 dst, 1,500 accept and 200 rare rows. The dst grid is 4,104 rows:
  the 2026f tzdata has 168 transitions in 2024-2030 for the twelve stable zones and
  three Pacific/Apia transitions in 2011 (the plan's §18.2 estimate assumed one), plus
  four EC extras and four witness rows.

## P-012 S2 file map additions

- `oracles/python/run.py` — the Python harness for cronsim 2.9 and croniter 7.0.0. It
  reads query JSONL from stdin or file arguments, emits a manifest line per oracle and
  answer JSONL to stdout, refuses a wrong package version, and has a `--self-test` with
  12 pinned behaviour checks. It never writes files or calls the network.
- `oracles/python/requirements.txt` — hash-pinned Python packages and licence notes
  (cronsim BSD-3-Clause, croniter MIT, python-dateutil Apache-2.0/BSD, tzdata
  Apache-2.0). The packages themselves are never committed.
- `oracles/README.md` — the install, provenance, licence, profile and regeneration notes
  for the harnesses; it also records the canonical query-file order used for
  `queries_sha256`.
- `fixtures/oracle/answers/cronsim-2.9.jsonl` — 13,312 cronsim answers (one per query).
- `fixtures/oracle/answers/croniter-7.0.0.jsonl` — 26,624 croniter answers (two profiles
  per query).
- `fixtures/oracle/manifest.json` — the aggregated answer-file manifest: the six query
  files with row counts and SHA-256, the combined `queries_sha256`, and for each oracle
  its manifest line plus `answer_file`, `answer_lines` and `answers_sha256`.

Each answer record is the MOD-00 §8.3 shape with one added `profile` key. A single
answer file per binding oracle id keeps the tree at `answers/<oracle>.jsonl`; the
croniter profiles are distinguished by that key. The first line of every answer file is
a `kind = "manifest"` record carrying the script, requirements and query digests.

## Explain every part (R7)

This section grows with each merged module. For every module, the human can explain:
what it owns, what it depends on, which invariant makes it exact, which hostile inputs
it refuses, and which test proves each claim.

- **core**: no I/O and no clock; `now` is always a parameter.
- **oracle**: a second, deliberately naive implementation with a different time-zone
  library; it certifies or refutes core's answers.
- **engine**: the only place that joins the two; CLI and wasm call it.
- **scan**: bounded repository walk; all user bytes are escaped before output.
- **cli**: thin rendering and exit-code layer; it contains no schedule logic.
