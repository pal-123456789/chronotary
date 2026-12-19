# Changelog

All notable changes to Chronotary. The package version is `0.1.0`; there is no release
tag yet and no release assets are published. Dates are the 72-hour build window
(18-21 December 2026).

## [0.1.0] — 2026-12-19 (checkpoint; not tagged)

This checkpoint is current through G-02, the P-006/P-007/P-010 merges and the P-012 S1
query-generator merge (`ff056b1`). The final judge path, screenshots and release notes
arrive at P-045a/P-033+.

### Added

- **P-000 / G-01 (2026-12-18):** Rust workspace, locked dependency pins, CI test/lint
  legs, placeholder Pages site and probe artifacts (`d61de1e`, `4745107`, `916f60c`;
  CI run 50357120546).
- **P-001:** core contracts — error/warning code registry (72 errors, 12 warnings),
  spans, escaping, limits, precheck, cursor, field scanner and hints (`e09a0a4`).
- **P-002:** independent oracle model, civil-date math and matcher; Python
  `datetime` cross-check (`f9c0b4c`, `a8aebdd`).
- **P-003 / P-003B:** IR bitsets, day/year/origin types, canonical keys and
  `to_dialect_text` (`d33cb8f`, `14484dd`, `015421a`).
- **P-004 / P-004B:** CLI shell, clap exit mapping, caret/JSON rendering, stable exit
  codes and the parse seam (`3d0d193`, `fccd106`).
- **P-005 and G-02:** vixie/cronie parser, macros, parse dispatch, the connected
  `parse` command, the manual parse/v1 `ir` object and 40 EC-VIX/EC-MAC/EC-LEX fixture
  rows; 48 `dialect_vixie` tests at G-02 (`84a056d`, `8007721`, `701a4be`, `b9cf08e`).
- **P-010:** strict POSIX parser and E021 refusals, grammar-driven proptests, and the
  ST-4 E204 refusal with its shipped-runtime hint (`bd0b5e1`, `eef4996`, `b735f97`). The
  parse fixture file now has 46 rows (EC-VIX-042 and EC-POSIX-001..005 were added).
- **P-006:** the independent UTC-stepping oracle (`zone`, `step`, `adapter`, `rows`,
  `explain`), the core `Certifier`/`CertifyError`, the engine `OracleCertifier` bridge,
  `xtask check-deps`, warn-only `xtask smells` and the CQ-11 `docs/CONTRIBUTING.md`
  block (`0b846d2`, `dfd4051`, `ba758fc`, `7dd7c5a`, `6c1fca0`).
- **P-007:** Hinnant civil-day arithmetic, the 400-year cycle, day-rule masks, the
  146,097-bit DaySet, finite-span lists and the crate-internal canonical day key;
  45 calendar tests (merged at `0687b8f`; the calendar docs are in `ee7509d`).
- **P-012 S1:** seeded oracle query generation with `xtask gen-queries`; 13,312 query
  rows under `fixtures/oracle/queries/` — accept 1,500, dst 4,112, k8s 2,000, quartz
  2,500 (including the EC-QZ-079 row), rare 200 and vixie 3,000. The Python harness,
  its answers and CK-17-1 are P-012 S2 and are still in progress (`ff056b1`). P-012 S1
  adds no new Rust tests; the rows are generated and evidenced, not snapped.
- **Documentation:** `docs/ERROR_CODES.md` generated from `codes!` and checked by
  T-01-064 (`6961735`), `docs/GATES.md` G-01/G-02/P-006/P-007 records, the P-006/P-007
  `docs/ARCHITECTURE.md` file maps, `docs/DECISIONS.md` through P-010/P-006/P-007,
  `docs/CONTRIBUTING.md` and `NOTES-FOR-HUMAN.md` (`d545d46`).

### Changed

- The vixie parser now returns E022 for an unknown macro with a `@daily` hint, and the
  CLI prints escaped control characters and stable exit classes.
- The oracle's fold probe is a one-day window (`FOLD_PROBE_SECONDS = 86_400`), with
  probes at -24 h, -8 h, -2 h, +2 h, +8 h and +24 h. T-11-043 asserts the measured
  widest bundled fold instead of the plan's two-hour bound.
- `xtask smells` scopes its counts to crates and lists files over 400 lines; it is
  warn-only and exits 0.
- Error and warning templates are documented in `docs/ERROR_CODES.md`; the A-16
  STRETCH note is included there.

### Fixed

- `b9cf08e`: the `#[cfg(unix)]` invalid-UTF-8 test helper now compiles on
  Linux/macOS (the Windows-only local run had hidden it).
- `6c1fca0`: xtask satisfies the workspace clippy lints without weakening the
  `smells`/`check-deps` behaviour.
- The G-02 CI history: the first `701a4be` run failed at `actions/checkout` because
  several runners could not connect to github.com:443; the rerun exposed the Unix-only
  helper above. The fixed run 50379781598 had the site, lint, Ubuntu and Windows legs
  green; the macOS-stable leg was runner-cancelled, not a test failure.

### Known issues and plan findings

- **MOD-11 fold claim:** the plan's "no fold wider than two hours after 1970" is false
  in tzdata 2026f. The measured widest fold is 25,200 s (7 h) at Antarctica/Vostok
  (1994-01-31T17:00Z); Antarctica/Casey has a 3 h fold (2010-03-04T15:00Z). The code
  follows the evidence; the ruling request is in `NOTES-FOR-HUMAN.md`.
- **MOD-07 W5:** `year_off: 26` for February 2027 conflicts with `year_off = y - 2000`
  (the table/test use 27); see `NOTES-FOR-HUMAN.md`.
- **MOD-03 T-03-072:** the plan expects a lower-case `mon` hint; the shared cursor and
  T-01-071 emit `MON`. Production code is unchanged; the conflict is recorded in
  `docs/DECISIONS.md`.
- **Not merged at this checkpoint:** P-008 (decider, `eq`/`never`, `selftest` skeleton),
  P-009, P-011, P-012 S2 (Python harness/answers/CK-17-1), P-013, P-014, P-015, P-016,
  P-016T, P-017, P-018, P-019, P-030 and later P0/P1 steps. G-03 has not been reached.
  P-008 is next (lane 5).
- **Not shipped (STRETCH):** Debian/Vixie4 quirks, AWS EventBridge Tier B, Spring,
  systemd Tier C, LSP, macOS release legs, Node oracle harnesses and the playground
  heatmap/timeline. The shipped surfaces refuse loudly (E034/E204); no STRETCH claim
  is made.

## Links

- [README](README.md) — the current checkpoint and the run commands.
- [docs/GATES.md](docs/GATES.md) — gate records and reproduction commands.
- [docs/DECISIONS.md](docs/DECISIONS.md) — decisions and plan-conflict notes.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — the file map and invariants.
- [docs/ERROR_CODES.md](docs/ERROR_CODES.md) — the generated code registry.
- [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md) — the requested rulings.
