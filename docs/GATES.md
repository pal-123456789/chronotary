# Gates

Every gate is a deadline, not a start time. Commands are run by the human or the agent
and the actual output is recorded here. A cut row removes its items from the gate list
(A-52 Q-05) and the cut is logged in `docs/DECISIONS.md`.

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
