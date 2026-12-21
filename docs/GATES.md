# Gates

> **This is the historical gate log written during the build.** Each entry describes the tree at the time it was written; the current state is in the README.

> **Day-2 status (2026-12-21 12:30 IST):** `main` includes P2-0..P2-8, ST-2..ST-8,
> OD-07 and OD-11. The latest release is **v1.1.1** at `4b32afd`; root and
> `/v1.1.1/` are live. The suite is 1,470 tests, 684 shipped edge cases with 561
> fixture rows, 6 foreign oracles, and 293 classified deferred P0 rows; selftest
> 20,280 checks. Remaining: OD-01..OD-06, OD-08..OD-10 and OD-12, the 293
> classified deferred rows, Q-2 g, P-019 rare-DST note, P-035 mutation score
> (run 50641477973 failed; no score), P-046 human video/form rows and
> P-019T/P-047/P-047V/P-047S.

Every gate is a deadline, not a start time. Commands are run by the human or the agent
and the actual output is recorded here. A cut row removes its items from the gate list
(A-52 Q-05) and the cut is logged in `docs/DECISIONS.md`.

## Lane 56 — P0 fixture wiring and enforced classification (not merged)

- **Base:** `lane56`, base `main` `b506a06`; `CARGO_TARGET_DIR=D:\co26\target-lane56`.
  No push, merge, rebase, reset or tag.
- **Catalogue:** 669 shipped ids, 561 fixture rows, 224 integration doc-linked ids;
  293 ids remain deferred and each has one enforced classification in
  `tests/deferred_classification.toml`. The 485-row deferred table also contained six
  duplicate ids that were already shipped; lane 56 newly moved 186 ids (156 fixture
  rows including the six existing LINT rows, and 30 integration doc links) and left
  293 classified entries.
- **Runner support:** the core edge driver accepts the `tz` op (with `warnings`
  expectations), an optional `anchor` for anchored triggers, and a `warnings` key.
  The new fixture files are `lex.toml`, `p0_parse.toml`, `p0_tz.toml`,
  `p0_occ.toml`, `p0_decide.toml`, `p0_translate.toml`, `p0_why.toml` and
  `p0_dst.toml`. Every new row has a written derivation and an explicit `expect`.
- **Classification enforcement:** `t_18_149_every_deferred_id_has_an_enforced_classification`
  passes with `deferred ids: 293, classifications: 293`; `t_18_150` rejects a missing
  entry, a nonexistent test id and a nonexistent path. The meta-test reports
  `fixture rows: 561, doc-linked: 224`, and the catalogue meta-test passes.
- **Checks:** `cargo fmt --all -- --check` OK; `cargo clippy --workspace --all-targets
  --locked -- -D warnings` OK; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked` OK; `cargo test --workspace --release --locked` OK (1,430 tests:
  30 + 324 + 657 + 146 + 7 + 10 + 11 + 28 + 8 + 55 + 29 + 2 + 13 + 18 + 92); `xtask
  check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips` and
  `check-history` OK; `cargo xtask docs-check --verify` OK (31 markers updated in
  CHANGELOG and README).
- **Readme claims:** `readme_claims` 8/8 passes after rewording two catalogue case
  cells that quoted banned phrases; the CLI parse driver skips only NUL-containing
  rows because an OS argv cannot carry NUL, while the core driver still checks them.

## G-01 — skeleton + placeholder live — GREEN

- **When:** 2026-12-18 18:11 UTC / 23:41 IST, H+0:11 (gate commit `4745107463504c2e4b01c207d5b63d6645605065`).
- **Local:** `cargo test --workspace --locked` green; `cargo run --locked -p chronotary-cli -- --version` prints `chronotary 0.1.0 (tzdata 2026f; jiff 1.1.0; tz-rs 0.7.3; commit dev)`.
- **CI:** run 50357120546 — all five test legs (Windows/Ubuntu 1.98.0 + stable, macOS stable), lint, site and pages jobs green.
- **Pages:** `build.json.commit` = `4745107463504c2e4b01c207d5b63d6645605065` = `git rev-parse HEAD`; root returns 200.
- **Probe:** `probe.wasm` returns 200, `Content-Type: application/wasm`, `Content-Length: 8`; root `Content-Type: text/html; charset=utf-8`, `Cache-Control: max-age=600`, HSTS present.
- **Live:** <https://pal-123456789.github.io/chronotary/> (placeholder; P-040 replaces the page).

## G-02 — vixie parse, 40 EC-VIX/LEX and parse/v1 — GREEN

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
  `parse` JSON uses the manual MOD-02 §5 `ir` shape and the text output prints canonical,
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

## P-007 — calendar math (CK-07)

- **CK-07-1 (G-03):** `cargo test -p chronotary-core cal --locked` — 45 passed, 0 failed,
  0 ignored, 130 filtered out. EC-CAL-004's 688 (Friday the 13th per cycle) is asserted by
  `t_07_004_friday_the_thirteenth_is_the_most_common_thirteenth`.
- **CK-07-2:** deferred per A-52 R-2 to the prompt where `rare` exists; the P0 half is
  already proven by T-07-005 (29 Februaries total 97 per 400 years) and T-07-010.
- **CK-07-3:** `cargo bench` has no gate before OD-08 (A-52 R-2); not run at P-007.

## P-006 — oracle S3-S4, check-deps and smells (CK-11-1/2)

- **When:** 2026-12-19 02:33 IST / 2026-12-18 21:03 UTC, gate commit `6c1fca0`.
- **CK-11-1 (G-04):** `cargo test -p chronotary-oracle --locked` → 22 passed, 0 failed.
- **CK-11-2 (G-04):** `cargo run --locked -p xtask -- check-deps` → `oracle independent: ok`,
  `dependency layers: ok`, `banned crates: ok`,
  `tzdata lockstep: ok (jiff-tzdb 1.0.0, tzdb_data 0.2.6)`, `forbid unsafe_code: ok` and
  `xtask check-deps: OK`.
- **CK-11-3:** deferred to P-018 / G-06 (S5 needs `next`, which is not built at P-006).
- **Smells:** `cargo run --locked -p xtask -- smells` exits 0 and prints its counts; files
  over 400: 8, `_ =>`: 34, vague names: 182, duplicate-prone names: 9, one-implementor
  traits: 1 (`Certifier`), Option/bool in core: 112, unlisted `.rs`: 1
  (`crates/chronotary-cli/tests/it/edge_driver.rs`, an R-5 helper). The report is in
  `NOTES-FOR-HUMAN.md`.
- **Plan finding:** MOD-11 §18.3 C.2 and §18.6 EC-ORA-028/T-11-043's "no fold wider than two
  hours after 1970" is false in tzdata 2026f. The measured widest fold is 7 h at
  `Antarctica/Vostok` (1994-01-31T17:00Z); `Antarctica/Casey` has a 3 h fold
  (2010-03-04T15:00Z). The oracle now uses a one-day probe and T-11-043 asserts the
  measured folds; the ruling request is in `NOTES-FOR-HUMAN.md`.
- **Deferred:** T-11-030 to P-016, T-11-046..048 to P-016T, T-11-050..057 to P-055.
- **Workspace:** after merging P-006 the full `cargo test --workspace --locked`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo fmt --all --check` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked` are green.

## P-014 — Go robfig and Java Quartz harnesses

- **When:** 2026-12-19 07:03 UTC. S3 commit `dd8660d`; the S4 commit adds this section.
- **CK-17-2 (harness stage):** `robfig.exe < fixtures/oracle/queries/k8s.jsonl` (Go
  1.27.4, robfig v3.0.1, 2026f `ZONEINFO` zip) wrote 2,000 answers plus the manifest in
  about 2.1 s: 1,997 `ok`, 2 `parse_error` (`Q-k8s-000001` zone `0`; `Q-k8s-000002`
  DOW 7), 1 `no_result` (`Q-k8s-000869`, `7 * 31 9 *`), 0 `crashed`. The witness
  `Q-k8s-002000` (`0 0 */2 * 1`) is `2026-12-19T00:00:00Z`. The full
  `agree + ruled` (every answer accounted for) figure needs the S5 comparator (P-015) and the core k8s parser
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

## P-015 — foreign oracle comparator, first half (MOD-17 S5)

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
  decided=2000/2000 = 100.00% (parse acceptance + UTC membership; next lists compared in
  CK-17-3)`. The two `parse_error` rows (`Q-k8s-000001` zone `0`,
  `Q-k8s-000002` DOW 7) agree by status and the 1 `no_result` row is `Q-k8s-000869`.
- **CK-17-3 (next/prev lists and DST set):** the exact list comparison is active in
  lane 26: `oracle_differential_next_lists_and_dst_agree_or_are_ruled` passes with 0
  unruled mismatches. The 15 previously unruled list differences are covered by the
  seed rulings `DIV-DOMDOW-02` (cronsim exact-star OR vs cronie AND),
  `DIV-QZ-32` (Quartz W forward bug) and `DIV-PREV-01` (Quartz binary-search prev);
  totals become agree 18,536, ruled 3,006, mismatch 0, not-computable 22,894.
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
  `chronotary-core` (approved; the literal CARGO-MANIFESTS §2 dev list did not name
  them); integration-test `main.rs` allows `clippy::disallowed_methods` for fixture
  reads; the manifest aggregation was repaired. No parser semantics were changed to
  make agreement except the separate uppercase-`WED` bug fix.
## P-011 — Quartz parser (lane 3)

- **CK-05-2 (G-04, runnable now):** `chronotary parse --dialect quartz '0 99 * * * ?'`
  prints `error[E010]: minute 99 is out of range 0-59` with the caret on column 3 and
  exits 2.
- **CK-05-1 (G-05):** deferred per A-52 R-2 to P-018, where `next` is built.
- **CK-05-3 (G-06):** deferred per A-52 R-2 to P-032, where `lint` is built.
- **Spring:** at P-011 `chronotary parse --dialect spring '0 0 0 * * *'` printed
  `error[E034]: this dialect is not shipped in this build` and exited 2; ST-6 later
  routed the dialect to `parse_spring` (see the ST-6 lane record below).
- **Fixtures:** `fixtures/edge/quartz.toml` has the P-011 parse rows; the CLI edge driver
  loads all `fixtures/edge/*.toml` rows and passes them (`cargo test -p chronotary-cli
  --test it edge --locked`). Next-date/count EC-QZ rows stay for MOD-09.
- **Deferred detail:** the explicit-year W003 warning needs a load year (core has no
  clock); the parser notes the unbounded case and `year_horizon_warning` takes the load
  year. See `NOTES-FOR-HUMAN.md`.
## P-012 — gen-queries and the Python harness (CK-17-1)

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
  Exit 0, 3,002 lines including the two manifests. R-06 §2.11 estimates are 1-4 min
  (croniter) and 1-3 min (cronsim) for the full corpus; the measured full run below is
  far inside ±3× of those estimates.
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
  extras `xtask/src/rng.rs` and `xtask/src/zones.rs`, both named in MOD-17 §10/§18.1 and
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

## P-016T remainder — `engine::ask`, `--certify-trace`, `certified_from`, W010/E902

- **Commits:** the engine ask path, then the CLI wiring, then this docs record; see the
  lane 16 log. No fixture row was added or changed.
- **Acceptance:** `chronotary eq --left-dialect quartz "0 0 9 ? * 2-6" "0 9 * * 1-5"
  --certify-trace --now 2026-12-18T18:00:00Z` prints `EQUAL`, evidence exact (period
  proof; tzdata 2026f), two `certify-trace:` lines containing `bridge IR agrees`, and
  exits 0. With `--format json` the same side pair is `result:true`, `witness:null`.
- **T-11-034..039:** `cargo test -p chronotary-oracle text --locked` 5 passed;
  `cargo test -p chronotary-engine --test it textcheck --locked` 5 passed; the engine ask
  suite (which also exercises T-11-036/037 through `ask::decide`) is part of the workspace
  run below.
- **T-11-036/037 CLI assertions:** `cargo test -p chronotary-cli --test it textcheck
  --locked` 3 passed: the quartz trace command above, a `CRON_TZ=` left side that warns
  W010 in text mode and certifies from `ir` in JSON, and the same W010 path on `never`.
  The P-008 decide tests (`--test it decide_cli`) are 16 passed; the P-008 JSON test now
  expects `certified_from:"text"` for an agreed vixie pair (the P-016T cross-parse result).
- **Engine ask:** `crates/chronotary-engine/src/ask.rs` calls core's parser and decider
  with `OracleCertifier`; every side is cross-parsed first. `Agree` gives
  `certified_from:"text"`, `OracleRejected` gives W010 + `"ir"`, and `Mismatch` gives E902
  (exit 7) with both field sets escaped. `never` has no witness object, so no JSON
  `certified_from` key, but W010 and the trace are wired through the same call.
- **Workspace:** `cargo test --workspace --locked` is green: CLI 27 + 39, core 419 + 4,
  engine 4 + 7, oracle 22 + 5, xtask 13.
- **Gates:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked
  -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo xtask check-deps`, `cargo xtask check-fixture-flips` exit 0. `cargo xtask smells`
  exits 0 with the known warn-only notices; `ask.rs` is 692 lines (recorded in
  `docs/DECISIONS.md`). `python tools/missing_tests.py 11 <repo>` reports 4 of 37
  committed MOD-11 tests found (the script reads MOD-11, not the A-17/NN-18 ids).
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
- **Policy table:** at P-016 `policy_table()` had exactly the six shipped rows;
  `debian.sys`, `vixie4.sys`, `eb-scheduler`, `spring` and `systemd` were not compiled in.
  ST-6 later added the `spring` row (gap skip, fold runtime-dependent).
- **Docs hook:** `ROWS` and `policy_table()` are the source for `docs/DST_POLICY.md`;
  `xtask docs-check` (MOD-21) does not exist yet, so that generated file is not committed.
- **Smells:** files over 400 lines increased by `tz/policy.rs` (402), `tz/resolve.rs` (754)
  and `tz/zone.rs` (741) because their unit tests live next to the code; there are no new
  unlisted `.rs` files.

## G-03 / P-008 — certified UTC/fixed decider, eq/never and selftest skeleton

- **When:** 2026-12-19 13:13 IST; P-008 commit `2e713f0`, merged at `802774d`. G-03 was
  reached 1 h 43 late against the 11:30 target, inside the two-hour slip window.
- **G-03 eq equal:** `chronotary eq "0 0 1-7 * 1" "0 0 1-7 * MON"` prints `EQUAL`, exit 0;
  evidence exact (period proof; tzdata 2026f).
- **G-03 eq not equal:** `chronotary eq "0 9 * * 1-5" "0 9 * * 1-6" --format json` gives
  `result:false`, exit 1, with the certified witness `2026-12-19T09:00:00Z` (left_fires
  false, right_fires true, `certified_from:"ir"`).
- **G-03 selftest:** at the gate it ended `selftest: OK (118 checks)`, exit 0;
  `cases: 106/106 ok`, `differential: 12/12 agree`. After P-016S/P-017 the skeleton
  handles the IANA `tz` fixture rows and reports `cases: 117/117 ok` and
  `selftest: OK (129 checks)`. The full selftest is P-032.
- **Tests:** the workspace is green with 397 core, 27 CLI unit, 36 CLI integration,
  22 + 5 oracle, 2 + 5 engine and 4 xtask tests; 47 core decide tests, 16 CLI decide tests
  and 8 `decide.toml` rows. `cargo clippy --workspace --all-targets --locked -- -D
  warnings`, `cargo fmt --all --check` and the doc gate are green.
- **Scope:** fixed offsets only; zoned decisions and EC-DEC-005/016 zone variants are
  P-019. P-018 next/count and the P-016T `engine::ask`/CLI remainder are not in this slice.
  The CLI's `eq`/`never`/`selftest` are the P-008 vertical slice; a JSON object key-set
  check is used because `serde_json`'s default map orders keys.
## P-016S - MOD-04 zone hook and @every (P-016 remainder)

- **Commits:** `3cff12c` (k8s `@every` and TZ zone lookup), `685485f` (gha timezone
  hook), the docs commit that adds this section.
- **CK-04-2 (G-04):** `cargo run --locked -p chronotary-cli -- parse --dialect k8s 'TZ=0'`
  prints `error[E033]: TZ=/CRON_TZ= prefix needs a space` and exits 2. GREEN.
- **E100 lookups:** `parse --dialect k8s 'TZ=0 * * * * *'` prints
  `error[E100]: unknown zone 0` and exits 4; `parse --dialect k8s '@every 1h30m'` prints
  `ir: {"period_seconds":5400,"trigger":"anchored"}` and exits 0; `@every 1d` prints
  E006 with the hint `Go durations have no \`d\` unit; use \`24h\`` and exits 2;
  `parse --dialect gha --tz America/New_York '30 2 * * *'` is accepted.
- **Deferred per A-52 R-2 (not reported green):** CK-04-1 (`eq` is absent, exit 64),
  CK-04-3 (no `oracle_differential_parse` test in this tree yet) and CK-08-1/2/3
  (`next` is absent, exit 64). The CK-08 behaviour is asserted at core level by
  T-04-012/013 (GHA gap at the transition, fold runtime-dependent), T-08-030 and T-08-053.
- **Local:** `cargo test -p chronotary-core --locked` - 352 passed, 0 failed;
  `cargo test --workspace --locked` is green; `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `cargo fmt --all --check`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` and
  `cargo xtask smells` are green.
- **Fixtures:** `fixtures/edge/parse.toml` has 106 rows (18 EC-GHA, 41 EC-K8S); the
  optional `tz` field passes `--tz` to the CLI. `missing_tests.py 04` reports 62 of 66
  (T-04-052/061/067/068 remain deferred); `missing_tests.py 08` reports 43 of 59
  (unchanged; this remainder adds no T-08 test).
- **Cross-parse:** T-11-034..038 pass; `@every` rows are non-calendar so T-11-035 takes
  `OracleRejected`, and the K8s `CRON_TZ=` rows stay unmodelled for the text oracle
  (T-11-037). No oracle file was edited.
- **UTC0 ruling:** EC-K8S-042/MOD-04.3 require E100 for `TZ=0` and `CRON_TZ=UTC0`;
  `tz::lookup("UTC0")` alone classifies that shape as a POSIX TZ string (E101), so the
  K8s prefix path maps every non-`Local` lookup failure to E100 and keeps the suggestion
  hint. `TZ=Local` stays E101 and missing-space prefixes stay E033. Recorded in
  `docs/DECISIONS.md` and `NOTES-FOR-HUMAN.md`.
## P-017 — DST truth table (lane 11)

- **When:** 2026-12-19 07:56 UTC.
- **Fixtures:** `fixtures/dst/VERSION` = `2026f`; `fixtures/dst/truth_table.jsonl`
  has 163 rows (81 gap, 79 fold, 3 no-offset-change) transcribed from R-05 2.6.2 for
  the 14 zones with 2024-2030 transitions; the four R-05 control zones are asserted
  empty. `fixtures/dst/policy_cells.toml` has the six shipped `[[row]]` cells and
  45 `[[case]]` resolutions covering `utc`, `cronie.sys`, `cronie.tz`, `k8s`,
  `gha-tz` and `quartz`; `fixtures/dst/gen.md` records the provenance.
- **Tests:** `cargo test -p chronotary-core --test it --locked` → 4 passed, 0 failed
  (`dst_truth::t_08_051_truth_table_matches_core_transitions`,
  `dst_truth::t_17_020_core_transition_cache_matches_the_dst_truth_table`,
  `policy_cells::policy_rows_match_the_cell_truth_table`,
  `policy_cells::policy_cases_resolve_to_the_tabulated_value`).
  `cargo test -p chronotary-core tz --locked` → 126 passed, 0 failed; the new
  `cronie_gap_threshold_is_179_minutes_inclusive` and
  `cronie_fold_threshold_starts_at_182_minutes` pin the A-52 Q-09 boundaries.
- **Workspace:** `cargo test --workspace --locked` green (core lib 352 + it 4,
  oracle 22 + 5, engine 2 + 5, CLI 20 + 20, xtask 4);
  `cargo clippy --workspace --all-targets --locked -- -D warnings` exit 0;
  `cargo fmt --all --check` exit 0;
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` exit 0.
- **P-017 ids:** T-08-051 and T-17-020 are present. `missing_tests.py 08` now reports
  44 of 59; T-08-052 (generated `docs/DST_POLICY.md`) still waits for `xtask docs-check`
  (P-034) and the remaining 14 rows are the P-018/P-019/P-020 tests.
- **Smells:** `cargo run --locked -p xtask -- smells` exits 0; the three new R-5 test
  files `crates/chronotary-core/tests/it/{main.rs,dst_truth.rs,policy_cells.rs}` are
  listed as unlisted by the MOD-00 §4 tool and are recorded in `docs/ARCHITECTURE.md`.
- **Findings recorded:** see `NOTES-FOR-HUMAN.md` P-017 (jiff-tzdb 2026f is
  rearguard-form, so the cronie isdst guard at Africa/Casablanca 2026-09-20T01:00Z
  sees a flip; and the `cronie.sys` `fold_large` cell has no reachable tzdata row
  after the isdst guard, so it is pinned by `effective_fold` unit boundaries).

## P-019R — release workflow, deploy gates and fixture-flip check

- **Workflows:** `.github/workflows/release.yml` is a reusable `workflow_call` workflow
  (workflow-level `permissions: contents: read`) with four build legs: windows-msvc
  (static CRT zip), linux-musl (`musl-tools` and a `cargo tree -i cc` guard), macOS
  aarch64 native and macOS x86_64 cross (A-45). The `publish` job downloads `site` and
  `notes`, makes `site-<tag>.tar.gz`, writes `SHA256SUMS`, attests `dist/*` with
  `actions/attest-build-provenance` (pinned `v4.2.2`) and creates the GitHub release.
  `.github/workflows/ci.yml` gains the `xtask` job (`check-deps`, `check-workflows`,
  `check-fixture-flips`, `fetch-depth: 0`) and the tag-only `release` job (needs test,
  lint, xtask, selftest, site), and the `pages` gate now includes xtask, selftest and
  release (release may be skipped).
- **Checks:** `cargo run --locked -p xtask -- check-workflows` → `xtask check-workflows: OK`.
  `cargo run --locked -p xtask -- check-fixture-flips` → `xtask check-fixture-flips: OK`.
  A dangling base commit whose `EC-DEC-007` `expect` differed (built with a temporary
  index under ignored `out/`) made `check-fixture-flips --base <commit>` print one problem
  naming `EC-DEC-007`, both `expect` tables and `without revised = "<reason>"`, and exit 1.
- **Tests:** `cargo test -p xtask --locked` — 13 passed, 0 failed; includes T-20-018
  (unpinned action), T-20-019 (pages needs gate and version tags), T-20-020 (`sha256sum -c`
  before `tar -x`) and T-20-021 (publish attestation step with the three write permissions)
  plus five DM-6 fixture-flip unit tests.
- **Workspace:** `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `cargo fmt --all --check` and
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` are green.
  Both workflow files parse with PyYAML (`ci.yml` jobs: test, lint, xtask, selftest, site,
  release, pages; `release.yml` jobs: build, publish); `actionlint` is not installed here.
- **Deferred, not green:** no tag or release was created (the prompt forbids it). The
  end-to-end release run needs the release asset build and the `site`/`notes` artifacts
  from P-033/P-042, `cargo xtask release-notes` from P-041, and `selftest --checks 2000`
  from P-032/P-033; the `site` job is still the G-01 placeholder until P-009/P-042.
  The mac x86_64 cross leg's self-test needs Rosetta on `macos-latest`; it is unverified
  until the ST-1 dry-run tag. The CycloneDX SBOM is OVERDRIVE OD-09 (P-078) and is absent
  per A-51, not implemented here.

## P-009 — wasm slice and hashed site (INN-07)

- **Build:** `cargo xtask wasm --site out/site` is green; the last line is
  `xtask wasm: OK (asset_dir b/41006d6594909c0e, wasm 3630a08b...c6f771b, commit 63ad388...)`.
  `cargo xtask web-check out/site` prints `xtask web-check: OK`.
- **Wasm content:** `version()` and `decide(req)` for `eq`/`never` over the P-008
  `decide_eq`/`decide_never` and `OracleCertifier`; shared core JSON structs keep
  CLI/wasm byte parity. No `engine::ask`, explain, occurrences, lint, translate or full
  playground in this slice.
- **T-19-007:** `cargo test -p chronotary-cli --test it wasm_parity --locked` — 2 passed
  (eq parity and never parity); the CLI has the A-43 dev-dependency on the wasm crate.
- **Deploy-smoke rows 1-4 (local):** served `build.json` commit == HEAD; served
  `build.json` == artifact byte-for-byte; wasm `Content-Type: application/wasm`; served
  wasm SHA-256 == `build.json.wasm_sha256`; every listed asset matches `build.json`.
  Site 957,206 bytes; wasm 943,400 bytes. U-D8 (no banned sinks in the wasm-bindgen glue)
  and U-D7 (Chrome 159 headless `data-ready="1"`, footer from `build.json`) pass.
- **Open:** U-D6 (Chrome on `ubuntu-latest`) is not locally verifiable and waits for the
  first CI deploy-smoke. No real Pages deployment was run from the lane; the site job is
  now the real wasm/site job, while `verify.html`/`facts`/full deploy-smoke remain P-042
  and the full playground remains P-040.
- **Workspace:** `cargo test --workspace --locked` is green with 419 core, 4 core
  integration, 27 CLI unit, 38 CLI integration, 8 wasm, 14 xtask, 22+5 oracle and 2+5
  engine tests; the selftest is 117/117 cases, 129 checks; clippy, fmt and doc gates are
  green; `xtask check-deps`, `check-workflows` and `check-fixture-flips` are OK.

## P-031 — scanner, SARIF and cross-parse

- **Scope:** MOD-15 S1-S6 scanner in `chronotary-scan`: bounded walk, GHA/K8s/crontab
  extractors, SC012 templated-YAML handling, `concurrencyPolicy` extraction, SARIF
  2.1.0/JSON/text reports and the INN-02 cross-parse with exit-7 precedence. The trap-repo
  count still waits for P-030; the CLI scan command is P-032.
- **Tests:** `cargo test -p chronotary-scan --locked` — 42 unit + 24 integration tests
  pass; the workspace is green (419 core, 4 core integration, 42 scan unit + 24 scan
  integration, 8 wasm, 14 xtask, 27 CLI unit + 38 CLI integration, 22+5 oracle, 2+5
  engine). Merged at `5250839`.
- **Provenance:** the work was salvaged from lane 13 after two agent failures; the
  trap-repo fixtures and the SARIF schema are committed under `examples/` and
  `fixtures/schema/`. Its own docs/PLAN-STATUS checkpoint refresh is the follow-up commit.
## P-031 - scanner and reporters (lane 13)

- **Commits:** `c11bfb9` (walk), `2fa7d47` (GHA), `d5e15da` (K8s), `c9554b4` (crontab),
  `5c8cc5b` (text/JSON), `41f7ee0` (SARIF and pipeline), `88f6345` (tests, examples and
  SARIF schema), `e44051e` (engine-backed Recheck double and JSON/path tests),
  `199c281` (unknown `CRON_TZ` scoping), `cc5df94` (SC012 position, 4096-document cap
  and `concurrencyPolicy` tests).
- **Local:** `cargo test -p chronotary-scan --locked` green: 46 unit + 27 integration
  tests; `cargo test --workspace --locked` green (exit 0); `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `cargo fmt --all --check`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` and
  `cargo xtask check-deps` green. `missing_tests.py 15` reports
  `50 of 50 committed tests found, 0 optional`. `cargo xtask smells` exits 0 (warn-only).
- **INN-02 in the scanner:** the test `Recheck` double calls
  `chronotary_engine::cross_parse` for every parsed expression (19 in the trap repo, 7
  in the clean control); the TZ-prefixed Kubernetes expression takes the
  `OracleRejected`/W010 path, and an injected mismatch wins with exit 7 over findings
  already collected. `chronotary-engine`/`chronotary-oracle` are dev-dependencies of
  the scan crate only, matching the MOD-00 section 4 table; `xtask check-deps` was
  extended to allow those two dev edges.
- **CK-15-1:** the exact trap-repo finding total is **deferred** because P-030 (core lint)
  is not merged. The scanner-scope trap result is green: 19 schedules, 3 SC findings
  (SC004 x2, SC010), 0 warnings/notes. The clean control is fully green: 8 files,
  7 schedules, 0 errors, 0 warnings, exactly 1 SC012 note on
  `charts/app/templates/cronjob.yaml`.
- **CK-15-2:** the CLI command itself belongs to P-032 (the `scan` subcommand is not in
  this lane). The SARIF of the trap repo is validated directly in
  `crates/chronotary-scan` by T-15-030 (structure) and T-15-049 (official 2.1.0 schema);
  both pass.
- **Trap count:** P0 total 16 and P1 total 22 (P0+P1 shipped, CP029 present) are intentionally not asserted until the
  lint registry exists; the fixture data and the engine-backed Recheck double are in
  place for P-032.
- **Smells:** `cargo xtask smells` exits 0; the scan crate adds files over the 400-line
  warn-only threshold and two R-5 test files listed above. `Recheck`'s production
  implementation arrives with the CLI in P-032; the tests provide its doubles.

## P-018 — occurrence engine, CLI next/prev/list/count and oracle next

- **Commits:** `126dede` (S1 timeset), `e92cc2a` (S2 UTC/fixed), `1430adc` (S3 zoned),
  `d329e1d` (S4 horizon), `305ff52` (S5 count/anchored), `78581b7` (`@every`),
  `bb16f52` (T-05-100), `592bbea` (CLI next/prev/list/count).
- **CK-09-1:** `chronotary next "0 0 29 2 *" --now 2096-03-01T00:00:00Z` prints
  `2104-02-29T00:00:00Z`, exit 0. GREEN.
- **CK-09-2:**
  `chronotary next --dialect quartz "0 30 2 ? 3 1#2" --tz America/New_York --now 2026-12-18T18:00:00Z`
  prints `never fires again` and
  `evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)`, exit 3.
  GREEN.
- **CK-09-3:** cronie wildcard `30 * * * *` after 2026-11-01T04:00:00Z with count 4
  prints 04:30Z, 05:30Z, 06:30Z, 07:30Z; fixed `30 0-23 * * *` prints 04:30Z, 05:30Z,
  07:30Z, 08:30Z. Both exit 0. GREEN.
- **CK-05-1:** `chronotary next --dialect quartz "0 0 0 ? * 6#3" --now 2026-12-01T00:00:00Z`
  prints `2026-12-18T00:00:00Z`, exit 0. GREEN.
- **CK-08-1/2/3:** CK-08-1 and CK-08-2 match the CK-09-3 rows. CK-08-3
  `next "30 1 * * *" --dialect gha --tz America/New_York --now 2027-11-06T12:00:00Z`
  prints `2027-11-07T05:30:00Z ... runtime-dependent here: gha-tz does not document
  this DST cell`, exit 0; `--strict` exits 8 with E205.
- **N15/N16:** `count "* * * * * ?" --dialect quartz` over
  2026-01-01T00:00:00Z..2126-01-01T00:00:00Z prints `3155673600` UTC and
  `3155313600` with `--tz America/New_York`, both exit 0.
- **Tests:** `cargo test -p chronotary-core --locked` is green: 362 unit tests and 48
  integration tests. `cargo test -p chronotary-cli --locked` is green: 20 unit tests and
  43 integration tests. `cargo test --workspace --locked` is green (core 362 + 48, CLI
  20 + 43, oracle 22 + 5, engine 2 + 5, xtask 4, scan 0).
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `cargo fmt --all --check` and `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked` are green.
- **missing_tests.py:** MOD-09 `39 of 39 committed tests found`; MOD-05 `68 of 71
  committed tests found` (remaining T-05-091 differential and T-05-110/111 W011
  engine-bug rows).
- **Deferred / blockers:** the T-11-032 core-vs-oracle differential is implemented in
  `crates/chronotary-core/tests/it`. W012/catchup starts (P-041b), the `--policy` CLI
  what-if (P1 S6) and ST-3 `Once` are not implemented.
- **Smells:** `cargo xtask smells` reports `occur/mod.rs` (619), `occur/count.rs` (419)
  and `occur/timeset.rs` (454) over 400 lines; the new test files are listed in
  `docs/ARCHITECTURE.md`.

## P-030 — P0 lint rules, silence matrix and CP009 help (lane 22)

- **Commits:** `cd96e8e` (P0 lints, silence matrix and RuleSpec registry) and
  `30604c6` (clippy-clean P0 checks).
- **Scope:** all 15 P0 rules are registered in id order: CP001..CP012, CP016, CP021
  and CP028. CP003/CP004/CP011/CP012 (the four P-021 names) are fully implemented
  here, so P-021 only adds explain/why and calls the existing `lint`. CP014/CP015
  (ST-4) and CP019 (ST-7) are absent from `RULES`; the P1/P2 rules are also absent.
- **CK-14-1:** `chronotary lint '0 0 1-31 * 1'` — the `lint` CLI subcommand belongs
  to P-032. The command exits 64 with `unrecognized subcommand 'lint'` on this tree;
  the core T-14-003/040 tests prove CP003 fires on the same input. Deferred per R-2.
- **CK-14-2:** `chronotary lint --dialect gha "0,10,12 9 15 * *"` — same CLI deferral
  (exit 64). The core T-14-047 test proves CP007 reports the pair
  `2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z`; the plan's shorthand writes
  `09:10Z -> 09:12Z`.
- **CK-14-3:** `cargo test -p chronotary-core --locked lint::silence_matrix` — GREEN:
  `lint::silence_matrix ... ok`.
- **Tests:** `cargo test --workspace --locked` green: core 459 unit + 75 integration,
  CLI 27 + 68, engine 4 + 7, oracle 22 + 5, scan 46 + 27, wasm 8, xtask 34. The new
  core tests include T-14-001..012, 016, 021, 030, 031, 033, 034, 037, 039, 040, 042,
  043, 044, 047, 048 and 049. `cargo clippy --workspace --all-targets --locked -- -D
  warnings`, `cargo fmt --all --check`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `cargo xtask check-deps`, `check-workflows`,
  `check-fixture-flips`, `smells` and `docs-check --verify` are GREEN.
- **Fixtures:** `fixtures/edge/lint.toml` adds the EC-LINT P0 firing/silence rows and
  the EC-LINT-031/033/034/036/037/040/041/042/043 edge rows. No existing fixture
  `expect` was edited. EC-LINT-036/037 use `hand` because the manifest has no cronie
  oracle. `fixtures/edge/lint.toml` raises the computed evidence profile to
  hand=188, spec=21, and the README/CHANGELOG markers were refreshed.
- **Deliberate deviation:** gha `*/5 * * * *` (the CP007 silence fixture) also fires
  CP008 because its minute set contains 0; the companion is recorded in the fixture
  row. CP028's help keeps the pre-P-020 fallback "Check the date inside the job."
  until `translate` is merged. CP009's help carries the UX-11 Kubernetes 1.25+/1.27
  text; its first sentence omits the CronJob name because `SourceMeta` has no name.
- **missing_tests.py 14:** `27 of 45 committed tests found, 2 optional`. Remaining:
  P1/ST rules T-14-013..027 (CP013/CP014/CP017/CP018/CP020/CP022..027), the
  EC-INC T-14-032 suite, P1 CP013 T-14-035/045/046, CP027/CP026 T-14-036/038 and the
  CLI `--disable` T-14-041; they belong to P-032/P-033/P-041b.
- **Smells:** `cargo xtask smells` exits 0. The new R-5 file
  `crates/chronotary-core/tests/it/lint.rs` and `lint/rules/mod.rs` are listed in
  `docs/ARCHITECTURE.md`.
- **Not touched:** wasm, scanner, `xtask/src/docs_check.rs`, `check-history`,
  `docs/SOUNDNESS.md`, Q-2 fixture files and any fixture `expect`.

## P-040 — full wasm boundary and the offline playground (merged)

- **Commits:** `32f3004` (`feat(wasm): JSON-in/JSON-out exports over core`),
  `be0d153` (`feat(web): offline playground for exact cron decisions`) and
  `0fe7156` (`ci: check the wasm graph for getrandom`), followed by this docs commit.
- **Build (code commit `0fe7156`):** `cargo run --locked -p xtask -- wasm --site
  out/site` is green and ends with
  `xtask wasm: OK (asset_dir b/604dfb2b903577e3, wasm 0fcb5026...a73455b, commit 0fe7156...)`.
  `cargo run --locked -p xtask -- web-check out/site` is green. The wasm is
  **1,321,486 bytes** (under the 2 MB budget) and the whole site is 1,379,065 bytes.
  The wasm embeds the short build commit, so the CI build at the merge commit will
  have a new asset dir and wasm hash with the same size; no deploy was performed.
- **CK-19-1 (local, GREEN):** a local `python -m http.server -d out/site 8000` plus
  headless Chrome (CDP) loaded the page with `data-ready="1"`. The form eq
  `*/15 * * * *` against `0,15,30,45 * * * *` returned `EQUAL` with
  `evidence: exact (period proof; tzdata 2026f; from 2026-12-19T15:39:51.911Z)` and
  the CLI line `chronotary eq "*/15 * * * *" "0,15,30,45 * * * *" --left-dialect
  vixie --left-runtime cronie --right-dialect vixie --right-runtime cronie --now
  2026-12-19T15:39:51.911Z` (the page's live clock, as expected for a Go click).
- **M-19-6 (local, GREEN):** on an empty hash the page ran example 1 by itself and
  rendered `TRANSLATED`, `proof: exact (period proof; tzdata 2026f; from
  2026-12-18T18:00Z)` and `vixie: 0 9 */31,2-7 * 1` with the demo clock.
- **Six example links (local, GREEN; each uses `now_ms = 1797616800000`):**
  1. First Monday in cron: `TRANSLATED`; `vixie: 0 9 */31,2-7 * 1`; exact proof.
  2. First Monday in Kubernetes: `REFUSED`; witness `2026-12-21T09:00:00Z`;
     `no single Kubernetes cron line can say this`; dates `2027-01-04`,
     `2027-02-04` and `2026-12-21`.
  3. Same text, two runtimes: `NOT EQUAL`; witness `2026-12-19T00:00:00Z`; only the
     second runs (Kubernetes), certified by chronotary-oracle.
  4. New York, November: `NOT EQUAL`; witness `2027-11-07T06:00:00Z` (`01:00 EST`);
     only the first runs, certified by chronotary-oracle.
  5. MON-FRI/2: `EXPLANATION`; left `E045` with `hint: 2-6/2`; right
     `at 09:00 on Monday, Wednesday and Friday in UTC`; next firings
     `2026-12-21T09:00:00Z` through `2026-12-30T09:00:00Z`.
  6. The either-day trap: `FINDINGS`; `CP028 either-day-trap`; `runs on 124 days in
     2027, not 12`.
- **Share hash:** a shared `#s=` hash filled the form without running (`#verdict`
  empty); pressing Go then returned `NOT EQUAL` with the live-clock witness
  `2026-12-23T00:00:00Z` for example 3. A hash-only load never auto-runs; only the
  empty-hash built-in example 1 does.
- **M-19-7 (local, GREEN):** `?debug=throw` makes the wrapper throw before the
  export call. The page showed the exact text `internal error (E901); reload the
  page`, disabled Go, showed the Reload button, kept the inputs and saved them in
  sessionStorage. After reload the form was restored, the verdict and evidence were
  empty, sessionStorage was cleared and Go was enabled again; nothing ran on its own.
- **Tests:** `cargo test --workspace --locked` is green: core 542 unit + 75
  integration, CLI 28 unit + 112 integration, engine 4 + 10, oracle 22 + 5, scan 46
  + 27, wasm 17, xtask 36 (924 total). The new wasm tests are T-19-003/004/006/
  010/011/012/013 plus the question, translate and lint shapes; the CLI parity file
  has 10 byte-for-byte tests. `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `cargo run --locked -p xtask -- check-deps`,
  `docs-check --verify`, `check-workflows`, `check-fixture-flips` and the warn-only
  `smells` are green. `smells` reports `crates/chronotary-wasm/src/lib.rs` (609) and
  `xtask/src/web_check.rs` (479) over the warn-only 400-line threshold; no new .rs
  file was added.
- **Deferred / not run:** CK-19-2 (Pages deploy) and deploy-smoke are not run from
  this lane; the `deploy-smoke` job and the live Pages check remain P-042 and the
  human deployment. The CLI `lint` command is P-032, so wasm lint byte parity with
  the CLI is deferred; the wasm lint document follows the MOD-00 section 8.2 schema
  and is tested natively for CP028. The ST-5 heatmap and 30-day timeline are not
  built. No tag, release, push or merge was performed.

## P-032 — CLI lint, scan, full selftest and demo (merged)

- **Base:** lane 24 at `4c858d3` (main with P-021 merged; P-032 work only, no push).
- **CK-14-1:** `cargo run --locked -p chronotary-cli -- lint "0 0 1-31 * 1"` prints a
  `warning  CP003  day-of-month 1-31 makes this every day: ...` finding with its help
  and `1 findings (0 errors, 1 warnings, 0 notes)`; exit 1. GREEN.
- **CK-14-2:** `cargo run --locked -p chronotary-cli -- lint --dialect gha
  "0,10,12 9 15 * *" --now 2026-12-18T18:00:00Z` prints
  `error  CP007  runs 2 minutes apart at 2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z; ...`
  and the CP008 companion; exit 1. GREEN (the plan's shorthand omits the seconds, as
  P-030 recorded).
- **CK-15-1:** `cargo run --locked -p chronotary-cli -- scan examples/trap-repo --now
  2026-12-18T18:00:00Z` prints the P0 findings and
  `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f`;
  exit 1. GREEN. The clean control is `8 files, 7 schedules, 1 findings (0 errors, 0
  warnings, 1 notes); tzdata 2026f`, exit 0 (one SC012 note).
- **CK-15-2:** `scan examples/clean-repo --format sarif --output clean.sarif` writes
  one SARIF 2.1.0 run atomically and leaves no `.chronotary-tmp`; the structural test
  validates the rule list (CP028 and SC012 present) and `--output` failure into an
  existing directory is E303/exit 74 with no temp file left. GREEN.
- **CK-16-2 / selftest:** `cargo run --release --locked -p chronotary-cli -- selftest`
  prints `cases: 60/60 ok`, `differential: 20000/20000 agree (seed 0xC0FFEE2026)`,
  `witnesses: 200/200 certified` and `selftest: OK (20260 checks)`; exit 0 (0.81 s
  measured on the release binary after the batched differential; budget < 10 s).
  `selftest --checks 5` prints `differential:
  5/5 agree` and `selftest: OK (265 checks)`. The plan's 20,280/285 totals include
  the P-041 audit group (20 pairs), absent on this base per MOD-16 18.3. `--hostile`
  (P-033) is absent and is a usage error.
- **CK-16-3 / demo:** `cargo run --locked -p chronotary-cli -- demo` prints the six
  real beats: CP028 124 days, quartz first-Monday translation `0 9 */31,2-7 * 1` and
  the K8s refusal with `2026-12-21T09:00:00Z`, the cronie New York `NOT EQUAL` plus
  its certified witness and the `why` trace at `2027-11-07T06:30:00Z`, the
  vixie-vs-k8s `2026-12-19T00:00:00Z`, the refused vixie-to-k8s translate with the
  same witness, and the trap-repo scan summary (when run from the repository root);
  exit 0. From a temporary directory beat 5 prints the P-032D skip note and the tour
  still exits 0. GREEN for the P-032 beats; the embedded trap repository and
  T-16-014 are P-032D.
- **Local checks:** `cargo test --workspace --locked` GREEN (CLI 28 unit + 128
  integration, core 542 + 75, scan 46 + 27, engine 4 + 10, oracle 22 + 5, wasm 8,
  xtask 34); `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked`, `cargo xtask check-deps`, `docs-check --verify`,
  `check-workflows`, `check-fixture-flips` and `smells` are GREEN.
- **Deviations recorded:** scanner lint wiring and core metadata switch were needed
  for the trap totals (P-031 had deferred the lint pass); scan gains a direct `jiff`
  dependency for `LintCtx::for_schedule`; selftest groups lack the P-041 audit and
  P-033 hostile rows; demo beat 2's real witness is `2027-03-14T07:00:00Z` per the
  shipped `cronie.sys` row, not the plan's `2027-11-07T06:30:00Z` (the `why` beat
  still prints the latter). See `docs/DECISIONS.md` P-032.

## P-041b — P1 lint rules, engine bugs and W011/W012 (merged)

- **Commits:** `41a70e4` (core P1 rules, cronie `~`, engine-bug helpers and the CP027
  companion fixture change), `54a49a3` (W011/W012 wiring in engine/CLI and
  EC-DEC-051), `86f48e6` (scanner metadata conversion). The later docs commit records
  this gate note; no push or merge was performed.
- **Scope:** the ten P1 lints CP013, CP017, CP018, CP020, CP022, CP023, CP024, CP026,
  CP027 and CP029 are registered in id order (25 shipped rules); CP014/CP015 (ST-4),
  CP019 (ST-7) and CP025 (P2) stay absent. CP013 uses `decide_overlap` over the
  earlier `ScheduleRef` peers of one file with the A-42 fewer-than-24-starts rule and
  the first-per-schedule report. CP029 fires only for scanned `CronJob`s with an
  absent/`Allow` policy and an exact minimum gap at most 900 s. The vixie parser accepts
  cronie `~` random ranges and marks the calendar nondeterministic. The engine-bug
  module implements `engine_bug`, `weekday_forward_bug`, `catchup_starts`, W011 (E205
  under `--strict`) and W012; EC-DEC-051 is wired through `eq`.
- **CK-14-1:** `chronotary lint '0 0 1-31 * 1'` — still deferred to P-032; on this tree
  the CLI prints `error: unrecognized subcommand 'lint'` and exits 64. The core
  T-14-003/040 tests prove CP003 on the same input.
- **CK-14-2:** `chronotary lint --dialect gha "0,10,12 9 15 * *"` — same deferral
  (`error: unrecognized subcommand 'lint'`, exit 64); core T-14-047 proves the
  `2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z` pair.
- **CK-14-3:** `cargo test -p chronotary-core --locked lint::silence_matrix` — GREEN:
  `test lint::silence_matrix ... ok`; 1 passed, 0 failed.
- **CP013 exact output:** T-14-035 asserts the CP013 message
  `collides with line 1 at 2027-03-28T03:00:00Z. Offset one job if they compete for resources.`
  and the four T-14-013/035/045/046 tests pass. The UTC/London pair's first common
  instant is `2027-03-28T03:00:00Z`.
- **CP029 exact output:** the firing fixture gives
  ``a run longer than 10 minutes starts a second copy; set concurrencyPolicy: Forbid. Set `concurrencyPolicy: Forbid` (or `Replace`) if two runs must not overlap.``
  The CP029 firing row and the `Forbid` silence row are in the silence matrix; the
  core tests also cover `Allow`, `Replace`, a daily job and a bare expression.
- **Tests:** `cargo test --workspace --locked` green: CLI 28 unit + 118 integration,
  core 575 unit + 75 integration, engine 4 + 10, oracle 22 + 5, scan 47 + 27, wasm 8,
  xtask 34. The CLI suite adds `engine_bugs.rs` (14 tests: T-08-062..068,
  T-08-071..074, T-05-110/111, T-10-001/EC-DEC-051). The core suite adds the P1 rule
  unit tests and T-14-013/017/018/020/022/023/024/026/027/029/030/031/035/036/038/
  045/046; MOD-05 now finds T-05-110/111.
- **Fixtures:** `fixtures/edge/lint.toml` adds the P1 EC-LINT F/S rows, the edge rows
  EC-LINT-029/030/032/038/039 and the `CP029-FIRE`/`CP029-SILENCE` rows.
  `fixtures/edge/decide.toml` adds EC-DEC-051. The only existing `expect` changes are
  EC-LINT-004 and EC-LINT-042 gaining CP027 as the plan's §18.4 allowed companion;
  both carry the `revised` reason and are recorded in `docs/EXPECT_CHANGES.md`, and
  `cargo xtask check-fixture-flips` is green. Evidence stays honest: no cronie oracle
  exists in the manifest, so no `foreign:cronie-*` id was added; EC-DEC-051 uses
  `spec`.
- **missing_tests.py:** MOD-14 41 of 45 (remaining T-14-014/015 ST-4, T-14-032
  incident suite, T-14-041 P-032 `--disable`); MOD-08 55 of 59; MOD-05 70 of 71;
  MOD-03 42 of 59.
- **Scanner merge note:** scanner extraction already had the CP029 policy cell; this
  lane adds `command` and a scanner-to-core `SourceMeta` conversion. P-032 still owns
  the per-schedule `lint` call, the CP013 peer loop with `recheck.certifier()`, the
  `collision_limit` skip note and mapping core findings to scanner findings. Column
  and rule metadata stay untouched for that lane.

## P-032D — embedded trap repository and T-16-014 (merged)

- **Base:** lane 28 at `42a9c38` (main with P-032, P-040 and P-041b merged); P-032D
  work only, no push or merge.
- **Embedding and guard:** `demo.rs` embeds the 19 schedule files of TRAP-REPO-SPEC
  section 2 (plus `TRAPS.md` for the 20-file summary) and writes them to
  `chronotary-demo-<pid>` under the system temp folder. `include_str!` is used for
  text files and `include_bytes!` for the CRLF `ops/cron/user.crontab`; a `Drop`
  guard removes the folder on every path. Beat 5 prints
  `$ chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z`, scans the
  embedded copy and prints root-relative finding paths.
- **Demo from a temporary current directory:** `demo` exits 0 and includes
  `certified`, `cannot translate` and the exact summary line
  `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f`.
  The temporary folder is removed after the process exits. Beats 0-1 are the
  first-Monday pair `lint "0 9 1-7 * 1"` and the two quartz
  `translate "0 0 9 ? * MON#1"` commands with their real outputs; the W-2 fallback
  is not triggered because both commands are present. Partial-demo skipping for a
  usage-error beat is unchanged; only a beat exit 7 fails the demo.
- **T-16-014:** `cargo test -p chronotary-cli --test it demo --locked` — 2 passed, 0
  failed. The new test
  `demo::t_16_014_demo_from_a_temp_dir_scans_the_embedded_trap_repo` asserts the
  summary, root-relative paths, absence of a skip note or temp-path leak, and folder
  removal; the repo-root test asserts the real beats and the same summary.
- **Quality gates:** `cargo test --workspace --locked` green (CLI 28 unit + 150
  integration, core 575 + 76, engine 4 + 10, oracle 22 + 5, scan 46 + 27, wasm 17,
  xtask 36); `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked`, `cargo xtask check-deps`, `docs-check --verify`,
  `check-workflows`, `check-fixture-flips` and warn-only `smells` are green. No
  fixture `expect`, plan file, tag, secret or deploy was touched; T-17-037 stays
  P-033 scope.

## P-041 — INN-03 full-cycle audit (merged)

- **Base and scope:** lane 29 at `42a9c38` (main with P-041b merged); no push, merge or
  tag. The oracle `audit.rs` (`cycle_days`, `time_set`, `relate`), the engine
  composition (`AuditReport`, W008, E903, witness-day check), the CLI `--audit` on
  `eq`/`subset`/`overlap`/`never`/`rare`, `--timing`, the additive JSON `audit` key
  and the selftest audit group. P-041b's W011/W012 code is untouched.
- **T-16-100 exact text (exit 0):**
  `eq "0 9 * * 1-5" "0 9 * * MON-FRI" --audit --now 2026-12-18T18:00:00Z`

  ```text
  EQUAL
  evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
  audited: 146097 days, 0 differences
  ```

- **T-16-101 exact text (exit 1, witness and audit lines):**
  `eq "0 0 1,15 * 5" "0 0 1,15 * *" --audit --now 2026-12-18T18:00:00Z`

  ```text
  NOT EQUAL
  evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
  witness:  2026-12-25 00:00 UTC (2026-12-25T00:00:00Z)  left fires, right does not
            certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
  audited: 146097 days, 19497 differences
  audit: first differing day 2026-12-25
  ```

  The JSON `audit.first_differing_day` is the cycle day `20812`, equal to the
  certified witness's day; `firings_per_400y` is 29,097 / 9,600.

- **T-16-102 exact warning (exit 0, verdict unchanged):**
  `eq "0 9 * * 1-5" "0 9 * * MON-FRI" --tz America/New_York --audit --now 2026-12-18T18:00:00Z`
  prints the same `EQUAL`/`evidence` stdout as a run without `--audit`, and on stderr:

  ```text
  warning[W008]: zoned: not audited
    = hint: the audit covers UTC or one shared fixed offset, without a year field or anchor; the verdict and exit code are unchanged
  ```

  The JSON form keeps stderr empty and carries
  `"audit":{"not_applicable":"zoned"}`.

- **T-16-125 exact text (exit 0):**
  `eq "0 9 */31,2-7 * 1" "0 0 9 ? * MON#1" --right-dialect quartz --audit --now 2026-12-18T18:00:00Z`

  ```text
  EQUAL
  evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
  audited: 146097 days, 0 differences
  ```

  Stderr carries `warning[W010]` for the right-hand Quartz `MON#1` before P2-7; the
  JSON audit reports `firings_per_400y` 4,800 / 4,800.

- **T-16-126 exact output (exit 1):**
  `eq "0 9 1-7 * 1" "0 0 9 ? * MON#1" --right-dialect quartz --now 2026-12-18T18:00:00Z`
  prints `NOT EQUAL`, witness `2026-12-21T09:00:00Z`, `left fires, right does not`,
  and `certified by chronotary-oracle`; stderr carries W010. The JSON witness has
  `left_fires: true`, `right_fires: false`, `certified_from: "ir"`.

- **T-16-108 / timing:** `--timing` prints `elapsed: <n> ms` on stderr only; stdout is
  byte-identical to the same run without the flag in text and JSON, and the JSON
  document contains no elapsed field.

- **Selftest:** `selftest` prints `audit:        20/20 agree (146097 days each)` and
  ends `selftest: OK (20280 checks)`; `selftest --checks 5` prints
  `audit:        20/20 agree (146097 days each)` and
  `selftest: OK (285 checks)`; `--checks 0` gives 280. The JSON form carries
  `"audit":{"pairs":20,"agreed":20}`. The 20-pair list is in `docs/SELFTEST.md`.

- **Tests:** T-11-040/041 in the oracle unit tests; T-16-100..105, T-16-108, T-16-125
  and T-16-126 in `crates/chronotary-cli/tests/it/audit.rs`; the updated totals in
  `decide_cli.rs` and `selftest_cli.rs`. The registered W008/E903 classes are asserted
  directly (`Ok` / `InternalMismatch`); the E903 path is exercised through the
  debug-only `CHRONOTARY_TEST_AUDIT_SHIFT` hook (the release binary has no trigger), as
  T-16-103 specifies for the test constructor. No fixture `expect` value changed.
- **Local checks:** `cargo test --workspace --locked` GREEN: core 575 unit + 76
  integration, CLI 28 unit + 169 integration, engine 4 + 10, oracle 28 + 5, scan 46 +
  27, wasm 17, xtask 36 (1,021 tests; all doc-test crates 0 tests). `cargo fmt --all
  --check` OK; `cargo clippy --workspace --all-targets --locked -- -D warnings` OK;
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` OK;
  `cargo xtask check-deps` OK (`oracle independent: ok`, layers, banned crates, tzdata
  lockstep and forbid unsafe all ok); `cargo xtask check-workflows` OK;
  `cargo xtask check-fixture-flips` OK; `cargo xtask smells` exits 0 (warn-only). The
  smells report lists the two new audit files over the 400-line threshold
  (`crates/chronotary-oracle/src/audit.rs` 481 lines and
  `crates/chronotary-cli/tests/it/audit.rs` 579 lines); all new `.rs` files are in the
  planned tree. `cargo xtask docs-check` refreshed markers: OK (`0 markers in 0 files
  updated`); `cargo xtask docs-check --verify`: OK. The markers are unchanged because no
  fixture row was added or edited.
- **Commits:** `da7efae` (oracle audit), `d805b14` (core JSON + engine audit), `4f3fcd5`
  (CLI `--audit`/`--timing`, selftest group), `0a0ffdd` (CLI audit tests), plus the P-041
  docs commit. No push, merge, rebase, reset or tag; no plan, fixture `expect` or secret
  edit.

## P-042b — composite Action, deep/mutants workflows, config/policies and stdin (merged)

- **Status:** merged into `main` at `68a5740`; the lane work was based on main `42a9c38`.
  No tag or release was created by the lane; the lane test counts below are historical.
- **Tests:** `cargo test --workspace --locked` green: core 577 unit + 76 integration,
  CLI 28 unit + 164 integration, engine 4 + 10, oracle 22 + 5, scan 46 + 27, wasm 17,
  xtask 39 (1015 total). New/extended CLI tests cover T-16-008 (policies JSON),
  T-16-011 (config E301 and `--no-config`), T-16-017 (bad `CHRONOTARY_NOW`), T-16-122
  (4,097-byte E002, newline stripping, empty E001, terminal exit 64), the policies text
  table, the row-id/what-if policy grammar, EC-OCC-013 via `--policy gap=shift`, and
  the what-if text/JSON evidence row marker. Existing P-032/P-041b assertions are
  unchanged.
- **Clippy/format/docs:** `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` are green. `cargo xtask check-deps` prints the five
  layer/banned/unsafe/lockstep checks and `xtask check-deps: OK`; `check-workflows`,
  `check-fixture-flips` and warn-only `smells` are green. `docs-check` and
  `docs-check --verify` are green after the marker refresh.
- **Action shell tests:** `bash scripts/action-test.sh` prints `T-20-023: ok`
  (unsupported runner Linux-ARM64 exits 2 with the `::error::` line), `T-20-008: ok`
  (tampered `SHA256SUMS` fails before extraction), `macOS assets in SHA256SUMS: ok`
  (both mac assets are selected and verified), `T-20-004: ok` (scan exit 2 is a tool
  error and records `code=2`), `T-20-005: ok` (scan exit 1 still runs the summary and
  the final check is red), and `action shell tests: OK`.
- **CK-20-3 / CK-20-4:** not run in this lane. CK-20-3 is the human `v0.9.0` tag/release
  step (P-043) and CK-20-4 needs the `chronotary-trap-demo` repository with visible
  code-scanning alerts. The local `ci.yml` has the `action` shell-test job and the
  `deep` job; `release.yml` still names Windows, Linux and both macOS targets. No tag,
  push, release or Pages deploy was performed.
- **Deep-job pending items:** `small_scope` (P-033) and `audit_minute_sweep` (P-041)
  are recorded as pending in the `deep` job and in `docs/DECISIONS.md`; they are not
  claimed green. The base `selftest` remains 60 cases / 20,000 differential / 200
  witnesses (`20,260` checks), not the P-041 total.
- **Mutants:** `.github/workflows/mutants.yml` has eight shards, no fixed `--timeout`,
  `PROPTEST_CASES=32` and shard artifacts; `.cargo/mutants.toml` scopes the run.
  `cargo test -p xtask --locked mutants_summary` is green (3 tests). No mutation run
  was executed, so no mutation score is recorded or claimed. `oracles.yml` is not added
  (its `cargo xtask oracles` command and Node harness are not on this base).

## P-042 — verify page, facts, deploy-smoke, redeploy and liveness (merged)

- **Base:** lane 31 at `42a9c38` (main with P-041b merged); the worktree is
  `D:\co26\lane31`, target `D:\co26\target-lane31`. No push, merge, rebase, tag,
  release or Pages setting was changed; no fixture `expect`, plan file or secret was
  edited.
- **Site build:** `cargo run --locked -p xtask -- wasm --site out/site` prints
  `xtask wasm: OK (asset_dir b/9219e1db0b9466d3, wasm
  08f39e96fd5e9dc948e8795ce635a2daef85e78be8f95d525a5f9fb7eaa5b519, commit
  42a9c38689d0cf62f05749d0d2aa6b8091227a08)`. This local build uses the base commit;
  the next CI build gets a new asset directory and hash for the same bytes.
- **Facts:** `cargo run --locked -p xtask -- facts --site out/site` prints
  `xtask facts: OK (tests 1011, edge cases 245, 4 oracles, unruled 0; out/site)` and
  writes schema `chronotary/facts/v1` with `meta_test`, `small_scope` and
  `audit_selftest` set to `unavailable` and `mutation` `{score:null,as_of:null}`
  (P-033, INN-04 and P-041 are absent on this base).
- **Web check:** `cargo run --locked -p xtask -- web-check out/site` prints
  `xtask web-check: OK`. The site contains `verify.html`, `verify.js` (no DOM sinks,
  `textContent` only), `facts.json`, `_headers` and the five hashed assets.
- **Commands:** `cargo run --locked -p xtask -- check-workflows` prints
  `xtask check-workflows: OK`. `cargo run --locked -p xtask -- docs-check` updated 14
  markers in README.md; the `docs-check --verify` run is recorded with the final
  verification below.
- **Deploy-smoke positive (local, built site):** with `out/site` served by
  `python -m http.server` and Windows Chrome driven through the local synchronous
  adapter, the WSL command
  `BASE_URL=http://172.30.144.1:8765 HEADLESS_BASE_URL=http://127.0.0.1:8765
  SITE_DIR=/mnt/d/co26/lane31/out/site EXPECTED_COMMIT=42a9c38... RUN_ID=local
  DEPLOY_SMOKE_LOCAL=1 POLL_ATTEMPTS=1 POLL_SECONDS=0 CHROME_BIN=<adapter>
  bash .github/scripts/deploy-smoke.sh` printed the five `sha256sum -c` OK lines and
  `deploy-smoke: OK (commit 42a9c38689d0cf62f05749d0d2aa6b8091227a08,
  http://172.30.144.1:8765)`.
- **Deploy-smoke negative (not canned):** the same run with `EXPECTED_COMMIT=deadbeef`
  failed with `EC-REL-009: served build.json commit '42a9c38...' != deadbeef` (exit
  1); a copy of the site with `verify.html` stripped of `boot.js` failed with
  `EC-REL-014: verify.html hash check did not print match` (exit 1); the same copy
  with `index.html` stripped of `boot.js` failed with
  `deploy-smoke: playground did not initialise (data-ready=1 missing)` (exit 1).
- **Deferred:** live GitHub Pages `deploy-smoke` (needs the next `main` push) and
  `liveness.yml` dispatch against a real release (needs the P-043/P-045 human tag
  steps). `liveness.yml` keeps `selftest --hostile` for the first release; that flag
  is P-033 and is not present on this base. The `ubuntu-latest` Chrome assumption
  (U-D6) is still unverified in CI.
- **Tests:** the xtask suite grew from 36 to 51 tests (the new P-042 unit tests are
  T-19-009, T-20-010..014, T-20-016, T-20-017 and the redeploy checksum test; the
  docs-check collectors gained test/edge-count tests). Final
  `cargo test --workspace --locked` is GREEN: 1011 tests (core 575 unit + 76
  integration, CLI 28 unit + 150 integration, engine 4 + 10, oracle 22 + 5, scan
  46 + 27, wasm 17, xtask 51), 0 failed. `cargo fmt --all --check`, `cargo clippy
  --workspace --all-targets --locked -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `cargo xtask
  check-deps`, `cargo xtask docs-check --verify`, `cargo xtask check-workflows`,
  `cargo xtask check-fixture-flips` and the warn-only `cargo xtask smells` are GREEN.
  `smells` keeps the existing unlisted-.rs and over-400-line warnings; no new `.rs`
  file outside the planned `xtask/src/facts.rs` was added.
- **Final rebuild at `7a09945`:** `cargo run --locked -p xtask -- wasm --site
  out/site` prints `asset_dir b/4c8b563cba93ee74`, wasm
  `34cdc6f54fe8b234a9bdaa75385a416a6ddfbdb731bc631c4255ae758050b0aa`, commit
  `7a09945fc8db076cfb2698e17f821f0a080b7819`; `facts --site out/site` prints
  `tests 1011, edge cases 245, 4 oracles, unruled 0`; `web-check out/site` prints
  `OK`. The local positive deploy-smoke at that commit prints `deploy-smoke: OK
  (commit 7a09945..., http://172.30.144.1:8765)`; the negative runs still fail with
  `EC-REL-009` for `EXPECTED_COMMIT=deadbeef` and `EC-REL-014` for the copy whose
  `verify.html` lacks `boot.js`. This rebuild is after the docs-only commit; the next
  CI build will hash the same bytes under the new commit.

## P-033 (merged): MOD-18 test arsenal

Lane base `42a9c38`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane30`.
This is a lane record, not a merge record.

- **Driver (`crates/chronotary-core/tests/it/edge_driver.rs`):** `cargo test -p chronotary-core --test it edge_driver --locked` gives `7 passed; 0 failed`.
- **Meta-test (`meta_edge_catalogue.rs`):** `cargo test -p chronotary-core --test it meta_edge_catalogue --locked -- --nocapture` prints `fixture rows: 348, doc-linked: 138` and `7 passed; 0 failed`; shipped catalogue: 377 ids (CK-18-2/3 floors met). Appendix: 54 ids; deferred P0 list: 527 ids (in `docs/EDGE_CASES.md`, not counted).
- **Hostile (`crates/chronotary-cli/tests/it/hostile.rs`):** all 80 rows of 01-STRATEGY 6.3 (EC-HOST-101..180) plus EC-HOST-001..010: `91 passed; 0 failed` (80 row tests, 10 R-07 rows, one class-count check). Every row checks exact exit/code and DM-14 printable ASCII.
- **`selftest --hostile`:** `hostile: OK (90 rows)`; class lines `ambiguous 19/19 ok`, `empty 5/5 ok`, `huge 9/9 ok`, `malformed 57/57 ok`. `selftest --checks 5` remains `selftest: OK (265 checks)`.
- **Claims (`readme_claims.rs`):** `5 passed; 0 failed`; C-01..C-47 ledger, markers and anti-overclaim checks green.
- **Determinism (`determinism.rs`):** the 20 commands x 3 environments are byte-identical; `3 passed; 0 failed` (35 s in debug).
- **Full suite:** `cargo test --workspace --locked`: 1142 tests total, all green: core unit 576, core integration 118, oracle 22+5, engine 4+10, scan 46+28, wasm 17, xtask 38, CLI unit 28, CLI integration 250. Wall time 465.5 s in this debug lane on the Windows laptop; the core integration binary (existing oracle/differential groups) dominates at 319.8 s, so the plan's <5 min debug budget is not met in this lane. The clean-checkout and release timings for CK-18-3 remain for the merge manager / `docs/TESTING.md`.
- **Other checks:** `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` clean; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` clean; `xtask check-deps` OK; `xtask check-workflows` OK; `xtask check-fixture-flips` OK; `xtask smells` OK (warn-only: new test files are not in the MOD-00 §4 tree and a few files exceed 400 lines, reported in NOTES-FOR-HUMAN); `docs-check --verify` OK. No existing `expect` was edited.
- **Deferred:** P-032D and P-041 are merged later; still deferred are INN-04 small scope, `docs/TESTING.md` timing write-up, and 527 P0 catalogue ids listed under "Deferred fixture wiring" in `docs/EDGE_CASES.md`. No claim is made for those.

## P-035 — feature-freeze sweep (2026-12-20)

- **Commands:** `cargo run --locked -p xtask -- test-all` exits 0: `fmt` OK, `clippy --workspace --all-targets --locked -- -D warnings` OK, `cargo test --workspace --release --locked` green (core 578+118, CLI 28+284, engine 4+10, oracle 28+5, scan 46+28, wasm 17, xtask 85; 1239 tests), `docs-check --verify` OK. `test-all` runs the four locked checks in MOD-20 section 8 order.
- **Selftest / demo:** release `selftest` prints 60/60 cases, 20,000/20,000 differential, 200/200 witnesses, 20/20 audit pairs, `selftest: OK (20280 checks)`; `selftest --checks 200000` prints `selftest: OK (200280 checks)`; `selftest --hostile` prints 90/90 rows; `demo` exits 0 and scans the embedded trap repo at `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f`.
- **G-08 targeted tests:** `anti_laws` 3/3 (T-18-125..127), `fixture_evidence` 8/8 (T-18-140..144 and triangulation), `t_11_034_bridge_and_text_agree_on_generated_schedules` 1/1, `meta_edge_catalogue` 7/7, `readme_claims` 5/5. `check-fixture-flips`, `check-deps`, `check-history`, `check-workflows` all OK.
- **Smell sweep:** `cargo xtask smells` exits 0 (warn-only); it reports 69 files over 400 lines and the unlisted test/helper files (P-033/P-041/P-042 additions and older engine/oracle test mains). No unlisted production file was added in P-035; the only new file is `xtask/src/test_all.rs`.
- **Hostile-judge probes:** both never-firing schedules `0 0 30 2 *` / `0 0 31 2 *` compare EQUAL with exact evidence; `0 0 29 2 *` audits EQUAL over 146097 days; a zoned audit prints W008 and keeps the verdict; AWS/systemd dialect refusal is E034/exit 2; `translate --to systemd` is E203/exit 8; `never 0 0 30 2 *` exits 3; `rare 0 0 29 2 *` prints 97 per 400 years and the next 2028-02-29. No false claim was observed.
- **G-08 status:** all executable checks above are green, but G-08 is not declared fully green: the mutation score is not yet recorded (the 8-shard workflow is still affected by runner shutdowns; no score or threshold is claimed), and the deferred P0 fixture wiring remains (P-033 records 527; the current deferred table lists 522). Those are evidence gaps, not hidden passes.
- **CI update:** the `selftest` job now runs `selftest --hostile` and `demo`; the `deep` job names `bridge_vs_text` in the release suite and the remaining `small_scope` / `audit_minute_sweep` echoes accurately.

## P-045a — README playground screenshot (lane 34)

- **Base:** lane 34 at `058edef`; target `D:\co26\target-lane34`. Only `docs/assets/playground.png` and this note were added; `README.md` was not edited.
- **Site build:** `cargo run --locked -p xtask -- wasm --site out/site` (with `CARGO_TARGET_DIR=D:\co26\target-lane34`) printed `xtask wasm: OK (asset_dir b/d4624b96f7c86593, wasm 9931c4414ffa22def00810dd1c3befd06fe7ca9edb9e0e3fc1ec60f9f5b2d66d, commit 058edef89d010caaa2d1f00edf290b5580882b2f)`.
- **Serve:** `python -m http.server 8765 --bind 127.0.0.1 --directory out/site`; local URL `http://127.0.0.1:8765/`.
- **Capture:** the empty hash auto-ran example 1 with the demo clock; a headless `--dump-dom` check showed `data-ready="1"`, `TRANSLATED`, `proof: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)` and `vixie: 0 9 */31,2-7 * 1`. The screenshot was then taken with
  `"C:\Program Files\Google\Chrome\Application\chrome.exe" --headless=new --no-sandbox --disable-gpu --hide-scrollbars --user-data-dir=D:\co26\lane34\out\chrome-profile-shot2 --window-size=1440,1000 --force-device-scale-factor=1 --virtual-time-budget=20000 --screenshot=D:/co26/lane34/docs/assets/playground.png http://127.0.0.1:8765/`.
- **Result:** `docs/assets/playground.png` is 1440x1000, 27,481 bytes, SHA-256 `44492227988753bcf67c86afefbd56a122a83e21a7f18c39f4babfefacd34e0c`; it shows the first-Monday `TRANSLATED` verdict, the exact proof, `vixie: 0 9 */31,2-7 * 1` and the note, not a loading page. `out/` stays ignored and uncommitted.

## P-045a — README/docs audit (lane 35)

- **Base:** lane 35 at `058edef`; target `D:\co26\target-lane35`. Docs-only in this lane: `README.md`, `docs/PLAN-STATUS.md`, `docs/GATES.md`, `CHANGELOG.md` and `AGENTS.md`. No code, plan, screenshot, readme-check or other-lane file was edited.
- **README audit against MOD-21 §13 S1-S5, §18.1 and §18.8:** title/tagline/screenshot/badge row in the G-2 order; the G-1 block and its three lines unchanged; "You wrote 'first Monday'. Cron disagrees. [C-45]", "Point it at a repo" and "One more [C-02]" on the first screen; badge row with measured `test_count`/`ec_count`/`oracle_count` markers, liveness badge and Live/Verify/Releases links; `Install` and `Stability` per PRODUCTION-READINESS §2/§4 (tier ≤ P1); "What is new" names the three ideas and keeps trycmd/cram as prior art; "What it answers" includes the Kathmandu `--since` row and the 1985-12-31T18:30:00Z offset change; "Why you can trust it" puts the foreign engines first; hostile table, dialects, one Action snippet `uses: pal-123456789/chronotary@v1.0.0` with `fail-on: error`, limits (W012, templates/SC012, atomic output, cronie fold), "Not shipped (STRETCH)" as the final section, "4 assets, 6 when the macOS legs are included" and mutation scope with no score claimed. Only merged claims and markers are present; no `[C-42]`, `[C-39]`, `[C-37]` or `[C-38]`; no video link; no `<owner>`/`<user>`/`<video link>` placeholder; no rust-toolchain mention.
- **Size:** `README.md` is 266 lines; the first screen through "One more" and the cronie fold sentence is 38 rendered lines. Six annotated `$ chronotary` blocks plus the three G-1 cargo lines; annotations are syntactically valid. `xtask readme-check` was not run (lane 33's job); the README commands changed only by adding the Kathmandu block and the fourth-row annotation, and their outputs were pasted from the real debug binary.
- **Checks:** `cargo test -p chronotary-cli --test it readme_claims` → `5 passed; 0 failed`; `cargo run -p xtask -- docs-check --verify` → `xtask docs-check: OK`; `cargo test -p chronotary-core --test it meta_edge_catalogue` → `7 passed; 0 failed`. The requested `cargo test -p chronotary-cli --test it meta_edge_catalogue` matches 0 tests (the meta-test lives in `chronotary-core`), exit 0. No code changed, so no fmt/clippy run was needed.
- **Not claimed:** no v1.0.0 tag, release assets, Pages deployment or liveness dispatch (P-045/P-046 human steps); no readme-check (lane 33) and no screenshot (lane 34) merge. P-045 is still open.

## P-045a (lane 33) — executable README check and first-screen CI

Lane base `058edef`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane33`.
This is a lane record, not a merge record.

- **`cargo xtask readme-check`:** prints `xtask readme-check: OK (5 annotated blocks)`
  on the current README. The new `xtask/src/readme_check.rs` parses
  `<!--run exit=N [evidence=CLASS] [contains="TEXT"] [trimmed]-->` directly above a
  fenced block whose first line starts with `$ chronotary `, splits the command with
  no shell (double quotes, only `\"` escapes, single quotes without escapes, no
  expansions), and asserts the exit code, the whole trimmed stdout, and `contains=`.
  `trimmed` and `<details>` blocks check `contains=` only; dangling annotations and
  unannotated `$ chronotary` blocks outside `<details>` fail with README line numbers.
  T-21-012 (`EC-DOC-012`) and T-21-001 (`EC-DOC-001`, `EC-DOC-006`, `EC-DOC-007`)
  unit tests are in the module; `docs-check --verify` now invokes the same check.
- **`cargo xtask readme-check --first-screen --dry-run`:** prints
  `xtask readme-check: OK (first-screen G-1 block matches; dry run)`. The first fenced
  block under the test-count badge row is compared character for character with the
  three G-1 lines.
- **`cargo xtask readme-check --first-screen`:** prints
  `xtask readme-check: OK (first-screen G-1 block; 3 commands passed)`. It extracts the
  G-1 block, checks it, then runs the three lines (the `selftest` line's last line must
  start with `selftest: OK`).
- **Annotation correction:** the fourth-row `chronotary translate ... --to gha` block
  (`README.md:387`) was missing its annotation; added
  `<!--run exit=1 contains="2027-03-14"-->` above the fence. The block text was not
  changed: the real stdout at `058edef` contains `2027-03-14T13:00:00Z`. No other README
  block or claim was edited. `docs-check` refreshed the two `test_count` markers from
  1202 to 1211 (9 new xtask tests).
- **CI (`readme-first-screen`, T-21-011):** `.github/workflows/ci.yml` gains a push-to-main
  ubuntu job with no build cache: it makes a fresh local `git clone` of the checked-out
  commit (`$GITHUB_SHA`), builds xtask in a separate target directory, removes and
  recreates an empty `CARGO_TARGET_DIR`, then runs the built xtask
  `readme-check --first-screen` from the clone. A differing G-1 line or a failing line
  fails the job with the README line number. `check-workflows` now validates this job and
  prints `xtask check-workflows: OK`.
- **Tests:** `cargo test -p xtask --locked` green (65 passed, 0 failed; 9 new tests).
  `cargo test --workspace --release --locked` green: 1211 tests total (core 578 unit +
  118 integration, CLI 28 unit + 284 integration, engine 4 + 10, oracle 28 + 5, scan
  46 + 28, wasm 17, xtask 65), 0 failed. The first-screen run also executed the debug
  `cargo test --workspace --locked`, `selftest` and `demo` lines through the G-1 block.
- **Other checks:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `cargo xtask check-deps`, `cargo xtask check-secrets`, `cargo xtask
  check-workflows`, `cargo xtask check-fixture-flips` and `cargo xtask docs-check
  --verify` (which prints `xtask readme-check: OK (5 annotated blocks)` then
  `xtask docs-check: OK`) are green.
- **Not touched:** plan files, other lanes, README final sections (only the missing
  annotation and the computed markers), `docs/PLAN-STATUS.md` (the lane is not merged),
  no push, merge, rebase, reset or tag.

## INN-04 — bounded-exhaustive small scope (2026-12-20)

- **Release run:** `cargo test --locked --release -p chronotary-core --test it small_scope` -> 7 passed; 16.86 s. Result: 1,579,682 strings, accepted 58,445, rejected 1,521,237, panics 0, set_disagreements 0, set_checks_skipped 572; 1,243 day rules over 146,097 days, day_disagreements 0; census 1,243 forms -> 1,091 classes. The debug run uses the deterministic 1-in-16 stripe.
- **Caret fixes:** the exhaustive run found E006/E007/E014 spans pointing at the separator or zero-length at the field end. `cursor.rs`, `dialect_vixie.rs`, `dialect_k8s.rs` and `dialect_quartz.rs` now choose the last field byte when the token is at a separator; existing parser, edge-driver and hostile tests stay green. No fixture expectation changed.
- **Wiring:** `tests/tiers.toml` INN-04 shipped = true; `tests/claims.toml` C-31 shipped = true; C-31 is in the README; `docs/EDGE_CASES.md` has EC-TST-016..018 in the main table; the deep CI job runs `small_scope`; markers `small_scope_strings`, `day_rules` and `census_classes` are refreshed by `cargo xtask docs-check` from `target/chronotary/small_scope.json` (or the existing values on a CI xtask job that has not run the test).
- **Remaining:** `audit_minute_sweep` (T-18-150) is still pending; mutation score is still not recorded.

## ST-2 — Node oracles cron-parser 5.10.7 and croner 11.0.1 (lane 43, 2026-12-20)

Lane base `31c8b14`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane43`.
This is a lane record, not a merge record. No push, merge, rebase, reset or tag.

- **Pins and install:** `npm ci --ignore-scripts --cache D:\co26\cache\npm` in
  `oracles/node` installed cron-parser 5.10.7, croner 11.0.1 and luxon 3.7.2 from the
  integrity-pinned `package-lock.json`; `node_modules/` is git-ignored. Node v24.14.1,
  ICU 78.2, `process.versions.tz` = 2025c.
- **Harness self-test:** `node oracles\node\run.mjs --self-test` prints
  `oracle self-test: OK (29 checks)`.
- **Committed answers:** `fixtures/oracle/answers/cron-parser-5.10.7.jsonl` and
  `fixtures/oracle/answers/croner-11.0.1.jsonl` have 13,312 answer lines each
  (26,624 new lines; 71,060 total committed oracle answers). A second full run of
  both oracles produced byte-identical answer bodies (the manifest `generated_utc`
  and `elapsed_ms` are the only changing fields). Both manifest lines record
  `script_sha256`, `package_lock_sha256`, `queries_sha256`
  `f2c62737cb43becafccef290dfed50cb85f8fa8854145661463511b1d3ae9984`,
  `oracle_tzdata` 2025c and all six sets.
- **Comparator:** the profile mapping adds `cronparser` and
  `cronerjs:domAndDow=0` to the strict POSIX / `utc` policy row / UTC-only subset.
  `cargo test --release -p chronotary-core --test it
  oracle_differential_parse_accepts_and_membership_agree_or_are_ruled -- --nocapture
  --test-threads=1` passes with no `MISMATCH` lines; `cargo xtask agreement` prints
  `6 rows x 6 shipped oracles; 71060 answers; agree 20689, excused 4783, skipped 45588, unruled 0`.
- **Earned rulings:** DIV-NODE-01 (E021; Node grammar beyond strict POSIX),
  DIV-NODE-02 (E004; NBSP accepted, oracle-bug), DIV-CRONPARSER-01 (duplicate list
  values; 84 rows), DIV-CRONPARSER-02 (impossible day-of-month; 5 rows); DIV-SIX-01,
  DIV-EXTRAS-01 and DIV-DOMDOW-02 also select the Node oracles. DIV-DST-01/02 are
  measured in `Q-dst-004105` (cron-parser 03:30 shift, croner 03:00 move) and remain
  out-of-scope for the UTC-only profile.
- **Tests:** T-17-022 (manifest lists every committed answer file and the reverse)
  and six Node divergence tests in `claims.rs`. `cargo test --workspace --release
  --locked` is green: 1,246 tests, 0 failed (CLI 28+285, core 578+132, engine 4+10,
  oracle 28+5, scan 46+28, wasm 17, xtask 85).
- **Other checks:** `cargo fmt --all -- --check` clean; `cargo clippy --workspace
  --all-targets --locked -- -D warnings` clean; `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` clean; `xtask check-deps`, `check-secrets`,
  `check-workflows`, `check-fixture-flips` and `docs-check --verify` OK; `smells`
  OK (warn-only). README/CHANGELOG markers now report 6 foreign oracles, 71,060
  answers, agree 20,689, 0 unruled and 19 earned rulings.
- **Not touched:** plan files, other lanes, tags, push, merge, rebase or reset. The
  Rust `croner` crate via an `xtask oracles` command was outside this Node-oracle
  task and is not added.

## ST-2 — Node oracles merged (2026-12-20)

- `oracles/node/` pins `cron-parser 5.10.7`, `croner 11.0.1` and `luxon 3.7.2`; both harnesses generated 13,312 committed answers each, all six query sets, matching the Python harnesses' `queries_sha256`.
- `oracle_differential_parse` (4 tests) and the oracle fixture/claims suites pass; `oracle_fixtures` 3/3, `claims` 10/10, `readme_claims` 6/6; README now reports 6 foreign oracles over 71,060 answers (20,689 agree, 0 unruled, 19 earned rulings). Oracle test time in debug is ~341 s because it runs all six answer sets; release remains under 60 s.

## ST-7 — systemd `OnCalendar=` Tier C subset (lane 41, pending merge)

- **Base:** lane 41 at `31c8b14`; target `D:\co26\target-lane41`. This is a lane record, not a merge record.
- **Dialect and trigger:** `Dialect::Systemd` / `Runtime::Systemd` dispatch, the R-04 §4.4 Tier C EBNF parser (`dialect_systemd.rs`), normal-form renderer (`ir/to_text.rs`), AND day rule, gap skip and first-fold row `systemd` (core `tz/policy.rs`, oracle `rows.rs`, `fixtures/dst/policy_cells.toml` P017-046/047). E039 for two-digit years, fractional seconds and `@epoch`; E051–E056 for the subset refusals. `.timer` extraction in `chronotary-scan/src/extract/systemd.rs` (comments, continuations, sections, empty-list reset, jitter options), SC009 for an invalid `OnCalendar=`, CP019 in `lint/rules/cp019_systemd_timer_jitter.rs`, translate target `systemd`, and the explain normal-form line. CP014/CP015/CP025 and ST-3/ST-6/ST-8 remain unshipped.
- **Fixtures and tiers:** EC-SD-001..013 are rows in `fixtures/edge/systemd.toml`; EC-LINT-019/119 are in `fixtures/edge/lint.toml`; EC-TR-015 now proves `*-*-* 09:00:00` (revised reason recorded); `tests/tiers.toml` ST-7 = true; `tests/claims.toml` C-16 stays `shipped = false` because it also needs unshipped ST-3; README marker `[C-16]` is absent. `docs/EDGE_CASES.md` moved 15 rows (13 EC-SD + 2 EC-LINT) from the appendix/deferred lists to the main table.
- **Checkpoints (release binary):** `next --dialect systemd 'Sat *-*-1..7 18:00' --tz UTC --now 2026-12-18T18:00:00Z` → `2027-01-02T18:00:00Z`, exit 0 (CK-06-3). `parse --dialect systemd daily` → `canonical: *-*-* 00:00:00`, exit 0. `translate --from vixie --to systemd '0 9 * * *' --now 2026-12-18T18:00:00Z` → `systemd:  *-*-* 09:00:00`, `proof: equal - exact (finite span 1970-2199; tzdata 2026f)`, exit 0; the text oracle does not model systemd, so the target cross-check prints W010.
- **Release run:** `cargo test --workspace --release --locked` → 1269 passed, 0 failed, 0 ignored: core 601 unit + 125 integration, CLI 28 + 287, engine 4 + 10, oracle 28 + 5, scan 50 + 29, wasm 17, xtask 85 (plus doc-tests with 0 tests). `cargo test -p chronotary-core --release --locked --lib dialect_systemd` → 21 passed. Scanner `.timer` integration test passed in the suite.
- **Checks:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `cargo xtask check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips`, `check-history` (253 commits, warnings only) all green. `cargo xtask docs-check` → `xtask readme-check: OK (6 annotated blocks)` and `xtask docs-check: OK (31 markers in 2 files updated)`; `cargo xtask docs-check --verify` → `xtask readme-check: OK (6 annotated blocks)` and `xtask docs-check: OK`. `cargo xtask smells` exits 0 (warn-only; no new unlisted production files).
- **Not claimed:** claim C-16 (AWS Scheduler vs systemd at fall-back) remains absent because ST-3 is not shipped; no ST-3/ST-6/ST-8 surface, no P2/OVERDRIVE item, no v1.0.0 tag, release asset, Pages or liveness dispatch; no push, merge, rebase, reset, plan edit or tag.

## ST-3 EventBridge (lane 38, unmerged)

- **Scope:** MOD-06 AWS `cron()` as the restricted Quartz profile, `rate()`/`at()`, `eventbridge-rule` (UTC-only E050) and `eventbridge-scheduler` with the `eb-scheduler` policy row, E035–E038/E050/W006, MOD-15 Terraform/SAM/CloudFormation/Serverless extractors, and the EC-EB-001..022 plus EC-DEC-020 fixtures. `tests/tiers.toml` ST-3 = true and C-15 shipped; EC-XRT-001 and EC-DEC-025 stay unshipped because they also need ST-7.
- **Release suite:** `cargo test --workspace --release --locked` green: 1254 tests (core 588 unit + 125 integration, CLI 28 + 285, engine 4 + 10, oracle 28 + 5, scan 51 + 28, wasm 17, xtask 85), 0 failed.
- **Targeted:** `edge_driver` 7/7, `meta_edge_catalogue` 7/7, `support_matrix` 3/3, `policy_cells` 2/2, `readme_claims` 6/6, scan integration 28/28, `dialect_aws` 10/10.
- **Checks:** `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` clean; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` clean; `cargo xtask check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips`, `check-history` and `docs-check --verify` recorded green for this lane.
- **Not done:** no push, merge, rebase, reset, tag or plan edit; the AWS translate target stays unshipped (E203) and ST-6/ST-7 remain refused.

## ST-5 — playground heatmap and 30-day timeline (lane 44, 2026-12-20)

- **Base and commits.** Lane 44 starts at `main` `31c8b14`; the feature and tests are
  `e116a46` (`feat(web): add the playground 30-day timeline and 24x7 heatmap`). This
  evidence and the other doc updates are the following docs commit. No push, merge,
  rebase, reset, tag or plan edit.
- **Build at code commit `e116a46`:** `CARGO_TARGET_DIR=D:\co26\target-lane44 cargo
  run --locked -p xtask -- wasm --site out/site` ends with `xtask wasm: OK (asset_dir
  b/6718c088caedd3ef, wasm 09de0ed548740a28668ac4c4c45be095f5420aba42b28100e70a1cb886b7f295, commit e116a469...)`.
  The wasm is **1,361,402 bytes** (under the 2 MB budget) and the whole site is
  **1,450,490 bytes** (under the 5 MB budget). `cargo run --locked -p xtask -- facts
  --site out/site` prints `tests 1243, edge cases 386, 4 oracles, unruled 0`;
  `cargo run --locked -p xtask -- web-check out/site` prints `xtask web-check: OK`.
  A CI build at the merge commit will have a new embedded commit, asset dir and wasm
  hash with the same sizes and checks.
- **Release tests:** `cargo test --workspace --release --locked` is green:
  **1,243 passed, 0 failed** (core 578 unit + 125 integration, CLI 28 + 286, engine
  4 + 10, oracle 28 + 5, scan 46 + 28, wasm 18, xtask 87). The four new tests are
  T-19-014 (wasm occurrences window), T-19-015 and T-19-016 (web-check contract and
  negative mutations) and T-21-013 (README shipped wording); the README test_count
  marker moved from 1239 to 1243 through `docs-check`.
- **Other checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `cargo run --locked -p xtask -- check-workflows`,
  `check-secrets`, `docs-check --verify` (which prints `xtask readme-check: OK (6
  annotated blocks)` and `xtask docs-check: OK`) are green. `smells` is warn-only; no
  new `.rs` file was added (`web/timeline.js` is a web asset, not Rust). `web_check.rs`
  and `readme_claims.rs` remain over the warn-only 400-line threshold.
- **M-19-9 (local, GREEN):** a local `python -m http.server -d out/site` plus
  headless Chrome 159 through CDP at code commit `e116a46`. The empty-hash auto-run of
  example 1 and all six example links draw both charts with no JavaScript exception:
  - First Monday in cron (auto-run and link): `TRANSLATED`; timeline legend
    `both: 0; first only: 1; second only: 0`; timeline summary
    `Next 30 days from 2026-12-18T18:00:00Z (UTC); first schedule 1 firing; second schedule not set.`;
    heatmap `first only 1` and busiest `Mon 09:00 (1 firing)`. Canvas pixel samples:
    timeline blue 8, orange 0, grey 0; heatmap blue 676, orange 0, grey 0.
  - First Monday in Kubernetes: `REFUSED`; same source-only charts.
  - Same text, two runtimes: `NOT EQUAL`; timeline legend `both: 2; first only: 0;
    second only: 16`; heatmap `first only 0, second only 6, both 1`; pixel samples
    timeline orange 128, grey 16; heatmap orange 1300, grey 676.
  - New York, November: `NOT EQUAL`; timeline legend `both: 720; first only: 0; second
    only: 0` (the 30-day window contains no difference; the November witness is later
    and is not drawn, as the static note says); heatmap `both 168`; timeline grey 5760,
    heatmap grey 32448.
  - MON-FRI/2: `EXPLANATION`; timeline summary names the first schedule
    `E045 QUARTZ_NAME_FORM` and the second schedule's 12 firings; heatmap `second only
    3`, busiest `Mon 09:00 (4 firings)`; timeline orange 96, heatmap orange 2028.
  - The either-day trap: `FINDINGS`; timeline `first only: 10`; heatmap `first only 7`,
    busiest `Mon 09:00 (4 firings)`; timeline blue 80, heatmap blue 676.
  - `?debug=throw`: `#verdict` is `internal error (E901); reload the page`, Go is
    disabled, Reload is shown and the charts are hidden. After navigating back to the
    plain page, the session restore leaves the verdict and both charts empty and does
    not auto-run. No exception was reported on any run.
- **Screenshot:** `docs/assets/playground.png` was regenerated from the same built
  site with headless Chrome 159 (`--headless=new --no-sandbox --disable-gpu
  --hide-scrollbars --window-size=1440,1500 --force-device-scale-factor=1
  --virtual-time-budget=20000 --screenshot=...`). It is 1440 × 1500, 34,854 bytes and
  shows the auto-run example 1 with the timeline and heatmap; the previous image was
  1440 × 1000 with no charts.
- **Not touched:** plan files, other lanes, fixture `expect` values, claims, tags,
  pushes, merges, rebases or resets. The worktree is clean after the docs commit.

## ST-4 (lane 39) — Debian and vixie4 runtimes

Lane base `31c8b14`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane39`.
This is a lane record, not a merge record.

- **Parser/runtime:** `--runtime debian|vixie4` accepted under the vixie dialect; Debian reversed ranges are empty and `*x`/`5:30` skip trailing junk, all with CP014; vixie4 `$` is `DomItem::Last { offset: 0 }`, a step above the stop index fills the range, and macro flags come from the per-runtime table. `t_03_024/026/027/028/030/067/069` and the extended `t_03_041` pass.
- **Policy/lints:** `policy_table()` has 8 rows including `debian.sys` (fold threshold 181) and `vixie4.sys` (182); core and oracle tables, `fixtures/dst/policy_cells.toml` (8 rows, 53 cases) and `docs/DST_POLICY.md` agree. CP014/CP015 are registered (27 rules) with firing and silence fixtures; the silence matrix and `t_14_031` pass.
- **Scanner/CLI:** `scan --runtime-crontab debian` reports `schedules[0].runtime = "debian"` and CP014/CP015; vixie4 crontab scans are accepted; `parse --runtime debian|vixie4` accepts the expressions; `policies` lists all 8 rows; `E204` remains only for a runtime outside the dialect.
- **Catalogue/docs:** EC-VIX-024/026/027/028/030/040/041/042, EC-MAC-002, EC-DST-049 and EC-LINT-014/015/114/115 are in the shipped catalogue (399 ids, 361 fixture rows); `tests/tiers.toml` has ST-4 shipped; C-19 includes the CP014/CP015 tests; README Not shipped/claim wording, SELFTEST, SOUNDNESS, ERROR_CODES, support matrix and PLAN-STATUS are updated. EC-VIX-042 and EC-LINT-128 carry `revised`.
- **Release suite:** `cargo test --workspace --release --locked` green: 1,251 tests (CLI 28+286, core 589+125, engine 4+10, oracle 28+5, scan 46+28, wasm 17, xtask 85), 0 failed.
- **Selftest:** `chronotary selftest --checks 5` -> `cases: 60/60 ok`, `differential: 5/5 agree`, `witnesses: 200/200 certified`, `audit: 20/20 agree`, `selftest: OK (285 checks)`.
- **Checks:** `cargo fmt --all --check` clean; `cargo clippy --workspace --all-targets --locked -- -D warnings` clean; `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` clean; `cargo xtask check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips`, `check-history` all OK; `cargo xtask docs-check --verify` prints `xtask readme-check: OK (6 annotated blocks)` then `xtask docs-check: OK`.
- **Not touched:** plan files, tags, push, merge, rebase or reset; no tag is claimed.

## ST-8 — LSP (lane 42, 2026-12-20)

- **Base:** lane 42 at `31c8b14`; target `D:\co26\target-lane42`. Implementation commits
  `131112e` (scan in-memory API), `c97f4fc` (lsp crate), `e701f55` (protocol tests);
  the docs/flip commit follows. No push, merge, rebase, reset or tag.
- **Protocol tests:** `cargo test -p chronotary-lsp --locked` -> 11 passed, 0 failed
  (T-22-001..010 plus didChange/didSave). Release `cargo test --workspace --release
  --locked` -> 1250 tests, 0 failed (lsp 0 unit + 11 integration; core 578+125, CLI
  28+285, engine 4+10, oracle 28+5, scan 46+28, wasm 17, xtask 85).
- **Meta and claims:** `meta_edge_catalogue` -> 7 passed; `fixture rows: 348,
  doc-linked: 157`; LSP: 10 shipped, 0 fixture, 10 doc-linked; shipped catalogue 396.
  `readme_claims` -> 6 passed. Tiers ST-8 and claim C-28 are shipped; EC-LSP-001..010
  are in the main table and `docs/EDITORS.md` documents Neovim, Helix and VS Code.
- **Docs markers:** `cargo xtask docs-check` refreshed 24 markers in `README.md`
  (`test_count` 1250, `ec_count` 396); `cargo xtask docs-check --verify` is OK.
- **Other checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips` and `check-history` are green. No fixture `expect` changed.
- **Not touched:** plan files, other lanes, tags.

## P2-1 DST replay (lane 45, unmerged)

- **Base:** lane 45 at `70a4011`; target `D:\co26\target-lane45`. Implementation commits
  `775347b` (core `replay()` and tests) and `618ccc0` (CLI `replay`, text/JSON and tests);
  no push, merge, rebase, reset or tag.
- **Core:** `crates/chronotary-core/src/replay.rs` adds `ReplayAround`, `ReplayCell`,
  `ReplayRow`, `ReplayVerdict` and `replay()`. Transition selection uses
  `TransitionCache`; affected walls come from the calendar day/time sets; every cell is
  `tz::resolve` under the runtime's default row; `first_divergence` is the earliest
  instant fired by one decided runtime and not another and is certified through the
  injected `Certifier` (a mismatch is E900). No transition in two years returns W009.
- **CLI:** `chronotary replay EXPR --tz Z [--runtimes LIST] [--around next|YYYY-MM-DD]`
  prints the cited runtime rows, the wall table and `first divergence:`; JSON is
  `chronotary/replay/v1` with the MOD-00 §8.2 key order. `--runtimes` accepts policy row
  ids or runtime aliases; `--no-certify` leaves the witness uncertified.
- **Tests:** T-13-040..044 and T-16-106 plus EC-DST-035..039 are covered by
  `crates/chronotary-core/tests/it/replay.rs` (6 tests) and
  `crates/chronotary-cli/tests/it/replay.rs` (4 tests); `t_16_106_replay_cli_json`
  checks text, JSON, citations and the certified divergence. Claim C-37 is shipped in
  `tests/claims.toml`; `meta_edge_catalogue` reports DST: 6 shipped, 1 fixture,
  5 doc-linked, `fixture rows: 405, doc-linked: 164`.
- **Release suite:** `cargo test --workspace --release --locked` green: 1356 passed,
  0 failed (core 649 unit + 139 integration, CLI 28 + 293, engine 4 + 10, oracle 28 + 5,
  scan 55 + 29, lsp 0 + 11, wasm 18, xtask 87).
- **Docs markers:** `cargo xtask docs-check` refreshed 24 markers in `README.md`
  (`test_count` 1356, `ec_count` 458); `cargo xtask docs-check --verify` is OK.
- **Other checks:** `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips` and
  `check-history` are green. No fixture `expect` changed.
- **Not touched:** plan files, other lanes, tags, wasm exports (P2-1 names no wasm
  parity item), and no existing test expectation was weakened.

## P2-6 certificates (lane 47) — `--emit-cert`, `chronotary-verify`

Lane base `70a4011`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane47`.
This is a lane record, not a merge record.

- **Worked certificates:** `chronotary eq "0 9 * * 1-5" "0 9 * * MON-FRI" --now 2026-12-18T18:00:00Z --emit-cert c1.json` prints the normal EQUAL stdout, writes
  `{"schema":"chronotary/cert/v1","chronotary":"0.1.0","tzdata":"2026f","question":"eq","left":{"expr":"0 9 * * 1-5","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"right":{"expr":"0 9 * * MON-FRI","dialect":"vixie","runtime":"cronie","row":"cronie.sys","offset_s":0},"claim":"equal","witness":null,"counts":{"left_days":104355,"right_days":104355,"left_times":1,"right_times":1}}`
  and `certificate written: c1.json` on stderr; `chronotary-verify c1.json` prints
  `verified: eq equal (146097-day audit; tzdata 2026f)`, exit 0. The second example
  (`eq "0 0 1,15 * 5" "0 0 1,15 * *"`) writes `claim":"not_equal"`, witness
  `2026-12-25T00:00:00Z`, counts 29097/9600/1/1 and verifies with
  `verified: eq not_equal`, exit 0. Certificates are byte-identical across runs.
- **Refusals and streams:** a zoned `--emit-cert` (EC-ORA-041) prints the unchanged
  verdict stdout, `error[E207]: certificates do not support zoned questions` plus the
  hint on stderr, exits 8 and writes no file; two different fixed offsets and
  `CRON_TZ=` text the oracle cannot read also exit 8 with E207. `parse`, `overlap` and
  `rare` with `--emit-cert` exit 64 (clap unknown argument). A shared fixed offset
  (`--tz +05:30`) certifies with `offset_s: 19800`.
- **Verifier:** `cargo test -p chronotary-verify --locked` -> 2 unit + 13 integration
  tests passed. T-11-050..055 and 057 cover EC-ORA-035..040/042; T-11-056 is in the
  CLI suite. Extra checks cover usage/missing-file exits 64/66, a >64 KiB file, invalid
  JSON, a wrong schema, stdin, the first-differing-day message, different offsets,
  unreadable text and subset/never certificates.
- **CLI tests:** `cargo test -p chronotary-cli --test it cert::` -> 6 passed
  (exact key order and determinism, subset/never claims, EC-ORA-041, fixed offsets,
  mixed offsets/unreadable text, usage on other commands).
- **Meta and claims:** `meta_edge_catalogue` -> 7 passed; `fixture rows: 405,
  doc-linked: 167`; ORA 9 shipped, 0 fixture, 9 doc-linked; the shipped catalogue has
  461 main-table rows. `readme_claims` -> 7 passed. `tests/tiers.toml` INN-03 and
  claim C-29 are shipped; C-29's five tests now name the existing audit tests.
  `docs/EDGE_CASES.md` moves EC-ORA-035..042 to the main table (header 461/405/167).
- **Release suite:** `cargo test --workspace --release --locked` -> **1,368 passed,
  0 failed** (CLI 28+295, core 649+133, engine 4+10, oracle 28+5, scan 46+29, wasm 17,
  xtask 88, verify 2+13; plus the 5 doc-test binaries with 0 tests).
- **Docs markers:** `cargo xtask docs-check` refreshed 24 markers in `README.md`
  (`test_count` 1368, `ec_count` 461); `cargo xtask docs-check --verify` prints
  `xtask readme-check: OK (6 annotated blocks)` then `xtask docs-check: OK`.
- **Other checks:** `cargo fmt --all -- --check` clean; `cargo clippy --workspace
  --all-targets --locked -- -D warnings` clean; `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked` clean; `check-deps` prints `dependency layers: ok`,
  `banned crates: ok`, `forbid unsafe_code: ok`, `xtask check-deps: OK`;
  `check-secrets`, `check-workflows`, `check-fixture-flips` and `check-history` are
  OK. No fixture `expect` changed.
- **Not touched:** plan files, tags, push, merge, rebase or reset; no tag is claimed.

## P2-2 (lane 46) - INN-11 semantic diff lite

Lane base `70a4011`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane46`.
This is a lane record, not a merge record.

- **Core:** `crates/chronotary-core/src/diff.rs` implements Lemma D in UTC or one shared
  fixed offset, drops empty products, and synthesises each piece through `synth::find_line`.
  Every `Expressed` line is re-parsed and its `DaySet` and `TimeSet` are compared bit for
  bit; `NotSingleLine` carries the target-scoped dates, and `TimeNotProduct` carries the
  three-point rectangle. A zoned side or two different fixed offsets is E206
  (`ALGEBRA_ZONED_UNSUPPORTED`, exit 8). `first` is the earliest difference at or after
  `--now` and is certified by the engine oracle; `chronotary/diff/v1` is built in
  `core::json`.
- **Engine and CLI:** `chronotary-engine/src/ask.rs` adds `DiffQuestion`, `DiffOut` and
  `ask::diff`, cross-parsing both sides and reusing the W010/E902 path. The thin CLI
  command `diff A B` supports `--left-*`/`--right-*` overrides and `--to`, prints one
  line per piece (including the cronie `*/31` step-size note), the first difference and
  the evidence, and exits 0 equal / 1 differ / 8 for E206.
- **Tests:** core T-12-040..046 pass (7 tests: full-cycle oracle property, re-parse
  equality, Quartz paste trap, time rectangle, E206, equal inputs and the cronie AND /
  not-single-line case); 7 CLI diff tests pass; the fixture driver gains a `diff` op for
  EC-DEC-032..037. `cargo test --workspace --release --locked` is green: **1,361 tests**
  (core 656 unit + 133 integration, CLI 29 + 296, engine 4 + 10, oracle 28 + 5, scan
  55 + 29, wasm 18, lsp 11, xtask 87), 0 failed.
- **Catalogue, claims and docs:** EC-DEC-032..037 moved from the deferred list to the
  shipped catalogue (459 shipped ids, 411 fixture rows, 164 doc-linked); `tests/claims.toml`
  C-38 is shipped with five exact test names and README carries `[C-38]`; `diff` is removed
  from README "Not shipped". `docs/SOUNDNESS.md` carries Lemma D; `docs/CLI.md`,
  `docs/ARCHITECTURE.md`, `docs/PLAN-STATUS.md` and this record describe the surface.
  `docs-check --verify` reports `xtask docs-check: OK` after refreshing `test_count` 1361,
  `ec_count` 459, `ec_fixture_rows` 411 and evidence profile hand=216, spec=184,
  property=1.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips` and
  `check-history` are green. No existing fixture `expect` changed.
- **Not touched:** plan files, tags, push, merge, rebase or reset.

## P2-7 INN-02 Quartz specials (lane 48, unmerged)

- **Base:** lane 48 at `2c11320`; target `D:\co26\target-lane48`. Implementation commits
  `1207473` (oracle `text.rs` and T-11-058..060), `5f65bfa` (small_scope gap removal and
  T-18-137) and `8338967` (CLI audit assertion flips); no push, merge, rebase, reset or
  tag.
- **Parser:** `crates/chronotary-oracle/src/text.rs` reads the Quartz DOM specials `L`,
  `L-n` (0..30), `LW`, `L-nW`, `nW` into `ODom::{Last, NearestWeekday, NearestWeekdayLastMinus}`
  and the DOW specials `L` alone (Saturday), `dL`, `d#k` into `ODow::{Day, Last, Nth}`,
  including names (`FRIL`, `MON#1`) and lower-case forms; `#`/`dL` remain sole DOW items
  and misplaced/out-of-range forms stay `ParseRejected`. No `ODom`/`ODow` model field was
  added.
- **Small scope:** release `cargo test --release --locked -p chronotary-core --test it
  small_scope` -> 8 passed; `small_scope: 1579682 strings (1579682 checked), accepted 58445,
  rejected 1521237, panics 0, set_disagreements 0, set_checks_skipped 0; 1243 day rules x
  146097 days, day_disagreements 0; census 1243 forms -> 1091 classes` in 27.23 s. The 572
  previously skipped accepted Quartz strings now compare and agree; T-18-137 asserts the
  zero skip and zero disagreement.
- **Oracle differential parse:** `cargo test --release --locked -p chronotary-core --test
  it oracle_differential_parse` -> 4 passed, 0 failed; every summary line reports
  mismatch=0.
- **Tests:** T-11-058..060 (EC-ORA-043..045) pass in `chronotary-oracle`; T-16-100,
  T-16-125 and T-16-126 now assert Quartz `L`/`W`/`MON#1` certify from text with no W010,
  and the JSON assertions name `certified_from: "text"`. EC-ORA-021 is updated in
  `docs/EDGE_CASES.md` (shipped ids 461, fixture rows 405, doc-linked 167).
- **Release suite:** `cargo test --workspace --release --locked` green: 1360 passed, 0
  failed (core 649 unit + 140 integration, CLI 28 + 293, engine 4 + 10, oracle 28 + 8,
  scan 55 + 29, lsp 0 + 11, wasm 18, xtask 87).
- **Docs markers:** `cargo xtask docs-check` refreshed 24 markers in `README.md`
  (`test_count` 1360, `ec_count` 461); `cargo xtask docs-check --verify` is OK.
- **Other checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `check-deps`, `check-secrets`, `check-workflows`, `check-fixture-flips` and
  `check-history` are green. No fixture `expect` changed and no existing assertion was
  weakened: the W010 expectations became `!contains("W010")` plus `certified_from: "text"`
  assertions, and small_scope compares sorted filter descriptors on both sides.

## P2-5 (lane 49) - INN-05 judge pin

Lane base `7d62302`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane49`.
This is a lane record, not a merge record.

- **Engine.** `chronotary-engine/src/ask.rs` adds `PinQuestion`, `PinOut` and
  `ask::pin`: parse the expression, build core `EvalCtx` with the runtime's default
  policy row, run core `why`, then ask the independent certifier `fires_at` at the
  same instant. Only when the two agree does it build the TOML row (`op = "why"`,
  the effective dialect/runtime/tz, `at` in UTC, `expect = { fired = true|false }`,
  `evidence = "oracle"`, `source = "oracle:chronotary-oracle"` and a derivation
  naming the policy row). A disagreement is E900/exit 7 with the core `why` steps
  and the oracle trace; a runtime-dependent fold is E205/exit 8. Core `why::steps_text`
  is re-exported for the E900 message. The row is never written to disk.
- **CLI.** `crates/chronotary-cli/src/commands/pin.rs` adds `pin EXPR --at T --id
  EC-JDG-nnn [--dialect D] [--runtime R] [--tz Z]`. `--id` is a clap value parser
  requiring `EC-JDG-` plus exactly three digits (else exit 64). Text prints the row
  byte for byte; `--format json` emits `chronotary/pin/v1` with keys `schema`,
  `chronotary`, `tzdata`, `command`, `row`, `agree`, where `command` is `pin`
  followed by the arguments as given and the expression double-quoted. Exits: 0 row
  printed; parse/zone/instant 2/4/5; E200-E202 and E205 exit 8; E900 exit 7 with no
  row on stdout. A debug-only `CHRONOTARY_TEST_PIN_SHIFT` hook flips the oracle for
  the disagreement test. The command is included in config defaults and the stdin
  expression slot.
- **Worked pins.** `pin "0 9 * * 1-5" --tz America/New_York --runtime cronie
  --at 2027-01-04T14:00:00Z --id EC-JDG-001` prints the MOD-16 §18.10 row and exits
  0; `pin "30 2 * * *" --tz America/New_York --runtime cronie --at
  2027-03-14T07:00:00Z --id EC-JDG-002` prints `fired = true` (cronie runs the gap
  job at the transition); the same with `--dialect k8s --id EC-JDG-003` prints
  `fired = false` and row `k8s`.
- **Tests and catalogue.** `crates/chronotary-cli/tests/it/pin_cli.rs` covers
  T-16-110..114 (EC-CLI-025..029): exact first row, cronie gap vs k8s skip, every
  printed row loaded by the MOD-18 driver (including a fixed-offset row) with
  `deny_unknown_fields`, the id parser, and the injected E900 path; it also checks
  the JSON key order/command quoting and that `pin` writes no files. Engine unit
  tests cover the exact row, a lying-certifier E900 and the E205 path. EC-CLI-025..029
  move from the deferred table to the shipped catalogue; `meta_edge_catalogue`
  reports CLI 27 shipped, `fixture rows: 411, doc-linked: 182`, shipped 477.
- **Release suite:** `cargo test --workspace --release --locked` green: **1,404
  passed**, 0 failed (core 656+139, CLI 30+313, engine 7+10, oracle 28+5, scan 55+29,
  lsp 11, wasm 18, xtask 88, verify 2+13). The release hook skips the debug-only E900
  CLI test as designed; engine unit tests cover the E900 path in release.
- **Docs markers:** `cargo xtask docs-check` refreshed 24 markers in `README.md`
  (`test_count` 1404, `ec_count` 477); `cargo xtask docs-check --verify` is OK. The
  evidence profile is unchanged (hand=216, oracle=0, foreign=8, iana=2, spec=184,
  property=1); judges.toml rows stay excluded and pin adds no fixture rows.
- **Other checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips` and `check-history` are green. No existing fixture `expect`
  changed.
- **Not touched:** plan files, tags, push, merge, rebase or reset.

## P2-4 (lane 50) — INN-09 metamorphic laws MR-03, MR-07, MR-09, MR-10

Lane base `7d62302`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane50`.
This is a lane record, not a merge record.

- **Tests:** `crates/chronotary-core/tests/it/props_metamorphic.rs` adds T-18-160
  (MR-03 names and numbers), T-18-161 (MR-07 400-year translation invariance in UTC
  and in 15 stable IANA zones from 2200), T-18-162 (MR-09 Vixie/Quartz embedding,
  checked with `decide_eq` and the independent oracle, never `translate`) and
  T-18-163 (MR-10 robfig/k8s five-field vs the shipped Spring six-field form with
  second 0, restricted to schedules where one day field is exactly `*`). Every
  proptest uses `RngSeed::Fixed` and a 30% vacuity floor. The test-crate generators
  `arb_expr(dialect)` and `arb_window()` live in `tests/common/mod.rs`; windows are
  half-open, 1-31 days, starting at or after 2200-01-01 UTC.
- **MR-10 boundary:** Chronotary's k8s/robfig dialect is robfig `ParseStandard`
  (five fields; six fields is EC-K8S-030), so the seconds-first six-field side is the
  shipped Spring grammar; a DOW `*/n` star step is rewritten to `0-6/n` because
  Spring starts DOW at 1. This is documented in `docs/TESTING.md`.
- **Production fix exposed by MR-03:** GHA uppercase `WED` was refused as E020
  foreign Quartz syntax because `dialect_gha::parse_item` checked `W` before the
  name path. `starts_name_candidate` moved to shared `src/field.rs` (Vixie and GHA
  both use it) and `t_04_009_gha_uppercase_wednesday_name_is_accepted` pins it. No
  existing fixture `expect` changed.
- **Release suite:** `cargo test --workspace --release --locked` -> **1,398 passed,
  0 failed** (core 657 unit + 143 integration, CLI 29 + 306, engine 4 + 10, oracle
  28 + 5, scan 55 + 29, verify 2 + 13, wasm 18, lsp 0 + 11, xtask 88, doc-tests 0).
  Targeted `cargo test -p chronotary-core --test it props_metamorphic --release
  --locked` -> 4 passed; the GHA uppercase-WED unit test passed in the core unit run.
- **Docs markers:** `cargo xtask docs-check` refreshed `test_count` to 1398 and
  `ec_count` to 472 in `README.md`; `ec_fixture_rows` stays 411. The 472 main-table
  rows were already in `docs/EDGE_CASES.md`; its header still said 467/167 after the
  P2-2 merge and was corrected to 472 shipped and 177 doc-linked, matching
  `meta_edge_catalogue` (`fixture rows: 411, doc-linked: 177`). P2-4 adds no EC id or
  fixture row. `docs/TESTING.md` records the laws and generators; no C-36 wording or
  `tests/claims.toml` entry changed.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `cargo xtask check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips`, `check-history` and `docs-check --verify` are green.
- **Not touched:** plan files, tags, push, merge, rebase, reset, `tests/claims.toml`,
  `fixtures/edge/*.toml` or existing test expectations.

## P2-3 executable README (lane 52, unmerged)

- **Base:** lane 52 at `24f5907`; target `D:\co26\target-lane52`. Implementation commit
  `c146955` adds `crates/chronotary-cli/tests/it/readme_commands.rs` and moves
  EC-DOC-005..007 into the shipped catalogue; the following docs commit ships C-39.
  No push, merge, rebase, reset or tag.
- **Runner:** the test parses README.md with the MOD-21 §18.2 grammar
  (`<!--run exit=N [evidence=CLASS] [contains="TEXT"] [trimmed]-->` directly above a
  `$ chronotary` block), splits arguments with double-quote grouping (`\"` the only
  escape, `*`/`$`/`~` literal) and runs the built binary directly, never through a
  shell. T-21-005 runs every annotated README command and checks its exit code and
  whole stdout (trailing whitespace trimmed; `contains=` only for `trimmed` or
  `<details>` blocks) and covers EC-DOC-005 with a wrong declared exit naming the
  README line. T-21-006 covers dangling annotations and real non-zero exit codes
  (EC-DOC-006). T-21-007 rejects an unannotated `$ chronotary` block outside
  `<details>` and checks `contains=` substring behaviour (EC-DOC-007). T-21-008 runs
  every annotated command twice, compares stdout and exit code, and checks the
  `evidence=` class against the `evidence:` line (mismatch named by README line).
- **Tests:** `cargo test -p chronotary-cli --test it readme_commands --locked` -> 4
  passed; `readme_claims` -> 7 passed; `meta_edge_catalogue` -> 7 passed with
  `DOC: 3 shipped, 0 fixture, 3 doc-linked` and `fixture rows: 411, doc-linked: 188`.
  EC-DOC-005..007 left the deferred table; the catalogue header now reads 483 shipped
  ids, 411 fixture rows and 188 doc-linked ids.
- **Release suite:** `cargo test --workspace --release --locked` -> **1,417 passed,
  0 failed** (CLI 30 unit + 317 integration, core 657 + 144, engine 7 + 10, oracle
  28 + 8, scan 55 + 29, verify 2 + 13, wasm 18, lsp 0 + 11, xtask 88, doc-tests 0).
- **Docs markers:** `cargo xtask docs-check` refreshed `test_count` 1417 and
  `ec_count` 483 in `README.md`; `ec_fixture_rows` stays 411 and the evidence profile
  is unchanged. `tests/claims.toml` C-39 is shipped with the four exact fn names and
  the README carries the ledger wording under `[C-39]`; `readme_commands` is listed
  in README status/Not shipped and `docs/TESTING.md`.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `cargo xtask check-workflows`, `check-secrets`, `check-deps`,
  `check-fixture-flips`, `check-history` (311 commits; historical conventional-subject
  warnings only) and `docs-check --verify` (`readme-check: OK (6 annotated blocks)`
  then `xtask docs-check: OK`) are green.
- **Not touched:** plan files, tags, push, merge, rebase, reset, fixture `expect`
  values, existing xtask/readme-check assertions and existing test expectations; no
  existing assertion was weakened.


## Checkpoint — 2026-12-21 02:00 IST

- **Release:** v1.0.1 at `24f5907` (website shows `v1.0.1`, not `vv1.0.0`; the CLI
  control is labelled "Copy CLI command"); 6 assets, `SHA256SUMS`, attestations,
  `/v1.0.1/`, `/v1.0.0/`, `/v0.9.0/`; root and v1.0.1 build.json tag/version
  `v1.0.1`; liveness run 50668438960 green; redeploy 50672242563 set the root.
- **Main:** `9009090` (P2-3 merged). P2-1 `replay`, P2-2 `diff`, P2-3 executable
  README/C-39, P2-4 metamorphic laws, P2-5 `pin`, P2-6 certificates/verify and
  P2-7 Quartz text specials are merged. P2-0 2D tape is on pushed branch `lane51`
  (`b9b67e0`); P2-8 Node parity/action-e2e is on pushed branch `lane53`.
- **Remaining:** P2-0, P2-8, OD-01..OD-12, 488 deferred P0 fixture rows, Q-2 g,
  the P-019 rare-DST note, P-035 mutation score (mutation run 50641477973 failed;
  no score), P-046 human video/form rows, P-019T and P-047/P-047V/P-047S.
- **P2-1..7 verification:** release suite 1,417 tests; `readme_commands` 4 passed;
  `readme_claims` 7 passed; `meta_edge_catalogue` 7 passed; full docs-check passed
  on the lane bases; `check-*` gates green.

## P2-0 — 2D tape in the playground (lane 51, 2026-12-21)

- **Base and commits.** Lane 51 starts at `main` `24f5907`; the feature and tests are
  `e757976` (`feat(web): add the playground 2D tape (INN-6)`). This evidence and the
  other doc updates are the following docs commit. No push, merge, rebase, reset, tag
  or plan edit.
- **Build at code commit `e757976`:** `CARGO_TARGET_DIR=D:\co26\target-lane51 cargo
  run --locked -p xtask -- wasm --site out/site` ends with `xtask wasm: OK (asset_dir
  b/57af066ef96633ef, wasm 08ea169f3546b15144eedc3b75bbe8e66d2ff68c4dd85581188afc7d97360281,
  commit e757976a3b4c154861e237d329fa39b5afcc5aa0)`. The wasm is **1,446,641 bytes**
  (under the 2 MB budget) and the whole site is **1,562,505 bytes** (under the 5 MB
  budget). `facts --site out/site` prints `tests 1416, edge cases 480, 6 oracles,
  unruled 0`; `web-check out/site` prints `xtask web-check: OK`.
- **Release tests:** `cargo test --workspace --release --locked` is green:
  **1,416 passed, 0 failed**. The new tests are T-19-017 and T-19-018 (web-check
  contract and negative mutations) and T-21-014 (README shipped wording); the README
  `test_count` marker moved from 1413 to 1416 through `docs-check`. Targeted
  `cargo test -p xtask --locked web_check` -> 11 passed, 0 failed; targeted
  `cargo test -p chronotary-cli --test it readme_claims --locked` -> 8 passed.
- **Pure Node tests:** `node --test web/tape.test.mjs` -> **8 passed, 0 failed**. The
  cases cover the centered/next-24-hour window, probe offset transitions, the
  witness-to-wall anchor, the New York fall fold (two strips, film, layer 1), the
  New York spring gap, Lord Howe 30 min, Troll 2 h, Apia 24 h, the two 1:00 holes on
  layers 0 and 1, both/first/second counts, the missing-side/error/truncation summary
  and the exact text `showing the first 2,000 firings`.
- **Headless check (local, GREEN):** a local `python -m http.server -d out/site` plus
  headless Chrome through CDP at code commit `e757976`. The empty-hash auto-run of
  example 1 and all six example links draw `#tape-canvas` and fill `#tape-summary`
  with no JavaScript exception:
  - First Monday in cron (auto-run and link): `TRANSLATED`; tape `next 24 wall-clock
    hours from 2026-12-18T18:00:00Z`, first schedule 0 firings (UTC), second schedule
    not set.
  - First Monday in Kubernetes: `REFUSED`; tape centered on witness
    `2026-12-21T09:00:00Z`, first schedule 0 firings in the 24-hour window.
  - Same text, two runtimes: `NOT EQUAL`; tape centered on
    `2026-12-19T00:00:00Z`; first 0 firings, second 1 firing; `both 0, first only 0,
    second only 1`.
  - New York, November: `NOT EQUAL`; tape centered on `2027-11-07T06:00:00Z`;
    first schedule 25 firings (America/New_York), second 24; `repeated hour
    01:00-02:00 drawn on a second layer 2`; `both 24, first only 1, second only 0`.
    Canvas pixel sample: 720 × 98, both/blue/rose/lamp colours present.
  - MON-FRI/2: `EXPLANATION`; tape names the first schedule's `E045 QUARTZ_NAME_FORM`
    and the second schedule's 0 firings in the next 24 hours.
  - The either-day trap: `FINDINGS`; tape `next 24 wall-clock hours`, first schedule
    0 firings (UTC), second schedule not set.
  - No exception was reported on any run; the `?debug=throw` E901 guard and the
    session-restore no-run behavior are unchanged (the tape section is cleared with
    the other charts).
- **Screenshot:** `docs/assets/playground.png` was regenerated from the rebuilt site
  with headless Chrome (`--headless=new --no-sandbox --disable-gpu --hide-scrollbars
  --window-size=1440,1600 --force-device-scale-factor=1 --virtual-time-budget=20000
  --screenshot=...`). It is 1440 × 1600, 38,605 bytes, SHA-256
  `7e9846390af7c1568f8949e69f8491a9731ca9bf857941342b03e06cb546106c`, and shows the
  auto-run example 1 with the 2D tape, timeline and heatmap; the previous image was
  1440 × 1500 without the tape.
- **Other checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc
  --workspace --no-deps --locked`, `cargo run --locked -p xtask -- check-workflows`,
  `check-secrets` and `docs-check --verify` (which prints `xtask readme-check: OK (6
  annotated blocks)` and `xtask docs-check: OK`) are green. `smells` is warn-only; no
  new `.rs` file was added (`web/tape.js` and `web/tape.test.mjs` are web assets, not
  Rust).
- **Not touched:** plan files, other lanes, fixture `expect` values, claims, tags,
  pushes, merges, rebases or resets. The worktree is clean after the docs commit.

## P2-8 (lane 53, unmerged) — deploy-smoke Node 24 parity and the three-OS Action matrix

- **Base:** lane 53 at `24f5907`; target `D:\co26\target-lane53`. No push, merge,
  rebase, reset or tag.
- **Node parity script:** `.github/scripts/deploy-smoke-parity.mjs` fetches the served
  `build.json`, glue and wasm, verifies the wasm SHA-256, calls `initSync`, and runs the
  six playground examples (seven wasm calls). It refuses a Node major other than 24,
  checks the wasm `version()` against `build.json`, and compares each response with
  the CLI JSON from the same commit.
- **Node parity (local, built site):** built `out/site` with
  `CHRONOTARY_VERSION=0.1.0 cargo xtask wasm --site out/site` (asset dir
  `b/e635cdc9425bdf3e`), generated `facts` and ran `web-check`; served the site over
  local HTTP and ran
  `node .github/scripts/deploy-smoke-parity.mjs --base-url http://127.0.0.1:8765 --cli D:\co26\target-lane53\release\chronotary.exe`
  -> `deploy-smoke parity: OK (6 demo examples, 7 wasm calls match the CLI JSON byte
  for byte; commit 24f5907cecbc361942a44aa2a90b7c9bb13a08ec)`.
- **deploy-smoke (local):** WSL `bash .github/scripts/deploy-smoke.sh` against the
  served `out/site` (headless Edge, `DEPLOY_SMOKE_LOCAL=1`) printed the six
  `sha256sum -c` OK lines and `deploy-smoke: OK (commit
  24f5907cecbc361942a44aa2a90b7c9bb13a08ec, http://localhost:8766)`.
- **Action shell tests:** `bash scripts/action-test.sh` -> T-20-023, T-20-008, macOS
  assets in SHA256SUMS, T-20-004, T-20-005, local action repository fallback; `action
  shell tests: OK`.
- **Release suite:** `cargo test --workspace --release --locked` -> **1,421 passed, 0
  failed** (CLI 30+319, core 657+144, engine 7+10, LSP 0+11, oracle 28+8, scan 55+29,
  verify 2+13, wasm 18, xtask 90, doc-tests 0). The six new CLI/wasm parity tests and
  the two new workflow-guard tests are included.
- **Docs markers:** `cargo xtask docs-check` refreshed `test_count` to 1421 in
  `README.md`; `ec_count` stays 480. No claim, tier or fixture `expect` changed.
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked`, `cargo xtask check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips`, `check-history` and `docs-check --verify` are green.
- **Not run from the lane:** the live GitHub Actions run of `deploy-smoke` and the
  three-OS `action-e2e` matrix needs a push; the job structure is enforced by
  `cargo xtask check-workflows` and the shell tests.
- **Not touched:** plan files, tags, push, merge, rebase, reset, `tests/claims.toml`,
  `tests/tiers.toml`, `fixtures/edge/*.toml` or existing test expectations.


## G-10 — v1.1.1 (2026-12-21 09:20 IST)

- Tags: v1.1.0 at `05b1974` (all P2) and v1.1.1 at `4b32afd` (deploy-smoke parity
  rebuild). Tag CI run 50689716361 green; main CI run 50689747582 green at `b506a06`.
- v1.1.1 root Pages and `/v1.1.1/` serve `tag: v1.1.1`, `commit: 4b32afd`.
- The v1.1.0 deploy-smoke failure was a stale cached CLI build reporting `0.1.0`
  against wasm `v1.1.0`; v1.1.1 clears `chronotary-core`/`chronotary-cli` before the
  parity build. The v1.1.1 tag still contains a generated `chronotary.sarif` sample;
  `b506a06` removes it on main (tags are not moved).
- Action e2e passed on ubuntu, macos and windows; Action fixes: workspace SARIF,
  checkable summary file, PowerShell zip extraction, wasm lint span parity.
- Remaining: OD-01..OD-06, OD-08..OD-12, 488 deferred P0 rows, Q-2 g, P-019 note, P-035 mutation
  score, human P-019T/P-046/P-047/P-047V/P-047S.

## OD-07 — GitHub annotations, multi-path scan, pre-commit (lane 59)

- `--format github` for `scan` and `lint`; one workflow command per finding
  (`::error`/`::warning`/`::notice`), sorted severity/file/line/col/rule, then the
  text summary. `lint EXPR` omits file/position. Other commands reject the format
  with exit 64.
- `scan PATH...` accepts several paths inside the current folder, merges and
  deduplicates them, adds optional JSON `roots`, gives E305 for an outside path
  (exit 64) and E300 per missing path while scanning the rest (exit 66).
- `.pre-commit-hooks.yaml` added; Action `annotations` input (default true); CI
  `precommit` job added.
- Tests: github reporter unit tests, `scan_multi.rs` (5 CLI tests),
  `precommit_manifest.rs`, and existing single-path scan tests unchanged.

## OD-11 distribution (lane 58, unmerged)

- **Base:** lane 58 at `b506a06`; target `D:\co26\target-lane58`. No push, merge,
  rebase, reset or tag.
- **CLI checks:** `chronotary --help` lists `completions` and `man` under `Setup:`;
  `completions` for bash, zsh, fish and powershell is ASCII and names every
  subcommand; `man` has only `MAN_DATE` (`2026-12-21`), no commit or 12-hex
  string, `man eq` is titled `chronotary-eq`, `man nosuch` lists the valid names
  and exits 64, and `completions powershell --format json` prints the fixed
  message and exits 64.
- **Shell behaviour measured locally:** Git Bash sourced
  `dist/completions/chronotary.bash` in a directory containing `eq` and
  `otherfile`; `_chronotary chronotary e chronotary` returned exactly `eq` and
  `explain`, not `otherfile`. PowerShell `TabExpansion2 -inputScript 'chronotary
  e' -cursorColumn 12` returned `eq` and `explain` from the dot-sourced
  `dist/completions/_chronotary.ps1`. The design sketch's `head -1` test is not
  used; the deterministic BrokenPipe tests are `t_16_200` and `t_16_201`.
- **Generation and freshness:** `cargo xtask dist` regenerated the four
  completion scripts, 25 man pages, `dist/scoop/chronotary.json` and
  `dist/homebrew/chronotary.rb` from the v0.9.0 sums copy (macOS assets present,
  layout 1, no man/completion install lines); `cargo xtask dist --check` printed
  `xtask dist: OK`. `cargo xtask dist --release v1.0.0 --sums
  dist/sums/v0.9.0.SHA256SUMS --out <temp>` wrote only `chronotary.json` and
  `chronotary.rb` with version `1.0.0` and the layout-2 install lines.
- **Tests:** `cargo test -p chronotary-cli --test it dist` -> 19 passed, 0 failed
  (6 `dist` tests, 13 included `dist_manifest`/xtask rendering tests);
  `cargo test -p xtask` -> 102 passed, 0 failed; `cargo test -p chronotary-core
  --test it meta_edge_catalogue` -> 7 passed, 0 failed; the claims test -> 8
  passed, 0 failed. The full release suite (`cargo test --workspace --release
  --locked`) -> 1,460 passed, 0 failed (CLI 33+343, core 657+144, engine 7+10,
  LSP 0+11, oracle 28+8, scan 55+29, verify 2+13, wasm 18, xtask 102, doc-tests
  0). The edge catalogue is 498 shipped ids / 411 fixture rows / 203 doc-linked
  ids.
- **Checks:** `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo xtask check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips`, `check-history`, `docs-check --verify` and
  `cargo xtask dist --check` are green.
- **Not run from the lane:** the live `dist-install` workflow (brew install,
  Scoop install, cargo binstall and `selftest --checks 2000`), the `dist-shells`
  zsh/fish/groff/mandoc/`man` steps and the `dist-pwsh` runner job need a push or
  tag; their job shape and checksum order are enforced by
  `cargo xtask check-workflows` and the new guard tests. The rc dry run
  (`v0.9.1-rcN`) is a merge-manager step.
- **Not touched:** plan files, tags, push, merge, rebase, reset,
  `tests/tiers.toml`, `fixtures/edge/*.toml` or existing test expectations.


## G-10 — v1.2.0 (2026-12-21 13:20 IST)

- Tag v1.2.0 at `fb8d13f`: includes OD-07, OD-11 distribution, 186 newly wired P0
  fixtures and 293 enforced deferred classifications (684 shipped edge ids / 561
  fixture rows / 239 doc links), plus the sanitized man pages and regenerated
  dist artifacts. Main CI run 50750755916 is green.
- README/action default set to v1.2.0; snapshots include v1.2.0.
- Remaining after v1.2.0: OD-01..OD-06, OD-08..OD-10, OD-12; 293 classified
  deferred rows; Q-2 g; P-019 note; P-035 mutation score; human P-019T/P-046/P-047.

## OD-01 (lane 57, unmerged) — certified autofix `lint --fix`

- **Base:** lane 57 at `b506a06`; target `D:\co26\target-lane57`. No push, merge,
  rebase, reset, tag or plan edit. `tests/claims.toml` gains C-48 with
  `shipped = false`; no fixture `expect` changed.
- **Acceptance command:** `cargo run --locked -p chronotary-cli -- lint --path
  examples/fix-demo --fix --dry-run --tz-crontab Etc/UTC --now
  2026-12-18T18:00:00Z` exits 1 and prints five `would fix` results (`tick.yaml`,
  `odd-days.yaml`, two in `two-jobs.yaml`, `crlf.yaml`), the `plain-empty.yaml`
  quoting refusal, three not-equal refusals (`etc/crontab` CP003 with
  2026-12-19T00:00:00Z and CP026 with 2026-12-19T03:01:00Z, `nightly.yml` CP004
  with 2026-12-19T00:00:00Z) and the pinned summary `fixes: 0 applied, 5 would
  apply, 3 refused (not equal), 1 skipped; 0 files changed; tzdata 2026f`.
- **Actual writes on a temp copy:** `fixes: 5 applied, 0 would apply, 3 refused
  (not equal), 1 skipped; 4 files changed; tzdata 2026f`, exit 1; tick.yaml,
  two-jobs.yaml, odd-days.yaml and crlf.yaml are byte-identical outside the
  replaced schedule strings; CRLF and the trailing comment survive.
- **Targeted tests:** `cargo test -p chronotary-cli --test it lint_fix` -> 10
  passed; `cargo test -p chronotary-scan --test it sarif_fixes` -> 2 passed
  (schema-validated; region 14..25); `cargo test -p chronotary-engine --test it
  fix_props` -> 1 passed (256 quirky k8s cases, at least 64 Portable, oracle
  text-parse audit equal); core `t_01_013` fixture guard passed.
- **Release suite:** `cargo test --workspace --release --locked` -> **1,467 passed,
  0 failed** (CLI 42+334, core 664+145, engine 13+11, LSP 0+11, oracle 28+8, scan
  55+31, verify 2+13, wasm 18, xtask 92, doc-tests 0).
- **Checks:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
  --locked -- -D warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace
  --no-deps --locked`, `cargo xtask check-deps`, `check-secrets`,
  `check-workflows`, `check-fixture-flips`, `check-history` and `docs-check
  --verify` are green; `docs-check` refreshed the `test_count` marker.
- **Not run from the lane:** live CI on another OS, the git push, and the human
  claim flip from `shipped = false` to `true` at merge.
- **Known limits:** the re-read-to-rename window of `write_atomic`, hard-link
  breakage by rename, Unix owner/ACL loss on replacement, and the rule scope
  (only Kubernetes/robfig get applied fixes today) are stated in README and
  docs/LINT_RULES.md §Fixes.


## v1.2.1 — build-version parity fix (2026-12-21)

- v1.2.0 deploy-smoke exposed that CLI JSON documents used `env!("CARGO_PKG_VERSION")`
  (0.1.0) while the wasm and text version used `chronotary_core::VERSION`
  (the release tag). v1.2.1 switches every CLI and scanner JSON/SARIF version field
  to `chronotary_core::VERSION`; a tag build now matches the wasm JSON byte for byte.
- No functional behavior changes beyond the reported build version.

## OD-09 supply chain — local verification (lane 60, 2026-12-21)

- **Local tools:** cargo-deny 0.22.3 `--locked check` reports `advisories ok,
  bans ok, licenses ok, sources ok` (two benign warnings: Zlib is not
  encountered by cargo-deny's feature graph, and the croner wrapper is unused
  until ST-2; exit 0). cargo-audit 0.23.0 `--deny warnings` reports zero
  vulnerabilities and zero warnings at database commit
  `6fe4086e32f60eab01f048dee05c271c9b681994`. cargo-cyclonedx 0.5.10 generated
  the `x86_64-unknown-linux-musl` SBOM and `cargo xtask sbom-check` -> OK.
- **Supply-chain document:** `cargo xtask supply-chain --deny-json ... --audit-json ...`
  wrote `docs/supply-chain.json`: deps normal 70, with_build 73, workspace 5;
  advisories 0/0, ignored 0; seven licences; unsafe tool `lexical-census`,
  `ours` 0; `repro.builds` 0 because no CI hash is recorded.
  `cargo xtask supply-chain --verify` -> OK; `--print-audit-ignores` prints
  nothing while `deny.toml` has no ignores.
- **Full suite:** `cargo test --workspace --release --locked` -> 1,481 passed,
  0 failed (CLI 33+348, core 657+144, engine 7+10, LSP 0+11, oracle 28+8,
  scan 57+30, verify 2+13, wasm 18, xtask 115, doc-tests 0).
- **Checks:** `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets --locked -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo xtask check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips`, `check-history`, `docs-check --verify`,
  `supply-chain --verify` and a `repro-compare` fixture (2/2 equal) are green.
  `check-history` prints the existing large-commit warnings and exits 0.
- **Not run from the lane (CI-only):** the `ci.yml` `supply-chain`, `repro-a`,
  `repro-b` and `repro-compare` jobs and the `release.yml` `repro-check` and
  publish SBOM steps need a push or tag. `docs/supply-chain.json` therefore keeps
  `repro.builds = 0` and an empty hash/run URL; no two-runner hash is claimed.
  The OD-09.T7 throwaway-branch negative run is also CI-only. Their shape is
  guarded by `cargo xtask check-workflows` and the new guard tests.
- **Not touched:** plan files, tags, push, merge, rebase, reset,
  `tests/tiers.toml`, `fixtures/edge/*.toml` or existing test expectations.

## OD-06 (lane 61) — coverage gate and `/coverage/` report

Lane base `1fb6955`; verification with `CARGO_TARGET_DIR=D:\co26\target-lane61`.
This is a lane record, not a merge record.

- **Measured locally (debug, same features as `cargo test --workspace --locked`):**
  `cargo-llvm-cov 0.9.3`, `rustc 1.98.0`, 103 measured files.
  `chronotary-core` 17,365 of 19,279 product lines = **90.07 %** (9,007 bp);
  `chronotary-oracle` 1,223 of 1,298 = **94.22 %** (9,422 bp). Every measured
  file is at or above the 70.00 % floor; exclusions are empty. All-line figures
  for the snapshot are core 25,438 of 27,461 (92.63 %) and oracle 1,675 of 1,750.
  The full HTML tree was 5.6 MB, over the 3 MB budget, so the CI command and the
  documented local command use `--uncovered-only`; the rendered tree is 837,085
  bytes over 101 pages.
- **Negative gate probes:** before the coverage sweep, the same command failed
  with `chronotary-core: 89.84 % < 90.00 % (product lines, 17321 of 19279)` and
  named the five files with the most uncovered product lines; an earlier run at
  88.87 % also failed the per-file floor for `decide/mod.rs`, `decide/span.rs`,
  `ir/origin.rs` and `ir/year.rs`. Unit tests cover the E1-style message, E3/E4,
  E8, E9, E10, E11, E13 and E14 rules; the throwaway-branch CI negative run is
  not run from this lane (no push).
- **Gate implementation:** `xtask/src/cov_gate.rs` (LCOV parser, Windows/Linux
  root stripping, duplicate-line max, test-module masking, code-after-test
  failure, unmeasured-file rule, per-file floor, basis-point arithmetic,
  `chronotary/coverage/v1`, `--check-json`); `xtask/src/cov_site.rs` (static
  HTML/CSS report, escaping, CSP-first head, deterministic output, 3 MB budget
  and `--uncovered-only`); `.config/coverage.toml`; `docs/coverage.json`;
  generated `docs/COVERAGE.md`; `facts.json` gains
  `coverage{core_bp, oracle_bp, commit}`; markers `cov_core`, `cov_oracle` and
  `cov_exclusions`.
- **Convention repair:** `crates/chronotary-core/src/ir/mod.rs` had the
  feature-gated `mod serde_impl` after `mod tests`; it was moved before the
  test module so the unit-test module is last. No test logic or assertions
  changed.
- **Tests added:** OD-06.T1..T9 as `t_06_001`..`t_06_009`, the structural CI
  guard `t_06_010` and the claim/catalogue test `t_20_027`; core coverage sweep
  tests `t_06_011`, `t_06_012`, `t_06_013`, `t_06_014`, `t_06_015` exercise
  anchored/once/zoned decisions, finite-span never/rare, lint-id and year-set
  helpers. `tests/claims.toml` ships C-43 with T9/T3/T4/T-20-027.
- **CI:** `ci.yml` job `coverage` runs on push and pull_request on
  ubuntu-24.04 with `llvm-tools-preview` and `cargo-llvm-cov@0.9.3`, uploads
  `coverage-site`; `site` needs `coverage` and downloads it into
  `out/site/coverage` before `facts` and `web-check`; `pages` and `release` are
  gated on `coverage`; `deploy-smoke.sh` fetches `coverage/index.html` and
  `coverage/coverage.json` and checks the CSP and commit. `check-workflows`
  enforces the job, commands, artifact, dependency order and Pages gate.
- **A-41 gap (recorded, not hidden):** the summary-only mode
  `cargo xtask cov-gate --summary FILE` still implements the P1 A-41 all-line
  thresholds (core 95 %, oracle 90 %, cli/scan 85 %), but this base is below
  them (core 92.63 %, scan 83.92 % on the snapshot). The OD-06 coverage job
  enforces the product-line gate only; the A-41 check remains available as a
  diagnostic and no all-line threshold is claimed.
- **Checks:** `cargo test --workspace --release --locked` -> 1,483 passed,
  0 failed (the run before the last added coverage-sweep test; the final core
  lib binary with that test, 662 tests, and the coverage run are green); a
  final release rerun was blocked on the shared cargo package-cache lock and
  cancelled. `cargo fmt --all -- --check`, `cargo clippy --workspace
  --all-targets --locked -- -D warnings`,
  `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo xtask check-deps`, `check-secrets`, `check-workflows`,
  `check-fixture-flips`, `check-history` and `docs-check --verify` are green.
  `cargo xtask cov-gate --check-json docs/coverage.json` is green.
- **Not run from the lane:** the live GitHub Actions `coverage`/`site`/`pages`/
  `deploy-smoke` runs and the throwaway-branch negative run need a push or
  merge; their shape is enforced structurally by `check-workflows` and the
  OD-06 unit tests, and the local site build was checked separately.
- **Not touched:** plan files, tags, push, merge, rebase or reset; no fixture
  `expect` changed; the README coverage numbers come from the local run at the
  base commit and will be refreshed from a green `main` artifact on merge.


## v1.3.0 — final integrated checkpoint (2026-12-21)

- Includes OD-01 certified lint --fix (C-49), OD-06 product-line coverage gate
  and /coverage/ report (C-43), OD-07 GitHub annotations/multi-path scan/pre-commit,
  OD-09 supply chain/deny/audit/SBOM/reproducibility (C-50), OD-10 The Chronotary
  Book under /book/ (C-51), OD-11 distribution (C-48), 186 newly wired P0 fixtures
  with 293 enforced deferred classifications, all P2/ST surfaces and the v1.2.1
  build-version parity fix.
- Final CI must be green before the tag; root Pages must be redeployed to v1.3.0;
  liveness v1.3.0 and trap-demo @v1.3.0 are the final checks.
- Not shipped: OD-02, OD-03, OD-04, OD-08 (benchmarks, over budget), OD-12,
  the 293 deferred P0 ids, Q-2 g, P-019 rare-DST note, mutation score, human
  P-019T/P-046/P-047 gates. OD-05 mutation merge/report infrastructure is on main
  but no score is claimed.


## v1.4.0 — OD-02/03/04 integrated (2026-12-21)

- Adds OD-02 real-world corpus study (C-52), OD-03 differential fuzzing and
  stable replay (C-53), OD-04 Kani bounded proof harnesses (C-54, pending CI run).
- OD-08 benchmarks and OD-12 systemd oracle are complete on local lanes but are
  not merged in v1.4.0; their claims/results are unclaimed.
- Final checks: docs-check, CI, tag v1.4.0 release, root redeploy, liveness,
  trap demo @v1.4.0.
