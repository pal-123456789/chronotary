# Notes for the human

## Current state (2026-12-20)

`main` includes P-033 (`f2c010d`) plus the docs refresh and is pushed (see `git log -1` for the tip). Every committed P0/P1 prompt through **P-033** is
merged, together with P-032, P-032D, P-034, P-040, P-041, P-041b, P-042 and P-042b.
The full suite is **1,239 tests**; the selftest is 60/60 cases, 20,000/20,000
differential checks, 200/200 witnesses, 20/20 audit pairs and 90/90 hostile rows
(`20,280` checks; 285 with `--checks 5`). **Still open:** P-035, P-045a/P-045, the
human gates P-043/P-044/P-046/P-047/P-047V/P-047S, the P-019 rare-DST note, and the
293 P0 fixture ids listed as deferred and classified in `docs/EDGE_CASES.md` and `tests/deferred_classification.toml`. The mutation workflow is
nightly/manual only; no mutation score is claimed. The sections below are historical
lane/ruling records; their "lane N", "not merged" and "pending" wording describes the
lane base at the time and is superseded by this current-state block, README and
docs/PLAN-STATUS.md.

## P-007 (lane 4): MOD-07 §18.4 W5 `year_off`

Status: P-007 is green; all required checks pass. No blocker.

MOD-07 §18.4 W5 gives `MonthInfo{start: 9833, year_off: 26, month: 2, len: 28, w1: 1}` for February 2027.
MOD-07 §18.3 A defines `year_off: y - 2000` with the March-first table loop; for February 2027 the loop's `y` is 2027, so `year_off` is 27.
The same W5 row's `start: 9833` and `w1: 1` identify February 2027 (February 2026 is `start: 9468`, `w1: 7`), and `2027 - 2000 = 27`.
The table and T-07-025 use 27; both values are recorded in docs/DECISIONS.md. Smallest plan fix: change W5's `year_off: 26` to `27`.

## P-006 (lane 2): MOD-11 §18.3 C.2 / EC-ORA-028 / T-11-043 plan-claim issue

**The plan claim.** MOD-11 §18.3 C.2 says the two-hour fold probe covers every fold up to two
hours and "there is none larger after 1970". §18.6 EC-ORA-028 repeats "no fold > 2 h after 1970
in any bundled zone" and expects T-11-043 to hold.

**The measured fact (tzdata 2026f, `tzdb_data` 0.2.6).** Scanning `tzdb_data::TZ_NAMES` at
daily resolution from 1970-01-01 to 2200-01-01, the widest offset drop is **25,200 s (7 h)** at
`Antarctica/Vostok`, transition **1994-01-31T17:00:00Z** (+07:00 to +00:00). A second concrete
case is `Antarctica/Casey`, **2010-03-04T15:00:00Z** (+11:00 to +08:00), a **3-hour** fold.

**Effect of the old probe.** With only `t ± 2 h` probes the later occurrence of these folds was
not recognised as a fold. For `cronie.sys` a fixed job would fire at both occurrences of the
3-hour Casey fold (its small-fold cell says First), and `gha-tz` would answer `true`/`false`
instead of `RuntimeDependent`. This is a certification-soundness gap, not just a slow path.

**What the code now does.** `FOLD_PROBE_SECONDS` is 86,400 s and `fold_at` probes at
`-24 h, -8 h, -2 h, +2 h, +8 h, +24 h`. T-11-043 now asserts the measured widest fold
(`Antarctica/Vostok`, 25,200 s at 1994-01-31T17:00Z) and the 3-hour Casey fold, instead of
asserting the false two-hour bound. Two behavioural tests cover the policies: the Vostok
7-hour fold is at or above cronie's 182-minute threshold and uses `fold_large = Both`; the
Casey 3-hour fold is below it and uses `FirstFixedBothWildcard` (First for a fixed job);
`gha-tz` reports `RuntimeDependent` at both. No existing assertion was weakened.

**Question for the plan author.** Amend MOD-11 §18.3 C.2 and §18.6 EC-ORA-028/T-11-043 to the
one-day probe and the measured widest fold, or specify the intended handling of folds wider
than the probe. The code follows the tzdata evidence above until that ruling.

## P-006 (lane 2): warn-only smell sweep (`cargo xtask smells`)

Run on the rebased P-006 tree. These are in files owned by other lanes and were **not** edited
here:

- Files over 400 lines: the sweep currently reports
  `crates/chronotary-cli/src/render.rs`, `crates/chronotary-cli/tests/it/edge_driver.rs`,
  `crates/chronotary-core/src/cal/dayset.rs`, `crates/chronotary-core/src/dialect_vixie.rs`,
  `crates/chronotary-core/src/error.rs`, `crates/chronotary-core/src/ir/canon.rs`,
  `crates/chronotary-core/src/ir/mod.rs`, `crates/chronotary-core/src/ir/to_text.rs`; run
  `cargo run --locked -p xtask -- smells` for the exact counts.
- Unlisted `.rs` file: `crates/chronotary-cli/tests/it/edge_driver.rs` (an R-5 test helper,
  named in `docs/ARCHITECTURE.md`).
- One-implementor trait: `Certifier` (implemented once by `OracleCertifier`, as MOD-00 §6
  requires).
- `_ =>` arms, vague names, duplicate-prone function names and Option/bool counts are printed
  by the sweep; the workspace-enum arms in `ir/to_text.rs`/`english.rs` are for the human's
  P-035 sweep.

## P-011 (lane 3): Quartz parser — two plan questions

Status: all required P-011 commands pass; CK-05-2 is green; CK-05-1/CK-05-3 are deferred per
A-52 R-2 (P-018 / P-032). No blocker.

1. **W003 has no field in the IR.** MOD-05 S3 says "year field + W003", but MOD-00 §5.3's
   `Schedule`/`SyntaxFlags` has no warning list, and the public change list in A-52 §2 does
   not add one. The parser puts the unbounded-year W003 text in a `ParseNote` with
   `LintId::CP017`, and `year_horizon_warning(schedule, load_year)` returns the actual
   `WarningCode::QuartzMaxYear` diagnostic when the caller supplies the JVM load year.
   Explicit-year W003 (EC-QZ-077, 2190) therefore needs P-030's CP017 lint (which has `now`).
   Question: should the IR gain a warning list, or is the CP017 note + lint enough?
2. **T-05-090 cannot use the full `/s` and full-range forms for minutes/hours.** The
   canonical key includes the cronie DST class (from `first_char_star`), and the Quartz
   renderer writes a full minute/hour set as `*`, so a valid Quartz expression written
   without a leading `*` (e.g. `* /1 /1 * * ?`) parses to a different canonical key after
   `to_dialect_text`. The property test keeps minute and hour star-headed and exercises the
   rest of the MOD-05 §4.1b grammar. Smallest plan fix: either exempt Quartz from the DST
   class in the canonical key or make the Quartz renderer preserve `first_char_star`; until
   then T-05-090 as written is too strong.
3. **T-05-101 / EC-QZ-069.** Only the Quartz half is tested (third Friday + CP012 note);
   the Spring half waits for ST-6.

## P-013 (lane 4): MOD-04 S1-S3 parsers

Status: P-013 is green for the parser scope (S1-S3). No blocker.

- CK-04-2 is green (`parse --dialect k8s 'TZ=0'` prints E033, exit 2). CK-04-1 is
  deferred to P-008 per A-52 R-2 because the `eq` command does not exist yet; at
  P-013 it prints `error: unrecognized subcommand 'eq'` and exits 64. Recorded in
  `docs/GATES.md`.
- EC-GHA-014 is covered by the core test T-04-014, not by a parse fixture: the fixture
  driver's `Case` schema has no `--tz` field and the CLI is frozen for this prompt. It
  is not in `fixtures/edge/parse.toml`.
- W002 (lower-case GHA names) is not emitted. Lower-case month/day names are accepted
  and covered by T-04-009, but `parse` returns only `Schedule` on success and the IR
  has no warning channel; warning plumbing is still missing.
- The E100 zone-lookup rows are deferred to P-016 as instructed: EC-K8S-017 and
  EC-K8S-042 are not fixture rows yet. Well-formed IANA prefix text is stored as
  `ZoneSpec::Iana` without validation until P-016; `TZ=Local` (E101) and missing-space
  prefixes (E033) are implemented here.
- T-04-061 (robfig differential fixtures) waits for P-014/P-015, `@every` rows wait for
  P-016 and the next/count rows for P-018.
## P-016 (lane 6): TZ/DST core - plan notes and blockers

Status: P-016 core is green; no wip commit.

**Parser hook blocker (MOD-04).** `crates/chronotary-core/src/dialect_gha.rs` and
`dialect_k8s.rs` do not exist in this lane at `ef6d15a` (P-013 is on another lane). The
`gha-tz` and `k8s` policy rows are in `policy_table()`, but the MOD-04 parser cannot set
`Schedule.zone`/the row or emit the P1 `gha timezone:` hook here. Wire it when P-013 merges:
GHA with a zone uses `row("gha-tz")`, GHA without `zone` uses `utc`; K8s with `timeZone`
uses `k8s`, without uses `utc` + W007/CP009.

**Plan conflicts resolved by the literal EC rows (A-52 R-1: MOD-00 > module section 18 >
rest).**

1. MOD-08 section 18.3 A.2 lists `Etc/Universal` and `Zulu` as no-warning UTC forms, but
   EC-TZ-013/T-08-069 requires all 146 ZONE-LINKS rows (which include both) to emit W004. I
   followed EC-TZ-013; EC-TZ-014 still asserts no W004 for UTC/Etc/UTC/Z.
2. MOD-08 section 18.3 D.1 applies the isdst-only rule to every covering transition, but
   X14/EC-DST-017 expects cronie.sys `Pacific/Apia` 2011-12-30 (gap 1,440 min, both sides
   standard DST) to be gap_large `Skip`. I restricted the isdst-only rule to folds, so X14
   is Skip and X17/EC-DST-034 (Pyongyang fold) is RuntimeDependent.
3. MOD-08 section 4 `default_row` enumerates no row for the shipped `Runtime::Posix`. I
   followed the comment "E901 only if a shipped runtime has no row" and returned E901 for a
   non-fixed Posix zone. Please rule the intended row (POSIX says nothing about DST; a row
   with all-None cells would give runtime-dependent on transition days, matching
   EC-POSIX-07).
4. `tz/zone.rs` keeps the generated 146-row W004 table inline (ZONE-LINKS asks for a
   generated `zone_links.rs`, which is not in the MOD-00 section 4 tree). `zone.rs` is 741
   lines, `resolve.rs` 754 and `policy.rs` 402, over the 400-line warn-only threshold.

**STRETCH rows.** `debian.sys`, `vixie4.sys`, `eb-scheduler`, `spring` and `systemd` are
not in `policy_table()` or `ROWS`. T-08-032/033 construct a what-if row directly to
exercise First/Second and assert the STRETCH ids are absent.

**Deferred.** CK-08-1/2/3 need the `next` command (the CLI has `parse` and `version`; all
three exit 64). T-08-051/052, 058/059, 061..068 and 071..074 belong to later prompts;
`missing_tests.py 08` reports 43/59.

**P-016S (lane 9): remainder done.** The parser hook is wired now that P-013 is merged:
`@every` lowers to `Trigger::Anchored` (EC-K8S-018..020, 034..036; E006 hints for `1d`
and a bare number, E008 above the i64 nanosecond bound, 1 s clamp), GHA zones are
validated through `tz::lookup` and select `gha-tz` while no zone stays `None` (runtime
default UTC, row `utc`), and K8s `TZ=`/`CRON_TZ=` zones are validated with E100
(EC-K8S-017/042). `TZ=Local` stays E101 and a missing space stays E033.

- **EC-K8S-042 UTC0.** The lane's P-016 notes contained no explicit UTC0 ruling at
  `e7ae7ec`. `tz::lookup("UTC0")` classifies that shape as a POSIX TZ string (E101,
  MOD-08 section 18.3 A.4), while EC-K8S-042/MOD-04.3 require E100 (robfig's "unknown
  time zone", no panic). Per A-52 R-1 the EC row/plan wins: the K8s prefix path maps
  every non-`Local` lookup failure to E100 and keeps any suggestion hint. Recorded in
  `docs/DECISIONS.md` and `docs/GATES.md`.
- **GHA no zone.** `Schedule.zone` stays `None` on purpose; `default_row(Runtime::Gha, ...)`
  then gets the fixed UTC zone and returns `utc`, while a zoned schedule returns `gha-tz`.
  `Etc/UTC` is accepted and resolves to the fixed `utc` row.
- **Fixtures.** `fixtures/edge/parse.toml` now has 106 rows (18 EC-GHA, 41 EC-K8S), with
  the optional `tz` field passing `--tz`. `missing_tests.py 04` reports 62/66
  (T-04-052/061/067/068 remain deferred); `08` stays 43/59.
- **Still deferred.** CK-08-1/2/3 (`next` absent, exit 64), CK-04-1 (`eq` absent, exit 64)
  and CK-04-3 (no `oracle_differential_parse` test in this tree) are not green.
## P-017 (lane 11): DST truth table - findings

Status: P-017 tests and all workspace checks are green; no blocker. The two notes below
are plan/evidence questions, not test failures.

1. **Zone count.** MOD-08 11 says the truth table covers "the 20 table zones 2024-2030",
   but R-05 2.6.2 prints 14 zones with transitions plus 4 control zones (Asia/Kathmandu,
   Asia/Tehran, America/Sao_Paulo, Pacific/Apia) = 18. `fixtures/dst/truth_table.jsonl`
   has 163 rows for the 14 transitioning zones; T-08-051 additionally asserts the four
   controls empty in 2024-2030. The four §18.2 zones not in the R-05 table are
   Europe/Berlin, Europe/Riga, Australia/Sydney and America/Nuuk. Question: is the R-05
   2.6.2 list the intended table, or should those four rows be added?
2. **jiff-tzdb 2026f is rearguard-form, so the isdst-only guard sees a flip at
   Africa/Casablanca 2026-09-20T01:00Z.** The bundled jiff-tzdb 1.0.0 TZif types for
   Casablanca are `(3600, isdst=1)` from 2026-03-22T02:00Z and `(0, isdst=0)` from
   2026-09-20T01:00Z; Dublin is likewise positive-DST (`(0, isdst=0)` winter,
   `(3600, isdst=1)` summer). R-05 2.6.2 and Python tzdata 2026.6 use the vanguard
   form (Casablanca both sides `dst=0m`, Dublin winter `dst=-60m`). The offsets are
   identical; only the isdst bit differs. MOD-08 §3.4 note 2 says isdst is read from
   jiff `is_dst`, so core treats Casablanca 2026-09-20 as an isdst flip and resolves
   `cronie.sys` fixed to FoldFirst = 2026-09-20T00:30Z. A cronie built on vanguard
   system tzdata would see no flip and not notice the change (RuntimeDependent).
   Case P017-017 in `fixtures/dst/policy_cells.toml` records the jiff 2026f result
   with this TZif evidence. Question: which tzdata form is authoritative for the
   isdst-only rule? No production code was changed.
3. **The `cronie.sys` `fold_large` cell has no reachable tzdata row.** A 1970-2030
   scan with Python tzdata 2026e finds only Antarctica/Vostok 1994-01-31T17:00Z
   (+07:00 -> +00:00, O = 420 min) as a fold >= 182 min; both sides are standard, so
   the isdst-only rule returns RuntimeDependent before `fold_large` is consulted
   (cases P017-014/015). The cell values are kept by the row truth-table test and by
   new unit tests on `effective_fold` at O = 181 and 182 (and `effective_gap` at
   G = 179 and 180, A-52 Q-09).
4. **Provenance deviation.** `truth_table.jsonl` is transcribed from R-05 2.6.2
   (its zic -b fat + zdump -v data, re-derived there with Python zoneinfo), not
   regenerated by a new zic/zdump run in this lane; no new timezone library was added.
   The transition rows agree with jiff's 2026f transitions in T-08-051/T-17-020.
## P-015 (lane 10): cronsim 2.9 on the 24-hour Pacific/Apia gap (EC-ORX-008)

Status: the P-015 comparator is green (mismatch 0 after rulings); this is a plan-wording
finding, not a blocker. No answer or parser was changed to hide it.

EC-ORX-008 says `0 12 * * *` on the skipped day 2011-12-30 has "no firing on the skipped
day; agree". The committed cronsim answer `Q-dst-004108` is
`2011-12-30T10:00:00Z`, `2011-12-30T22:00:00Z`, `2011-12-31T22:00:00Z`: the first is the
transition instant (local 2011-12-31 00:00, the first existing minute after the 24-hour
gap), the second is local 2011-12-31 12:00. The `cronie.sys` row skips gaps of 180
minutes or more, so it has no firing at 10:00Z and its next firing is 22:00Z. cronsim 2.9
runs a fixed job at the first existing minute after the gap regardless of gap length;
R-06 §2.4 records that rule. Nine `dst` rows (Q-dst-004081, 004082, 004086, 004093,
004094, 004098, 004102, 004103, 004108) are ruled `DIV-CRONSIM-04`. Smallest plan fix:
amend EC-ORX-008 / T-17-008 to expect the cronsim transition instant, or state that the
row is a ruled divergence for cronsim rather than agreement.

Also: the comparator found uppercase `WED` refused with E020 by the vixie parser because
the single-letter Quartz `W` check ran before the name reader. R-01 §2.2 makes names
case-insensitive and EC-VIX-014 expects `MON-FRI` accepted. Fixed in a separate
`fix(core/vixie)` commit with a `WED`/`WEDNESDAY` unit test; the 25 affected answer rows
remain in the comparator evidence and now agree.
## P-031 (lane 13): scanner - deferred lint integration

**Update (2026-12-20):** the deferred integration is now merged through P-030, P-032 and
P-041b: core lint/rules/SourceMeta, the per-schedule lint pass, CP013 peers/certifier,
CP029 and the 22-finding trap repo are in `main`. The paragraphs below are historical
lane evidence.

At the lane base, CK-15-1 and CK-15-2 were deferred to P-030/P-032.

1. **Core lint was not merged at this lane base.** The lane tree had no `chronotary_core::lint`, `SourceMeta`,
   `LintCtx`, `LintFinding` or `rules()` accessor. `chronotary-scan` therefore defines its
   own `SourceMeta`/`SourceKind`/`LineEnding` in `meta.rs` and a local rule metadata table
   (CP001..CP013, CP016..CP018, CP020..CP024, CP026..CP029, SC001..SC012) for SARIF. When
   P-030 merges, replace the local definitions with core's `SourceMeta` and `rules()` and
   run `lint` per extracted schedule plus CP013/CP029 (done in P-032/P-041b). `scan` at
   the lane base emitted SC findings only (SC004, SC005, SC007, SC008, SC010, SC011, SC012, SC006, SC002, SC003, SC001).
2. **Trap total deferred.** EC-SCAN-025 expects exactly 22 shipped P0+P1 findings (22/21 with P1),
   which needs the lint registry. Scanner-scope trap result: 19 schedules and 3 SC
   findings (SC004 x2, SC010). The clean control is already green: 8 files, 7 schedules,
   0 errors/warnings, exactly one SC012 note. The integration-test `Recheck` double wraps
   `chronotary_engine::cross_parse` (dev-dependencies on engine and oracle only; the
   production scan graph still depends on core alone) and treats `OracleRejected` as the
   W010 path; a mismatch returns `ScanError::Mismatch` (exit 7) even after earlier
   findings. The CLI's real `Recheck` implementation arrived in P-032.
3. **A-52 non-string cron wording.** A-52 Q-11 says a non-string `cron:` value gets
   SC004 with EC-SCAN-037's message text, while EC-SCAN-037 itself describes `cron: 5`
   as read as `5` and then E005. I followed A-52 (SC004) and kept the
   "expected 5 fields, found 1" text plus the quote hint in the finding message.
4. **SARIF schema source.** `fixtures/schema/sarif-2.1.0.json` is the official OASIS
   SARIF 2.1.0 draft-07 schema copied from the existing probe asset; T-15-031/049 validate
   both reports with the `jsonschema` dev-dependency.
5. **Smells.** Several scan files exceed the 400-line warn-only threshold and the two
   `crates/chronotary-scan/tests/it/` files are R-5 extras; both are documented in
   `docs/ARCHITECTURE.md`. The local rule table is temporary and should disappear with
   the P-030 merge.

## P-020 (lane 21): translator and INN-13

Status: core/direct/synth/refusal tests and the fixed-offset path are green; CK-12-1
is green. CK-12-2 and the zoned EC-TR rows are blocked by P-019 (lane 20) and are not
claimed green.

- **CK-12-1 (green):** `chronotary translate --from vixie --to quartz "0 9 * * 1-5"
  --now 2026-12-18T18:00:00Z` prints `quartz:  0 0 9 ? * 2-6` and a `proof: equal -`
  line, exit 0.
- **CK-12-2 (blocked):** `chronotary translate --from vixie --to k8s --tz
  America/New_York --from-runtime cronie "30 2 * * *"` currently exits 4 with E101
  because core `decide_eq` only decides UTC and fixed offsets in this lane. It needs
  P-019's zoned decider; do not mark it green until that merges.
- **EC-TR-027 (green):** quartz→vixie `0 0 9 ? * MON#1` prints
  `vixie:  0 9 */31,2-7 * 1`, the proof line and the cronie `*/31` step-size note,
  exit 0. The clean-room oracle rejects the Quartz `#` source (W010), which is the
  expected pre-P2-7 behaviour.
- **EC-TR-028 (green):** quartz→k8s is refused, exit 1, with the no-line proof dates
  `2027-01-04` (runs), `2027-02-04` (day 4 adds) and `2026-12-21` (Monday adds), plus
  the counterexample `2026-12-21T09:00:00Z`.
- **EC-TR-008 plan/derivation conflict:** the plan prints `0 0-2,22-23 * * 1-5`; the
  current MOD-02 renderer lists a two-value run, so this lane derives
  `0 0-2,22,23 * * 1-5`. Both are recorded in `docs/DECISIONS.md`; the renderer was
  not changed.
- **Not in this lane:** P-019 (zoned decider), P-021, P-030, P-032..P-035, P-040,
  P-041/P-041b/P-042, any P2/ST/OD item. No existing fixture `expect` was edited.

## P-032 (lane 24): CLI lint/scan, selftest and demo

Status: **merged** into `main` (P-032 at `0dba820`; P-032D at `522547c`). The lane-base
notes below are historical.

1. **Demo beat 2 witness (plan finding).** MOD-16 18.4 says the beat-2 witness for
   `eq "30 * * * *" "30 0-23 * * *" --tz America/New_York --runtime cronie` is
   `2027-11-07T06:30:00Z`. With the shipped `cronie.sys` row, `30 *` is wildcard
   (`gap_wildcard = Skip`) and `30 0-23` is fixed (`gap_small = AtTransition`), so the
   first difference after the demo clock is the spring gap at `2027-03-14T07:00:00Z`
   (right fires at the transition, left skips). The demo prints that real witness, then
   the `why` trace at `2027-11-07T06:30:00Z`. The plan sentence needs a correction; no
   output was faked.
2. **Selftest totals (deferred groups).** `selftest` reports 60 cases (50 committed
   fixture rows plus 10 in-code explain/why cases; docs/SELFTEST.md), 20,000
   differential checks and 200 certified witnesses: `selftest: OK (20260 checks)`;
   `--checks 5` gives 265 checks at the P-032 lane base. MOD-16 18.3's 20,280/285 totals
   include the P-041 audit group (20 pairs) and P-033 hostile rows; both are now merged
   (`20,280` checks and `selftest --hostile` 90/90).
3. **P-032D (resolved in lane 28).** Beat 5 now writes the embedded trap repository to
   a guarded `chronotary-demo-<pid>` folder, runs the real scan and removes it on every
   path; `demo` works from a temporary current directory. T-16-014 asserts the exact
   trap summary line and folder removal. T-17-037 is supplied by P-033.
4. **Scan dependency deviation.** `chronotary-scan` gains a direct `jiff` dependency
   to build the `Timestamp` for `LintCtx::for_schedule`; the plan's scan manifest listed
   core only. `check-deps` is green and the reason is in `docs/DECISIONS.md`.
5. **Selftest file size.** `crates/chronotary-cli/src/selftest.rs` is 1,316 lines
   (warn-only smell) because the 60 case checkers, differential and witnesses live in
   one module. It is not a correctness issue.
6. **CP028 help.** P-030's fallback help (`Check the date inside the job.`) remains;
   tightening it to the `translate` suggestion is left for P-045a.

## P-042b (lane 32): composite Action, workflows, config/policies and stdin

Status: **merged** into `main` at `68a5740`; the lane-base details below are historical.
No tag, release or Pages deploy was created.

1. **Action `version` default.** `action.yml` keeps `default: "latest"` until the P-045
   tag-pin commit changes it to `v1.0.0`, matching MOD-20 §18.5's staged default. The
   README's consumer snippet is marked "once the P-045 tag exists"; every shell test
   passes `version` explicitly. If the human wants the default flipped in this lane,
   it is a one-line change after the release tag exists.
2. **CK-20-3 / CK-20-4 are not green here.** CK-20-3 is the human `v0.9.0` tag/release
   step (P-043); CK-20-4 needs the `chronotary-trap-demo` repository and visible
   code-scanning alerts. The local `action` shell tests (T-20-004/005/008/023 and the
   macOS asset selection) are green, but they are not a release or a demo-repo run.
3. **Deep-job pending echoes.** The `deep` job still records `small_scope` (P-033) and
   `audit_minute_sweep` (P-041) echo steps; both feature sets are merged now, while the
   job wiring remains to be completed in P-035/P-045a. The current selftest is the
   60-case / 20,000-differential / 200-witness / 20-audit-pair run (`20,280` checks).
4. **Mutants and oracles.** `mutants.yml`, `.cargo/mutants.toml` and
   `xtask mutants-summary` are present, but no mutation score is claimed. The mutation
   workflow is nightly/manual only because push-triggered shards were cancelled by the
   runner; the shard timeout is 90 minutes. `oracles.yml` is not added because the `oracles`
   xtask command and the Node harness are not on this base; the wasm build remains in
   the existing `site` job.
5. **What-if evidence wording.** The core `Evidence` enum is unchanged. For a what-if
   selection the CLI prints the note on stderr in text mode and appends `; row what-if`
   to text and JSON `evidence.text`; occurrence JSON already carries
   `policy_row: "what-if"`. Real-runtime evidence strings stay byte-identical.
6. **`[gha] ghes`.** The key is parsed and validated, but CP025 (GHES version gating)
   is P2 and not registered, so it does not change lint output.
7. **Smell sweep.** `cargo xtask smells` is warn-only and green. The new `.rs` files
   (`config.rs`, `commands/policies.rs`, `xtask/src/mutants_summary.rs`) are in the
   MOD-00 §4 tree; the existing unlisted-test-file list is unchanged. `next.rs` and the
   other touched CLI files remain over the 400-line warn-only threshold where they
   already were.

## P-033 (merged): MOD-18 driver, hostile suite, claims ledger

Status: **merged** into `main` at `f2c010d`; the lane-base wording below is historical.
Added the MOD-18 testkit/driver with the exact A-41 failure block,
`fixtures/edge/judges.toml`, the meta-test, the 80-row hostile suite plus
EC-HOST-001..010, the T-18 property tests, the support matrix, the claims ledger
(C-01..C-47), `tests/tiers.toml`, `docs/EDGE_CASES.md`, `docs/SUPPORT_MATRIX.md`,
the README G-1 block/sampling/claims and `selftest --hostile`.

Deferred and not claimed at the lane base: P-032D and P-041 are now merged. Still
deferred: INN-04 small scope, P-035 freeze sweep, and the 527 P0 catalogue ids listed
under "Deferred fixture wiring" in `docs/EDGE_CASES.md`.
The 20-command determinism suite and the hostile scan setups are measured in
debug on this lane (see docs/GATES.md); CK-18-3's clean-checkout release timing
and docs/TESTING.md write-up remain for the merge manager.

## ST-2 (lane 43): Node oracles cron-parser 5.10.7 and croner 11.0.1

Status: **lane work, pending merge**; no push, merge, tag or plan edit. npm was
available and the pinned packages installed from the local cache with
`--ignore-scripts`; no blocker. `oracles/node/{run.mjs,package.json,package-lock.json}`
is the harness and pin set; both oracles answer all six query sets (13,312 answers
each, 26,624 new lines, total 71,060 committed oracle answers).

- The comparator maps both Node profiles to core's strict POSIX row in the UTC subset
  (MOD-17 §3.3), so non-UTC rows are counted out of scope and the 2025c Node tzdata
  skips DENY-list zones. Node tzdata is `process.versions.tz` = 2025c.
- Earned rulings: DIV-NODE-01 (Node accepts Vixie syntax beyond POSIX, E021),
  DIV-NODE-02 (NBSP accepted by both libraries, E004, oracle-bug),
  DIV-CRONPARSER-01 (cron-parser rejects duplicate list values, 84 rows),
  DIV-CRONPARSER-02 (cron-parser rejects impossible day-of-month, 5 rows).
  DIV-SIX-01, DIV-EXTRAS-01 and DIV-DOMDOW-02 now also select the Node oracles.
- The committed gap answers measure DIV-DST-01 (cron-parser shifts 02:30 to 03:30)
  and DIV-DST-02 (croner moves it to 03:00); these rows are out of scope for the
  UTC-only comparator profile and are documented with the answer evidence.
- Tests: T-17-022 (manifest lists every committed answer file and the reverse) and
  six Node divergence tests in `claims.rs`. README markers now report 6 oracles,
  71,060 answers, agree 20,689, 0 unruled and 19 earned rulings.
- The Rust `croner` crate via an `xtask oracles` command (MOD-17 S7's optional
  croner-xtask half) was not part of this Node-oracle task and is not added; the
  `oracles` xtask command is still absent on this base.
