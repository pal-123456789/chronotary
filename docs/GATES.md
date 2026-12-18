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
