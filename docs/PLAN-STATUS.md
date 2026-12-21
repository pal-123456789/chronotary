# Plan status audit

## Final state (21 December 2026, supersedes the tables below)

The tables further down are lane-by-lane history; their "active", "queued", "pending merge" and
count wording is as of when each row was written.

| Item | State at the final tag |
|---|---|
| P0 and P1 prompts | merged |
| P2-0..P2-8, ST-2..ST-8 | merged |
| OD-01, 02, 03, 06, 07, 09, 10, 11 | merged |
| OD-04 Kani harnesses | merged; claim C-54 stays unshipped (no full green Kani run) |
| OD-05 mutation gate | infrastructure merged; no mutation score is measured or claimed |
| OD-08 benchmarks | not merged (two zoned rows are over budget) |
| OD-12 systemd oracle | not merged (CI harness not proven) |
| cronie-sim, parse-fuzz (C-42) | not shipped |
| Deferred P0 fixture ids | 293, classified in `tests/deferred_classification.toml` |

This is the live, evidence-based audit of the build against the read-only plan in
`D:\codeOlympics-Ref` (the PROMPT-INDEX rows and the master-plan queue). It is updated
after every merge. A row is not "done" until its commit, tests and gate/check evidence
are in `main` and `docs/GATES.md`; "active" means an agent is working in a lane worktree;
"queued" means the committed order has not reached it yet; "human" means the plan makes
it a human action.

**Audit snapshot (day 2, 2026-12-21 12:30 IST):** `main` includes P2-0..P2-8, ST-2..ST-8, OD-07 and OD-11; v1.1.1 at `4b32afd` is live with 6 assets, root and `/v1.1.1/`. The suite is 1,470 tests, 684 shipped edge cases with 561 fixture rows, 6 foreign oracles, and 293 classified deferred P0 rows; selftest 20,280 checks. Remaining: OD-01..OD-06, OD-08..OD-10 and OD-12, 293 classified deferred rows, Q-2 g, P-019 rare-DST note, P-035 mutation score (run 50641477973 failed; no score), P-046 human video/form rows, P-019T/P-047/P-047V/P-047S.

## Phase A and Q-1

| Row | Status | Evidence / open item |
|---|---|---|
| P-000 / G-01 | done | workspace, pins, CI, Pages placeholder, probe artifacts |
| P-001 | done | error/warning registry (72+12), spans, escaping, limits, precheck, cursor, hints |
| P-002 | done | independent oracle model, civil math, matcher; Python cross-check |
| P-003 | done | IR, bitsets, canonical keys, day/year/origin types |
| P-003B | done | `to_dialect_text`, CQ-12 renames |
| P-004 | done | hints, carets |
| P-004B | done | CLI shell, exit precedence, panic hook, parse stub, first fixture driver |
| P-005 / G-02 | done | vixie/cronie parser, 40 rows, no-panic proptest; G-02 |
| P-006 | done | oracle model, certifier, bridge, `check-deps`, `smells`, CQ-11; S5 moved to P-018 |
| P-007 | done | Hinnant calendar, cycles, day rules, 146,097-bit DaySet, finite spans |
| P-008 / G-03 | done | UTC/fixed decider, eq/never, witness, selftest skeleton; G-03 at 13:13 IST on 19 Dec; 47 core + 16 CLI decide tests; G-03 commands recorded in GATES |
| Q-1 lane 1 | done | P-007 then P-008 |
| Q-1 lane 2 a) | done | parse fixture driver, full MOD-18 driver/meta-test and hostile suite are merged (P-033); 383 shipped edge rows wired, 348 data rows |
| Q-1 lane 2 b) | done (lane 56) | Every P0 row from `specs/EDGE-CASES-A/B.md` that has a driver op is wired: 669 shipped ids, 561 fixture rows, 224 doc-linked ids. The 293 remaining deferred ids are classified with enforced reasons in `tests/deferred_classification.toml`; the meta-test fails on an unclassified or stale id. New fixture files: `lex.toml`, `p0_parse.toml`, `p0_tz.toml`, `p0_occ.toml`, `p0_decide.toml`, `p0_translate.toml`, `p0_why.toml`, `p0_dst.toml`. |
| Q-1 lane 2 c) | done | parser proptests exist and T-18-100..103 are recorded in `crates/chronotary-core/tests/it/props.rs`; the release suite runs them |
| Q-1 lane 2 d) | done | `docs/ERROR_CODES.md` generator input from `codes!` |

## Phase B

| Row | Status | Evidence / open item |
|---|---|---|
| P-009 | done | wasm slice (`version`/`decide` eq/never), shared core JSON, `xtask wasm --site`, `web-check`, hashed site, T-19-007, local deploy-smoke rows 1-4; merged `8558fa7`; U-D6 (CI Chrome) still open |
| P-010 | done | POSIX parser, E204, proptests |
| P-011 | done | Quartz parser, 71 tests, 61 rows |
| P-012 | done | query generator, Python harness, 13,312 cronsim + 26,624 croniter answers |
| P-013 | done | GHA/K8s parsers; E100 hook was P-016S |
| P-014 | done | Go robfig / Java Quartz harnesses and answers; EC-QZ-079 |
| P-015 | done | comparator over 44,436 answers: agree 18,536, ruled 3,006, mismatch 0, not-computable 22,894 (the exact next/prev list half reduces agree by 15 and increases ruled by 15); CK-17-2 robfig/k8s 2000/2000; Quartz 2,271 agree + 31 ruled; approved uppercase-WED vixie fix; merged `7c949bd`. The next-list/DIV-QZ-32 comparison is measured by P-018's CK-17-3; the Apia finding is in NOTES-FOR-HUMAN |
| P-016 | done | bundled zones, transitions, classify, six shipped policy rows |
| P-016S | done | GHA `timezone:` hook, K8s lookup, `@every`; merged `47ec79d` |
| P-016T | done | text oracle + CrossParse + engine `ask`, CLI eq/never wiring, `--certify-trace`, `certified_from`, W010/E902, T-11-036/037 CLI; engine 4+7 and CLI 27+42; merged `f1c466d`. The wasm `decide`/`explain` follow-up is wired through `engine::ask` in P-040 (`32f3004`, with byte parity tests) and merged |
| P-017 | done | 163 transition rows, four control zones, 45 policy-cell cases; merged `db1c4d5` |
| P-018 | done | occurrence engine S1-S5, next/prev/list/count CLI, count/anchored, core oracle differential and T-05-100 tests; 39/39 MOD-09 ids; CK-09-1/2/3 and CK-08-3 measured; core 432+57 and CLI 27+65; merged at `5e42585`. CK-17-3 is measured: exact next/prev lists and the DST set agree or are ruled (0 unruled mismatches); the 15 list differences are covered by DIV-DOMDOW-02, DIV-QZ-32 and DIV-PREV-01; `oracle_differential_next_lists_and_dst_agree_or_are_ruled` passes |
| P-019 | done (documented follow-ups) | S4 zoned Theorem 2 (RD-aware scan, policy pairs), S5 finite spans and S6 never/rare/overlap/subset plus the zoned CLI merged at `2511b60` (from `aebaa9c`/`d76c330`/`de707b0`); core 452+71, CLI 27+73, engine 4+10; CK-10-1/2/3 measured (CK-10-2 witness `2027-11-07T06:00:00Z`; localized `2027-11-07 01:00 EST`; CK-10-3 witness `1970-01-01T00:15:00Z`). CQ-5 `LintCtx::for_schedule` is supplied by P-030's lint engine and used by P-021's explain; the local witness text now uses the zone offset/abbreviation. Open: CK-10-4 benchmark (OD-08), rare DST note absent, T-10-014 waits for ST-6, EC-DEC rows are supplied by P-032/P-033 |
| P-019R | done | release.yml, macOS legs, checks, check-workflows/fixture-flips; merged `5fce821`; end-to-end release/SBOM deferred/not green |
| P-019T | **human** | `v0.1.0-rc1` dry-run tag/push; must wait for the release workflow to be usable |
| Q-2 a) | done (lane 56) | EC-QZ/GHA/K8S/DST/OCC rows are wired through P-032/P-033 and the lane-56 fixtures; all remaining ids carry the enforced classification in `tests/deferred_classification.toml` |
| Q-2 b) INN-05 | done | derivation lint, triangulation, area floor and evidence-profile checks in `fixture_evidence`/`policy_rows`; the P-034 markers are computed (evidence_profile hand=158, spec=12, foreign=8); merged `b0360f2` |
| Q-2 c) INN-06 | done | dead-ruling, double-excuse and link checks in `oracle_rulings` and the comparator test; merged `b0360f2` |
| Q-2 d) INN-09 | done | anti-law rows EC-DEC-029..031 plus `anti_laws` CLI checks; existing `expect` values unchanged; merged `b0360f2` |
| Q-2 e) | done | `docs/SOUNDNESS.md` (soundness argument, certification trust and DM-13 paragraph); merged `b0360f2` |
| Q-2 f) | done | P-020 translator (with INN-13 `synth.rs`) and the translate CLI merged at `54466e5` (zoned follow-up `bc910ed`) |
| Q-2 g) | **queued** | A-41 cronie-sim / parse-fuzz, only after P-020; record what is missing |
| P-020 | done (zoned stage now proved; P2-2 implemented by P-051) | Translator, INN-13 synth, translate CLI, INN-02 cross-parse, certified refusal witnesses; merged at `54466e5` (commits `5dd4280`/`93ad1ba`/`b83c983`). Zoned-stage follow-up `bc910ed` adds IANA offset-at-from shifts, the GHA `timezone:` note/hint, and CLI tests T-12-010..013, 053..055, 059; CK-12-2 refuses with witness `2027-03-14T07:00:00Z`, CK-12-1 and EC-TR-027/028 pass. T-12-040..046 (P2-2 diff) are implemented by P-051 in this lane; EC-TR-027/028 evidence is `hand` pending cronie-sim |
| P-021 | done (CK-13-2 literal command deviation) | `english.rs`, `explain.rs`, `why.rs`, rare narrative, E900 trace, engine `ask::explain`, `explain`/`why` CLI text+JSON; merged at `8873641` (commits `b10c128`/`3b0f264`); CK-13-1 passes; CK-13-2 as written exits 2/E204 because `--runtime k8s` under the default vixie dialect is disallowed by MOD-00; the equivalent `--dialect k8s --runtime k8s` produces the full Y1 trace. The first four lints are P-030's rules; explain uses the MOD-13 CP011 sentence and the capitalized CP012 dialect while lint keeps the MOD-14 §18.2 wording. T-13-001..031 covered; T-13-040..044 are P2-1 replay scope; rare narrative is an additive public helper recorded in DECISIONS |

## Phase C

| Row | Status | Evidence / open item |
|---|---|---|
| P-030 | done | P0 lint engine and rules (CP001..CP012, CP016, CP021, CP028), CP009 UX-11 help, RuleSpec/`rules()` registry and the silence matrix; merged at `1bf1a56` (commits `cd96e8e`/`30604c6`/`a9eac4c`); CK-14-3 green. CK-14-1/2 CLI lint, CP013/peers and the scanner metadata switch are now merged through P-032/P-041b |
| P-031 | done | scanner, GHA/K8s/crontab extractors, SARIF/JSON/text reports, INN-02 engine-backed cross-parse, 4096-doc cap, CRON_TZ withholding, SC012/concurrencyPolicy; 46 unit + 27 integration scan tests; merged at `5250839` with follow-ups `d5cafdf`. The P-032/P-041b merges add the lint pass, core metadata/rules switch, CP013 peers/certifier and the real CLI Recheck; the trap repo reports exactly 22 shipped P0+P1 findings (6 errors, 10 warnings, 6 notes) and the clean control stays at 0 errors/warnings with one SC012 note |
| P-032 | done | CLI `lint` (text/JSON/SARIF, `--fail-on`/`--rules`/`--disable`, CK-14-1/2), CLI `scan` with the production engine Recheck and atomic `--output` (CK-15-1/2, T-16-012), full selftest (60 judge cases incl. explain/why, 20,000 differential, 200 witnesses, 20,260 checks), demo beats 0-5 (beat 5's embedded trap copy is completed by P-032D); tests in `lint_cli.rs`, `scan_cli.rs`, `selftest_cli.rs`, `demo.rs`; docs/SELFTEST.md; merged (commits `c7cb2e0`/`da69d6e`/`7e2f8e6`/`a2da7e9`); after P-041b the trap repo reports the shipped P0+P1 total of 22 findings (6 errors, 10 warnings, 6 notes). The P-041 audit group and P-033 hostile rows were added by their later merges. See docs/DECISIONS.md and docs/GATES.md P-032 |
| P-032D | done | `demo` beat 5 embeds every trap-repo schedule file (`include_str!`; CRLF `ops/cron/user.crontab` with `include_bytes!`), writes to a `Drop`-guarded `chronotary-demo-<pid>` temp folder, runs the real `scan` with root-relative paths and removes it; beats 0-1 keep the first-Monday pair and real outputs; T-16-014 runs from a temporary cwd and asserts the exact `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f` summary and folder removal; `docs/DEMO.md` added; merged at `522547c` (commits `f691bbe`/`c48ab21`); no fixture `expect` changed; T-17-037 is supplied by P-033. See docs/DECISIONS.md and docs/GATES.md P-032D |
| P-033 | done | MOD-18 driver/testkit with the A-41 failure block, meta-test, 80-row hostile fixture plus EC-HOST-001..010, property suite, C-01..C-47 claims ledger, tiers, support matrix, `selftest --hostile` (90/90) and README claims; `fixtures/edge/judges.toml`; merged commits `e9225b1`/`7d8ec50`/`632d86a`. Lane 56 now records 669 shipped ids, 561 fixture rows and 224 doc-linked ids, with the remaining 293 deferred ids classified in `tests/deferred_classification.toml`; debug full-suite time exceeds the 5-minute target |
| P-034 | done | `xtask check-history`, `docs-check`/`--verify` markers, INN-08 `.github` dogfood; 34 xtask tests; merged `3b754f8`; `docs-check --verify`, `check-history`, `check-workflows` green. The final docs markers remain live as later prompts change the numbers |
| P-035 | done (G-08 evidence gaps documented) | `cargo xtask test-all` added (fmt, clippy, release suite, docs-check) and green; release suite 1239 tests; selftest 20,280, deep selftest 200,280, hostile 90/90, demo; T-18-125..127, T-18-140..144, T-11-034, meta-test and readme_claims green; smell sweep and hostile-judge probes recorded in GATES. Open G-08 evidence: mutation score not recorded (runner shutdowns); the lane-56 classification closes the catalogue gap with 293 enforced entries (see GATES lane 56) |

## Phase D

| Row | Status | Evidence / open item |
|---|---|---|
| P-040 | done | six wasm exports (`version`, `decide`, `explain`, `lint`, `translate`, `occurrences`), shared core JSON, and the offline playground with the guard, auto-run of example 1 on an empty hash and the six binding example links; 17 wasm tests, 10 CLI/wasm parity tests and 36 xtask tests; merged (commits `32f3004`/`be0d153`/`0fe7156`/`15f7cc0`); CK-19-1, M-19-6 and M-19-7 headless evidence is in GATES. P-042 is merged; live Pages deployment, tag and release remain human/P-043 |
| P-041 | done | INN-03 full-cycle audit: `crates/chronotary-oracle/src/audit.rs` (`cycle_days`, `time_set`, `relate`, `AuditRelation`; T-11-040/041), engine audit comparison with W008/E903 and the witness-day check, CLI `--audit` on eq/subset/overlap/never/rare, global `--timing` on stderr only, additive `audit` in decide/v1 and selftest/v1, the 20-pair selftest audit group (`audit: 20/20 agree (146097 days each)`, 20,280 checks; 285 with `--checks 5`), and T-16-100..105/108/125/126. Commits `da7efae`/`d805b14`/`4f3fcd5`/`0a0ffdd`/`2b6e22b`; merged at `d4984bf` (docs `156d85c`); no fixture `expect`, plan, tag or secret changed. GATES records the exact outputs and checks. |
| P-041b | done | P1 lints CP013/CP017/CP018/CP020/CP022/CP023/CP024/CP026/CP027/CP029 (25 shipped rules), CP013 `ScheduleRef` peers and certified collisions, CP029 firing/silence rows, cronie `~` random-range parsing, `tz/engine_bugs.rs` with `engine_bug`/`weekday_forward_bug`/`catchup_starts`, W011/W012 and EC-DEC-051, scanner metadata conversion for P-032; commits `41a70e4`/`54a49a3`/`86f48e6`/`eda8579`/`3de43d1`/`a450b43`; CK-14-3 green and CK-14-1/2 green through P-032's `lint`; the merge wires scanner CP013 peers/certifier and the P0+P1 trap count 22; final core 575+76, CLI 28+150, engine 4+10, scan 47+27; missing_tests 14 41/45, 08 55/59 |
| P-042 | done | verify page with browser SHA-256, `facts`, stronger `web-check`, local deploy-smoke (positive + three negative failures), `ci.yml` site/pages/deploy-smoke, `redeploy.yml` and `liveness.yml`; merged (commits `0a7cad6`/`a36e435`/`b6722df`/`7a09945`/`46eca63`); live Pages/liveness dispatch remains P-043/human |
| P-042b | done | composite `action.yml` + scripts, `ci.yml` action/deep, `mutants.yml`, `mutants-summary`, `.chronotary.toml`/`--no-config`, `policies`, `--policy` what-if, bounded stdin, `CHRONOTARY_NOW` E110; merged (commits `56c828c`/`b2b972b`/`b3d900f`/`655fd05`/`719dd8e`); CK-20-3/4 remain human/P-043 |
| P-043 | done | v0.9.0 tag at `31c8b14`, 6 release assets, `redeploy` run 50602325186 and `liveness` run 50603224367 green; G-09 recorded 2026-12-20 14:20 IST in DECISIONS. The public `chronotary-trap-demo` Action run 50606583203 passes after the Action manifest YAML fix `ba421ba`; CK-20-4 will pin `@v1.0.0` after the final tag. Deviation: v0.9.0 binary reports 0.1.0 |
| P-044 | **queue open** | ST-2..ST-8 merged; P2-1..P2-7 merged; P2-0 on branch `lane51`; P2-8 on branch `lane53`; OD-01..OD-12 and 293 classified deferred P0 rows remain |
| ST-4 | done (merged) | Debian and vixie4 runtimes, `debian.sys`/`vixie4.sys` policy rows, CP014/CP015, scanner runtime metadata, EC-VIX-024/026/027/028/030/040/041/042, EC-MAC-002, EC-DST-049, EC-LINT-014/015/114/115; tiers ST-4 shipped; 28 shipped CP rules after CP019/CP014/CP015 |
| ST-7 | done (merged) | systemd `OnCalendar=` Tier C subset, `.timer` scanner, CP019, EC-SD-001..013 and EC-LINT-019/119; C-16 now shipped with ST-3 |
| P-051 | done (lane 46, not merged) | P2-2 INN-11 semantic diff lite: core `diff.rs` (Lemma D, `Synthesis`, E206), engine `ask::diff`, CLI `diff` text/JSON `chronotary/diff/v1`, T-12-040..046, EC-DEC-032..037, claim C-38; release suite and docs-check green in `D:\co26\target-lane46`; see GATES P2-2 |
| P-054 | done (lane 49, not merged) | P2-5 INN-05 `chronotary pin`: engine `ask::pin` (core `why` + oracle `fires_at`; E900 on disagreement, E205 on runtime-dependent), CLI `pin` text/JSON `chronotary/pin/v1`, `--id` parser, T-16-110..114, EC-CLI-025..029, judge-row driver validation; release suite and docs-check green in `D:\co26\target-lane49`; see GATES P2-5 |
| P-049 | done (lane 51, not merged) | P2-0 INN-6 2D tape in the playground: `web/tape.js` pure wall-clock geometry (`tapeWindow`, `tapeTransitions`, `tapeAnchor`, `tapePieces`, `tapeSide`, `tapeTracks`, `tapeSummary`), `#tape-canvas` and `#tape-summary`, occurrences-only data with a per-minute zone probe, Node tests `web/tape.test.mjs`, T-19-017/T-19-018 (web-check) and T-21-014 (README); release suite 1,416 tests and docs-check green in `D:\co26\target-lane51`; see GATES P2-0 |

| P-053 | done (lane 50, not merged) | P2-4 INN-09 metamorphic laws MR-03, MR-07, MR-09 and MR-10: `props_metamorphic.rs` T-18-160..163, fixed-seed proptest cases, `arb_expr(dialect)` and `arb_window()`; MR-10 compares k8s/robfig 5-field with the shipped Spring 6-field seconds-first form and documents the ParseStandard boundary; MR-03 exposed and fixed GHA uppercase `WED`; C-36 unchanged; release suite 1,398 tests and docs-check green in `D:\co26\target-lane50`; see GATES P2-4 |
| OD-01 | done (lane 57, not merged) | Certified autofix `chronotary lint --fix`: core `fix_candidates` and six rule suggestions; engine `prove_fix` gate with both-side cross-parse, exact period proof, 146,097-day audit, re-lint and E903 seam; scan raw spans plus `RawFile`/`extract_raw` and SARIF `fixes`/`fix_refusal`; CLI `--fix`/`--dry-run`/`--path`/`--portable` and scan flags, expression mode `fix` key, `chronotary/lint-fix/v1`, atomic writer with `expect_old`, E304; `examples/fix-demo`; T1-T14 and the pinned acceptance summary; release suite and docs-check green in `D:\co26\target-lane57`; C-48 row is `shipped = false` until merge; see GATES OD-01 |
| P-045a | done | Merged README/docs audit, `xtask readme-check` (T-21-001/012), first-screen CI (T-21-011), T-21-010 placeholder test, check-secrets, devcontainer, tests/README, AI_USAGE/TESTING/SECURITY, and the real playground screenshot; audit against MOD-21 §18.1/§13 S1-S5/§18.8: README is 266 lines with a 38-rendered-line first screen (G-1 block, first Monday, scan, One more), claims markers kept, `Install`/`Stability`, What is new (three ideas), What it answers incl. Kathmandu 1985-12-31T18:30:00Z, Why you can trust it (foreign engines first), hostile table, dialects, Action snippet with `fail-on: error`, Limits (W012, SC012, atomic output), Not shipped (STRETCH) last. `readme_claims` 6/6, `docs-check --verify` OK, core `meta_edge_catalogue` 7/7. `tests/README.md`, `.devcontainer`, `check-secrets`, `docs/TESTING.md`, `docs/SECURITY.md` and `docs/AI_USAGE.md` were merged at `058edef`. No P2/STRETCH/OVERDRIVE claim and no v1.0.0 tag; readme-check and the screenshot are merged; the Action version default is v1.0.0. |
| P-045 | done | v1.1.1 live at `4b32afd`; 6 assets; root and `/v1.1.1/`; tag CI 50689716361 green; v1.1.0/v1.0.1/v1.0.0/v0.9.0 preserved; the Action default is v1.1.1 |
| P-046 | partial (human rows) | Build identity, commit, wasm content-type/hash, checksums, attestations, binary v1.0.1/selftest 20,280, snapshots, headers, liveness and Action checks were run; `chronotary-trap-demo` passed at `@v1.0.0`; the human video/form rows remain |
| ST-3 | done (merged) | EventBridge Tier B dialect, `rate()`/`at()`, `eventbridge-rule`/`eventbridge-scheduler`, `eb-scheduler` row, E035–E038/E050, W006, Terraform/SAM/CloudFormation/Serverless extractors, EC-EB-001..022/EC-DEC-020; ST-3 = true, C-15 shipped; EC-XRT-001/EC-DEC-025 now have both ST-3 and ST-7; release suite green in lane 38 and merged |
| P-047 | **human** | submit form; resubmit only at G-11 |
| P-047V | **human** | video block and upload |
| P-047S | **agent docs + human** | README video link, G-10 outputs, `VIDEO_URL`, submit, liveness; G-11 |

## Sleep-queue tasks and coverage status

These are plan tasks even where the P-numbered row later subsumes them; they are tracked
so nothing is silently dropped.

- **Q-2 a-g:** Q-2 b/c/d/e (INN-05/06/09 and SOUNDNESS) and Q-2 f (P-020) are merged;
  Q-2 a EC row wiring is done in lane 56 (669 shipped ids; 293 classified deferred ids); Q-2 g
  cronie-sim/parse-fuzz remains queued after P-020.
- **Q-3 a-g:** INN-04 `small_scope.rs` (tests only), the mutants/coverage wiring,
  `selftest --checks 200000` and the remaining T-21/T-01 evidence are still open; the
  README splitter and readme-check are merged (P-045a); T-17-037
  was implemented by P-033; ARCHITECTURE/DIVERGENCES/TESTING/SECURITY docs are merged.
  The mutation workflow is nightly/manual only.
- Target prompts that must prove each item: P-032, P-033, P-034, P-035, P-041, P-041b,
  P-042b, P-045a. If a Q-2/Q-3 item is not covered by its target prompt, it is a **gap**
  and must be added before G-08.

## Post-G-09 queue (not open)

The queue opens only when G-09 is green (the P-043 human tag). It is **not** open at this
snapshot. Plan order: P2-0 (if G-09 green), then P2-1..P2-8, ST-1..ST-8, OD-01..OD-12,
one item per lane, merge only green + human-reviewed before H+62. P2 preview: P2-0 2D
tape, P2-1 replay, P2-2 diff, P2-3 executable README, P2-4 laws, P2-5 `pin`, P2-6
certificates, P2-7 Quartz specials in `text.rs`, P2-8 deploy-smoke Node parity/action
matrix. No P2/STRETCH/OVERDRIVE code, flag, job or claim may be merged before the queue
opens. All STRETCH items ST-2..ST-8 have now shipped on main; the remaining queue is
the P2/OVERDRIVE set (P2-0..P2-8, OD-01..OD-12), which still has no command, flag, job
or claim. ST-1 (`v0.9.1-rc1` dry run) and the final v1.0.0 tag/release follow the
G-10 checklist.

## Gaps found by this audit

1. **P-016T remainder** (engine::ask/CLI/--certify-trace/certified_from/W010/E902/T-11-036/037):
   merged at `f1c466d`; the wasm `decide`/`explain` wiring follow-up is closed in lane 25.
2. **Q-1 lane 2 a-c / Q-2 a-g / Q-3 a-g:** Q-1 a/c are evidenced; lane 56 completes
   Q-1 b and Q-2 a with 669 shipped ids, 561 fixture rows and 224 doc-linked ids;
   the remaining 293 deferred ids are classified with enforced reasons in
   `tests/deferred_classification.toml` (meta-test `t_18_149`). Q-2 b-f are merged; Q-2 g (cronie-sim/parse-fuzz) is still queued. Q-3 a (INN-04 small_scope) is merged and shipped (1,579,682 strings, 1,243 day rules, 1,091 census classes; release 17.8 s); Q-3 c coverage/cov-gate and Q-3 d/e remain open. This is a real audit record, not a green claim.
3. **P-015 uppercase-WED parser fix:** the comparator exposed a core vixie bug (uppercase
   `WED` rejected as Quartz syntax). Fixed and merged in `7c949bd` with a regression test;
   no fixture `expect` changed.
4. **P-016T/engine::ask is the one path for CLI and wasm:** merged through P-040
   (`32f3004`); the extended T-19-007 parity tests (decide, explain, translate and
   occurrences) pass.
5. **Human gates:** P-019T (rc1 dry-run tag), P-043 (v0.9.0 tag, liveness, G-09), P-046,
   P-047, P-047V and the human half of P-047S are not agent actions. They require your
   explicit go-ahead; no tag has been pushed.
6. **Release execution:** P-019R's end-to-end release is deferred (needs P-033/P-041/P-042
   artifacts); macOS x86_64 Rosetta and SBOM (OD-09) are not green.

## Next rows in order

P-019 -> P-020 -> P-021 -> P-030 -> P-032 -> P-032D -> P-033 -> P-034 -> P-035 -> P-040
-> P-041 -> P-041b -> P-042 -> P-042b -> P-045a -> P-045. All rows through P-033,
P-040, P-041, P-041b, P-042 and P-042b are merged; P-035 sweep is done; the P-045a
README/docs audit, readme-check, screenshot and check-secrets are merged; P-045 remains human.
P-019T/P-043/P-044/P-046/P-047/P-047V/P-047S remain human/queue gates.

*Audit rule: the status column is updated only from merged commits and recorded commands.
A row that has not been merged is never "done".*

## ST-6 (lane 40, not merged)

Lane 40 (base `31c8b14`) implements the Spring `CronExpression` dialect/runtime (ST-6):
`crates/chronotary-core/src/dialect_spring.rs` plus the `Dialect::Spring` parser route;
DOW 0-7, DOM AND DOW, 6 space-only fields, the seven macros, `L`/`W`/`#` and non-wrapping
ranges; the `DayNoGuard` IR variant for Spring's month-end `nW`; the `spring` DST policy
row (gap skip, fold runtime-dependent) in core, the oracle copy and
`fixtures/dst/policy_cells.toml`; EC-SP-001/006, EC-DEC-014 and EC-TR-014 fixtures; CP012
silence for Spring; the Spring translate target and the Quartz `d#k` showcase; the
`tests/tiers.toml` ST-6 shipped flip; the `docs/SUPPORT_MATRIX.md` spring column; and the
README shipped/not-shipped wording. No claim id was added: the plan has no Spring claim,
and C-15 is ST-3 and stays unshipped. Verification output is in `docs/GATES.md`; this is
a lane record, not a merge record.

## P2-1 (lane 45, not merged)

Lane 45 (base `70a4011`) implements the INN-10 DST replay (P2-1): core
`crates/chronotary-core/src/replay.rs` with `ReplayAround`, `ReplayCell`, `ReplayRow`,
`ReplayVerdict` and `replay()`; the CLI `replay EXPR --tz Z [--runtimes LIST]
[--around next|YYYY-MM-DD]` with text and `chronotary/replay/v1` JSON output; the
`W009` no-transition warning; T-13-040..044 and T-16-106; EC-DST-035..039 in the
shipped catalogue; and claim C-37 shipped. The replay path is a pure composition of
the transition cache, calendar day/time sets and `tz::resolve`; the first divergence
is certified through the engine certifier. No wasm export was added because the P2-1
scope names no wasm parity item. Verification output is in `docs/GATES.md`; this is a
lane record, not a merge record.

## P2-6 (lane 47, not merged)

Lane 47 (base `70a4011`) implements the INN-03 certificates on top of the merged
P-041 audit: `chronotary-verify` (new binary-only crate, workspace deps
`chronotary-oracle`, `serde`, `serde_json`; `check-deps` allows only the oracle edge and
now also scans the crate for banned crates and `#![forbid(unsafe_code)]`), the
`chronotary/cert/v1` writer behind `--emit-cert FILE` on `eq`, `subset` and `never`,
E207 refusals for zoned sides, two different fixed offsets and oracle-unreadable text,
and the schema's exact key order with no timestamps. `--emit-cert` stays a stdout
no-op and reports `certificate written: FILE` on stderr; other commands reject the
flag as a clap usage error (exit 64). Tests T-11-050..057 / EC-035..042 are wired in
`crates/chronotary-verify/tests/verify.rs` and
`crates/chronotary-cli/tests/it/cert.rs`; the catalogue, README, CLI, ARCHITECTURE,
DECISIONS and GATES docs are updated. `tests/tiers.toml` INN-03 and claim C-29 are
flipped to shipped with C-29's test names pointing at the existing audit tests; no
new claim id was added (the plan assigns none to P-055). No fixture `expect`, plan
file, tag, push, merge, rebase or reset is touched. Verification output is in
`docs/GATES.md`; this is a lane record, not a merge record.

## P2-7 (lane 48, not merged)

Lane 48 (base `2c11320`) implements the INN-02 Quartz specials (P2-7) in the
clean-room oracle text parser: `crates/chronotary-oracle/src/text.rs` reads
`L`, `L-n`, `LW`, `L-nW`, `nW` in day-of-month and `L` alone, `dL`, `d#k` in
day-of-week into the existing `ODom`/`ODow` model, with names and case-insensitive
forms. The small-scope test removes the Quartz known-gap skip and the bridge
fallback and compares every accepted field string against the text oracle; T-11-058
to T-11-060 and EC-ORA-043 to EC-ORA-045 cover the new parser, and T-18-137 asserts
zero skipped or disagreeing value sets. T-16-100/T-16-125/T-16-126 flip the Quartz
`L`/`W`/`MON#1` certification assertions from W010 to `certified_from: "text"`.
C-30/C-31 wording is unchanged. Verification output is in `docs/GATES.md`; this is
a lane record, not a merge record.

## P2-4 (lane 50, not merged)

Lane 50 (base `7d62302`) implements the INN-09 P2-4 metamorphic laws MR-03, MR-07,
MR-09 and MR-10 as T-18-160..163 in
`crates/chronotary-core/tests/it/props_metamorphic.rs`, with fixed
`RngSeed::Fixed` proptest cases and the test-crate generators `arb_expr(dialect)` and
`arb_window()` in `tests/common/mod.rs`. MR-03 rewrites month and weekday
names/numbers; MR-07 checks fire-set translation by 146,097 days in UTC and in 15
stable IANA zones from 2200; MR-09 embeds plain Vixie and Quartz texts in each other
without calling `translate` and checks both `decide_eq` and the oracle; MR-10 compares
k8s/robfig 5-field text with the shipped seconds-first Spring 6-field form on
schedules where one day field is `*`, rewriting a DOW `*/n` star step to `0-6/n`
(k8s/robfig is robfig `ParseStandard`, so 6 fields stays EC-K8S-030). MR-03 also
exposed GHA uppercase `WED` being refused as E020; the shared
`starts_name_candidate` helper now guards the `W` token in GHA as it already did in
Vixie, with a regression unit test. C-36 wording is unchanged (still the three AM
rows); no new claim id, EC id, fixture `expect`, plan file, tag, push, merge, rebase
or reset is touched. Verification output is in `docs/GATES.md`; this is a lane record,
not a merge record.

## P2-3 (lane 52, not merged)

Lane 52 (base `24f5907`) implements the INN-12 executable README (P2-3) in
`crates/chronotary-cli/tests/it/readme_commands.rs`. T-21-005 runs every annotated
README command and asserts its documented exit code and output (EC-DOC-005);
T-21-006 covers dangling annotations and real exit-code mismatches (EC-DOC-006);
T-21-007 rejects unannotated `$ chronotary` blocks outside `<details>` and checks
`contains=` for trimmed/details blocks (EC-DOC-007); T-21-008 runs every annotated
command twice with identical stdout and checks the `evidence=` class against the
`evidence:` line. The parser follows the MOD-21 §18.2 double-quote splitter and
block rules; `xtask readme-check` and `readme_claims` are unchanged. Claim C-39 is
shipped in `tests/claims.toml`, the README carries the ledger wording, and
EC-DOC-005..007 moved from the deferred table to the shipped catalogue (483
shipped ids, 411 fixture rows, 188 doc-linked). Verification output is in
`docs/GATES.md`; this is a lane record, not a merge record.

## P2-0 (lane 51, not merged)

Lane 51 (base `24f5907`) implements the INN-6 2D tape in the offline playground.
`web/tape.js` holds the pure wall-clock geometry: `tapeWindow` centers 24 wall-clock
hours on the witness or takes the next 24 hours from the run clock; `tapeTransitions`
reads offset changes from a per-minute `* * * * *` occurrence probe; `tapePieces`
emits strips, a film and one 10 px layer per fold, and an empty gap for a missing
hour; `tapeSide` places holes from the existing `occurrences` data; `tapeTracks`
colours and counts both/first/second; `tapeSummary` is the visible line and canvas
aria-label. `web/app.js` draws `#tape-canvas` under the verdict using only the
existing `occurrences` export (no new wasm export, core code, network request,
framework or CSP directive); `#tape-summary` is the text line under it. T-19-017 and
T-19-018 (web-check) pin the committed contract and its negative mutations; T-21-014
checks the README shipped wording. `web/tape.test.mjs` is the browser-free Node test
for the pure functions. Verification output is in `docs/GATES.md`; this is a lane
record, not a merge record.

## P2-8 (lane 53, not merged)

Lane 53 (base `24f5907`) implements the INN-07 P2 extras: deploy-smoke Node 24 parity
and the `action-e2e` matrix on Linux, Windows and macOS. The new
`.github/scripts/deploy-smoke-parity.mjs` fetches the served `build.json`, wasm-bindgen
glue and wasm, checks the served wasm hash, loads the module with `initSync`, runs the
six playground examples (seven wasm calls) and compares each JSON document byte for
byte with the CLI from the same commit. The `deploy-smoke` job sets up Node 24 with
`actions/setup-node`, builds `chronotary-cli` with the site's `CHRONOTARY_VERSION`, and
runs the parity script after the existing smoke script. The new `action-e2e` job runs
the local composite Action (`uses: ./`) against the published `v1.0.1` release on
`ubuntu-latest`, `windows-latest` and `macos-latest` with `upload-sarif: false`, then
checks the SARIF report and job summary; `action.yml` falls back to
`github.repository` when `github.action_repository` is empty. The parity check exposed
a missing `span.col_utf16`/`span.col_char` in the wasm lint document; core
`LintFindingOut` now emits `LintSpanOut` with all four span fields and
`LintOut::from_findings` takes the source, and six tests in
`crates/chronotary-cli/tests/it/wasm_parity.rs` pin the six examples. Two
`check_workflows` tests enforce the Node 24 setup, the same-commit CLI build, the
parity step and the three-OS matrix. No claim id, EC id, fixture `expect`, plan file,
tag, push, merge, rebase or reset is touched. Verification output is in
`docs/GATES.md`; this is a lane record, not a merge record.


## OVERDRIVE queue

- **OD-07 — shipped:** GitHub annotations (`--format github` for `scan`/`lint`),
  multi-path scan with merged roots, `.pre-commit-hooks.yaml`, Action annotations
  input and a pre-commit CI job. See GATES OD-07 record.
- **Remaining:** OD-01..OD-06 and OD-08..OD-12; 488 deferred P0 fixture rows;
  Q-2 g; P-019 note; P-035 mutation score; human P-019T/P-046/P-047.

## OD-11 distribution (lane 58, not merged)

Lane 58 (base `b506a06`) implements the OVERDRIVE OD-11 distribution item:
`completions <bash|zsh|fish|powershell>` and `man [SUBCOMMAND]` in the CLI,
the `args::command()` single parser definition, the `Setup:` help section, the
buffered-output closed-pipe rule, fixed `MAN_DATE`, renamed subcommand pages,
`xtask src/dist.rs` generation/freshness/tag-time manifests, the committed
`dist/` tree (completions, man pages, Scoop manifest, Homebrew formula,
`release.toml`, v0.9.0 sums copy, README), `cargo-binstall` package metadata,
the release archive layout and manifest attachment, the `dist-shells`,
`dist-pwsh` and `dist-install` CI wiring and the `check-workflows` guards.
OD-11.E1..E15 are EC-REL-024..EC-REL-038; the edge catalogue is 498 shipped
ids and 203 doc-linked ids. Claim C-48 is added to `tests/claims.toml` with the
offline tests T1-T3, T7 and T8; the CI-only install runs (T4/T5/T6/T9 and the
v0.9.1-rcN dry run) remain for the merge manager because this lane does not
push or tag. Verification output is in `docs/GATES.md`; this is a lane record,
not a merge record.
