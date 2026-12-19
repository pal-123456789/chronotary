# Notes for the human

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
