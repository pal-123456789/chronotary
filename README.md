# Chronotary

**Code Olympics Winter 2026 · Discipline: PRECISION**

Chronotary is being built as a notary for cron: an answer about when a schedule fires
should come with a proof, a certified counterexample, or an honest "I cannot decide".

> **Current checkpoint, not the final submission README.** This file is current through
> the P-008/G-03 merge (`802774d`), the P-016S/P-017 merges (`47ec79d`, `db1c4d5`), the
> P-019R release-workflow merge (`5fce821`), the P-009 wasm/site merge (`8558fa7`), the
> P-031 scanner merge (`5250839`), the P-015 comparator merge (`7c949bd`), the
> P-011/P-012/P-013/P-014/P-016/P-016T merges, the P-016 core TZ/DST merge
> (`3f89141`), the P-019 S4/S5/S6 merge (`2511b60`), the P-020 translator merge
> (`54466e5`, with the zoned-stage follow-up `bc910ed`), the P-030 lint merge
> (`1bf1a56`), the P-021 explain/why merge (`8873641`), the CK-17-3 next-list
> comparator (P-018/P-015), the P-040 wasm playground (`6798066`), the P-032 CLI
> lint/scan, selftest and demo, and the P-041b P1 lints/engine bugs (`e106a18`), with
> the P-019 witness/rare follow-ups still open. P-042b (composite Action, config and
> policies, `--policy`, bounded stdin) is implemented in lane 32 on top of this base and
> is not merged yet. The P-016T wasm follow-up is closed by P-040. The P-034
> oracle/evidence markers are live; other checkpoint counts remain historical gate
> records until the final judge path, screenshots, claim table and measured counts are
> added at P-045a.

## Run the tests

The full local gate is one command:

```text
cargo test --workspace --locked
```

The other locked checks are:

```text
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo run --locked -p xtask -- check-deps
cargo run --locked -p xtask -- check-history
cargo run --locked -p xtask -- docs-check --verify
cargo run --locked -p xtask -- dogfood
cargo run --locked -p xtask -- smells
```

The seeded oracle-query set is regenerated with:

```text
cargo run --locked -p xtask -- gen-queries
```

At the current checkpoint the measured test run is: 577 core, 76 core integration, 22 + 5
oracle, 4 + 10 engine, 17 wasm, 46 scan unit + 27 scan integration, 39 xtask, 28 CLI unit
and 164 CLI integration tests (1015 total); the CLI driver runs 167 parse fixture rows
(106 in `parse.toml` and 61 in `quartz.toml`) and the P-008 slice adds 8 decide rows plus
the lint/translate fixture rows. The selftest is 60/60 cases, 20,000/20,000 differential
checks and 200/200 certified witnesses: `selftest: OK (20260 checks)`; `--checks 5` gives
265 checks (the plan's 285 includes the P-041 audit group). The generated registry has 72
error codes and 12 warning codes. The P-012 query set adds 13,312 generated rows; its
SplitMix64 vector is one of the xtask tests. Commands and gate records are in
[docs/GATES.md](docs/GATES.md).

## Current checkpoint

- **G-02 is GREEN locally:** the vixie/cronie parser, the `parse` command, the parse/v1
  JSON document and 40 EC-VIX/EC-MAC/EC-LEX rows (gate commit `b9cf08e`).
- **P-010 merged:** strict POSIX parsing, grammar proptests, the ST-4 E204 refusal and
  six more parse rows (46 total).
- **P-006 merged:** the independent UTC-stepping oracle, its policy rows, the
  `OracleCertifier` bridge, `xtask check-deps`, `xtask smells` and the CQ-11
  `docs/CONTRIBUTING.md` block.
- **P-007 merged:** the Hinnant civil-date math, the 400-year cycle, day-rule masks, the
  146,097-bit DaySet, finite-span lists and 45 calendar tests.
- **P-011 merged:** the Quartz 2.5.2 strict parser, E045 name-step hints, 71 Quartz tests
  and 61 `quartz.toml` parse rows (`c224396`..`7ef5dd4`, merged at `5250277`).
- **P-013 merged:** GitHub Actions and robfig/Kubernetes parsers, the 18 GHA and 40 K8s
  tests, 95 `parse.toml` rows and the K8s NBSP row; E100 zone lookup is deferred to the
  P-016 hook (`16b4b30`, `5bbf573`, `1789f01`, merged at `f4ed067` and `72403c4`).
- **P-012 complete:** seeded query generation (`xtask gen-queries`, 13,312 rows) plus the
  Python harness, 13,312 cronsim answers, 26,624 croniter answers, the aggregate manifest
  and CK-17-1 (`ff056b1`, `e617817`, `7819f25`, merged at `5c6c211`).
- **P-014 complete:** the Go robfig v3.0.1 and Java Quartz 2.5.2 harnesses with their
  committed answers (2,000 k8s, 2,500 quartz) and the EC-QZ-079 measurement
  (`dd8660d`, `1ab0a5b`, merged at `7d3237d`).
- **P-016T merged:** the clean-room text oracle, `CrossParse` and the T-11-033..039 tests;
  the GHA combine follows DIV-GHA-01 and K8s follows DIV-ROBFIG-01
  (`bb2c08a`..`2f46cc0`, merged at `dc8a410`; alignment fixes at `637bfc6`/`4652b0d`).
- **P-016 core merged:** bundled-zone lookup, transition cache, gap/fold classification,
  the six shipped DST policy rows and 53 TZ tests (`66600b8`..`60fee3a`, merged at
  `3f89141`); the GHA/K8s hooks and `@every` follow in P-016S.
- **P-008 merged; G-03 reached** at 13:13 IST on 2026-12-19 (1 h 43 late against the
  11:30 target, inside the two-hour slip window): the certified UTC/fixed decider, `eq`
  and `never` with a certified witness, the `selftest` skeleton, 47 core decide tests,
  16 CLI decide tests and 8 `decide.toml` rows (`2e713f0`, merged at `802774d`).
  `eq "0 0 1-7 * 1" "0 0 1-7 * MON"` prints `EQUAL` exit 0;
  `eq "0 9 * * 1-5" "0 9 * * 1-6" --format json` prints `result:false` with a certified
  witness (`2026-12-19T09:00:00Z`, left false/right true) exit 1. At the gate `selftest`
  ended `selftest: OK (118 checks)`; after P-016S/P-017 it is 117/117 cases and
  `selftest: OK (129 checks)` exit 0.
- **P-016S merged:** the GHA `timezone:` hook, K8s `TZ=`/`CRON_TZ=` lookup (E100/E033/E101)
  and `@every` as an anchored trigger; `parse.toml` grows to 106 rows (18 EC-GHA, 41
  EC-K8S) with the optional `tz` fixture field (`3cff12c`, `685485f`, merged at `47ec79d`).
- **P-017 merged:** the DST truth table (163 transition rows for the 14 zones with
  2024-2030 transitions, four control zones) and 45 policy-cell cases covering all six
  shipped rows; core integration tests 4 (`bb0ef4d`, merged at `db1c4d5`).
- **P-019R merged:** the reusable `release.yml` (Windows MSVC, Linux musl, macOS aarch64
  native and x86_64 cross; site tarball, SHA256SUMS, build-provenance attestation,
  tag-only publish), the `ci.yml` xtask/release jobs and the `check-workflows` /
  `check-fixture-flips` commands; xtask tests 13 (`451460e`..`c331118`, merged at
  `5fce821`). End-to-end release, SBOM (OVERDRIVE OD-09) and the macOS x86_64 Rosetta
  run remain deferred; no tag or release was created.
- **P-009 merged:** the wasm slice (`version` and `decide` for eq/never over the P-008
  decider and `OracleCertifier`), shared core JSON structs, `cargo xtask wasm --site`,
  `cargo xtask web-check`, the hashed site, `boot.js`/`build.json`, the `ci.yml` site job
  and T-19-007 parity; 8 wasm tests and 38 CLI integration tests (`4c36ffd`..`63ad388`,
  merged at `8558fa7`). Local deploy-smoke rows 1-4 are green; U-D6 (Chrome on
  ubuntu-latest) remains open for the first CI deploy-smoke; the full playground is P-040.
- **P-031 merged:** the MOD-15 scanner (bounded walk, GHA/K8s/crontab extractors,
  SARIF 2.1.0/JSON/text reports, INN-02 cross-parse, SC012 templated YAML and
  `concurrencyPolicy`); 46 scan unit + 27 scan integration tests; merged at `5250839`
  with follow-ups at `d5cafdf` (engine-backed cross-parse, 4096-document cap, unknown
  CRON_TZ withholding). The P-032 lane adds the lint pass, the core metadata/rules
  switch and the CLI scan command; the trap repo now reports 22 shipped P0+P1 findings.
- **P-032 in lane 24 (awaiting merge):** `lint` (text/JSON/SARIF, `--fail-on`,
  `--rules`/`--disable`, CK-14-1/2), `scan` (production engine Recheck, text/JSON/SARIF,
  atomic `--output`, CK-15-1/2, E300/E204/E303 exits), the full selftest (60 judge cases
  including explain/why, 20,000 differential checks, 200 certified witnesses,
  `selftest: OK (20260 checks)`) and the six-beat demo. The trap repo is exactly 16
  findings (6 errors, 7 warnings, 3 notes) and the clean control stays at 0
  errors/warnings with one SC012 note. P-032D owns the embedded temporary-folder trap
  repository and T-16-014; the P-041 audit group and P-033 hostile rows are absent.
- **P-018 merged:** the occurrence engine (field-jumping, UTC/fixed, DST-correct zoned,
  never-again horizon, count/anchored) and `next`/`prev`/`list`/`count` CLI; core 432+57
  and CLI 27+65 tests; 39/39 MOD-09 ids; CK-09-1/2/3 and CK-08-3 measured; merged at
  `5e42585`. CK-17-3 is measured: the exact next/prev list comparison over the committed
  answers has 0 unruled mismatches, with the 15 list differences covered by the
  DIV-DOMDOW-02, DIV-QZ-32 and DIV-PREV-01 seed rulings.
- **P-019 S4/S5/S6 merged:** the zoned Theorem 2 decider with RD-aware scan, finite spans,
  never/rare/overlap/subset decisions, `Pair<T>` policies, and the zoned CLI
  (`eq`/`never`/`overlap`/`subset`/`rare`, `--strict`, `--fail-on-overlap`, IANA `--tz`);
  core 452+71, CLI 27+73 and engine 4+10 tests; CK-10-1/2/3 measured (the CK-10-2 witness
  is `2027-11-07T06:00:00Z`; CK-10-3's is `1970-01-01T00:15:00Z`); merged at `2511b60`
  from `aebaa9c`/`d76c330`/`de707b0`. CK-10-4 waits for OD-08; the CQ-5 `LintCtx` item
  waits for P-021/P-030; the local witness text display and the rare DST note remain
  follow-ups; EC-DEC rows are P-032/P-033; T-10-014 waits for ST-6.
- **P-020 merged:** the proved translator (`translate` API and CLI), INN-13 day/time
  synthesis with Lemmas E/F, `NoLine` refusal witnesses, INN-02 source/target
  cross-parse and IANA offset-at-from shifts; merged at `54466e5` with the zoned-stage
  follow-up `bc910ed`. CK-12-1/2 and EC-TR-027/028 pass; the zoned tests T-12-010..013,
  053..055 and 059 are in the CLI suite; T-12-040..046 (P2-2 diff) remain P2 scope and
  EC-TR-027/028 evidence is `hand` pending cronie-sim. The full suite is core 511+75,
  CLI 28+87, engine 4+10.
- **P-030 merged:** 15 P0 lint rules (CP001..CP012, CP016, CP021, CP028), `LintCtx`
  and `SourceMeta`, the silence matrix, `RuleSpec`/`rules()` registry and the CP009
  UX-11 help; merged at `1bf1a56` (commits `cd96e8e`/`30604c6`/`a9eac4c`). CK-14-3 is
  green on the lane; the CK-14-1/2 CLI `lint` cases belong to P-032. CP013/peers waits
  for P-041b; the scanner's local metadata should switch to core `rules()` in P-032.
- **P-041b merged:** the P1 lints CP013, CP017, CP018, CP020, CP022, CP023, CP024,
  CP026, CP027 and CP029 join the registry (25 shipped rules; CP014/CP015/CP019/CP025
  stay absent); `LintCtx` gains `ScheduleRef` peers and a certifier for proved
  collisions, the vixie parser accepts cronie `~` random ranges, and
  `tz/engine_bugs.rs` adds `engine_bug`, `weekday_forward_bug`, `catchup_starts`,
  W011 and W012 for `next`/`count`/`list`/`eq` and the EC-DEC-051 case. CK-14-3 is
  green; CK-14-1/2 are green through P-032's `lint` command. The scanner extracts the
  CP029 policy and crontab command, converts its metadata to the core type, and now
  passes earlier `ScheduleRef` peers and the engine certifier so CP013 fires in
  `scan`; the trap repo reports the P0+P1 total (22 findings: 6 errors, 10 warnings,
  6 notes). Smoke tests on the merged tree: core 575+76, CLI 28+150, engine 4+10,
  scan 47+27, oracle 22+5, wasm 17, xtask 36.
- **P-021 merged:** `english.rs`, `explain.rs`, `why.rs`, rare narrative, E900 trace
  integration, `engine::ask::explain` and `explain`/`why` CLI text+JSON; merged at
  `8873641` (`b10c128`/`3b0f264`). CK-13-1 passes; CK-13-2's literal `--runtime k8s`
  form exits 2/E204 under the default vixie dialect (MOD-00), while `--dialect k8s
  --runtime k8s` produces the full Y1 trace. Explain uses the MOD-13 CP011 sentence and
  capitalized CP012 dialect; lint keeps P-030's MOD-14 wording. The core suite is
  542+75, CLI 28+104, engine 4+10.
- **P-040 (lane 25):** the full wasm boundary (`version`, `decide` for
  eq/overlap/subset/never/rare, `explain`, `lint`, `translate`, `occurrences`), the
  shared core JSON documents (the CLI and wasm serialize the same structs; 10
  byte-for-byte parity tests) and the offline playground in `web/` (form, verdict,
  evidence, witness, explain, next, lint and translate panels; `#s=` share hash; the
  E901 guard; auto-run of example 1 on an empty hash; the six demo-clock examples).
  CK-19-1 and M-19-6/M-19-7 headless evidence is in [docs/GATES.md](docs/GATES.md);
  17 wasm, 28+112 CLI and 36 xtask tests. The heatmap and 30-day timeline are ST-5
  and not built. No deploy-smoke, Pages deploy, tag or push; P-042 and the human
  deployment remain.
- **P-041b merged:** the P1 lints CP013, CP017, CP018, CP020, CP022, CP023, CP024,
  CP026, CP027 and CP029 (25 shipped rules), `ScheduleRef` peers and CP013 collisions,
  cronie `~` random ranges, `tz/engine_bugs.rs` with W011/W012 and EC-DEC-051; merged
  at `e106a18` (commits `41a70e4`..`a450b43`). The smoke run is core 577 unit + 76
  integration, CLI 28 unit + 150 integration, engine 4 + 10, oracle 22 + 5, scan 46 + 27,
  wasm 17 and xtask 36 before this lane.
- **P-042b in lane 32 (awaiting merge):** the composite Action (`action.yml` plus
  `scripts/action-*.sh`) with `fail-on: error`, a `version` input, SARIF upload with
  `continue-on-error` and a `::notice::`, the text step summary, and macOS assets
  verified from `SHA256SUMS`; `.github/workflows/ci.yml` gains the `action` and `deep`
  jobs (the latter records `small_scope`/`audit_minute_sweep` as pending for P-033/P-041);
  `mutants.yml`, `.cargo/mutants.toml` and `xtask mutants-summary`; CLI `.chronotary.toml`
  loading (`--no-config`, E301), the `policies` command, the `--policy` row-id/what-if
  grammar wired through `engine::ask` and the occurrence, lint, explain and why paths,
  bounded stdin (4,097 bytes -> E002, one trailing line break stripped, empty -> E001,
  terminal -> exit 64 with the hint), and invalid `CHRONOTARY_NOW` -> E110. The atomic
  `--output` path from P-032 is verified by T-16-124. CK-20-3/CK-20-4 (the release and
  the demo repository) are human/CI evidence and are not claimed green here; no tag,
  push or release was made.
- **P-016T merged:** the engine `ask` path, CLI `eq`/`never` routed through it,
  `--certify-trace`, `certified_from` (`text`/`ir`), W010/E902 and the T-11-036/037 CLI
  assertions; engine 4+7 and CLI 27+42 tests; merged at `f1c466d`. The wasm slice still
  calls the decider directly (follow-up); `ask::explain` waits for P-021.
- **P-015 merged:** the foreign-oracle comparator (<!--V:oracle_count-->4<!--/V--> foreign
  implementations: <!--V:oracle_names-->cronsim 2.9, croniter 7.0.0, robfig/cron v3.0.1, Quartz 2.5.2<!--/V-->) over <!--V:oracle_lines-->44436<!--/V--> committed
  answers (agree <!--V:oracle_agree-->18536<!--/V-->, unruled mismatch <!--V:agree_unruled-->0<!--/V-->,
  <!--V:div_count-->15<!--/V--> earned rulings; the per-oracle breakdown is in the generated table
  below), the CK-17-2 robfig/k8s and Quartz DIV-QZ-16 results in docs/GATES.md, and the
  approved uppercase-`WED` vixie fix; core integration comparator tests (`ee8d44f`,
  `cd5275b`, merged at `7c949bd`). The next-list/DIV-QZ-32 half is measured by P-018's
  CK-17-3 (the seed list rulings are in the comparator); the
  EC-ORX-008 Apia finding is in NOTES-FOR-HUMAN.
- **P-034 merged:** `cargo xtask check-history`, `cargo xtask docs-check [--verify]` with the
  oracle and evidence markers, and the `.github` dogfood step in the CI xtask job.
- The CI/Pages history and the G-02 CI caveat (the macOS-stable leg was runner-cancelled;
  the Linux/Windows and lint legs were green) are recorded in [docs/GATES.md](docs/GATES.md).

## Foreign-oracle agreement

`cargo xtask docs-check` fills this table from the committed answers and the divergence
rulings; the P-015 comparator test fails on any unruled mismatch.

<!--V:oracle_table-->| Oracle | Answers | Agree | Ruled | Unruled | Not computable |
|---|---:|---:|---:|---:|---:|
| cronsim 2.9 | 13312 | 12034 | 1276 | 0 | 2 |
| croniter 7.0.0 | 26624 | 2231 | 1699 | 0 | 22694 |
| robfig/cron v3.0.1 | 2000 | 2000 | 0 | 0 | 0 |
| Quartz 2.5.2 | 2500 | 2271 | 31 | 0 | 198 |
| **total** | 44436 | 18536 | 3006 | 0 | 22894 |
<!--/V-->

## What works now

| Surface | State at this checkpoint |
|---|---|
| Parser | vixie/cronie, strict POSIX, GHA, robfig/K8s and Quartz; 167 parse rows |
| IR | parse/v1 JSON `ir` object, canonical keys and `to_dialect_text` |
| Calendar | `cal/civil`, `cycle`, `dayrule`, `dayset`, finite-span lists |
| Core TZ | bundled-zone lookup, transition cache, gap/fold classes, six shipped policy rows |
| Oracle | UTC-stepping oracle, its policy rows, gaps/folds/trace and the clean-room text parser |
| Engine | `OracleCertifier` bridge and the cross-parse `CrossParse` |
| Scan | bounded scanner, GHA/K8s/crontab extraction, core lint findings, SARIF/JSON/text reports, CLI `scan` |
| Lint | 25 shipped CP rules (P0 + P1), silence matrix, CLI `lint` with text/JSON/SARIF and filters |
| Wasm | `version`, `decide` (eq/overlap/subset/never/rare), `explain`, `lint`, `translate` and `occurrences` over the certified engine and core; hashed site; offline playground |
| CLI | `parse`, `next`/`prev`/`list`/`count`, `eq`/`overlap`/`subset`/`never`/`rare`, `translate`, `explain`/`why`, `lint`, `scan`, `selftest`, `demo`, `policies`, `version`; stable exit codes, JSON/SARIF/caret, bounded stdin `-`, `.chronotary.toml` and `--policy` (lane 32) |
| Action | `action.yml` composite Action for Linux, Windows and macOS with checksum verification, `fail-on: error`, SARIF upload `continue-on-error`, notice and job summary; shell-tested locally |
| xtask | `check-deps`, `check-history`, `docs-check`, `dogfood`, `smells`, `gen-queries`, `mutants-summary`, `check-workflows`, `check-fixture-flips`, `wasm`, `web-check` |
| Registry | 72 errors + 12 warnings, generated in [docs/ERROR_CODES.md](docs/ERROR_CODES.md) |

Try the parser:

```text
cargo run --locked -p chronotary-cli -- --version
cargo run --locked -p chronotary-cli -- parse '*/15 9-17 * * 1-5' --format json
cargo run --locked -p chronotary-cli -- parse '0 0 */2 * sun' --format json
cargo run --locked -p chronotary-cli -- parse --dialect posix '0 0 1,15 * 1'
cargo run --locked -p chronotary-cli -- parse '@Daily'
cargo run --locked -p chronotary-cli -- parse '0 0 * * *' --runtime debian
```

The last two are intentional refusals: E022 with the `@daily` hint, and E204 because
Debian is ST-4 and is not shipped.

## Composite Action (lane 32)

`action.yml` is a composite Action that downloads the release binary for Linux, Windows
or macOS, verifies it against `SHA256SUMS`, runs `chronotary scan --format sarif`, writes
the text report to the job summary, uploads SARIF with `continue-on-error` and a
`::notice::` when the upload fails, and fails the job only when findings meet `fail-on`
(default `error`). Once the P-045 tag exists, the consumer block is:

```yaml
permissions: { contents: read, security-events: write }
steps:
  - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
  - uses: pal-123456789/chronotary@v1.0.0
```

Code-scanning alerts need public repos or GitHub Code Security on private ones; without
it set `upload-sarif: false`. Errors block; warnings appear as code-scanning alerts.
Tighten with `fail-on: warning` once clean, or silence a rule with `args: --disable CP009`.
Fork PRs cannot upload because their token is read-only; run the Action on push or a
schedule. The `version` input defaults to `latest` until the P-045 tag-pin commit changes
it to `v1.0.0`.

## Cron lines that surprise people

| Line | What it looks like | What it does |
|---|---|---|
| `0 9 1-7 * 1` | the first Monday of the month | cron and Kubernetes run it on days 1 to 7 **and** on every Monday: 124 days in 2027, not 12 |
| `MON-FRI/2` | Monday, Wednesday, Friday | Kubernetes: yes. Quartz 2.5.2 ignores the `/2` and runs all five days |
| `0 2,3 * * *` in New York, 14 March 2027 | two runs, an hour apart | cron starts it twice within seconds at 3:00; Kubernetes runs it once |
| `0 9 * * *` in a GitHub workflow, meant as 09:00 New York | 09:00 in New York | GitHub runs it at 09:00 UTC: 04:00 EST in winter and 05:00 EDT from 14 Mar 2027 |

The fourth row is a certified refusal rather than a UTC rewrite:

```text
$ chronotary translate "0 9 * * *" --from vixie --tz America/New_York --to gha --now 2026-12-18T18:00:00Z
cannot translate: same text, different runtime behaviour
counterexample: 2027-03-14T13:00:00Z (Sunday 14th): the source fires, the rewrite does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
hint: GitHub Actions runs cron in UTC; set `timezone:` in the workflow or pass `--to-tz`.
```

## Not merged yet

The P-032 CLI lint/scan, full selftest and demo are merged; the P-040 playground and the
P-041b P1 lints/engine bugs are merged; P-032D owns the embedded temporary-folder trap
repository and T-16-014. P-041's audit group (`--audit`, `--timing`, the selftest audit
line and the `audit_minute_sweep` deep check), P-033's driver/hostile rows/claims and
`small_scope`, P-042's verify/facts/deploy-smoke, P-045a's final README and the release
assets are not merged. P-042b is implemented in lane 32 and is not merged yet. The
P-019 witness/rare follow-ups remain. The AWS, Spring and systemd parsers are STRETCH and
are not shipped. No claim is made for any of these until they are merged and tested.

Debian and Vixie4 are refused with E204 until ST-4, and the AWS, Spring and systemd
dialects are refused with E034 until their STRETCH items ship.

## Main decisions

- The read-only plan folder is binding. A-52 is applied literally: gates are deadlines,
  plan contradictions go to `NOTES-FOR-HUMAN.md`, and no expected value is copied from a
  run or used to hide a failing case.
- The core has no I/O and never reads the clock. The oracle is independently implemented
  (no core/jiff/chrono/chrono-tz) and certifies the core. The engine is the only join
  point; CLI and wasm reach the engine.
- The parser follows the vixie/cronie and strict POSIX grammars; the parse/v1 `ir` shape
  is the manual MOD-02 §5 object; every edge fixture row carries evidence and a
  derivation, and the current evidence profile is
  <!--V:evidence_profile-->hand=203, oracle=0, foreign=8, iana=2, spec=32, property=0<!--/V-->.
- ST-4 is refused, not approximated: Debian and Vixie4 return E204 and no quirks are
  implemented. The R-5 parse helper is listed in `docs/ARCHITECTURE.md`.
- `docs/ERROR_CODES.md` is generated from the `codes!` table; T-01-064 checks every code
  appears. `docs/CONTRIBUTING.md` holds the CQ-11 convention block.
- Plan findings: the oracle found that MOD-11's "no fold wider than two hours after 1970"
  claim is false in tzdata 2026f (7 h at Antarctica/Vostok, 3 h at Antarctica/Casey); the
  oracle uses a one-day probe and T-11-043 asserts the measured folds. MOD-07 W5's
  `year_off: 26` is inconsistent with `year_off = y - 2000` (the table/test use 27).
  MOD-03's lower-case `mon` hint conflicts with the shared upper-case `MON`; the code
  keeps `MON`. The rulings are requested in [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md).
- The final README at P-045a will carry the complete judge path, claim table and
  measured counts; this checkpoint README lists merged surfaces and labels the lane-32
  P-042b work separately.

## Limits and cases we do not handle

- **cronie and the repeated hour (W012).** cronie runs a job with a `*` hour on both
  passes of the repeated hour; with `0-23` it is a fixed job, which runs once in that
  hour. (`eq` compares start times; in March cronie also starts the fixed job twice,
  10 s apart: see Limits, W012.) `count` prints the start total and `next`/`list`
  print the W012 warning; equality still compares start times only.
- Debian and Vixie4 runtime acceptance is not shipped; E204 is proved by
  `runtime_switches_are_refused_until_st4` and fixture `EC-VIX-042`.
- The hostile EC-HOST 1-37 suite (`T-01-030..050`) and the K8s NBSP row (`T-01-072`) are
  pending. The current hostile checks are the 4097-byte E002, ESC E003, tab and
  no-panic property `t_01_063_parse_never_panics`; the CLI parse rows are run by
  `edge_driver::parse_fixture_rows_match_the_cli_parse_command`.
- The unshipped dialects (`aws`, `spring`, `systemd`) are refused by the E034 branch in
  `crates/chronotary-core/src/dialect.rs`; they are STRETCH and are not shipped. The P0
  Quartz/GHA/K8s parsers and their tests are merged.
- The P-041 audit group (`--audit`, `--timing`, the selftest audit line and the
  `audit_minute_sweep` deep check), the P-032D embedded demo trap repository and P-033's
  hostile rows/claims and `small_scope` are not shipped at this checkpoint; no claim is
  made for them.
- An expression read from stdin (`-`) is capped at 4,096 bytes; 4,097 bytes gives E002
  exit 6 (`t_16_122_stdin_size_limit_and_empty_input`). Exactly one trailing line break
  is stripped (`t_16_122_stdin_strips_exactly_one_line_break`), and a terminal on stdin
  exits 64 with the hint (`t_16_122_terminal_stdin_is_refused_with_exit_64`).
- `.chronotary.toml` is searched from the current directory upward and stops at `.git`;
  invalid content is E301 exit 64 (`t_16_011_invalid_config_is_e301_exit_64`).
  `[gha] ghes` is accepted and validated but CP025 GHES gating is P2 and not shipped.
- The final judge path and the 8 tests to read first (`tests/README.md`) arrive with
  P-045a; the committed fixture rows and the module tests are the current evidence.

## Not shipped (STRETCH)

Debian/Vixie4 quirks, AWS EventBridge Tier B, Spring, systemd Tier C, the LSP, the macOS
release legs, the Node oracle harnesses and the playground heatmap/timeline are not
shipped. The shipped surfaces refuse loudly: E034 for unshipped dialects and E204 for
Debian/Vixie4. No STRETCH claim is made.

## How AI was used

- The implementation, tests, fixtures and documentation were written with the DeepSeek
  Harness coding agent under the human owner's direction.
- The human set the product, the Precision lane, the binding plan and the deadlines, is
  responsible for the final review, and makes the plan rulings.
- The AI read the read-only plan folder and the pinned API cheatsheet; it did not copy
  third-party code. The plan folder is not part of this repository.
- Merged features are covered by tests or fixtures; the gate/decision notes record what
  was run, and gaps are listed under Limits. No measured claim is invented.
- No percentage of AI involvement is claimed here; the human owner is responsible for the
  submission, the final review and the remaining rulings.

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — the file map and the invariants.
- [docs/DECISIONS.md](docs/DECISIONS.md) — the decisions and the plan-conflict notes.
- [docs/GATES.md](docs/GATES.md) — the gate records and commands.
- [docs/PLAN-STATUS.md](docs/PLAN-STATUS.md) — the live audit of every plan row, its lane
  and the open gaps.
- [docs/ERROR_CODES.md](docs/ERROR_CODES.md) — the generated 72 + 12 registry.
- [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) — the CQ-11 convention block.
- [docs/DIVERGENCES.md](docs/DIVERGENCES.md) — the divergence log.
- [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md) — requested plan rulings and the smell sweep.

Live (G-01 placeholder): <https://pal-123456789.github.io/chronotary/>. There is no
release tag yet. The repository is <https://github.com/pal-123456789/chronotary>.

## License

MIT OR Apache-2.0; see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
