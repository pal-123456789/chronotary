# Gates

Every gate is a deadline, not a start time. Commands are run by the human or the agent
and the actual output is recorded here. A cut row removes its items from the gate list
(A-52 Q-05) and the cut is logged in `docs/DECISIONS.md`.

## G-01 â€” skeleton + placeholder live â€” GREEN

- **When:** 2026-12-18 18:11 UTC / 23:41 IST, H+0:11 (gate commit `4745107463504c2e4b01c207d5b63d6645605065`).
- **Local:** `cargo test --workspace --locked` green; `cargo run --locked -p chronotary-cli -- --version` prints `chronotary 0.1.0 (tzdata 2026f; jiff 1.1.0; tz-rs 0.7.3; commit dev)`.
- **CI:** run 50357120546 â€” all five test legs (Windows/Ubuntu 1.98.0 + stable, macOS stable), lint, site and pages jobs green.
- **Pages:** `build.json.commit` = `4745107463504c2e4b01c207d5b63d6645605065` = `git rev-parse HEAD`; root returns 200.
- **Probe:** `probe.wasm` returns 200, `Content-Type: application/wasm`, `Content-Length: 8`; root `Content-Type: text/html; charset=utf-8`, `Cache-Control: max-age=600`, HSTS present.
- **Live:** <https://pal-123456789.github.io/chronotary/> (placeholder; P-040 replaces the page).

## G-02 â€” vixie parse, 40 EC-VIX/LEX and parse/v1 â€” GREEN

- **When:** 2026-12-18 20:17 UTC / 2026-12-19 01:47 IST, H+2:17 (early; the gate window opens
  2026-12-19 00:00 UTC / 05:30 IST). Gate commit `b9cf08e0bfdb4f273ef527ccaf989d3427629921`
  (the P-005 code plus the Unix-only test-helper fix).
- **Local:** `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `cargo fmt --all --check` and
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` are all green.
- **Parser:** `CK-02-2` prints the parse/v1 `ir` object; `CK-03-1` prints
  `combine=and` with the odd DOM days; `CK-03-2` is 48 `dialect_vixie` tests (>=45);
  `CK-03-3` is E022 with the `@daily` hint and exit 2; `CK-01-2` prints the escaped
  `\u{1b}` echo with exit 2.
- **Fixtures:** 40 parse cases and 40 `evidence` rows at the G-02 checkpoint (30 EC-VIX,
  5 EC-MAC, 5 EC-LEX). The CLI driver comparison test is enabled and passes all 40; the
  `parse` JSON uses the manual MOD-02 Â§5 `ir` shape and the text output prints canonical,
  canonical-key, flags, notes and IR. After G-02, P-010 adds EC-VIX-042 and
  EC-POSIX-001..005, so the current file has 46 rows.
- **Registry:** `docs/ERROR_CODES.md` is generated from the `codes!` table (72 errors,
  12 warnings, the A-16 STRETCH note); T-01-064 checks that every code appears.
- **CI:** run <https://github.com/pal-123456789/chronotary/actions/runs/50379781598> for
  `b9cf08e`: site, lint, Ubuntu (1.98.0 and stable) and Windows (1.98.0 and stable) are
  green; the macOS-stable job was cancelled by the runner, not by a test failure. The run
  for `701a4be` (`50378628458`) first failed only at `actions/checkout` because several
  runners could not connect to github.com:443; the rerun exposed the Unix-only
  invalid-UTF8 test helper, fixed in `b9cf08e`. The docs/ERROR_CODES commit is `6961735`.
- **Red-listed by design:** T-03-072 (lower-case `mon` vs the shared upper-case hint),
  T-02-006 (Quartz year 1969, P-011), T-01-030..050 (hostile suite), T-01-072 (K8s NBSP,
  P-013), T-01-074's `eq`-side half (P-008), T-03-024/026/027/036 (ST-4, P-010),
  T-03-050..054/060/061 (P-010), T-03-064..066 (P-007/P-018), T-03-067/069 (P-010) and
  T-03-062/075 (P-017).

## P-007 â€” calendar math (CK-07)

- **CK-07-1 (G-03):** `cargo test -p chronotary-core cal --locked` â€” 45 passed, 0 failed,
  0 ignored, 130 filtered out. EC-CAL-004's 688 (Friday the 13th per cycle) is asserted by
  `t_07_004_friday_the_thirteenth_is_the_most_common_thirteenth`.
- **CK-07-2:** deferred per A-52 R-2 to the prompt where `rare` exists; the P0 half is
  already proven by T-07-005 (29 Februaries total 97 per 400 years) and T-07-010.
- **CK-07-3:** `cargo bench` has no gate before OD-08 (A-52 R-2); not run at P-007.

## P-006 â€” oracle S3-S4, check-deps and smells (CK-11-1/2)

- **When:** 2026-12-19 02:33 IST / 2026-12-18 21:03 UTC, gate commit `6c1fca0`.
- **CK-11-1 (G-04):** `cargo test -p chronotary-oracle --locked` â†’ 22 passed, 0 failed.
- **CK-11-2 (G-04):** `cargo run --locked -p xtask -- check-deps` â†’ `oracle independent: ok`,
  `dependency layers: ok`, `banned crates: ok`,
  `tzdata lockstep: ok (jiff-tzdb 1.0.0, tzdb_data 0.2.6)`, `forbid unsafe_code: ok` and
  `xtask check-deps: OK`.
- **CK-11-3:** deferred to P-018 / G-06 (S5 needs `next`, which is not built at P-006).
- **Smells:** `cargo run --locked -p xtask -- smells` exits 0 and prints its counts; files
  over 400: 8, `_ =>`: 34, vague names: 182, duplicate-prone names: 9, one-implementor
  traits: 1 (`Certifier`), Option/bool in core: 112, unlisted `.rs`: 1
  (`crates/chronotary-cli/tests/it/edge_driver.rs`, an R-5 helper). The report is in
  `NOTES-FOR-HUMAN.md`.
- **Plan finding:** MOD-11 Â§18.3 C.2 and Â§18.6 EC-ORA-028/T-11-043's "no fold wider than two
  hours after 1970" is false in tzdata 2026f. The measured widest fold is 7 h at
  `Antarctica/Vostok` (1994-01-31T17:00Z); `Antarctica/Casey` has a 3 h fold
  (2010-03-04T15:00Z). The oracle now uses a one-day probe and T-11-043 asserts the
  measured folds; the ruling request is in `NOTES-FOR-HUMAN.md`.
- **Deferred:** T-11-030 to P-016, T-11-046..048 to P-016T, T-11-050..057 to P-055.
- **Workspace:** after merging P-006 the full `cargo test --workspace --locked`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo fmt --all --check` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked` are green.

## P-014 â€” Go robfig and Java Quartz harnesses

- **When:** 2026-12-19 07:03 UTC. S3 commit `dd8660d`; the S4 commit adds this section.
- **CK-17-2 (harness stage):** `robfig.exe < fixtures/oracle/queries/k8s.jsonl` (Go
  1.27.4, robfig v3.0.1, 2026f `ZONEINFO` zip) wrote 2,000 answers plus the manifest in
  about 2.1 s: 1,997 `ok`, 2 `parse_error` (`Q-k8s-000001` zone `0`; `Q-k8s-000002`
  DOW 7), 1 `no_result` (`Q-k8s-000869`, `7 * 31 9 *`), 0 `crashed`. The witness
  `Q-k8s-002000` (`0 0 */2 * 1`) is `2026-12-19T00:00:00Z`. The full
  `agree + ruled = 100%` figure needs the S5 comparator (P-015) and the core k8s parser
  (P-013); it is not computed at P-014. **Deferred per A-52 R-2 to P-015.**
- **EC-QZ-079:** Quartz 2.5.2 on JDK 25.0.4 (tzdb 2026b), `0 0 9 15W,LW * ?` from
  `2027-01-01T00:00:00Z`, n=24: 24 listed results, 23 of them in 2027, no
  `2027-05-31T09:00:00Z`, 24th result `2028-01-14T09:00:00Z`. The jar loses 2027-05-31;
  the second half of `weekday_forward_bug` stays. Query `Q-quartz-000004` and answer
  `fixtures/oracle/answers/quartz-2.5.2.jsonl`.
- **Java harness:** `java -Xmx256m -Xshare:off -cp quartz-2.5.2.jar
  oracles/java/QuartzOracle.java < fixtures/oracle/queries/quartz.jsonl` wrote 2,500
  answers plus the manifest in about 2.6 s: 2,392 `ok`, 108 `no_result`, 0
  `parse_error`, 0 `crashed`.

## P-015 â€” foreign oracle comparator, first half (MOD-17 S5)

- **When:** 2026-12-19 08:46 UTC. Commits `ee8d44f` (`fix(core/vixie)`), `cd5275b`
  (`test(core): per-runtime differential against foreign oracles`); the docs commit adds
  this section. All builds used `CARGO_TARGET_DIR=D:\co26\target-lane10`.
- **Fixture aggregation:** `fixtures/oracle/manifest.json` now lists `robfig-v3.0.1`
  (2,000 answers) and `quartz-2.5.2` (2,500 answers); P-014 committed the answer files
  but omitted these two entries. The answer files are byte-identical; the comparator
  checks their SHA-256 against the manifest.
- **CK-17-3a:** `cargo test --release --locked -p chronotary-core --test it
  oracle_differential_parse -- --nocapture` exits 0 and prints:
  `test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out`.
  The comparator reads 44,436 answer rows (2,000 robfig + 2,500 quartz + 13,312 cronsim
  + 26,624 croniter) and reports:
  - **agree 18,551; ruled 2,991; mismatch 0; not-computable 22,894.**
  - not-computable: `out_of_scope` 22,690 (croniter non-UTC rows, 11,345 per profile),
    `crashed` 6 (`Q-k8s-000001` and `Q-dst-004106` for cronsim and both croniter
    profiles), `skipped_tzdata` 198 (all quartz `Europe/Dublin` rows; JDK tzdb 2026b vs
    core 2026f).
  - ruled: `DIV-CRONITER-01=749, DIV-CRONSIM-01=29, DIV-CRONSIM-02=113,
    DIV-CRONSIM-03=69, DIV-CRONSIM-04=9, DIV-DOMDOW-01=1, DIV-EXTRAS-01=29,
    DIV-QZ-16=17, DIV-RANGE-01=2, DIV-RANGE-02=109, DIV-SIX-01=697, DIV-STEP-01=1167`.
  - core exit classes over all rows: 0 = 27,838; 2 = 16,591; 4 = 7.
  - per oracle exit classes: cronsim 0=8,896, 2=4,414, 4=2; croniter 0=14,444,
    2=12,176, 4=4; quartz 0=2,500; robfig 0=1,998, 2=1, 4=1.
- **CK-17-2 (robfig k8s set):** `CK-17-2 robfig-v3.0.1 k8s: agree=2000 ruled=0
  decided=2000/2000 = 100.00% (parse acceptance + UTC membership; next lists deferred to
  P-018)`. The 1,998 deferred rows are the `ok` and `no_result` answers whose list
  comparison waits for P-018; the two `parse_error` rows (`Q-k8s-000001` zone `0`,
  `Q-k8s-000002` DOW 7) agree by status and the 1 `no_result` row is `Q-k8s-000869`.
- **Quartz:** 2,285 agree, 17 ruled `DIV-QZ-16` (all `prev`, all W schedules), 198
  skipped_tzdata, 0 mismatch. `Q-quartz-000004` (EC-QZ-079) is in the 2,285 agreed
  membership rows; its committed answer has 24 instants, all firing under core, and
  lacks `2027-05-31T09:00:00Z` (it has `2028-01-14T09:00:00Z` instead). The targeted
  test `quartz_ec_qz_079_loses_may_31_per_div_qz_32` asserts the loss and that core
  fires at the lost instant; the list-level `DIV-QZ-32` ruling belongs to P-018.
- **Core fix:** the comparator found 25 answer rows where cronsim/croniter accepted
  uppercase `WED` and core vixie refused E020: `parse_item` tested the single-letter
  Quartz `W` before reading a name. R-01 makes names case-insensitive and EC-VIX-014
  expects `MON-FRI` accepted. Fixed in `ee8d44f`; unit test
  `t_03_014b_uppercase_wed_parses_as_wednesday` also checks `W` stays E020 and
  `WEDNESDAY` is E015. No answer was edited.
- **Plan finding:** for `0 12 * * *` on Pacific/Apia 2011-12-30, cronsim 2.9 returns
  `2011-12-30T10:00:00Z` (local 2011-12-31 00:00, the transition instant) while the
  `cronie.sys` row skips gaps of 180 minutes or more. EC-ORX-008's "agree" wording does
  not hold for cronsim on this gap; the 9 `dst` rows are ruled `DIV-CRONSIM-04` and the
  finding is in `NOTES-FOR-HUMAN.md`.
- **Workspace checks:** `cargo test --workspace --locked` green (core unit 351, core it
  5, oracle unit 22, oracle it 5, engine unit 2, engine it 5, CLI unit 20, CLI it 20,
  xtask 4, doctests 0); `cargo clippy --workspace --all-targets --locked -- -D warnings`
  green; `cargo fmt --all --check` green; `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` green; `cargo xtask check-deps --locked` prints
  `xtask check-deps: OK`; `cargo xtask smells` prints `xtask smells: OK` (warn-only: the
  new test files `oracle_differential_parse.rs` 950 lines and `oracle_fixtures.rs` 531
  lines are over the 400-line warning; the four core `tests/it` files are R-5 files
  named in `docs/ARCHITECTURE.md`).
- **Deviations:** test-only dev-dependencies `serde_json` and `sha2` added to
  `chronotary-core` (approved; the literal CARGO-MANIFESTS Â§2 dev list did not name
  them); integration-test `main.rs` allows `clippy::disallowed_methods` for fixture
  reads; the manifest aggregation was repaired. No parser semantics were changed to
  make agreement except the separate uppercase-`WED` bug fix.
## P-011 â€” Quartz parser (lane 3)

- **CK-05-2 (G-04, runnable now):** `chronotary parse --dialect quartz '0 99 * * * ?'`
  prints `error[E010]: minute 99 is out of range 0-59` with the caret on column 3 and
  exits 2.
- **CK-05-1 (G-05):** deferred per A-52 R-2 to P-018, where `next` is built.
- **CK-05-3 (G-06):** deferred per A-52 R-2 to P-032, where `lint` is built.
- **Spring:** `chronotary parse --dialect spring '0 0 0 * * *'` still prints
  `error[E034]: this dialect is not shipped in this build` and exits 2 (ST-6 is unshipped).
- **Fixtures:** `fixtures/edge/quartz.toml` has the P-011 parse rows; the CLI edge driver
  loads all `fixtures/edge/*.toml` rows and passes them (`cargo test -p chronotary-cli
  --test it edge --locked`). Next-date/count EC-QZ rows stay for MOD-09.
- **Deferred detail:** the explicit-year W003 warning needs a load year (core has no
  clock); the parser notes the unbounded case and `year_horizon_warning` takes the load
  year. See `NOTES-FOR-HUMAN.md`.
## P-012 â€” gen-queries and the Python harness (CK-17-1)

- **When:** 2026-12-19 07:08 UTC, H+13:08; commits `ff056b1` (S1), `e617817` (S2) and
  `7819f25` (S2 LF answer-file fix).
- **S1 generator:** `cargo run --locked -p xtask -- gen-queries --seed 20261218` exits 0
  and prints `xtask gen-queries: OK (13312 queries, seed 20261218)`: vixie 3,000,
  k8s 2,000, quartz 2,500, dst 4,112, accept 1,500, rare 200. A second run with the same
  seed leaves `fixtures/oracle/queries/` unchanged (`git diff --quiet` exit 0), which is
  the EC-ORX-021 / T-17-029 determinism evidence.
- **Python environment:** `D:\co26\venvs\oracles\Scripts\python.exe` is CPython 3.14.6
  with cronsim 2.9, croniter 7.0.0, python-dateutil 4.0.0 and tzdata 2026.6
  (`IANA_VERSION` 2026f). `python -I oracles\python\run.py --self-test` prints
  `oracle self-test: OK (12 checks)` and exits 0.
- **CK-17-1 smoke:** 1,000 vixie queries through both Python oracles,
  `python -I oracles\python\run.py --stats --limit 1000 fixtures\oracle\queries\vixie.jsonl`:
  ```
  cronsim-2.9: 1000 queries -> 1000 answers in 505 ms
  croniter-7.0.0: 1000 queries -> 2000 answers in 2071 ms
  oracle harness: 1000 queries, 3000 answer lines, 2576 ms total
  ```
  Exit 0, 3,002 lines including the two manifests. R-06 Â§2.11 estimates are 1-4 min
  (croniter) and 1-3 min (cronsim) for the full corpus; the measured full run below is
  far inside Â±3Ã— of those estimates.
- **Full answer generation:** all 13,312 queries. cronsim:
  `13312 queries -> 13312 answers in 4147 ms`; croniter:
  `13312 queries -> 26624 answers in 21815 ms` (two profiles). Committed under
  `fixtures/oracle/answers/cronsim-2.9.jsonl` (3,911,878 B) and
  `fixtures/oracle/answers/croniter-7.0.0.jsonl` (9,128,521 B), both with manifest first
  lines. The harness writes answer JSONL as LF bytes so a Windows checkout does not
  change the file hash. `fixtures/oracle/manifest.json` aggregates them; the combined
  query digest is
  `f2c62737cb43becafccef290dfed50cb85f8fa8854145661463511b1d3ae9984`.
- **Tests/lint:** `cargo test --workspace --locked` green (all legs), `cargo clippy
  --workspace --all-targets --locked -- -D warnings` green, `cargo fmt --all --check`
  green. `cargo run -q -p xtask --locked -- smells` exits 0 and reports 9 files over
  400 lines (including `xtask/src/gen_queries.rs`), and 3 unlisted `.rs` files: the
  existing R-5 helper `crates/chronotary-cli/tests/it/edge_driver.rs` plus the R-5
  extras `xtask/src/rng.rs` and `xtask/src/zones.rs`, both named in MOD-17 Â§10/Â§18.1 and
  in `docs/ARCHITECTURE.md`.
- **Plan finding:** the dst grid is 4,104 rows, not 4,056, because tzdata 2026f has three
  `Pacific/Apia` transitions in 2011, not one. See `docs/DIVERGENCES.md` and
  `docs/DECISIONS.md`.


## P-013 — GitHub Actions and robfig/Kubernetes parsers (MOD-04 S1-S3)

- **Commits:** `16b4b30` (gha), `5bbf573` (robfig grammar), `1789f01` (TZ prefix).
- **CK-04-2 (G-04):** `cargo run --locked -p chronotary-cli -- parse --dialect k8s 'TZ=0'`
  prints `error[E033]: TZ=/CRON_TZ= prefix needs a space` and exits 2. GREEN.
- **CK-04-1 (G-04):** deferred per A-52 R-2. The `eq` command is not built until P-008;
  at P-013 the CLI prints `error: unrecognized subcommand 'eq'` and exits 64, so this
  checkpoint is not reported green.
- **Core tests:** `cargo test -p chronotary-core gha --locked` 18 passed;
  `cargo test -p chronotary-core k8s --locked` 40 passed;
  `cargo test -p chronotary-core --locked` 238 passed, 0 failed, plus 0 doc-tests.
- **Gates:** `cargo clippy -p chronotary-core --all-targets --locked -- -D warnings`,
  `cargo fmt --all --check` and
  `RUSTDOCFLAGS="-D warnings" cargo doc -p chronotary-core --no-deps --locked` are green.
- **Fixtures:** `fixtures/edge/parse.toml` has 95 rows (31 EC-VIX, 5 EC-MAC, 6 EC-LEX,
  5 EC-POSIX, 15 EC-GHA, 33 EC-K8S); the CLI parse fixture driver passes all of them.
- **missing_tests.py 04:** 52 of 66 committed ids found; the remaining ids are the
  P-016 zone/`@every` rows, P-018 next/count rows and T-04-061 (robfig differential).
- **Deferred:** EC-K8S-017/EC-K8S-042 (E100, P-016 zone lookup), EC-GHA-012/013
  (P-016 S5), EC-K8S-018..020 and EC-K8S-034..036 (P-016 `@every`), EC-K8S-033/037/038
  (P-018 next/count) and T-04-061 (P-014/P-015 differential fixtures).

## P-016T — clean-room text oracle and cross-parse (lane 2)

- **Commits:** `bb2c08a` (oracle text parser), `c99d198` (engine cross-parse),
  `2f46cc0` (docs); merged at `dc8a410` with the follow-up fixes.
- **T-11-033 hand table:** 68 rows; `cargo test -p chronotary-oracle text --locked`:
  5 passed, 0 failed. T-11-039's source guard passes; `text.rs` is 577 lines and is
  recorded in `docs/DECISIONS.md`.
- **T-11-034..038:** `cargo test -p chronotary-engine --test it textcheck --locked`:
  5 passed, 0 failed; the cross-parse suite now includes GHA, K8s and Quartz because
  those core parsers are enabled. T-11-035 treats the accepted K8s `TZ=`/`CRON_TZ=`
  rows as `OracleRejected` (unmodelled zone); T-11-037 uses `CRON_TZ=UTC` as that
  rejection probe.
- **DIV-GHA-01:** the text oracle's GHA day combine follows the first-character-`*`
  reading; the hand-table rows carry the DIV-GHA-01 citation. K8s accepts Unicode
  White_Space separators per DIV-ROBFIG-01.
- **Workspace:** after the P-011/P-012/P-013/P-014/P-016T merges, `cargo test
  --workspace --locked` is green: core 303, oracle 22 + 5, engine 2 + 5, CLI 20 + 20,
  xtask 4; `fixtures/edge/parse.toml` has 95 rows and `quartz.toml` 61 rows.
## P-016 - core TZ/DST and policy rows (CK-08)

- **CK-08-1/2/3:** deferred per A-52 R-2 to the prompt where `next` exists. At P-016 the CLI
  has only `parse` and `version`; all three commands exit 64 with `error: unrecognized
  subcommand 'next'`. The core behaviour they exercise is covered by T-08-021/022 (cronie
  wildcard vs fixed fold) and T-08-030 (gha-tz runtime-dependent fold).
- **Local:** `cargo test -p chronotary-core tz --locked` - 53 passed, 0 failed;
  `cargo test -p chronotary-core --locked` - 231 passed, 0 failed; clippy, `fmt --all
  --check` and `cargo doc` with `-D warnings` are green.
- **Tests:** T-08-001..050, 053..057, 060, 069 and 070 are present; T-08-051/052
  (truth table and generated docs) and T-08-058/059/061..068/071..074 belong to later
  prompts (P-017/P-018/P-019/P-020). `missing_tests.py 08` reports 43 of 59.
- **Hook blocker:** `dialect_gha.rs` and `dialect_k8s.rs` (P-013) are not in this tree, so
  the MOD-04 `gha-tz`/`k8s` parser hook could not be wired. The rows themselves are in
  `policy_table()`.
- **Policy table:** `policy_table()` has exactly the six shipped rows; `debian.sys`,
  `vixie4.sys`, `eb-scheduler`, `spring` and `systemd` are not compiled in.
- **Docs hook:** `ROWS` and `policy_table()` are the source for `docs/DST_POLICY.md`;
  `xtask docs-check` (MOD-21) does not exist yet, so that generated file is not committed.
- **Smells:** files over 400 lines increased by `tz/policy.rs` (402), `tz/resolve.rs` (754)
  and `tz/zone.rs` (741) because their unit tests live next to the code; there are no new
  unlisted `.rs` files.
