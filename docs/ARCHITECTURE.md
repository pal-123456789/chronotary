# Chronotary architecture

Chronotary is a notary for cron: it answers exact questions about when schedules fire,
with a proof or a certified counterexample. It is a pure function from
`(text, dialect, runtime, zone, instant)` to answers; only the CLI, the scanner and the
LSP server do I/O.

## Crates (P-000 skeleton)

| Crate | Role | I/O |
|---|---|---|
| `chronotary-core` | parsers, IR, calendar, zones/DST, occurrences, decider, translate, diff, explain, lint | none |
| `chronotary-oracle` | independent naive oracle; no core, jiff, chrono or chrono-tz | none |
| `chronotary-engine` | the one place that joins core and oracle | none |
| `chronotary-wasm` | JSON-in/JSON-out wasm exports (`version`, `decide`, `explain`, `lint`, `translate`, `occurrences`) over core and the engine certifier | none |
| `chronotary-scan` | repository walk, extraction and text/JSON/SARIF reporters | yes |
| `chronotary-cli` | `chronotary` binary; arguments, rendering, exits, selftest, demo | yes |
| `chronotary-lsp` | `chronotary-lsp` binary; LSP 3.17 over stdio: scanner diagnostics, hover, proved quick fixes | yes (stdio; only open buffers) |
| `chronotary-verify` | `chronotary-verify` binary; re-checks a `chronotary/cert/v1` certificate using only the oracle (no core, jiff or engine) | yes (the certificate file) |
| `xtask` | repository automation | yes |

The dependency arrows are enforced by `cargo xtask check-deps` in a later prompt.
The oracle never depends on core, jiff or chrono; the engine depends on core, oracle and
jiff only to name `jiff::Timestamp`; scan and cli never depend on each other. The LSP
server depends on core and scan (plus `lsp-server`, `lsp-types`, `serde_json` and the
`jiff::Timestamp` type of core's `explain` API), never on the CLI or the oracle, and
never on tokio.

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

## P-014 file map additions

- `oracles/go/{main.go,go.mod,go.sum}` — the robfig v3.0.1 harness, its module pin
  (`h1:WdRxkvbJztn8LMz/QEvLN5sBU+xKpSqwwUO1Pjr4qDs=`) and the `TZ=` prefix call.
- `oracles/java/{QuartzOracle.java,PINS.txt}` — the Quartz 2.5.2 harness and its jar pin
  (SHA-256, SHA-1, MD5, URL, licence); the jar is not committed.
- `oracles/README.md` — provenance, licences, the 2026f `ZONEINFO` zip recipe, the answer
  record shape and the EC-QZ-079 measurement.
- `fixtures/oracle/answers/{robfig-v3.0.1,quartz-2.5.2}.jsonl` — committed answers for
  the k8s (2,000 rows) and quartz (2,500 rows) query files. Each file starts with its
  manifest line; `queries_sha256` equals the committed query file.

## P-015 file map additions

- `fixtures/oracle/divergences.toml` — the machine copy of the divergence rulings the
  comparator applies. Each `[[ruling]]` has an id, kind, selector, citation and optional
  links; the P-015 selectors cover the accepted/refused and UTC-membership mismatches.
- `fixtures/oracle/manifest.json` — gains the `robfig-v3.0.1` and `quartz-2.5.2`
  entries that P-014 omitted (answer lines, file hashes, sets, pins, runtime and tzdata).
- `crates/chronotary-core/tests/it/{main.rs,oracle_fixtures.rs,oracle_membership.rs,
  oracle_differential_parse.rs}` — R-5 integration-test files: fixture loading and
  SHA-256 freshness checks, the profile mapping, the UTC membership check under the
  profile's DST row, and the comparator test that prints the oracle x set table.
- `crates/chronotary-core/Cargo.toml` and `Cargo.lock` — test-only dev-dependencies
  `serde_json` and `sha2`, both already workspace-pinned, for answer JSONL and fixture
  digests (deviation from the literal CARGO-MANIFESTS §2 dev list; recorded in
  `docs/DECISIONS.md`). Core's normal dependency graph and parsers are unchanged.
- `crates/chronotary-core/src/dialect_vixie.rs` — the uppercase `WED` fix: a three-letter
  name is read before the single-letter Quartz `W` check (`fix(core/vixie)`, EC-VIX-014).
- `crates/chronotary-core/tests/it/main.rs` starts with the standard integration-test
  allow list plus `clippy::disallowed_methods`, because the comparator reads committed
  fixture files. The runtime remains I/O-free; this allowance is test-only.
- `docs/DIVERGENCES.md`, `docs/DECISIONS.md`, `docs/GATES.md` and `NOTES-FOR-HUMAN.md`
  record the rulings, measured counts, deviations and the cronsim Apia finding.

## P-016T file map additions

- `crates/chronotary-oracle/src/text.rs` — the clean-room split-and-expand text parser
  (MOD-00 §4, MOD-11.8; NN-18). It is written only from R-01, R-02 and R-03.
- `crates/chronotary-oracle/tests/it/{main.rs,text.rs}` — R-5 test files: the T-11-033 hand
  table, T-11-046..048 parser points, and the T-11-039 clean-room guard.
- `crates/chronotary-engine/src/textcheck.rs` — `CrossParse` and `cross_parse` (MOD-00 §5.7).
- `crates/chronotary-engine/tests/it/{main.rs,textcheck.rs}` — R-5 test files: T-11-034..038
  bridge-versus-text checks and the T-11-038 rejection-agreement report.
- `crates/chronotary-engine/src/ask.rs` — the one decision path (`decide`, `PairQuestion`,
  `SideReq`, `DecideOut`): parses each side, runs the text cross-parse, then calls core's
  decider with the `OracleCertifier` when certification is on.
- `crates/chronotary-engine/tests/it/ask.rs` — R-5 test file: T-11-036/037 assertions at
  the engine boundary.
- `crates/chronotary-cli/tests/it/textcheck.rs` — R-5 test file: T-11-036 quartz trace and
  shifted-bridge E902 exit-7 assertions, plus T-11-037 W010/IR-fallback assertions through
  the binary.
## P-017 file map additions

- `fixtures/dst/{VERSION,truth_table.jsonl,gen.md}` - R-5 fixture files: the
  MOD-00 8.3 transition truth table (163 rows from R-05 2.6.2, tzdata 2026f), its
  version marker and provenance note.
- `fixtures/dst/policy_cells.toml` - R-5 fixture file: the seven shipped policy rows
  and 49 resolve() cases covering every non-None DST cell (the Spring row was added by
  ST-6).
- `crates/chronotary-core/tests/it/{main.rs,dst_truth.rs,policy_cells.rs}` - R-5
  test files: T-08-051, T-17-020 and the policy-cell truth-table tests.

## P-011 file map additions

- `crates/chronotary-core/src/dialect_quartz.rs` — the Quartz 2.5.2 parser (MOD-00 §4,
  MOD-05 S1-S4). `dialect.rs` dispatches `Dialect::Quartz` to `parse_quartz`.
- `fixtures/edge/quartz.toml` — R-5 fixture file with the P-011 Quartz parse rows
  (EC-QZ-001..046, 055, 056, 061..077, the Quartz side of EC-QS-002/005/010, and
  EC-IR-006). Every row carries `evidence` and a checkable `derivation`. Next-date and
  count rows stay for MOD-09.
- `docs/DIVERGENCES.md` gains the `DIV-QZ` rows for the strict-grammar refusals.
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

## P-008 file map additions

- `crates/chronotary-core/src/decide/{mod,evidence,source,utc,fixed,witness}.rs` — the
  certified UTC/fixed equality decider, its evidence/refusal types and the witness
  (MOD-10 S1-S3 + S7). The zone variants remain P-019.
- `crates/chronotary-cli/src/commands/{eq,never}.rs` — the `eq` and `never` commands;
  `crates/chronotary-cli/src/{instant,selftest}.rs` — the `--now` parsing and the
  selftest skeleton.
- `crates/chronotary-cli/tests/it/decide_cli.rs` — the 16 CLI decide tests;
  `crates/chronotary-core/src/decide` carries the 47 core decide tests.
- `fixtures/edge/decide.toml` — the 8 P-008 decide rows with evidence and derivations.
- `.github/workflows/ci.yml` — the selftest step added by P-008.

## P-019R file map additions

- `.github/workflows/release.yml` — the reusable release workflow: windows-msvc and
  linux-musl builds, the two A-45 macOS legs, the site tarball and `SHA256SUMS`, the
  build-provenance attestation and the GitHub release (MOD-00 §4, DEPLOY-PLAN §12.2).
- `.github/workflows/ci.yml` — the `xtask` job (`check-deps`, `check-workflows`,
  `check-fixture-flips`), the tag-only `release` job and the widened `pages` needs gate.
- `xtask/src/check_workflows.rs` where the workflow checks and the T-20-018..021 unit
  tests live; `xtask/src/check_fixture_flips.rs` is the A-48 DM-6 fixture-flip check with
  its unit tests. Both files are in the MOD-00 §4 tree; no new `.rs` file is unlisted.
## P-009 file map additions

- `crates/chronotary-core/src/json.rs` — the shared output structs of MOD-00 §8
  (`EqOut`, `NeverOut`, `VersionOut`, `ErrorDocument` and their helpers), behind the
  `serde` feature. The CLI, the engine boundary and the wasm crate serialize the same
  types so the CLI and wasm JSON cannot drift.
- `crates/chronotary-wasm/src/{lib.rs,req.rs}` — the P-009 wasm slice (`version` and
  `decide` for `eq`/`never`) and its serde request structs (MOD-00 §4, MOD-19). The
  `engine::ask` path, `explain`, `occurrences` and the remaining exports stay P-016T/P-040.
- `crates/chronotary-cli/tests/it/wasm_parity.rs` — the R-5 test file for T-19-007
  (`chronotary eq --format json` versus `chronotary_wasm::decide`) and the never parity
  check. `crates/chronotary-cli/Cargo.toml` gains the allowed A-43 dev-dependency.
- `xtask/src/{wasm.rs,web_check.rs}` — `cargo xtask wasm [--site <dir>]` (lockstep check,
  wasm build, bindgen, hashed layout, `build.json`, `boot.js`) and
  `cargo xtask web-check <site dir>`.
- `web/{boot.js,app.js,style.css}` — the stable loader and the minimal P-009 page; the
  full playground page is P-040. `web/index.html` moved from the G-01 placeholder to a
  shell that loads only `./boot.js`.
- `.github/workflows/ci.yml` — the placeholder `site` job is replaced by the wasm build,
  `web-check`, notes artifact and site artifact; `facts` and the full deploy-smoke job
  remain P-042.
## P-040 file map additions

- `crates/chronotary-wasm/src/{lib.rs,req.rs}` — the full P-040 boundary: `version`,
  `decide` (eq/overlap/subset/never/rare), `explain`, `lint`, `translate` and
  `occurrences` (at most 2,000 firings). `decide` and `explain` call
  `chronotary_engine::ask`; `translate` certifies through the engine's
  `OracleCertifier`; there is no bridge copy in the crate. Request shapes are in
  `docs/WASM_API.md`.
- `crates/chronotary-core/src/json.rs` — the shared `PairDecisionOut`, `NeverOut`,
  `RareOut`, `DecisionOut`, `TranslateOut`, `LintOut` and `OccurrencesOut` documents
  with their constructors. The CLI and the wasm crate serialize the same structs, so
  their JSON cannot drift.
- `crates/chronotary-engine/src/ask.rs` — `DecideOut::document` maps one engine answer
  to the shared `chronotary/decide/v1` document for both the CLI and wasm.
- `web/{index.html,app.js,style.css,timeline.js,tape.js}` — the offline playground: the
  form, the verdict/evidence/witness/explain/next/lint/translate panels, the `#s=`
  share hash, the six binding example links with the demo clock, the internal-error
  guard (E901, sessionStorage, Reload, disabled Go), the `computing...` paint wait and
  the auto-run of example 1 on an empty hash. The 2D tape (`#tape-canvas`,
  `#tape-summary`) uses the witness-centered or next-24-hour `occurrences` window;
  the ST-5 30-day timeline (`#timeline-canvas`, 30 day rows × 1,440 UTC minutes
  scaled to 720 px) and 24x7 heatmap (`#heatmap-canvas`, local weekday × hour) call
  the existing `occurrences` export for each populated schedule.
  `web/timeline.js` holds the pure binning functions (`timelineMarks`, `localClock`,
  `heatmapCells`) and `web/tape.js` the pure wall-clock geometry (`tapeWindow`,
  `tapeTransitions`, `tapeAnchor`, `tapePieces`, `tapeSide`, `tapeTracks`,
  `tapeSummary`); `app.js` draws the three canvases and fills the text legends and
  aria labels through `textContent`. There is no DOM node per firing, no new network
  request and no new wasm export.
- `crates/chronotary-cli/tests/it/wasm_parity.rs` — byte-for-byte parity for decide
  (eq/overlap/subset/never/rare), explain (success and E045 error), translate (proved
  and refused) and occurrences versus `list --format json`.
- `xtask/src/web_check.rs` — the internal-error guard, the six example links, the
  binding element ids, the 40 zones, the demo clock in the six examples, the 2D tape
  and the ST-5 timeline/heatmap canvases, assets, legends, truncation text and
  pure-function markers.
- `.github/workflows/ci.yml` — the site job checks that `getrandom` is absent from the
  wasm dependency graph.
- `docs/WASM_API.md` — the JSON request shapes and response schema ids of the six
  exports.
## P-031 file map additions

- `crates/chronotary-scan/src/{lib.rs,walk.rs,classify.rs,meta.rs,finding.rs}`,
  `extract/{mod.rs,gha.rs,k8s.rs,crontab.rs}` and
  `report/{mod.rs,text.rs,json.rs,sarif.rs}` implement the MOD-00 section 4 scan tree.
- `crates/chronotary-scan/tests/it/{main.rs,scanner.rs}` are R-5 integration tests
  (end-to-end scan, Recheck double, reporters and trap/clean controls).
- `fixtures/schema/sarif-2.1.0.json` is the official OASIS SARIF 2.1.0 schema
  (draft-07), used by T-15-031 and T-15-049.
- `examples/trap-repo/**` and `examples/clean-repo/**` are fixture data re-typed from
  `specs/TRAP-REPO-SPEC.md`; the trap repo's `user.crontab` stays CRLF through
  `examples/** -text`.
- `meta.rs` carries a local `SourceMeta`, `SourceKind`, `LineEnding` and rule metadata
  table until the core lint crate API and `rules()` accessor from P-030 exist. The
  scanner currently parses and emits SC findings; CP lint findings and the exact trap
  total wait for P-030/P-032. `Recheck` is the MOD-15 trait the CLI will implement in
  P-032; the integration tests' double wraps `chronotary_engine::cross_parse` through
  dev-dependencies on `chronotary-engine` and `chronotary-oracle`. The production scan
  graph still depends on core only; `xtask check-deps` permits those dev edges as the
  MOD-00 section 4 table does (`scan` may not depend on `engine`/`oracle` except dev).

## P-018 file map additions

- `crates/chronotary-core/src/occur/{mod,timeset,utc,zoned,anchored,count}.rs` — the
  occurrence engine (MOD-00 §4, MOD-09). `mod.rs` owns `EvalCtx`, `Occurrence`,
  `NoNextReason`, `OccurrenceIter` and the shared `DaySource`; the other files own the
  time set, constant-offset search, zoned buffer/horizon, anchored triggers and counts.
- `crates/chronotary-core/src/limits.rs` — the library default window cap is 400 years
  (A-31); the CLI lowers it to 100.
- `crates/chronotary-cli/src/instant.rs` — `--now`, `--from`, `--to` and `--anchor`
  parsing with E110/E111/E112 diagnostics (MOD-00 §4).
- `crates/chronotary-cli/src/commands/{next,list,count}.rs` — the four occurrence
  commands; `next.rs` also implements `prev`.
- `crates/chronotary-core/tests/it/{main,occur,zoned,count,properties,differential,quartz_next}.rs`
  — R-5 test files: T-09-001..042, T-05-047..059/100 and the T-11-032 differential.
- `crates/chronotary-cli/tests/it/occurrences.rs` — R-5 CLI tests for CK-09-1/2/3 and the
  occurrence exits, JSON and `--now` paths.

## P-034 file map additions

- `xtask/src/check_history.rs` — `cargo xtask check-history [--since TIMESTAMP]`: the
  NN-01 window check on author and committer dates, conventional-subject warnings and
  large-commit warnings, with fake-log unit tests.
- `xtask/src/docs_check.rs` — `cargo xtask docs-check [--verify]`: rewrites the V-markers
  (an HTML comment opening with `V:`, the value, and a closing comment) in README,
  CHANGELOG and `docs/**/*.md` from the committed oracle manifest/answers, the P-015
  comparator output, the divergence rulings and the edge fixtures. The registered names
  are `oracle_count`, `oracle_names`,
  `oracle_table`, `oracle_agree`, `oracle_lines`, `div_count`, `agree_unruled` and
  `evidence_profile`; unknown names fail.
- `xtask/src/dogfood.rs` — `cargo xtask dogfood`: scans this repository's `.github` tree
  with the P-031 scanner API and `fail_on = warning`; the CI xtask job runs it.
- `.github/workflows/ci.yml` — the xtask job adds `check-history`, `docs-check --verify`
  and `dogfood`.
- `xtask/Cargo.toml` gains the workspace crates `chronotary-core` and `chronotary-scan`
  for the dogfood helper.

## P-020 file map additions

- `crates/chronotary-core/src/{translate,synth}.rs` — the proved translator, the
  day/time synthesis with Lemmas E and F, `NoLine`/`NoLinePart`/`Blocked` and the
  certified refusal path (MOD-12, INN-13).
- `crates/chronotary-core/src/cal/dayset.rs` — a `shifted` helper used only by the
  fixed-offset candidate path.
- `crates/chronotary-cli/src/commands/translate.rs` — the thin `translate` command,
  text/JSON output and the INN-02 source/target cross-parse.
- `crates/chronotary-cli/tests/it/translate_cli.rs` — R-5 CLI tests for CK-12-1,
  EC-TR-027/028/040, E203 and the fixed-offset split-time refusal.
- `fixtures/edge/translate.toml` — R-5 fixture rows EC-TR-027 and EC-TR-028.

## P-030 file map additions

- `crates/chronotary-core/src/lint/{mod,registry,transition_days}.rs` — the lint
  engine (`lint`, `LintCtx`, `SourceMeta`, `SourceKind`, `LineEnding`, `Confidence`,
  `LintFinding`), the `RuleSpec`/`RULES` table with the public `rules()` metadata
  accessor, and the shared transition-day scan used by CP001/CP002/CP021.
- `crates/chronotary-core/src/lint/rules/mod.rs` — the module list for the one-file-per-
  rule modules `cp001_dst_gap.rs` through `cp028_either_day_trap.rs` (MOD-00 §4 allows
  the directory; this file is the Rust module root).
- `crates/chronotary-core/tests/it/lint.rs` — R-5 integration tests for the EC-LINT
  fixture rows, the silence matrix, the registry metadata and the no-panic property
  (T-14-030/031/033 and the core T-14 rule tests).
- `fixtures/edge/lint.toml` — the EC-LINT fixture rows (MOD-00 §4).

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

## P-021 file map additions

- `crates/chronotary-core/src/{english,explain,why}.rs` — MOD-13 deterministic English,
  the explanation (sentence, the first four traps, next N, notes, rare narrative) and
  the per-field/gap/fold `why` trace. `sentence` is `pub(crate)`; `explain`, `why` and
  `rare_narrative` are public core helpers.
- `crates/chronotary-core/src/lint/{mod.rs,registry.rs,rules/cp003_dom_dow_or_trap.rs,
  rules/cp004_star_step_quirk.rs,rules/cp011_month_end_skip.rs,
  rules/cp012_weekday_numbering_paste.rs}` — the four rules `explain` prints in this
  lane, with an isolated `RuleSpec` registry. P-030 owns the full registry, the other
  P0 rules, the silence matrix, SARIF metadata and the `lint` command.
- `crates/chronotary-core/src/json.rs` — `ExplainOut`, `OccurrenceOut`, `DstNoteOut`,
  `TrapOut` for `chronotary/explain/v1`.
- `crates/chronotary-engine/src/ask.rs` — `explain` (the one explain path).
- `crates/chronotary-cli/src/commands/{explain.rs,why.rs}` and
  `crates/chronotary-cli/src/{args.rs,main.rs,commands/mod.rs,instant.rs}` — the
  `explain`/`why` commands, `--at` offset parsing (E112) and dispatch.
- `crates/chronotary-cli/tests/it/explain_why.rs` — R-5 CLI integration tests for
  CK-13-1, CK-13-2 and the explain/why edge cases.
- `crates/chronotary-core/src/decide/witness.rs` — the E900 trace now prints the why
  steps and English sentence for each side, next to the oracle's `explain_at`.

## P-032 file map additions

- `crates/chronotary-cli/src/commands/lint.rs` — the thin `lint` command: one
  `core::lint` call on a `LintCtx` built from expression metadata, `--fail-on`,
  `--rules`/`--disable`, W007 for a bare k8s expression, and text, `chronotary/lint/v1`
  and SARIF output.
- `crates/chronotary-cli/src/commands/scan.rs` — the thin `scan` command: zone and
  `--now` parsing, `ScanOptions`, the production `Recheck` (the engine
  `OracleCertifier` plus clean-room `cross_parse`), text/JSON/SARIF rendering,
  atomic `--output`, `--fail-on` and the scan exit classes.
- `crates/chronotary-cli/src/demo.rs` — the six fixed-clock beats; each calls the real
  command in-process. Beat 5 embeds every trap-repo schedule file (`include_str!`;
  CRLF `ops/cron/user.crontab` with `include_bytes!`), writes it to a `Drop`-guarded
  `chronotary-demo-<pid>` temporary folder, scans that folder with root-relative
  paths and removes it again; the script is mirrored in `docs/DEMO.md`.
- `crates/chronotary-cli/src/selftest.rs` — the 60-case judge set (50 committed fixture
  rows and 10 in-code explain/why cases), the batched core-vs-oracle differential and
  the 200 certified equality witnesses.
- `crates/chronotary-cli/src/render.rs` — `write_atomic` (temporary sibling file,
  flush, rename; cleanup on error) for `scan --output`.
- `crates/chronotary-scan/src/lib.rs`, `meta.rs`, `finding.rs`, `extract/mod.rs` and
  `extract/crontab.rs` — the scanner now uses core's `SourceMeta`, `SourceKind`,
  `LineEnding`, `Confidence` and `rules()`, runs `core::lint` on every extracted
  schedule and maps its spans into file positions. SC metadata remains scanner-local
  and is merged after the core CP metadata in id order.
- `crates/chronotary-scan/src/report/sarif.rs` — `render_lint_sarif` (one run, synthetic
  `chronotary:lint` URI, UTF-16 columns, the shared rules list).
- `crates/chronotary-scan/Cargo.toml` and `Cargo.lock` — a direct `jiff` dependency to
  build the `Timestamp` passed to `LintCtx::for_schedule`; the plan's scan manifest
  listed core only, and the deviation is recorded in `docs/DECISIONS.md`.
- `crates/chronotary-cli/tests/it/{lint_cli,scan_cli,selftest_cli,demo}.rs` — R-5 CLI
  tests for CK-14-1/2, CK-15-1/2, T-14-039/041, T-16-008/012/013/107/109/124 and the
  real demo beats.
- `docs/SELFTEST.md` — the judge set list, totals, audit group and hostile suite.
- The CLI command list now includes `lint`, `scan` and `demo`; `main.rs` rejects
  `--format sarif` on commands other than `lint`/`scan` with exit 64.

## P-041b file map additions

- `crates/chronotary-core/src/lint/rules/cp{013_collision,017_quartz_year_horizon,
  018_nondeterministic_field,020_anchor_dependent,022_crontab_format,
  023_percent_in_command,024_k8s_starting_deadline,026_hours_not_minutes,
  027_uneven_step,029_k8s_concurrency_allow}.rs` — the ten P1 rule modules; each
  exports only `check` and keeps its unit tests beside it.
- `crates/chronotary-core/src/lint/min_gap.rs` — the shared exact minimum-gap helper
  used by CP007 and CP029 (the existing shared helper file is still
  `lint/transition_days.rs`).
- `crates/chronotary-core/src/lint/mod.rs` — `ScheduleRef`, the `LintCtx` peers and
  certifier hooks, and the `ScheduleRef` export in `lib.rs` (A-52).
- `crates/chronotary-core/src/tz/engine_bugs.rs` — `EngineBug`, `engine_bug`,
  `weekday_forward_bug`, `catchup_starts`, the W011/W012 helpers and the
  changeover/catch-up range searches (MOD-08.7/08.8).
- `crates/chronotary-core/src/dialect_vixie.rs` — cronie `~` random ranges parsed to
  `CalendarSpec.nondeterministic` (MOD-03 P1).
- `crates/chronotary-cli/tests/it/engine_bugs.rs` — R-5 CLI tests for T-08-062..068,
  T-08-071..074, T-05-110/111 and the EC-DEC-051 warning.
- `fixtures/edge/lint.toml` and `fixtures/edge/decide.toml` — the P1 EC-LINT F/S
  rows, the CP029 firing/silence rows and the EC-DEC-051 row.
- `docs/EXPECT_CHANGES.md` — the recorded CP004/CP027 companion changes.
- `crates/chronotary-scan/src/{meta.rs,extract/crontab.rs}` — `command` on the
  scanner metadata and its conversion to the core `SourceMeta`; the scanner still
  leaves the per-schedule lint and CP013 peer loop to P-032.

## P-041 file map additions

- `crates/chronotary-oracle/src/audit.rs` — the full-cycle audit:
  `cycle_days` (146,097-bit day set over an incremental civil walk),
  `time_set` (sorted, deduplicated second-of-day product), `relate` and
  `AuditRelation`; `first_differing_day` is a cycle day searched from `from`'s
  cycle day, skipping a start-day difference whose times are all before `from`.
- `crates/chronotary-oracle/src/matcher.rs` — `day_matches_context`, the same
  month-scanning day rules with the month length and ISO weekdays passed in by
  the cycle walk; `day_matches` keeps its existing behavior and signature.
- `crates/chronotary-oracle/src/lib.rs` — exports the `audit` module and its
  four public items.
- `crates/chronotary-engine/src/ask.rs` — `AuditReport`/`AuditCycle` on
  `DecideOut`; the audit applicability check (W008 `zoned`, `mixed-offset`,
  `year-field`, `anchored`), the oracle relation comparison (E903), the
  eq-not-equal witness-day check, and the debug-only `decide_with_corrupt_audit`
  hook used by T-16-103. The audit runs after P-041b's W011/W012 warnings and
  before the strict E205 check; it does not change those paths.
- `crates/chronotary-core/src/json.rs` — `AuditOut`, `AuditFiringsOut` and
  `AuditFieldOut`; the additive `audit` key on `PairDecisionOut`, `NeverOut` and
  `RareOut` is omitted unless `--audit` is requested.
- `crates/chronotary-cli/src/args.rs` — `--audit` on `eq`, `overlap`, `subset`,
  `never` and `rare`, and the global `--timing` flag.
- `crates/chronotary-cli/src/audit_render.rs` — the `audited:`/`audit:` text
  lines, cycle-day date formatting and the 20 fixed selftest audit pairs.
- `crates/chronotary-cli/src/commands/{eq,overlap,subset,never,rare}.rs` — pass
  the `--audit` bit to `engine::ask` and render the audit lines in text mode.
- `crates/chronotary-cli/src/selftest.rs` — the audit group, its `audit:`
  line, the 20-check total (20,280 full; 285 with `--checks 5`) and the JSON
  `audit: {pairs, agreed}` object.
- `crates/chronotary-cli/src/main.rs` — `--timing` writes `elapsed: <ms> ms` to
  stderr only, after the dispatch outcome is decided, so JSON stdout is
  unchanged.
- `crates/chronotary-cli/src/commands/mod.rs` — the debug-only
  `CHRONOTARY_TEST_AUDIT_SHIFT` hook alongside the existing bridge-shift hook.
- `crates/chronotary-cli/tests/it/audit.rs` — R-5 CLI tests for T-16-100..105,
  T-16-108, T-16-125 and T-16-126, plus the registered W008/E903 exit classes.
- `crates/chronotary-oracle/src/audit.rs` unit tests — T-11-040 and T-11-041
  hand checks for the cycle counts, time set, witness pair and differing times.

## P-042b file map additions

- `action.yml` — the composite GitHub Action: inputs `path`, `version`, `fail-on`
  (default `error`), `upload-sarif`, `category` and `args`; the download/verify step,
  SARIF scan, text step summary, upload with `continue-on-error` and `::notice::`, and
  the final fail step. The `version` default stays `latest` until the P-045 tag-pin
  commit changes it to `v1.0.0`.
- `scripts/action-{download,scan,summary}.sh` — the Action's shell bodies factored out
  for the local shell tests: checksum verification before extraction, exit 0/1 handling
  and the step-summary fence.
- `scripts/action-test.sh` — the T-20-004/005/008/023 shell checks with mock `gh`,
  `tar` and `chronotary`; it also checks the two macOS assets against `SHA256SUMS`.
- `.github/workflows/ci.yml` — the `action` job runs the shell checks; the `deep` job
  runs release tests and `selftest --checks 200000` on main and records the
  `small_scope` (P-033) and `audit_minute_sweep` (P-041) echo steps; both feature sets are merged later.
- `.github/workflows/mutants.yml` — eight shards of `cargo mutants -p chronotary-core`
  with no fixed `--timeout`, job-level `PROPTEST_CASES=32`, `mutants.out` artifacts and
  a summary job.
- `.cargo/mutants.toml` — the mutation scope (`cal/`, `decide/`, `occur/`,
  `tz/resolve.rs`, `dialect_*.rs`) and no timeout key.
- `xtask/src/mutants_summary.rs` — `cargo xtask mutants-summary FILE...`; counts
  caught/missed/timeout/unviable and prints caught / (caught + missed + timeout).
- `crates/chronotary-core/src/tz/policy.rs` — `PolicySelection` and `parse_policy` for
  the row-id or `gap=...,fold=...` what-if grammar; the what-if row is owned by the
  caller and borrowed into `EvalCtx`/`DecideCtx`/`LintCtx`.
- `crates/chronotary-engine/src/ask.rs` — `SideReq.policy` now selects a shipped row or
  a local what-if row for decisions and explain; no policy is leaked or ignored.
- `crates/chronotary-cli/src/config.rs` — `.chronotary.toml` discovery (upward, stops
  at `.git`), strict validation (E301), defaults for `[defaults]`, `[lint]`, `[scan]`
  and the accepted `[gha] ghes` key; CLI flags win by argv presence.
- `crates/chronotary-cli/src/commands/policies.rs` — the `policies` text table and
  `chronotary/policies/v1` JSON with citations and the `--runtime` filter.
- `crates/chronotary-cli/src/args.rs`, `main.rs`, `commands/mod.rs` — `--policy` and
  `--no-config` common flags, bounded stdin (`take(4097)`), the what-if note and the
  text/JSON evidence row marker, and the `policies` dispatch.
- `crates/chronotary-cli/tests/it/{cli_exit_codes,decide_cli}.rs` — T-16-008 (policies
  JSON), T-16-011 (config E301/--no-config), T-16-017 (bad `CHRONOTARY_NOW`), T-16-122
  (stdin bounds/newline/terminal), policy grammar and what-if decision tests.

## P-042 file map additions

- `web/verify.html` and `web/verify.js` — the static verify page. It reads
  `build.json` and `facts.json`, recomputes the served WASM SHA-256 with
  `crypto.subtle`, prints `match`/`MISMATCH` in `#wasm-hash-status`, shows the CI
  facts with `textContent` only, lists the release verification commands and says what
  a hash match does and does not prove. The `crypto.subtle` fallback text is
  `hash unavailable here; use sha256sum`; a missing `facts.json` renders `unavailable`.
- `web/style.css` — the verify-panel, facts-grid and code-block styles.
- `xtask/src/facts.rs` — `cargo xtask facts [--site <dir>]` writes
  `chronotary/facts/v1` from the docs-check collectors and refuses to write when the
  README markers (`test_count`, `ec_count`, `evidence_profile`, `oracle_count`,
  `oracle_agree`, `oracle_lines`, `agree_unruled`) disagree with the collected values.
  Unavailable slow values are explicit: `meta_test`, `small_scope` and
  `audit_selftest` are `unavailable`, and `mutation` is `{score: null, as_of: null}`.
- `xtask/src/docs_check.rs` — the shared collectors gained `test_count` (the
  `cargo test --workspace --locked -- --list --format terse` count), `ec_count` (the
  `[[case]]` row count under `fixtures/edge`) and the per-oracle rows copied into
  `facts.json`.
- `xtask/src/web_check.rs` — now requires `verify.html`, `facts.json` and `_headers`,
  validates the facts schema and build identity, requires the five hashed assets,
  checks the verify ids/commands/fallback strings, and keeps the CSP, external-URL,
  DOM-sink, wasm-size and site-size refusals.
- `xtask/src/wasm.rs` — `verify.html` and `verify.js` are required web inputs; the
  build fails when either is absent instead of silently omitting the verify surface.
- `.github/scripts/deploy-smoke.sh` — the full post-deploy check: commit equality,
  served `build.json`/`facts.json` equality with the CI artifact, WASM content type,
  every asset hash on the artifact and on the served bytes, CSP meta on both pages,
  optional snapshot checks, and headless `data-ready="1"` / `wasm-hash-status=match`
  checks. `DEPLOY_SMOKE_LOCAL=1` skips only the GitHub API and snapshot calls;
  `HEADLESS_BASE_URL` lets a local run point the browser at `localhost` for a secure
  context.
- `.github/workflows/ci.yml` — the `site` job runs `wasm`, `facts` and `web-check`;
  `pages` unpacks frozen snapshots only after `sha256sum -c`; the new `deploy-smoke`
  job runs the script after a successful `pages` job.
- `.github/workflows/redeploy.yml` — the byte-identical rollback from
  `site-<tag>.tar.gz` after checksum and optional attestation verification.
- `.github/workflows/liveness.yml` — the read-only six-hour watch with `pages`,
  `release`, `binary`, warn-only `links` and `summary` jobs; it never commits, tags,
  pushes or builds with a floating toolchain.
- `xtask/src/check_workflows.rs` — validates the liveness schedule/permissions/jobs,
  the redeploy checksum and page permissions, and the ci deploy-smoke gate and script.
- `xtask/src/{main.rs,smells.rs}` — registers the `facts` command; the planned tree
  already listed `facts.rs`.

## P-033: test arsenal (MOD-18)

- **Driver.** `crates/chronotary-core/tests/common/mod.rs` holds the MOD-18 testkit: strict `Case` loading (`deny_unknown_fields`), `load_cases`, `load_all_rows`, `CHRONOTARY_CASE` filtering, library-API dispatch for parse/next/prev/list/count/eq/overlap/subset/never/rare/translate/why/lint, the test certifier (clean-room oracle text parser) and the exact A-41 failure block. `judges.toml` rows are exempt from required metadata. The CLI parse driver remains as the CLI-level check; the core driver is the library-level check.
- **Suites.** `meta_edge_catalogue.rs` (T-18-001..007, 010, 011, 147, 148), `hostile.rs` (80 rows of 01-STRATEGY 6.3 + EC-HOST-001..010), `props.rs` (T-18-100..124), `support_matrix.rs`, `claims.rs` (T-03-062, T-14-030, T-17-001, T-17-037), `readme_claims.rs` (T-18-200..204), `determinism.rs` (T-18-300..302), `json_shape.rs` (T-18-118).
- **Fixtures.** `fixtures/edge/judges.toml` (one judge row), `fixtures/edge/hostile.toml` (90 hostile rows with class, args, exact exit/code, setup, evidence), new translate/quartz/lint rows; `tests/tiers.toml` and `tests/claims.toml` are the catalogue and claim ledgers.
- **Docs.** `docs/EDGE_CASES.md` (main shipped table, "Planned, not shipped" appendix, deferred P0 list) and `docs/SUPPORT_MATRIX.md` (dialect x construct; unshipped columns E034).
- **CLI.** `selftest --hostile` runs the fixture rows and prints one line per row and per class.

## ST-2: Node cross-checks (cron-parser 5.10.7 and croner 11.0.1)

- `oracles/node/run.mjs` — the one-file Node harness for cron-parser 5.10.7 and
  croner 11.0.1. It reads query JSONL from stdin or file arguments, emits one
  manifest line per selected oracle followed by answer JSONL, refuses wrong
  installed versions, converts parse-time throws, loop-limit exhaustion and
  unknown zones into status records, and has a 29-check `--self-test`. It never
  writes files or calls the network.
- `oracles/node/package.json` and `oracles/node/package-lock.json` — the exact
  npm pins with `integrity` hashes for cron-parser 5.10.7, croner 11.0.1 and
  luxon 3.7.2. `node_modules/` is git-ignored and installed with
  `npm ci --ignore-scripts`.
- `fixtures/oracle/answers/cron-parser-5.10.7.jsonl` and
  `fixtures/oracle/answers/croner-11.0.1.jsonl` — 13,312 committed answers each
  over the six query sets, with the Node 24.14.1 / ICU 78.2 / tz 2025c manifest
  line, `script_sha256`, `package_lock_sha256` and `queries_sha256`.
- `fixtures/oracle/manifest.json` — gains the two oracle entries (`sets` all six,
  profiles `cronparser` and `cronerjs:domAndDow=0`, answer line counts and
  `answers_sha256`); the compatibility digest over the six query files is
  unchanged.
- `crates/chronotary-core/tests/it/oracle_fixtures.rs` — the `Profile` mapping
  for the two Node profiles (strict POSIX row, UTC subset, `utc` policy row) and
  T-17-022 (every committed answer file is listed in the manifest and the
  reverse).
- `crates/chronotary-core/tests/it/claims.rs` — tests for DIV-NODE-01,
  DIV-NODE-02, DIV-CRONPARSER-01, DIV-CRONPARSER-02, the croner DIV-DOMDOW-02
  row and the DIV-DST-01/02 committed gap answers.
- `fixtures/oracle/divergences.toml` — DIV-NODE-01/02 and DIV-CRONPARSER-01/02,
  plus the Node oracles added to the shared DIV-SIX-01, DIV-EXTRAS-01 and
  DIV-DOMDOW-02 selectors; `docs/DIVERGENCES.md` documents each one.

## ST-8: LSP (MOD-22)

- **Crate.** `crates/chronotary-lsp` (binary `chronotary-lsp`; `src/main.rs`,
  `src/server.rs`, `src/docs.rs`) is a synchronous, single-threaded LSP 3.17 server over
  stdio. It uses `lsp-server 0.10` and `lsp-types 0.97`; there is no tokio.
- **Buffers.** The server keeps a `BTreeMap` of at most 200 open documents, each at most
  1 MiB. A larger buffer stores nothing and publishes one SC002 diagnostic at 0:0. No
  filesystem walk, no network, and only open buffers are scanned.
- **Diagnostics.** `chronotary-scan` exposes `extract_in_memory(path_hint, text)` and
  `scan_document(uri, path_hint, text, opts, recheck)`; the LSP server runs the scanner's
  in-memory pipeline so CP and SC findings carry the same UTF-16 positions as SARIF,
  with `source = "chronotary"` and `codeDescription.href` pointing at
  `docs/LINT_RULES.md#<rule>-<slug>`.
- **Hover.** Over an extracted cron value, the server calls core `explain` with the
  system clock, renders the sentence, next five runs (local abbreviation and UTC),
  period-proof evidence and lint notes, and returns the value's range.
- **Code actions.** CP004 offers `Make the OR portable: 1-31/2` only in a Kubernetes or
  robfig document after exact `decide_eq` proofs (original vs edited under the document
  runtime, edited under k8s vs edited under cronie); a crontab receives only the
  diagnostic. CP003 (day-of-month 1-31) and SC004 (unquoted cron in a workflow) are
  proof-gated the same way.
- **Protocol handling.** Unknown requests get `MethodNotFound`; malformed params are
  logged and ignored (notifications) or answered with `InvalidParams` (requests) while
  the loop continues. `didClose` publishes `[]`. `initializationOptions` accepts
  `runtimeCrontab`, `assumeK8sZone` and `failOn`.
- **Tests.** `crates/chronotary-lsp/tests/it/protocol.rs` runs the server in-process over
  `lsp_server::Connection::memory()`: T-22-001..010 (EC-LSP-001..010), plus a didChange
  and didSave test. Editor setup is in `docs/EDITORS.md`.

## P2-1: DST replay (INN-10)

- **Core.** `crates/chronotary-core/src/replay.rs` adds `ReplayAround`, `ReplayCell`,
  `ReplayRow`, `ReplayVerdict` and `replay()`. It is pure composition: transition
  selection uses `TransitionCache`, the affected walls come from the calendar day and
  time sets, each cell is `tz::resolve` under the runtime's default policy row, and
  `first_divergence` is the earliest instant fired by one decided runtime and not by
  another. The witness is checked through the injected `Certifier`; a disagreement is
  E900. No new DST semantics exist in this file.
- **CLI.** `crates/chronotary-cli/src/commands/replay.rs` wires `replay EXPR --tz Z
  [--runtimes LIST] [--around next|YYYY-MM-DD]`; `--runtimes` accepts policy row ids or
  runtime aliases. Text output prints the zone, transition, cited runtime rows, the
  wall table and `first divergence:`; JSON is `chronotary/replay/v1`. A zone without a
  transition in two years returns W009 (exit 0). `--no-certify` leaves the divergence
  uncertified.
- **Tests.** `crates/chronotary-core/tests/it/replay.rs` covers EC-DST-035..039 and
  T-13-040..044, including a 20-zone truth-table sweep; `crates/chronotary-cli/tests/it/replay.rs`
  covers T-16-106 and the CLI fold, W009 and no-affected-run paths. `tests/claims.toml`
  marks C-37 shipped and `docs/EDGE_CASES.md` lists the five EC rows.

## P2-6 certificates (`--emit-cert`, `chronotary-verify`)

- **Crate.** `crates/chronotary-verify` is a binary-only workspace member whose normal
  dependencies are `chronotary-oracle`, `serde` and `serde_json`; `xtask check-deps`
  permits only the oracle workspace edge and scans it for banned crates and
  `#![forbid(unsafe_code)]`. It shares no code with core, jiff or the engine.
- **Schema.** `--emit-cert FILE` on `eq`, `subset` and `never` writes
  `chronotary/cert/v1` with the fixed key order `schema, chronotary, tzdata, question,
  left{expr, dialect, runtime, row, offset_s}, right, claim, witness, counts{left_days,
  right_days, left_times, right_times}` and no timestamps; stdout is unchanged and
  stderr carries `certificate written: FILE`. `eq` and `subset` state `equal`/`not_equal`
  and `subset`/`not_subset`; `never` states `never`/`fires` with a null right side and
  right counts of 0.
- **Refusals.** A zoned side, two different fixed offsets, or a side the clean-room text
  oracle cannot read refuses with E207 (exit 8) and writes no file. The flag is absent
  from every other command, so clap reports a usage error (exit 64).
- **Checker.** `chronotary-verify CERT` (or `-` for stdin) validates the schema with
  `deny_unknown_fields`, checks tzdata, parses both sides with the oracle text parser,
  requires one shared offset, recomputes `cycle_days`/`time_set` and compares all four
  counts, checks the claim and re-evaluates the witness at `utc + offset_s` with
  `fires_at`. Exit codes are 0 verified, 1 rejected, 64 bad file or usage, 66 missing
  file; the success line is `verified: <question> <claim> (146097-day audit; tzdata
  2026f)`.
- **CLI wiring.** `crates/chronotary-cli/src/commands/cert.rs` builds the document from
  the engine `DecideOut` and the oracle text parse, maps each runtime to its system
  policy row, and writes the file atomically after stdout. The commands report a
  certificate refusal on stderr and merge its exit class, so stdout stays byte-identical
  to the same run without the flag.
- **Tests.** `crates/chronotary-verify/tests/verify.rs` covers T-11-050..055 and
  057 (EC-ORA-035..040, 042) plus usage, missing file, malformed files, stdin, false
  claims, different offsets and subset/never certificates; `crates/chronotary-cli/tests/it/cert.rs`
  covers T-11-056 (EC-ORA-041), the exact key order, determinism, fixed offsets, the
  oracle-unreadable refusal and the usage error on other commands.

## P2-2: semantic diff (INN-11)

- **Core.** `crates/chronotary-core/src/diff.rs` implements Lemma D over UTC or one
  shared fixed offset: two products per side (`D_A \ D_B` times `T_A`, and
  `D_A ∩ D_B` times `T_A \ T_B`, symmetrically for the right). Empty products are
  dropped. Each piece is synthesised by `synth::find_line`; an `Expressed` line is
  re-parsed and its `DaySet` and `TimeSet` are compared bit for bit before it is
  returned. `Synthesis` has the `Expressed`, `NotSingleLine` and `TimeNotProduct`
  variants of MOD-00 §5.8, and `synth::time_rectangle` supplies the three-point
  rectangle for a non-product time set. A zoned side or two different fixed offsets is
  E206. `DiffVerdict.first` is the earliest difference at or after the domain start and
  is certified through the engine's certifier.
- **Engine.** `chronotary-engine/src/ask.rs` adds `DiffQuestion`, `DiffOut` and
  `ask::diff`: both sides are parsed and cross-parsed like a decision question (W010
  for unmodelled text, E902 for a model mismatch), then core `diff` runs with the
  oracle certifier. `DiffOut::document` builds the shared `chronotary/diff/v1` JSON.
- **CLI.** `crates/chronotary-cli/src/commands/diff.rs` is a thin `diff A B` command
  with `--left-*`/`--right-*` overrides and `--to`; text output prints one line per
  piece (with the cronie `*/31` note when applicable), the first difference and its
  certification; JSON uses `chronotary/diff/v1`. Exit 0 when equal, 1 when they differ,
  8 for E206.
- **Tests and catalogue.** Core unit tests T-12-040..046 cover the full-cycle oracle
  property, re-parse equality, the Quartz paste trap, the time rectangle, E206, equal
  inputs and the cronie AND / not-single-line case. CLI tests are in
  `crates/chronotary-cli/tests/it/diff_cli.rs`; fixtures EC-DEC-032..037 live in
  `fixtures/edge/decide.toml` with the `diff` driver op.

## P2-5: judge pin (INN-05)

- **Engine.** `chronotary-engine/src/ask.rs` adds `PinQuestion`, `PinOut` and
  `ask::pin`. It parses the schedule, builds core `EvalCtx` with the runtime's
  default policy row, runs core `why` and asks the independent certifier
  `fires_at` at the same instant. Only when the two booleans agree does it build
  the TOML row (`op = "why"`, `evidence = "oracle"`,
  `source = "oracle:chronotary-oracle"`, and a derivation naming the policy row).
  A disagreement is E900/exit 7 with the core `why` steps and the oracle trace;
  an oracle runtime-dependent fold is E205/exit 8. Core `why::steps_text` is
  re-exported for that trace. The row is never written to disk.
- **CLI.** `crates/chronotary-cli/src/commands/pin.rs` validates the instant,
  requires `--id` to be `EC-JDG-` plus three digits, prints the row in text mode or
  `chronotary/pin/v1` in JSON mode (`schema`, `chronotary`, `tzdata`, `command`,
  `row`, `agree`), and rebuilds `command` from argv with the expression in double
  quotes. Exit 0 prints the row, 2/4/5 keep parse/zone/instant errors, 8 covers
  E200–E202 and E205, and 7 is E900. The command is registered with the shared
  config defaults and stdin expression slot, and a debug-only
  `CHRONOTARY_TEST_PIN_SHIFT` hook flips the oracle for the E900 test.
- **Judge fixture behavior.** The printed row is a complete edge row with
  `evidence = "oracle"`; it also loads in `fixtures/edge/judges.toml`, where
  `derivation`, `source` and `evidence` stay optional but are checked when present
  (A-41/DM-12). The testkit zone lookup accepts fixed offsets so a pinned
  `--tz +HH:MM` row passes the same driver.
- **Tests.** `crates/chronotary-cli/tests/it/pin_cli.rs` covers T-16-110..114
  (EC-CLI-025..029): the first worked row byte for byte, the cronie gap vs k8s skip
  rows, every printed row loaded by the MOD-18 driver, the id parser and the
  injected E900 path; it also checks the JSON document and that no files are
  written. Engine unit tests cover the exact row, a lying-certifier E900 and the
  runtime-dependent E205 path.

## P2-0: 2D tape in the playground (INN-6)

- **Pure geometry.** `web/tape.js` exports `tapeWindow`, `tapeTransitions`,
  `tapeAnchor`, `tapePieces`, `tapeSide`, `tapeTracks` and `tapeSummary` (plus
  `tapeOffsetAt` and the layer/category constants). `tapeWindow` centers 24
  wall-clock hours on a witness or takes the next 24 hours from the run clock.
  `tapeTransitions` reads offset changes from a per-minute `* * * * *` occurrence
  probe; `tapePieces` emits strips, a film and one 10 px layer per fold, and an
  empty gap for a spring-forward hour; `tapeSide` places holes at wall-clock x from
  the occurrences; `tapeTracks` colours both/first/second and counts them;
  `tapeSummary` is the visible line and the canvas aria-label.
- **Playground.** `web/app.js` calls the existing `occurrences` export only (one
  schedule window per populated side, plus one probe per non-fixed zone), computes
  the data and draws `#tape-canvas`; `#tape-summary` is the text line under it. The
  witness comes from `decide` or a translate refusal; without a witness the tape
  uses the next 24 hours. `web/index.html` carries the canvas with `role="img"`
  and the summary with `aria-live="polite"`; `web/style.css` adds the lamp colour.
  There is no new wasm export, core code, network request, framework or CSP
  directive.
- **Tests.** T-19-017 and T-19-018 (web-check) require the committed contract
  markers and fail when the canvas id, `role="img"`, a pure-function marker,
  `TAPE_LAYER_PX = 10` or the truncation text is removed. `web/tape.test.mjs` is the
  browser-free Node test for the pure functions (New York fold/gap, 30-minute,
  2-hour and whole-day changes, hole layers, counts and summary); run
  `node --test web/tape.test.mjs`.

## P2-8: deploy-smoke Node parity and the three-OS Action matrix

- `.github/scripts/deploy-smoke-parity.mjs` — Node 24 parity for the live site. It
  fetches `build.json`, the content-addressed glue and the wasm from the served URL,
  checks the served wasm SHA-256 against `build.json`, loads the module with
  `initSync`, runs the six playground examples (seven wasm calls: example 5 explains
  both boxes) and compares each response byte for byte with the CLI JSON from the same
  commit. The script refuses a Node major other than 24 and passes `--no-config` and
  the demo clock `--now 2026-12-18T18:00:00Z` to the CLI.
- `.github/workflows/ci.yml` — `deploy-smoke` now sets up Node 24 with the pinned
  `actions/setup-node`, builds `chronotary-cli` from the same commit with the site's
  `CHRONOTARY_VERSION`, and runs the parity script after the existing smoke script.
  The new `action-e2e` job runs the local composite Action (`uses: ./`) on
  `ubuntu-latest`, `windows-latest` and `macos-latest` against the published
  `v1.0.1` release, scans `examples/clean-repo` with `upload-sarif: false`, and checks
  that the Action wrote a SARIF 2.1.0 report and a job summary.
- `action.yml` — the download step resolves `github.action_repository || github.repository`
  so the same composite Action works when it is checked out locally for `action-e2e`.
- `crates/chronotary-core/src/json.rs` — `LintFindingOut` now carries the CLI's span
  columns (`col_utf16`, `col_char`), and `LintOut::from_findings` takes the source text
  so the wasm lint document matches `chronotary lint --format json` byte for byte.
- `crates/chronotary-cli/tests/it/wasm_parity.rs` — six tests cover the six playground
  examples (translate proved/refused, two runtime-difference `eq` answers, both
  `explain` calls, and the either-day lint with its span columns).
- `xtask/src/check_workflows.rs` — enforces the Node 24 setup, the same-commit CLI
  build, the parity step and the three-OS `action-e2e` matrix.

## OD-11: distribution (completions, man pages, package metadata)

- `crates/chronotary-cli/src/args.rs` owns the single parser definition;
  `pub(crate) fn command() -> clap::Command` returns it. `completions` and `man`
  use that definition, so a new subcommand or flag reaches both outputs without a
  second list. `chronotary --help` shows them under a `Setup:` heading after the
  `Commands:` block; clap 4.6 has one subcommand heading, so the CLI moves those
  two lines in the rendered top-level help.
- `crates/chronotary-cli/src/commands/completions.rs` renders `clap_complete`
  output into memory first (its generators panic on a write error) and then writes
  with the CLI closed-pipe rule: `BrokenPipe` is success, any other error is E303.
  `commands/man.rs` renders `clap_mangen` pages with the fixed `MAN_DATE`
  (`2026-12-21`), overrides the version string so no build commit reaches the
  page, renames a subcommand page to `chronotary-<sub>`, lists valid names on an
  unknown subcommand, and applies the same write rule. Both commands skip config,
  stdin and clock reads.
- `xtask/src/dist.rs` builds `chronotary-cli` (debug), runs `chronotary
  completions <shell>` four times, `chronotary man` once and once per subcommand
  parsed from `--help`, and renders `dist/scoop/chronotary.json` and
  `dist/homebrew/chronotary.rb` from `dist/release.toml`, the committed
  `SHA256SUMS` copy and the package fields. `--check` regenerates into a scratch
  directory and prints unified diffs; `--release TAG --sums FILE --out DIR` writes
  only the two tag-time manifests. The committed manifests describe v0.9.0
  (`archive_layout = 1`); a different release tag uses layout 2, where archives
  contain `completions/` and `man/`.
- `dist/` holds the generated completion scripts, one man page per subcommand,
  the Scoop and Homebrew manifests, `release.toml`, the v0.9.0 sums copy and a
  README. The release workflow copies `dist/completions` and `dist/man` into every
  archive (GNU tar with deterministic flags; `gtar` on macOS; the Windows zip is
  not claimed reproducible), then generates and attaches the two manifests for
  that tag after `SHA256SUMS`; the manifests stay outside `SHA256SUMS` because
  they contain its hashes.
- CI runs `cargo xtask dist --check` in the `xtask` job, shell/man behaviour in
  `dist-shells`, PowerShell completion in `dist-pwsh`, and the three install
  managers in `dist-install.yml` (triggered by `release: published` and
  `workflow_dispatch` with `tag`). `check-workflows` enforces the job shape, the
  checksum-before-extract order and the committed-sums comparison.

## OD-01 (lane 57): certified autofix `lint --fix`

- `crates/chronotary-core/src/lint/fix.rs` — pure `FixCandidate`/`FixKind` and
  `fix_candidates`; `cp003`, `cp004`, `cp012`, `cp016`, `cp026` and `cp028` each
  own their `suggestion(..)`; the crate root re-exports the three names.
- `crates/chronotary-engine/src/fix.rs` — `ProveReq`, `ProofOutcome`,
  `RuntimeProof`, `prove_fix` and the `gate_evidence`/`prove_fix_with` test
  seams. The gate cross-parses both sides, runs `decide_eq` with
  `OracleCertifier`, accepts only `ExactPeriodProof`, audits UTC/fixed-offset
  schedules with the oracle's 146,097-day relation, and re-lints before and
  after.
- `crates/chronotary-scan/src/extract/{mod,k8s,gha,crontab}.rs` — additive
  `Extracted.raw: Option<RawSpan>` with `QuoteStyle`; block scalars and aliases
  are `None`; crontab fields carry one byte range per field. `lib.rs` gains
  `RawFile`, `extract_raw`, `extract_in_memory_kind` and the additive
  `ScanReport.fixes`/`fix_refusals` used only by the dry-run SARIF path.
- `crates/chronotary-scan/src/report/sarif.rs` — optional `fixes` on a result
  and `properties.fix_refusal` on a refused one; existing results are unchanged
  when the lists are empty.
- `crates/chronotary-cli/src/args.rs`, `commands/lint.rs`, `fix/mod.rs`,
  `fix/splice.rs` — `--fix`, `--dry-run`, `--path`, `--portable` and the scan
  flags on `lint`; expression and path dispatch; right-to-left `splice` with an
  order-independent result and `SpliceError`; per-file planning, quote-style
  decode/encode, re-extraction and the write phase. `render.rs` now has one
  `write_atomic(path, bytes, expect_old)` with `WriteError::{Symlink, ReadOnly,
  FileChanged, Io}` and permission copy/sync, shared with `scan --output` and
  `--emit-cert`.
- `crates/chronotary-core/src/error.rs` — E304 `FIX_SOURCE_CHANGED` (exit 74).
- `examples/fix-demo/` — `tick.yaml`, `odd-days.yaml`, `two-jobs.yaml`,
  `plain-empty.yaml`, `crlf.yaml` (CRLF bytes kept by `examples/** -text`),
  `.github/workflows/nightly.yml` and `etc/crontab`.
- Tests: `crates/chronotary-cli/tests/it/lint_fix.rs` (T1-T14 including the
  acceptance summary), `crates/chronotary-scan/tests/it/sarif_fixes.rs` (T7
  SARIF schema), `crates/chronotary-engine/tests/it/fix_props.rs` (T12),
  `crates/chronotary-core/tests/it/lint.rs` (T13) and the writer/splice/gate
  unit tests.
- `docs/LINT_RULES.md` §Fixes, `docs/schemas/lint-fix.json`, `docs/CLI.md`,
  `docs/ERROR_CODES.md`, `docs/WASM_API.md`, README, DECISIONS, GATES and
  PLAN-STATUS record the design rule, outcomes, flags and evidence. The C-48
  claim row is `shipped = false` until the lane merges.
