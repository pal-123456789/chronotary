# Notes for the human

## P-007 (lane 4): MOD-07 Â§18.4 W5 `year_off`

Status: P-007 is green; all required checks pass. No blocker.

MOD-07 Â§18.4 W5 gives `MonthInfo{start: 9833, year_off: 26, month: 2, len: 28, w1: 1}` for February 2027.
MOD-07 Â§18.3 A defines `year_off: y - 2000` with the March-first table loop; for February 2027 the loop's `y` is 2027, so `year_off` is 27.
The same W5 row's `start: 9833` and `w1: 1` identify February 2027 (February 2026 is `start: 9468`, `w1: 7`), and `2027 - 2000 = 27`.
The table and T-07-025 use 27; both values are recorded in docs/DECISIONS.md. Smallest plan fix: change W5's `year_off: 26` to `27`.

## P-006 (lane 2): MOD-11 Â§18.3 C.2 / EC-ORA-028 / T-11-043 plan-claim issue

**The plan claim.** MOD-11 Â§18.3 C.2 says the two-hour fold probe covers every fold up to two
hours and "there is none larger after 1970". Â§18.6 EC-ORA-028 repeats "no fold > 2 h after 1970
in any bundled zone" and expects T-11-043 to hold.

**The measured fact (tzdata 2026f, `tzdb_data` 0.2.6).** Scanning `tzdb_data::TZ_NAMES` at
daily resolution from 1970-01-01 to 2200-01-01, the widest offset drop is **25,200 s (7 h)** at
`Antarctica/Vostok`, transition **1994-01-31T17:00:00Z** (+07:00 to +00:00). A second concrete
case is `Antarctica/Casey`, **2010-03-04T15:00:00Z** (+11:00 to +08:00), a **3-hour** fold.

**Effect of the old probe.** With only `t Â± 2 h` probes the later occurrence of these folds was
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

**Question for the plan author.** Amend MOD-11 Â§18.3 C.2 and Â§18.6 EC-ORA-028/T-11-043 to the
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
- One-implementor trait: `Certifier` (implemented once by `OracleCertifier`, as MOD-00 Â§6
  requires).
- `_ =>` arms, vague names, duplicate-prone function names and Option/bool counts are printed
  by the sweep; the workspace-enum arms in `ir/to_text.rs`/`english.rs` are for the human's
  P-035 sweep.

## P-011 (lane 3): Quartz parser â€” two plan questions

Status: all required P-011 commands pass; CK-05-2 is green; CK-05-1/CK-05-3 are deferred per
A-52 R-2 (P-018 / P-032). No blocker.

1. **W003 has no field in the IR.** MOD-05 S3 says "year field + W003", but MOD-00 Â§5.3's
   `Schedule`/`SyntaxFlags` has no warning list, and the public change list in A-52 Â§2 does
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
   rest of the MOD-05 Â§4.1b grammar. Smallest plan fix: either exempt Quartz from the DST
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

## P-031 (lane 13): scanner - deferred lint integration

No blocker for the scanner itself; CK-15-1 and CK-15-2 are deferred to P-030/P-032.

1. **Core lint is not merged.** This tree has no `chronotary_core::lint`, `SourceMeta`,
   `LintCtx`, `LintFinding` or `rules()` accessor. `chronotary-scan` therefore defines its
   own `SourceMeta`/`SourceKind`/`LineEnding` in `meta.rs` and a local rule metadata table
   (CP001..CP013, CP016..CP018, CP020..CP024, CP026..CP029, SC001..SC012) for SARIF. When
   P-030 merges, replace the local definitions with core's `SourceMeta` and `rules()` and
   run `lint` per extracted schedule plus CP013/CP029. `scan` currently emits SC findings
   only (SC004, SC005, SC007, SC008, SC010, SC011, SC012, SC006, SC002, SC003, SC001).
2. **Trap total deferred.** EC-SCAN-025 expects exactly 16 P0 findings (22/21 with P1),
   which needs the lint registry. Scanner-scope trap result: 19 schedules and 3 SC
   findings (SC004 x2, SC010). The clean control is already green: 8 files, 7 schedules,
   0 errors/warnings, exactly one SC012 note. The integration-test `Recheck` double wraps
   `chronotary_engine::cross_parse` (dev-dependencies on engine and oracle only; the
   production scan graph still depends on core alone) and treats `OracleRejected` as the
   W010 path; a mismatch returns `ScanError::Mismatch` (exit 7) even after earlier
   findings. The CLI's real `Recheck` implementation arrives in P-032.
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
