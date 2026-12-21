# Changelog

All notable changes to Chronotary. Source builds report version `0.1.0`; release binaries
report their tag. Releases are on the GitHub releases page. Dates are the 72-hour build window
(18-21 December 2026).

## [1.4.2] - 2026-12-21

The v1.4.1 tag was not published: its CI stopped on a stale README coverage marker.

### Fixed
- README coverage exclusion count; CP012 labels a day-of-month note by its text, not as a weekday field.
- README Limits now state the GitHub Actions day-field assumption (DIV-GHA-01) and the Quartz version
  needed for `L`/`W` in a list.

### Fixed
- Fuzz harness: Debian reversed ranges (empty by design, CIT-DEBIAN-02) and firings before
  1970-01-01T00:00Z (outside the supported span) are classified, not reported as mismatches.
  The three CI crash inputs are kept in `fixtures/fuzz-corpus/` and replay in `cargo test`.

## [1.4.1] - 2026-12-21

### Fixed
- Runtime-dependent DST cells (GitHub Actions, Spring, AWS `at()`) no longer report a firing
  every second on a fall-back night: a fold now has exactly its two candidate instants.
- The time-of-day search returns at once for an empty set.
- The `diff_eq` fuzz harness treats cronie random `~` as outside the oracle's model.
- Coverage gate: the Kani-only proofs file is excluded with a stated reason.
- README claim ids, sample scan output and release wording corrected.

## Lane history (historical; "pending merge" wording is superseded, all listed lanes are merged)

## [0.1.0] — 2026-12-20 (checkpoint; not tagged)

**Current state:** `main` includes P-033 (`f2c010d`), the docs refresh and the P-045a
submission docs at `058edef`; every committed P0/P1 prompt through P-042b is merged,
together with P-032, P-032D, P-033, P-034, P-035, P-040, P-041, P-041b, P-042 and P-042b.
The P-045a README/docs audit is complete in lane 35 (pending merge). The full suite is
1,239 tests; the selftest is 60/60 cases, 20,000/20,000 differential checks, 200/200
witnesses, 20/20 audit pairs and 90/90 hostile rows (20,280 checks; 285 with
`--checks 5`). The trap repo reports 22 P0+P1 findings. **P-035's freeze sweep is done**:
`cargo xtask test-all` is added and green; the G-08 targeted tests pass. **Still open:**
P-045 (v1.0.0 release notes, tag, Pages and liveness, human authorization), the human
gates P-043/P-044/P-046/P-047/P-047V/P-047S, the P-019 rare-DST note, the mutation score
(runner shutdowns; workflow is nightly/manual only) and the 293 classified deferred P0
fixture ids (lane 56). No v1.0.0 tag or release is claimed.

This checkpoint supersedes the earlier checkpoint entries below. Earlier `lane N` /
`awaiting merge` wording is historical evidence of the lane base, not the current merge
state; [README.md](README.md) and [docs/PLAN-STATUS.md](docs/PLAN-STATUS.md) carry the
current row-by-row state. The final judge path and README/docs audit are P-045a; the
release notes, tag, Pages and liveness remain P-045.

### Added

- **ST-2 (lane 43; pending merge):** Node foreign oracles cron-parser 5.10.7 and
  croner 11.0.1: `oracles/node/{run.mjs,package.json,package-lock.json}`, 13,312
  committed answers per oracle over all six query sets (26,624 new lines; 71,060
  total), the comparator profile mapping (strict POSIX row, UTC subset), earned
  rulings DIV-NODE-01/02 and DIV-CRONPARSER-01/02 plus the Node oracles in
  DIV-SIX-01/DIV-EXTRAS-01/DIV-DOMDOW-02, DIV-DST-01/02 gap evidence, T-17-022 and
  six Node divergence tests. README markers now report 6 foreign oracles and 0
  unruled mismatches; no tag, push or plan edit.

- **ST-4 (lane 39; pending merge):** Debian and vixie4 runtimes under `--runtime
  debian|vixie4`; Debian junk/reversed-range quirks and vixie4 `$`/step fill with
  per-runtime macros; `debian.sys`/`vixie4.sys` DST rows in core, oracle and fixtures;
  CP014/CP015 lints (27 shipped rules); scanner crontab runtime metadata and
  `CRON_TZ=`-ignored handling; README Not shipped/claim wording and docs updated.

- **ST-8 (lane 42; pending merge):** `chronotary-lsp` (synchronous LSP 3.17 over
  stdio, no tokio): in-memory scanner diagnostics with SARIF-identical UTF-16 ranges,
  hover with the next five runs and evidence, proof-gated CP004/CP003/SC004 quick
  fixes, 1 MiB and 200-document caps, didOpen/didChange/didSave/didClose handling and
  T-22-001..010; scan gains `extract_in_memory` and `scan_document`; claim C-28, the
  ST-8 tier and EC-LSP-001..010 move to shipped.
- **P-045a (lane 35; pending merge):** README audited against MOD-21 §13 S1-S5/§18.1/
  §18.8: G-2 first screen, badge row with measured markers and liveness badge,
  `Install`/`Stability`, What is new (three ideas), What it answers incl. the Kathmandu
  `--since` row, "Why you can trust it" with the foreign engines first, hostile table,
  dialects, Action snippet with `fail-on: error`, Limits (W012, SC012, atomic output),
  claims and "Not shipped (STRETCH)" last. `tests/README.md`, `.devcontainer`,
  `check-secrets`, `docs/TESTING.md`, `docs/SECURITY.md` and `docs/AI_USAGE.md` were
  merged at `058edef`. No P2/STRETCH/OVERDRIVE claim and no v1.0.0 tag.
- **P-000 / G-01 (2026-12-18):** Rust workspace, locked dependency pins, CI test/lint
  legs, placeholder Pages site and probe artifacts (`d61de1e`, `4745107`, `916f60c`;
  CI run 50357120546).
- **P-001:** core contracts — error/warning code registry (72 errors, 12 warnings),
  spans, escaping, limits, precheck, cursor, field scanner and hints (`e09a0a4`).
- **P-002:** independent oracle model, civil-date math and matcher; Python
  `datetime` cross-check (`f9c0b4c`, `a8aebdd`).
- **P-003 / P-003B:** IR bitsets, day/year/origin types, canonical keys and
  `to_dialect_text` (`d33cb8f`, `14484dd`, `015421a`).
- **P-004 / P-004B:** CLI shell, clap exit mapping, caret/JSON rendering, stable exit
  codes and the parse seam (`3d0d193`, `fccd106`).
- **P-005 and G-02:** vixie/cronie parser, macros, parse dispatch, the connected
  `parse` command, the manual parse/v1 `ir` object and 40 EC-VIX/EC-MAC/EC-LEX fixture
  rows; 48 `dialect_vixie` tests at G-02 (`84a056d`, `8007721`, `701a4be`, `b9cf08e`).
- **P-010:** strict POSIX parser and E021 refusals, grammar-driven proptests, and the
  ST-4 E204 refusal with its shipped-runtime hint (`bd0b5e1`, `eef4996`, `b735f97`). The
  parse fixture file now has 46 rows (EC-VIX-042 and EC-POSIX-001..005 were added).
- **P-006:** the independent UTC-stepping oracle (`zone`, `step`, `adapter`, `rows`,
  `explain`), the core `Certifier`/`CertifyError`, the engine `OracleCertifier` bridge,
  `xtask check-deps`, warn-only `xtask smells` and the CQ-11 `docs/CONTRIBUTING.md`
  block (`0b846d2`, `dfd4051`, `ba758fc`, `7dd7c5a`, `6c1fca0`).
- **P-007:** Hinnant civil-day arithmetic, the 400-year cycle, day-rule masks, the
  146,097-bit DaySet, finite-span lists and the crate-internal canonical day key;
  45 calendar tests (merged at `0687b8f`; the calendar docs are in `ee7509d`).
- **P-011:** the Quartz 2.5.2 strict parser with wrap ranges, L/W/# constructs, the
  1970-2199 year field, E045 name-step hints, 71 Quartz tests and 61 `quartz.toml`
  parse rows; `Dialect::Quartz` dispatches (`c224396`, `7391dec`, `abda26d`, `0ece6da`,
  `7ef5dd4`, merged at `5250277`).
- **P-012:** seeded oracle query generation (`xtask gen-queries`, 13,312 rows under
  `fixtures/oracle/queries/` — accept 1,500, dst 4,112, k8s 2,000, quartz 2,500 with
  EC-QZ-079, rare 200, vixie 3,000), the Python harness (`oracles/python/run.py`), 13,312
  cronsim answers and 26,624 croniter answers, the aggregate manifest and CK-17-1
  (`ff056b1`, `e617817`, `7819f25`, merged at `5c6c211`). The dst grid is 4,104 rows,
  not 4,056, because tzdata 2026f has three `Pacific/Apia` transitions in 2011.
- **P-013:** the GitHub Actions and robfig v3.0.1 Kubernetes parsers; 18 GHA and 40 K8s
  tests; `parse.toml` grows to 95 rows (31 VIX, 5 MAC, 6 LEX, 5 POSIX, 15 GHA, 33 K8S)
  including the K8s NBSP row (`16b4b30`, `5bbf573`, `1789f01`, merged at `f4ed067` and
  `72403c4`). E100 zone lookup is deferred to the P-016 hook.
- **P-014:** the Go robfig v3.0.1 and Java Quartz 2.5.2 harnesses; 2,000 committed
  robfig answers and 2,500 committed Quartz answers; the EC-QZ-079 measurement shows 23
  firings in 2027 and no 2027-05-31; Go used a 2026f `ZONEINFO` zip, the JDK tzdb is
  2026b (`dd8660d`, `1ab0a5b`, merged at `7d3237d`).
- **P-016 core:** bundled-zone lookup, offset-delta transition cache, gap/fold
  classification, the six shipped runtime policy rows and 53 TZ tests; STRETCH rows are
  absent (`66600b8`, `94757fd`, `d917430`, `665f250`, `60fee3a`, merged at `3f89141`).
  The GHA/K8s parser hooks and `@every` remain.
- **P-008 / G-03:** the certified UTC/fixed decider (`core/src/decide`), `eq`/`never`
  with certified witnesses, the `selftest` skeleton, 47 core decide tests, 16 CLI decide
  tests and 8 `decide.toml` rows; `eq` exact, `eq` not-equal witness and `selftest`
  (`selftest: OK (118 checks)`) are green (`2e713f0`, merged at `802774d`). G-03 was
  reached at 13:13 IST on 2026-12-19, 1 h 43 late against the 11:30 target and inside the
  two-hour slip window.
- **P-016S:** the GHA `timezone:` hook, K8s `TZ=`/`CRON_TZ=` zone lookup (E100/E033/E101)
  and `@every` as an anchored trigger; `parse.toml` grows to 106 rows (18 EC-GHA, 41
  EC-K8S) with the optional `tz` fixture field (`3cff12c`, `685485f`, merged at `47ec79d`).
- **P-031:** the MOD-15 scanner (bounded walk, GHA/K8s/crontab extractors, SARIF
  2.1.0/JSON/text reports, INN-02 cross-parse, SC012 templated YAML and
  `concurrencyPolicy`); 46 scan unit + 27 scan integration tests (`41f7ee0`..`88f6345`,
  merged at `5250839` with follow-ups at `d5cafdf` for engine-backed cross-parse, the
  4096-document cap and unknown CRON_TZ withholding). The P-032 lane adds the lint
  pass, the core metadata/rules switch and the CLI scan command; the trap repo now
  reports exactly 22 shipped P0+P1 findings.
- **P-009:** the wasm slice (`version` and `decide` for eq/never over the P-008 decider
  and `OracleCertifier`), shared core JSON structs, `cargo xtask wasm --site`,
  `cargo xtask web-check`, the hashed site, `boot.js`/`build.json`, the `ci.yml` site job
  and T-19-007 parity; 8 wasm tests and 38 CLI integration tests (`4c36ffd`..`63ad388`,
  merged at `8558fa7`). Local deploy-smoke rows 1-4 are green; U-D6 (Chrome on
  ubuntu-latest) remains open for the first CI deploy-smoke; the full playground is P-040.
- **P-017:** the DST truth table (163 transition rows for the 14 zones with 2024-2030
  transitions plus four control zones) and 45 policy-cell cases covering the six shipped
  rows; core integration tests 4 (`bb0ef4d`, merged at `db1c4d5`). The selftest now
  handles the IANA `tz` fixture rows: 117/117 cases and `selftest: OK (129 checks)`.
- **P-018:** the occurrence engine (field-jumping, UTC/fixed, DST-correct zoned,
  never-again horizon, count/anchored) and `next`/`prev`/`list`/`count` CLI; core 432+57,
  CLI 27+65; MOD-09 39/39; CK-09-1/2/3 and CK-08-3; merged at `5e42585`. CK-17-3 is
  measured: the exact next/prev list comparison over the committed answers has 0 unruled
  mismatches; the 15 list differences are the DIV-DOMDOW-02, DIV-QZ-32 and DIV-PREV-01
  seed rulings.
- **P-019 S4/S5/S6:** zoned Theorem 2 decisions with RD-aware scan, finite spans,
  never/rare/overlap/subset, `Pair<T>` policies, the zoned CLI (`eq`/`never`/`overlap`/
  `subset`/`rare`, `--strict`, `--fail-on-overlap`, IANA `--tz`); core 452+71, CLI 27+73
  and engine 4+10 tests; CK-10-1/2/3 measured (CK-10-2 witness `2027-11-07T06:00:00Z`;
  CK-10-3 witness `1970-01-01T00:15:00Z`); merged at `2511b60` from
  `aebaa9c`/`d76c330`/`de707b0`. CK-10-4 waits for OD-08; the CQ-5 `LintCtx` item waits
  for P-021/P-030; the local witness text display and rare DST note remain follow-ups;
  EC-DEC rows are P-032/P-033; T-10-014 waits for ST-6.
- **P-020:** the proved translator (`translate` API and CLI), INN-13 synthesis with
  Lemmas E/F, `NoLine` refusal witnesses, INN-02 cross-parse and IANA offset-at-from
  shifts; merged at `54466e5` (commits `5dd4280`/`93ad1ba`/`b83c983`) with the zoned
  follow-up `bc910ed`. CK-12-1/2 and EC-TR-027/028 pass; T-12-010..013, 053..055 and 059
  are in the CLI suite; T-12-040..046 (P2-2 diff) remain P2 scope and EC-TR-027/028
  evidence is `hand` pending cronie-sim. Core 511+75, CLI 28+87, engine 4+10.
- **P-030:** 15 P0 lint rules (CP001..CP012, CP016, CP021, CP028), `LintCtx` and
  `SourceMeta`, the silence matrix, `RuleSpec`/`rules()` and the CP009 UX-11 help;
  merged at `1bf1a56` (`cd96e8e`/`30604c6`/`a9eac4c`). CK-14-3 green; the CK-14-1/2
  CLI `lint` cases and the scanner metadata switch to core `rules()` are green in the
  P-032 lane; CP013/peers waits for P-041b.
- **P-021:** `english.rs`, `explain.rs`, `why.rs`, rare narrative, the E900 trace,
  `engine::ask::explain` and the `explain`/`why` CLI text+JSON; merged at `8873641`
  (`b10c128`/`3b0f264`). CK-13-1 passes; CK-13-2's literal `--runtime k8s` form exits
  2/E204 under the default vixie dialect, while `--dialect k8s --runtime k8s` gives the
  full Y1 trace. Explain uses the MOD-13 CP011 sentence and capitalized CP012 dialect;
  lint keeps P-030's MOD-14 wording. Core 542+75, CLI 28+104, engine 4+10.
- **P-040 (lane 25):** the full wasm boundary (`version`, `decide` for
  eq/overlap/subset/never/rare, `explain`, `lint`, `translate`, `occurrences`), the
  shared core JSON documents (10 CLI/wasm byte-for-byte parity tests) and the offline
  playground in `web/` with the E901 guard, the `#s=` share hash, auto-run of example 1
  on an empty hash and the six demo-clock example links. CK-19-1, M-19-6 and M-19-7
  headless evidence is in `docs/GATES.md`; wasm 17, CLI 28+112, xtask 36 (924 total).
  The ST-5 heatmap/timeline are not built; no deploy-smoke, Pages deploy, tag or push.
**P-042 merged:** `web/verify.html` and `web/verify.js` with a
  browser-computed WASM SHA-256 and the CI facts panel, `cargo xtask facts --site out/site`
  (schema `chronotary/facts/v1`, reusing the docs-check collectors), the stronger
  `cargo xtask web-check` (verify page, facts schema, required assets, `_headers`),
  the full `.github/scripts/deploy-smoke.sh` with headless checks, the `site`/`pages`/
  `deploy-smoke` wiring in `ci.yml`, `redeploy.yml` and `liveness.yml`. The facts
  panel reports unavailable values when the contributing prompt is absent; P-033 and P-041 are merged now. No tag, push, release or live Pages change was made from the lane.
**P-032 merged:** `lint` (text/JSON/SARIF, `--fail-on`,
  `--rules`/`--disable`, W007 for bare k8s, CK-14-1/2), `scan` (production engine
  Recheck over `OracleCertifier` and `cross_parse`, text/JSON/SARIF, atomic `--output`,
  E300/E204/E303 paths, CK-15-1/2), the scanner lint pass and core metadata/rules
  switch (trap repo exactly 22 shipped P0+P1 findings: 6 errors, 10 warnings, 6 notes; clean
  control 0 errors/warnings with one SC012 note), the full selftest (60 judge cases
  including in-code explain/why rows, 20,000 differential checks, 200 certified
  witnesses, `selftest: OK (20260 checks)`; `--checks 5` gives 265) and the six-beat
  demo. P-032D is merged and embeds the trap repository with T-16-014; the P-041 audit
  group and P-033 hostile rows were added by later merges. New CLI tests are in `lint_cli.rs`,
  `scan_cli.rs`, `selftest_cli.rs` and `demo.rs`.
- **P-016T remainder:** the engine `ask` path, CLI `eq`/`never` wired through it,
  `--certify-trace`, `certified_from` (`text`/`ir`), W010/E902 and the T-11-036/037 CLI
  assertions; engine 4+7 and CLI 27+42 tests; merged at `f1c466d`. The wasm wiring
  follow-up is closed in lane 25 (`32f3004`); `ask::explain` arrived with P-021.
- **P-016T:** the clean-room oracle text parser, `CrossParse` and the T-11-033..039
  tests; the hand table carries DIV-GHA-01, K8s accepts Unicode White_Space and the
  T-11-034 generated suite now includes GHA/K8s/Quartz (`bb2c08a`, `c99d198`, `2f46cc0`,
  merged at `dc8a410`; follow-up alignment at `637bfc6`/`4652b0d`).
- **P-015:** the foreign-oracle comparator (<!--V:oracle_count-->6<!--/V--> foreign
  implementations: <!--V:oracle_names-->cronsim 2.9, croniter 7.0.0, robfig/cron v3.0.1, Quartz 2.5.2, cron-parser 5.10.7, croner 11.0.1<!--/V-->) over <!--V:oracle_lines-->71060<!--/V--> committed
  answers (agree <!--V:oracle_agree-->20689<!--/V-->, unruled mismatch <!--V:agree_unruled-->0<!--/V-->,
  <!--V:div_count-->19<!--/V--> earned rulings); CK-17-2 robfig/k8s and Quartz DIV-QZ-16
  records in `docs/GATES.md`; the approved uppercase-`WED` vixie fix; merged at `7c949bd`.
- **P-034:** `cargo xtask check-history`, `cargo xtask docs-check [--verify]` with the
  oracle and evidence markers (current evidence profile
  <!--V:evidence_profile-->hand=216, oracle=0, foreign=8, iana=2, spec=334, property=1<!--/V-->), and the `.github` dogfood scan in the CI xtask job.
- **P-041b:** P1 lint rules CP013, CP017, CP018, CP020, CP022, CP023, CP024, CP026,
  CP027 and CP029; `ScheduleRef` peers and certified CP013 collisions; cronie `~`
  random-range parsing; `tz/engine_bugs.rs` with `engine_bug`, `weekday_forward_bug`,
  `catchup_starts`, W011 and W012 (including EC-DEC-051); scanner metadata conversion
  for the P-032 lint wiring. The two stale CP004 fixture rows gain the plan-allowed
  CP027 companion (`revised` reason and `docs/EXPECT_CHANGES.md`); CK-14-3 is green
  and CK-14-1/2 remain P-032's CLI checks.
- **P-032D (merged at `522547c`):** `demo` beat 5 embeds every trap-repo schedule file in the
  binary (`include_str!` for text; `include_bytes!` for the CRLF
  `ops/cron/user.crontab`), writes it to a `Drop`-guarded `chronotary-demo-<pid>`
  temporary folder, runs the real `scan` with root-relative output and removes the
  folder on every path, so the demo works from any current directory. Beats 0-1 keep
  the first-Monday pair and their real outputs; the partial-demo skip rule is
  unchanged. T-16-014 runs from a temporary cwd and asserts the exact
  `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f`
  summary and folder removal; `docs/DEMO.md` records the script. No fixture `expect`
  changed; T-17-037 stays P-033 scope.
- **Documentation:** `docs/ERROR_CODES.md` generated from `codes!` and checked by
  T-01-064 (`6961735`), `docs/GATES.md` G-01/G-02/P-006/P-007 records, the P-006/P-007
  `docs/ARCHITECTURE.md` file maps, `docs/DECISIONS.md` through P-010/P-006/P-007,
  `docs/CONTRIBUTING.md` and `NOTES-FOR-HUMAN.md` (`d545d46`).

### Changed

- The vixie parser now returns E022 for an unknown macro with a `@daily` hint, and the
  CLI prints escaped control characters and stable exit classes.
- The oracle's fold probe is a one-day window (`FOLD_PROBE_SECONDS = 86_400`), with
  probes at -24 h, -8 h, -2 h, +2 h, +8 h and +24 h. T-11-043 asserts the measured
  widest bundled fold instead of the plan's two-hour bound.
- `xtask smells` scopes its counts to crates and lists files over 400 lines; it is
  warn-only and exits 0.
- Error and warning templates are documented in `docs/ERROR_CODES.md`; the A-16
  STRETCH note is included there.

### Fixed

- `b9cf08e`: the `#[cfg(unix)]` invalid-UTF-8 test helper now compiles on
  Linux/macOS (the Windows-only local run had hidden it).
- `6c1fca0`: xtask satisfies the workspace clippy lints without weakening the
  `smells`/`check-deps` behaviour.
- The G-02 CI history: the first `701a4be` run failed at `actions/checkout` because
  several runners could not connect to github.com:443; the rerun exposed the Unix-only
  helper above. The fixed run 50379781598 had the site, lint, Ubuntu and Windows legs
  green; the macOS-stable leg was runner-cancelled, not a test failure.

### Known issues and plan findings

- **MOD-11 fold claim:** the plan's "no fold wider than two hours after 1970" is false
  in tzdata 2026f. The measured widest fold is 25,200 s (7 h) at Antarctica/Vostok
  (1994-01-31T17:00Z); Antarctica/Casey has a 3 h fold (2010-03-04T15:00Z). The code
  follows the evidence; the ruling request is in `NOTES-FOR-HUMAN.md`.
- **MOD-07 W5:** `year_off: 26` for February 2027 conflicts with `year_off = y - 2000`
  (the table/test use 27); see `NOTES-FOR-HUMAN.md`.
- **MOD-03 T-03-072:** the plan expects a lower-case `mon` hint; the shared cursor and
  T-01-071 emit `MON`. Production code is unchanged; the conflict is recorded in
  `docs/DECISIONS.md`.
- **Not merged yet:** P-045 and the human gates; the P-045a README/docs audit is
  complete in lane 35 (pending merge). P-032, P-032D, P-033, P-040, P-041, P-041b,
  P-042 and P-042b are merged; G-03 is reached; P-008, P-009, P-015, P-016S, P-016T,
  P-017, P-018, P-019R, P-020, P-021, P-030, P-031, P-032, P-034, P-040, P-041, P-041b,
  P-042 and P-042b are merged. The 527 P0 fixture ids in `docs/EDGE_CASES.md` remain
  explicitly deferred.
- **Not shipped (STRETCH):** the P2/OVERDRIVE commands. All six dialects and runtimes,
  Debian/Vixie4, AWS EventBridge, Spring, systemd, the LSP and the playground
  timeline/heatmap ship. Translation into AWS remains unshipped.

## P-042b (merged; not tagged)

Status: merged into `main` at `68a5740`; the lane-base details below are historical.
No tag or release was created.

### Added

- **Composite Action:** `action.yml` plus `scripts/action-{download,scan,summary}.sh`.
  Inputs `path`, `version` (default `latest` until the P-045 tag-pin changes it to
  `v1.0.0`), `fail-on` (default `error`), `upload-sarif`, `category` and `args`. The
  download step verifies `SHA256SUMS` before extraction and handles Linux, Windows and
  both macOS assets; the SARIF upload uses `continue-on-error: true` and a `::notice::`,
  the text report goes to the job summary, and the final step alone decides red/green.
- **Workflows:** `ci.yml` gains the `action` shell-test job and the `deep` job (release
  tests with `PROPTEST_CASES=4096`, `selftest --checks 200000`, pending `small_scope`
  and `audit_minute_sweep` notes); `mutants.yml` runs eight shards with no fixed
  `--timeout`, `PROPTEST_CASES=32`, `.cargo/mutants.toml` and a summary job.
- **xtask:** `mutants-summary FILE...` prints caught / (caught + missed + timeout) with
  timeout and unviable counts.
- **CLI config:** `.chronotary.toml` search stops at `.git`; strict validation is E301
  exit 64; `[defaults]`, `[lint]`, `[scan]`, `[gha] ghes` are accepted; CLI flags win and
  `--no-config` skips the file.
- **CLI policies:** `chronotary policies [--runtime R]` prints the shipped rows with
  citations; JSON is `chronotary/policies/v1`.
- **CLI `--policy`:** row id or `gap=<...>[,fold=<...>]` what-if, wired through
  `engine::ask` and the occurrence, lint, explain and why paths. The what-if row is
  local, the note is printed in text mode, and text/JSON evidence names `what-if`.
- **Bounded stdin:** EXPR `-` reads at most 4,097 bytes via `take(4097)`; 4,097 bytes is
  E002 exit 6, one trailing `\n` or `\r\n` is stripped, empty is E001 exit 2, and a
  terminal exits 64 with the hint.
- **Tests:** T-16-008 (policies JSON), T-16-011 (config), T-16-017 (bad
  `CHRONOTARY_NOW`), T-16-122 (stdin), T-16-124 (atomic output, unchanged), EC-OCC-013
  via `--policy gap=shift`, the policy grammar and what-if decision tests, and
  `scripts/action-test.sh` for T-20-004/005/008/023 and the macOS assets. Measured
  workspace total: 1015 tests (core 577+76, CLI 28+164, engine 4+10, oracle 22+5,
  scan 46+27, wasm 17, xtask 39).

### Deferred

- CK-20-3 (`v0.9.0` release) is the human P-043 tag/release step; CK-20-4 needs the
  `chronotary-trap-demo` repository and visible code-scanning alerts. Neither is claimed
  green here.
- `small_scope` (P-033) and `audit_minute_sweep` (P-041) are recorded pending in the
  deep job and docs at the lane base; P-033 and P-041 are merged later, so the current
  selftest is 20,280 checks with 90/90 hostile rows.
- No mutation run was executed, so no mutation score is claimed. `oracles.yml` is not
  added because the `oracles` xtask command and the Node harness are not on this base.
- CP025 GHES gating is P2; `[gha] ghes` is parsed and validated but does not change
  lint output.

## Links

- [README](README.md) — the current checkpoint and the run commands.
- [docs/GATES.md](docs/GATES.md) — gate records and reproduction commands.
- [docs/DECISIONS.md](docs/DECISIONS.md) — decisions and plan-conflict notes.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — the file map and invariants.
- [docs/ERROR_CODES.md](docs/ERROR_CODES.md) — the generated code registry.
- [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md) — the requested rulings.

## P-033 (merged): test arsenal and claims ledger

Status: merged into `main` at `f2c010d`; `e9225b1`/`7d8ec50`/`632d86a` are the lane
commits. The lane-base wording below is historical.

- **Driver and meta-test:** `crates/chronotary-core/tests/common/mod.rs` (library API driver, exact A-41 failure block, `judges.toml` exemption, `CHRONOTARY_CASE`), `meta_edge_catalogue.rs`, `hostile.rs`, `props.rs`, `support_matrix.rs`, `claims.rs`, `readme_claims.rs`, `determinism.rs`, `json_shape.rs`.
- **Ledgers:** `tests/claims.toml` (C-01..C-47 with tier/shipped and exact fn names), `tests/tiers.toml` (tiers, areas, id exceptions, doc-link areas), `docs/EDGE_CASES.md` (383 shipped ids wired after the P-041/P-042b merges, 54 appendix, 527 deferred), `docs/SUPPORT_MATRIX.md`.
- **README:** G-1 three-command block, sampling disclosure under it, C-01..C-47 claims section with docs-check markers (C-24 ec_count/ec_fixture_rows; C-32 evidence_profile; C-40/C-42 markers as shipped).
- **CLI:** `selftest --hostile` runs all 90 hostile fixture rows and prints per-class summary lines; `selftest --checks 5` remains 265 checks.
- **Verification:** full workspace debug suite, fmt, clippy, rustdoc, check-deps, check-workflows, check-fixture-flips and smells run in the lane; see docs/GATES.md for the exact outputs and timings.

## P-035 — feature-freeze sweep (2026-12-20)

- Added `cargo xtask test-all` (`xtask/src/test_all.rs`): fmt, clippy with `-D
  warnings`, the release workspace suite and `docs-check --verify`; it exits 0 on the
  merged tree. The release suite is 1,239 tests (core 578+118, CLI 28+284, engine
  4+10, oracle 28+5, scan 46+28, wasm 17, xtask 85).
- G-08 targeted checks: T-18-125..127 anti-laws 3/3; T-18-140..144 evidence checks
  8/8; T-11-034 `bridge_vs_text` 1/1; meta-test 7/7; readme claims 5/5;
  check-fixture-flips, check-deps, check-history and check-workflows OK.
- Release selftest 20,280 checks; `--checks 200000` 200,280 checks; hostile 90/90;
  demo 22-finding trap summary. Smells warn-only (69 files over 400 lines and the
  existing unlisted test/helper files); hostile-judge probes recorded in docs/GATES.md.
- CI: the selftest job now also runs `selftest --hostile` and `demo`; the deep job
  names `bridge_vs_text` as part of the release suite and keeps accurate echoes for the
  still-unbuilt `small_scope` and `audit_minute_sweep` checks.
- Open G-08 evidence (not hidden): the mutation score is not recorded (the manual
  shard run is affected by runner shutdowns) and the deferred P0 fixture wiring remains
  (P-033 records 527; the current deferred table lists 522).

## INN-04 — bounded-exhaustive small scope (2026-12-20)

- `crates/chronotary-core/tests/it/small_scope.rs` (T-18-130..136, EC-TST-016..018), Tiers/INN-04 and claim C-31 shipped; release 16.9 s, 1,579,682 strings, 1,243 day rules, 1,091 census classes, 0 panics and 0 set/day disagreements.
- Parser caret spans for E006/E007/E014 now stay inside the field when the token is at a separator; existing parser, edge and hostile suites remain green.
- The deep CI job runs `small_scope`; the README/`docs/TESTING.md` markers `small_scope_strings`, `day_rules` and `census_classes` are generated.
- `audit_minute_sweep` and the mutation score remain open.
