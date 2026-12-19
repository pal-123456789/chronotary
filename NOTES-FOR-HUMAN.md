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
