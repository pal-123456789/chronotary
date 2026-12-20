# Chronotary · Code Olympics Winter 2026 · Discipline: PRECISION

A notary for cron: every answer about when a schedule fires comes with a proof or a certified counterexample.

[![The playground answering "first Monday": the exact cron line, and the proof that Kubernetes has none](docs/assets/playground.png)](https://pal-123456789.github.io/chronotary/)

<!--V:test_count-->1211<!--/V--> tests · <!--V:ec_count-->383<!--/V--> named edge cases · <!--V:oracle_count-->4<!--/V--> foreign oracles · mutation not recorded · 0 unsafe · [playground](https://pal-123456789.github.io/chronotary/) · [releases](https://github.com/pal-123456789/chronotary/releases)

```text
cargo test --workspace --locked                    # the whole suite, one command. Needs Rust >= 1.98 (rustup update stable); the first run downloads crates, later runs are offline
cargo run --locked -p chronotary-cli -- selftest   # the judge set + a differential against the independent oracle, inside the binary
cargo run --locked -p chronotary-cli -- demo       # the guided tour, fixed clock 2026-12-18T18:00:00Z
```
Debug builds run 10 % of the differential lines and 1 in 16 small-scope strings; `cargo test --workspace --release --locked` runs every line (C-31, C-33, C-40).
To type `chronotary` as in the rest of this page: `cargo install --path crates/chronotary-cli --locked`, or use a release binary.
[No Rust here? Codespaces, Docker or a binary](#no-rust-here)

## You wrote 'first Monday'. Cron disagrees. [C-45]

`0 9 1-7 * 1` runs on 124 days in 2027, not 12: cron runs it when the day of month OR the weekday matches (`chronotary lint`, CP028).
<!--run exit=0 contains="*/31,2-7"-->
```text
$ chronotary translate "0 0 9 ? * MON#1" --from quartz --to vixie --now 2026-12-18T18:00:00Z
vixie:  0 9 */31,2-7 * 1
proof: equal - exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
note:  cronie reads */31 as day 1 and logs "Step size 31 higher than possible maximum of 30"
```
<!--run exit=1 contains="2026-12-21"-->
```text
$ chronotary translate "0 0 9 ? * MON#1" --from quartz --to k8s --now 2026-12-18T18:00:00Z
cannot translate: no single Kubernetes cron line can say this
counterexample: 2026-12-21T09:00:00Z (Monday 21st): the rewrite fires, the source does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
no single Kubernetes cron line can say this
  it runs on Mon 2027-01-04, so a line must contain "day 4" or "Monday"
  "day 4" would also run on Thu 2027-02-04
  "Monday" would also run on Mon 2026-12-21
every date above was re-checked by chronotary-oracle
```

## Point it at a repo

<!--run exit=1 trimmed contains="CP009"-->
```text
$ chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z
.github/workflows/backup.yml:4:14  warning  CP021  01:30 on 2027-11-07 is in a fold; gha does not document what happens (row gha-tz): runtime-dependent.
    help: Avoid local times in DST transition hours.
.github/workflows/poll.yml:4:14  error  CP007  runs 3 min apart at 2026-12-18T18:00:00Z -> 2026-12-18T18:03:00Z; GitHub's minimum interval is 5 minutes.
.github/workflows/yearly.yml:4:14  error  CP005  never fires: exact (period proof).
deploy/k8s/cleanup-cronjob.yaml:6:14  warning  CP009  CronJob "cleanup" has no spec.timeZone: it runs in kube-controller-manager's local time zone.
...
20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f
```

## One more [C-02]

<!--run exit=1 evidence=exact contains="2027-11-07 01:00 EST"-->
```text
$ chronotary eq "0 * * * *" "0 0-23 * * *" --tz America/New_York --runtime cronie --now 2026-12-18T18:00:00Z
NOT EQUAL
evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
witness:  2027-11-07 01:00 EST (2027-11-07T06:00:00Z)  left fires, right does not
          certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
```
cronie runs a job with a `*` hour on both passes of the repeated hour; with `0-23` it is a fixed job, which runs once in that hour. (`eq` compares start times; in March cronie also starts the fixed job twice, 10 s apart: see Limits, W012.)

## Other locked checks

```text
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo run --locked -p xtask -- test-all
cargo run --locked -p xtask -- check-deps
cargo run --locked -p xtask -- check-history
cargo run --locked -p xtask -- check-secrets
cargo run --locked -p xtask -- docs-check --verify
cargo run --locked -p xtask -- dogfood
cargo run --locked -p xtask -- smells
```

## No Rust here?

1. **Codespaces:** open the repository, then `cargo test --workspace --locked`.
2. **Docker:** `docker run --rm -v "${PWD}:/w" -w /w -e CARGO_TARGET_DIR=/tmp/t rust:1.98 cargo test --workspace --locked` (PowerShell or bash; in cmd.exe write `%cd%` instead of `${PWD}`).
3. **Windows with Rust:** install the Visual Studio C++ Build Tools (the linker), then use the G-1 block above.
4. **A binary:** download the release asset for your OS, verify `SHA256SUMS`, then run `./chronotary` (or `.\chronotary.exe` on Windows) from the extracted folder; the binary is not on PATH.

The release page is <https://github.com/pal-123456789/chronotary/releases>. The first run of `cargo test` downloads crates; later runs are offline.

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
- **P-032 and P-032D merged:** `lint` (text/JSON/SARIF,
  `--fail-on`, `--rules`/`--disable`, CK-14-1/2), `scan` (production engine Recheck,
  text/JSON/SARIF, atomic `--output`, CK-15-1/2, E300/E204/E303 exits), the full
  selftest (60 judge cases including explain/why, 20,000 differential checks, 200
  certified witnesses, the 20 audit pairs and `selftest: OK (20280 checks)`) and the six-beat demo. The trap
  repo reports 22 findings after P-041b and the clean control stays at 0
  errors/warnings with one SC012 note. P-032D embeds every trap-repo schedule file
  (the CRLF `ops/cron/user.crontab` with `include_bytes!`), writes it to a
  `Drop`-guarded temporary folder, runs the real `scan` with root-relative output and
  removes the folder again, so `demo` works from any current directory; T-16-014 checks
  the exact summary and folder removal. Beats 0-1 keep the first-Monday pair. The
  P-041 audit group and P-033 hostile rows were added by their later merges.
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
  is supplied by P-030; the local witness text now renders the zone abbreviation and
  offset (CK-10-2 shows `2027-11-07 01:00 EST`); the rare DST note remains a follow-up;
  EC-DEC rows are supplied by P-032/P-033; T-10-014 waits for ST-6.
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
  green on the lane; the CK-14-1/2 CLI `lint` cases, CP013/peers and the scanner metadata switch are now merged (P-032/P-041b); the scanner now uses core `rules()` and metadata (P-032).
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
- **P-041 merged:** the INN-03 full-cycle audit.
  `crates/chronotary-oracle/src/audit.rs` adds `cycle_days`, `time_set` and `relate`
  over all 146,097 days; `engine::ask` compares the oracle relation and counts with the
  verdict, emits W008 (`zoned`/`mixed-offset`/`year-field`/`anchored`) when the question
  is outside the audit, and E903/exit 7 on a disagreement. `--audit` works on `eq`,
  `subset`, `overlap`, `never` and `rare`; `--timing` prints `elapsed: <ms> ms` on
  stderr only. `eq "0 9 * * 1-5" "0 9 * * MON-FRI" --audit` prints `EQUAL` and
  `audited: 146097 days, 0 differences`; T-16-125's first-Monday pair audits equal
  with 4,800 firings per cycle. The selftest gains `audit: 20/20 agree (146097 days
  each)` and the totals 20,280 (285 with `--checks 5`). T-11-040/041, T-16-100..105,
  T-16-108, T-16-125/126 are green.
- **P-033 merged:** the MOD-18 driver/testkit with the exact A-41 failure block, `fixtures/edge/judges.toml`, the meta-test (383 shipped edge rows wired, 348 data rows, 527 P0 rows transparently deferred), the 80-row hostile suite plus EC-HOST-001..010, property tests, C-01..C-47 claims ledger, `tests/tiers.toml`, `docs/EDGE_CASES.md`, `docs/SUPPORT_MATRIX.md`, README claims and `selftest --hostile` (90/90). The full debug suite is 1,202 tests; the debug core integration run takes about five minutes, so the 5-minute debug target is not claimed.
- **P-021 merged:** `english.rs`, `explain.rs`, `why.rs`, rare narrative, E900 trace
  integration, `engine::ask::explain` and `explain`/`why` CLI text+JSON; merged at
  `8873641` (`b10c128`/`3b0f264`). CK-13-1 passes; CK-13-2's literal `--runtime k8s`
  form exits 2/E204 under the default vixie dialect (MOD-00), while `--dialect k8s
  --runtime k8s` produces the full Y1 trace. Explain uses the MOD-13 CP011 sentence and
  capitalized CP012 dialect; lint keeps P-030's MOD-14 wording. The core suite is
  542+75, CLI 28+104, engine 4+10.
- **P-040 merged:** the full wasm boundary (`version`, `decide` for
  eq/overlap/subset/never/rare, `explain`, `lint`, `translate`, `occurrences`), the
  shared core JSON documents (the CLI and wasm serialize the same structs; 10
  byte-for-byte parity tests) and the offline playground in `web/` (form, verdict,
  evidence, witness, explain, next, lint and translate panels; `#s=` share hash; the
  E901 guard; auto-run of example 1 on an empty hash; the six demo-clock examples).
  CK-19-1 and M-19-6/M-19-7 headless evidence is in [docs/GATES.md](docs/GATES.md);
  17 wasm, 28+112 CLI and 36 xtask tests. The heatmap and 30-day timeline are ST-5
  and not built. P-042 and P-042b are merged; the live Pages deployment, tag and release remain human/P-043.
- **P-041b merged:** the P1 lints CP013, CP017, CP018, CP020, CP022, CP023, CP024,
  CP026, CP027 and CP029 (25 shipped rules), `ScheduleRef` peers and CP013 collisions,
  cronie `~` random ranges, `tz/engine_bugs.rs` with W011/W012 and EC-DEC-051; merged
  at `e106a18` (commits `41a70e4`..`a450b43`). The smoke run is core 577 unit + 76
  integration, CLI 28 unit + 150 integration, engine 4 + 10, oracle 22 + 5, scan 46 + 27,
  wasm 17 and xtask 36 before this lane.
- **P-042b merged:** the composite Action (`action.yml` plus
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
  assertions; engine 4+7 and CLI 27+42 tests; merged at `f1c466d`. The wasm slice now routes through `engine::ask`; `ask::explain` arrived with P-021 and P-040.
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
- **P-042 merged:** `web/verify.html` and `web/verify.js` (browser WASM
  hash, CI facts panel, textContent only), `cargo xtask facts --site out/site`,
  the stronger `web-check` (verify page, facts schema, asset list, `_headers`), the full
  `.github/scripts/deploy-smoke.sh` with headless checks, `ci.yml` site/pages/deploy-smoke
  wiring, `redeploy.yml` and `liveness.yml`. Live Pages smoke and the `v0.9.0`/`v1.0.0`
  snapshots are human deployment steps; no tag, push or release was created from the lane.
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

## Verify it yourself

The deployment is built by the `site` job from a green CI run. The lane-31 verify page,
[verify.html](https://pal-123456789.github.io/chronotary/verify.html), recomputes the
served WASM SHA-256 in the browser and compares it with `build.json`; [facts.json](https://pal-123456789.github.io/chronotary/facts.json)
records what the same CI run measured. The footer shows the version, tzdata, commit and
WASM hash. The live page appears after the next green `main` deploy that includes this
worktree.

- `build.json` carries the version, tag, commit, CI run, tzdata, `wasm_sha256` and the
  content-addressed asset directory.
- `facts.json` carries <!--V:test_count-->1211<!--/V--> tests, <!--V:ec_count-->383<!--/V-->
  named edge cases, evidence profile <!--V:evidence_profile-->hand=212, oracle=0, foreign=8, iana=2, spec=126, property=0<!--/V-->,
  <!--V:oracle_count-->4<!--/V--> foreign oracles over <!--V:oracle_lines-->44436<!--/V-->
  answers with <!--V:agree_unruled-->0<!--/V--> unruled mismatches. The values are
  produced by the same collectors as `cargo xtask docs-check`.
- Local checks: `cargo run --locked -p xtask -- facts --site out/site` and
  `cargo run --locked -p xtask -- web-check out/site`.
- The deploy-smoke script compares the served bytes with the CI artifact, checks the
  CSP meta and runs headless checks on the playground and the verify page.

The facts panel reports `small_scope` as `unavailable` because INN-04 is not built;
`meta_test` and `audit_selftest` are available from the merged P-033/P-041 work, so
`cargo xtask facts` must be re-run on the current tree to refresh a stale panel.

To check a release yourself:

```text
sha256sum -c --ignore-missing SHA256SUMS
Get-FileHash .\chronotary-x86_64-pc-windows-msvc.zip -Algorithm SHA256
gh attestation verify chronotary-x86_64-unknown-linux-musl.tar.gz -R pal-123456789/chronotary
```

A hash match shows that the served file equals the file CI built. A provenance
attestation shows that CI built it from the named commit. Neither proves that the
decider is correct: that is what [SOUNDNESS.md](docs/SOUNDNESS.md), the independent
oracle and the tests are for.

## What works now

| Surface | State at this checkpoint |
|---|---|
| Parser | vixie/cronie, strict POSIX, GHA, robfig/K8s and Quartz; 167 parse rows |
| IR | parse/v1 JSON `ir` object, canonical keys and `to_dialect_text` |
| Calendar | `cal/civil`, `cycle`, `dayrule`, `dayset`, finite-span lists |
| Core TZ | bundled-zone lookup, transition cache, gap/fold classes, six shipped policy rows |
| Oracle | UTC-stepping oracle, its policy rows, gaps/folds/trace, the clean-room text parser and the 146,097-day audit (`audit.rs`) |
| Engine | `OracleCertifier` bridge, the cross-parse `CrossParse` and the full-cycle audit with W008/E903 |
| Scan | bounded scanner, GHA/K8s/crontab extraction, core lint findings, SARIF/JSON/text reports, CLI `scan` |
| Lint | 25 shipped CP rules (P0 + P1), silence matrix, CLI `lint` with text/JSON/SARIF and filters |
| Wasm | `version`, `decide` (eq/overlap/subset/never/rare), `explain`, `lint`, `translate` and `occurrences` over the certified engine and core; hashed site; offline playground |
| CLI | `parse`, `next`/`prev`/`list`/`count`, `eq`/`overlap`/`subset`/`never`/`rare` (with `--audit`), `translate`, `explain`/`why`, `lint`, `scan`, `policies`, `selftest`, `demo`, `version`; `--timing` on stderr only; stable exit codes, JSON/SARIF/caret |
| xtask | `check-deps`, `check-history`, `docs-check`, `dogfood`, `facts`, `smells`, `gen-queries`, `check-workflows`, `check-fixture-flips`, `mutants-summary`, `wasm`, `web-check` |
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

## Composite Action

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

<!--run exit=1 contains="2027-03-14"-->
```text
$ chronotary translate "0 9 * * *" --from vixie --tz America/New_York --to gha --now 2026-12-18T18:00:00Z
cannot translate: same text, different runtime behaviour
counterexample: 2027-03-14T13:00:00Z (Sunday 14th): the source fires, the rewrite does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
hint: GitHub Actions runs cron in UTC; set `timezone:` in the workflow or pass `--to-tz`.
```

## Current state and remaining work

All committed P0/P1 prompts through P-033 are merged, including P-032/P-032D, P-040,
P-041, P-041b, P-042 and P-042b. P-035's freeze sweep is done; its open G-08 evidence is
the mutation score and the 527 deferred P0 fixture ids. The remaining committed work is
P-045a/P-045 and the human gates P-043/P-044/P-046/P-047/P-047V/P-047S; the P-019
rare-DST note remains documented. The AWS, Spring and systemd parsers are STRETCH and
are not shipped. No claim is made for any item that is not merged and tested.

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
  <!--V:evidence_profile-->hand=212, oracle=0, foreign=8, iana=2, spec=126, property=0<!--/V-->.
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
- The 80 hostile rows of 01-STRATEGY section 6.3 and EC-HOST-001..010 run from
  `fixtures/edge/hostile.toml` in `hostile.rs` and `selftest --hostile`; every row
  asserts its exact exit/code and that stdout/stderr are printable ASCII (or newline).
  The CLI parse rows are also run by
  `edge_driver::parse_fixture_rows_match_the_cli_parse_command`.
- The unshipped dialects (`aws`, `spring`, `systemd`) are refused by the E034 branch in
  `crates/chronotary-core/src/dialect.rs`; they are STRETCH and are not shipped. The P0
  Quartz/GHA/K8s parsers and their tests are merged.
- P-045a/P-045 and INN-04 are not shipped at this checkpoint; P-041 and P-033
  are merged and tested, and no claim is made for the remaining items.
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

## Claims

Every capability below is a ledger claim in `specs/README-CLAIMS-LEDGER.md` (the
read-only plan folder) and is checked by the tests named in `tests/claims.toml`.
Claims of unshipped tiers are absent from this page.

- [C-01] Equivalence, overlap, subset and never-fires are decided **exactly** over all future time: a period proof over the 400-year Gregorian cycle, not a sampled window.
- [C-02] Every counterexample is re-checked by an independent oracle (different tz library, different civil-date algorithm) before it is printed.
- [C-03] Every answer states its evidence class: exact period proof, exact finite span, checked window, or runtime-dependent.
- [C-04] No input crashes Chronotary. Every rejection has a stable code and exit status, every rejection of an expression points a caret at the offending character, and a hint appears when exactly one fix is likely.
- [C-05] DST behaviour is modelled per runtime (cronie, Kubernetes/robfig, Quartz, GitHub Actions), each row cited to upstream code or docs; anything uncited is reported as runtime-dependent.
- [C-06] `next` never gives up: rare schedules (Feb 29 after 2096 -> 2104-02-29, an 8-year gap past robfig's 5-year limit) are found, and 'never again' is proved.
- [C-07] When the runtime's behaviour is undocumented, Chronotary says *runtime-dependent* instead of guessing.
- [C-08] The oracle shares no code and no time-zone library with the core.
- [C-09] Every translation is either proved equivalent or refused with a certified counterexample.
- [C-10] `*` and `0-23` are different schedules to cronie during DST; Chronotary keeps that distinction.
- [C-11] The Vixie day-of-month/day-of-week rule is reproduced exactly, including cronie's first-character star flag.
- [C-12] Kubernetes (robfig) and cronie disagree on `0 0 */2 * 1`; Chronotary decides both and certifies the difference.
- [C-13] GitHub Actions `timezone:` is supported with GitHub's documented spring-forward rule; fall-back is labelled runtime-dependent.
- [C-14] The Quartz parser refuses 20+ inputs that Quartz itself silently misreads.
- [C-17] Cron reads `0 0 13 * 5` as the 13th OR any Friday: 24,983 days per 400 years, not the 688 Friday-the-13ths people expect; `rare` and lint CP028 say so.
- [C-18] `why` explains every fire or no-fire with the runtime's cited DST rule.
- [C-19] Every lint rule has a firing fixture and a silence fixture.
- [C-20] The GitHub Actions 5-minute minimum is decided over the whole schedule. Example: `0,10,12 9 15 * *` runs twice within 2 minutes; a check that looks only at the first two runs misses it.
- [C-21] SARIF output that GitHub code scanning accepts.
- [C-22] Hostile repositories (YAML bombs, symlink loops, ANSI in values) never crash the scanner.
- [C-23] One binary, no runtime dependencies, works offline.
- [C-24] <!--V:ec_count-->383<!--/V--> named edge cases (generated); a meta-test fails if a case has no test or a test names an unknown case; <!--V:ec_fixture_rows-->348<!--/V--> of them are data rows checked against their written expected value.
- [C-25] Every unsupported construct in every dialect is refused with a named code (support matrix).
- [C-26] The browser playground runs the same core as the CLI, locally.
- [C-27] Every number in this README is regenerated by `cargo xtask docs-check` in CI.
- [C-30] Counterexamples are certified from your original text: a second, independently written parser inside the oracle re-reads every expression, and if it disagrees with the main parser Chronotary stops with exit 7 instead of answering.
- [C-32] Every named edge case declares where its expected value came from (hand derivation, oracle, foreign implementation, IANA data, specification or property); every hand-derived value the oracle can compute is recomputed by it in `cargo test` (<!--V:evidence_profile-->hand=212, oracle=0, foreign=8, iana=2, spec=126, property=0<!--/V-->).
- [C-33] Every disagreement with a foreign implementation is ruled in DIVERGENCES.md with a citation; a test fails if any ruling excuses no real mismatch or any mismatch is excused twice. Unruled mismatches: <!--V:agree_unruled-->0<!--/V-->.
- [C-36] Three documented runtime quirks are pinned as anti-laws: rewrites that look harmless must change the schedule, and Chronotary proves each difference with a certified witness.
- [C-40] Correctness is graded against <!--V:oracle_count-->4<!--/V--> foreign implementations (<!--V:oracle_names-->cronsim 2.9, croniter 7.0.0, robfig/cron v3.0.1, Quartz 2.5.2<!--/V-->), an independent oracle crate, an IANA-derived DST table and hand derivations.
- [C-41] Chronotary tells you when the scheduler itself gets a clock change wrong: robfig/cron v3.0.1 drops the 09:00 run in Australia/Lord_Howe on changeover day, and Quartz 2.5.2 runs no hourly job at all in America/Nuuk on the Sunday after the spring change. Both are reproduced by `oracles/`.
- [C-44] Quartz silently ignores a step after a name: `MON-FRI/2` runs every weekday. Chronotary refuses it and prints the form that works.
- [C-45] If no single line in the target syntax can express a schedule, Chronotary proves it and names the dates that show it. Scope: cronie, Kubernetes, POSIX and Quartz, equal or fixed offsets.
- [C-46] GitHub runs `0 9 * * *` at 09:00 UTC: 04:00 in New York in winter and 05:00 from 14 March 2027. `chronotary translate --to gha` refuses a New York 09:00 schedule, prints the certified first instant where the UTC line runs at the wrong hour (2027-03-14T13:00:00Z) and points to `timezone:`.
- [C-47] `eq` also looks backwards with `--since`: `0 12 * * *` in Asia/Kathmandu and `15 6 * * *` in UTC are equal today, but not before 1986, when Nepal moved from +05:30 to +05:45 (first difference 1970-01-01T06:15:00Z).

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
