# Chronotary

**Code Olympics Winter 2026 · Discipline: PRECISION**

Chronotary is being built as a notary for cron: an answer about when a schedule fires
should come with a proof, a certified counterexample, or an honest "I cannot decide".

> **Current checkpoint, not the final submission README.** This file is current through
> G-02, the P-006/P-007/P-010 merges and the P-012 S1 query-generator merge (`ff056b1`),
> with P-008/P-011/P-012 S2/P-013/P-014/P-016/P-016T in progress. The final judge path,
> screenshots, claim table and final measured counts are added at P-045a. The
> equality/`never`/`selftest` commands are **not shipped yet** (P-008 is next, in lane 5).

## Run the tests

The full local gate is one command:

```text
cargo test --workspace --locked
```

The other locked checks are:

```text
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all --check
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
cargo run --locked -p xtask -- check-deps
cargo run --locked -p xtask -- smells
```

The seeded oracle-query set is regenerated with:

```text
cargo run --locked -p xtask -- gen-queries
```

At the `d545d46` checkpoint the test run was: 184 core, 22 oracle, 2 engine, 3 xtask,
20 CLI unit and 20 CLI integration tests; the CLI driver runs 46 parse fixture rows.
The generated registry has 72 error codes and 12 warning codes. P-012 S1 added the
13,312 generated query rows described below and no new Rust tests. Commands and gate
records are in [docs/GATES.md](docs/GATES.md).

## Current checkpoint

- **G-02 is GREEN locally:** the vixie/cronie parser, the `parse` command, the parse/v1
  JSON document and 40 EC-VIX/EC-MAC/EC-LEX rows (gate commit `b9cf08e`).
- **P-010 merged:** strict POSIX parsing, grammar proptests, the ST-4 E204 refusal and
  six more parse rows (46 total).
- **P-006 merged:** the independent UTC-stepping oracle, its policy rows, the
  `OracleCertifier` bridge, `xtask check-deps`, `xtask smells` and the CQ-11
  `docs/CONTRIBUTING.md` block.
- **P-007 merged:** the Hinnant civil-date math, the 400-year cycle, day-rule masks, the
  146,097-bit DaySet, finite-span lists and 45 calendar tests.
- **P-012 S1 merged:** seeded oracle query generation (`xtask gen-queries`) with 13,312
  query rows under `fixtures/oracle/queries/` — accept 1,500, dst 4,112, k8s 2,000,
  quartz 2,500 (including EC-QZ-079), rare 200 and vixie 3,000 (`ff056b1`). The Python
  harness, its answers and CK-17-1 are P-012 S2 and are still in progress.
- **P-008 is next and not merged:** the decider, `eq`/`never`, and the `selftest` skeleton
  (lane 5). G-03 has not been reached.
- The CI/Pages history and the G-02 CI caveat (the macOS-stable leg was runner-cancelled;
  the Linux/Windows and lint legs were green) are recorded in [docs/GATES.md](docs/GATES.md).

## What works now

| Surface | State at this checkpoint |
|---|---|
| Parser | vixie/cronie and strict POSIX; macros; the 46 parse rows |
| IR | parse/v1 JSON `ir` object, canonical keys and `to_dialect_text` |
| Calendar | `cal/civil`, `cycle`, `dayrule`, `dayset`, finite-span lists |
| Oracle | UTC-stepping oracle, its own policy rows, gaps/folds and trace |
| Engine | `OracleCertifier` bridge between the core and the oracle |
| CLI | `parse`, `--version`, stable exit codes, JSON and caret rendering |
| xtask | `check-deps`, the warn-only `smells` sweep and the seeded `gen-queries` generator |
| Registry | 72 errors + 12 warnings, generated in [docs/ERROR_CODES.md](docs/ERROR_CODES.md) |

Try the parser:

```text
cargo run --locked -p chronotary-cli -- --version
cargo run --locked -p chronotary-cli -- parse '*/15 9-17 * * 1-5' --format json
cargo run --locked -p chronotary-cli -- parse '0 0 */2 * sun' --format json
cargo run --locked -p chronotary-cli -- parse --dialect posix '0 0 1,15 * 1'
cargo run --locked -p chronotary-cli -- parse '@Daily'
cargo run --locked -p chronotary-cli -- parse '0 0 * * *' --runtime debian
```

The last two are intentional refusals: E022 with the `@daily` hint, and E204 because
Debian is ST-4 and is not shipped.

## Not merged yet

`eq`, `never` and `selftest` (P-008); zoned and finite-span decisions (P-018/P-019);
the Quartz, GHA and K8s parsers (P-011/P-013); the P-012 S2 Python harness, its answers
and CK-17-1; the Go/Java oracle harnesses and comparator (P-014/P-015); the scanner and
reporters (P-031); lints (P-030); translate (P-020); wasm and the judge page
(P-009/P-040); the LSP (P-067/ST-8); the full selftest (P-032); release assets (P-033+).
The AWS, Spring and systemd parsers are STRETCH and are not shipped. No claim is made
for any of these until they are merged and tested.

The P0 Quartz/GHA/K8s parser tests arrive with P-011/P-013; the dispatch currently
refuses `quartz`, `gha`, `k8s`, `aws`, `spring` and `systemd` with E034. Debian and
Vixie4 are refused with E204 until ST-4.

## Main decisions

- The read-only plan folder is binding. A-52 is applied literally: gates are deadlines,
  plan contradictions go to `NOTES-FOR-HUMAN.md`, and no expected value is copied from a
  run or used to hide a failing case.
- The core has no I/O and never reads the clock. The oracle is independently implemented
  (no core/jiff/chrono/chrono-tz) and certifies the core. The engine is the only join
  point; CLI and wasm reach the engine.
- The parser follows the vixie/cronie and strict POSIX grammars; the parse/v1 `ir` shape
  is the manual MOD-02 §5 object; the 46 fixture rows carry evidence and a derivation.
- ST-4 is refused, not approximated: Debian and Vixie4 return E204 and no quirks are
  implemented. The R-5 parse helper is listed in `docs/ARCHITECTURE.md`.
- `docs/ERROR_CODES.md` is generated from the `codes!` table; T-01-064 checks every code
  appears. `docs/CONTRIBUTING.md` holds the CQ-11 convention block.
- Plan findings: the oracle found that MOD-11's "no fold wider than two hours after 1970"
  claim is false in tzdata 2026f (7 h at Antarctica/Vostok, 3 h at Antarctica/Casey); the
  oracle uses a one-day probe and T-11-043 asserts the measured folds. MOD-07 W5's
  `year_off: 26` is inconsistent with `year_off = y - 2000` (the table/test use 27).
  MOD-03's lower-case `mon` hint conflicts with the shared upper-case `MON`; the code
  keeps `MON`. The rulings are requested in [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md).
- The final README at P-045a will carry the complete judge path, claim table and
  measured counts; this checkpoint README lists only merged surfaces.

## Limits and cases we do not handle

- Debian and Vixie4 runtime acceptance is not shipped; E204 is proved by
  `runtime_switches_are_refused_until_st4` and fixture `EC-VIX-042`.
- The hostile EC-HOST 1-37 suite (`T-01-030..050`) and the K8s NBSP row (`T-01-072`) are
  pending. The current hostile checks are the 4097-byte E002, ESC E003, tab and
  no-panic property `t_01_063_parse_never_panics`; the CLI parse rows are run by
  `edge_driver::parse_fixture_rows_match_the_cli_parse_command`.
- The unshipped dialects (`quartz`, `gha`, `k8s`, `aws`, `spring`, `systemd`) are refused
  by the E034 branch in `crates/chronotary-core/src/dialect.rs`. The P0 Quartz/GHA/K8s
  parser-level tests arrive with P-011/P-013; the AWS, Spring and systemd parsers are
  STRETCH and are not shipped. Until then no parser claim is made for them.
- Deciding equality, `never`, overlap or subset is not shipped at this checkpoint
  (P-008/P-018/P-019); no such claim is made.
- The final judge path and the 8 tests to read first (`tests/README.md`) arrive with
  P-045a; the checkpoint's 46 parse rows and the module tests are the current evidence.

## Not shipped (STRETCH)

Debian/Vixie4 quirks, AWS EventBridge Tier B, Spring, systemd Tier C, the LSP, the macOS
release legs, the Node oracle harnesses and the playground heatmap/timeline are not
shipped. The shipped surfaces refuse loudly: E034 for unshipped dialects and E204 for
Debian/Vixie4. No STRETCH claim is made.

## How AI was used

- The implementation, tests, fixtures and documentation were written with the DeepSeek
  Harness coding agent under the human owner's direction.
- The human set the product, the Precision lane, the binding plan and the deadlines, is
  responsible for the final review, and makes the plan rulings.
- The AI read the read-only plan folder and the pinned API cheatsheet; it did not copy
  third-party code. The plan folder is not part of this repository.
- Merged features are covered by tests or fixtures; the gate/decision notes record what
  was run, and gaps are listed under Limits. No measured claim is invented.
- No percentage of AI involvement is claimed here; the human owner is responsible for the
  submission, the final review and the remaining rulings.

## Documentation

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — the file map and the invariants.
- [docs/DECISIONS.md](docs/DECISIONS.md) — the decisions and the plan-conflict notes.
- [docs/GATES.md](docs/GATES.md) — the gate records and commands.
- [docs/ERROR_CODES.md](docs/ERROR_CODES.md) — the generated 72 + 12 registry.
- [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) — the CQ-11 convention block.
- [docs/DIVERGENCES.md](docs/DIVERGENCES.md) — the divergence log.
- [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md) — requested plan rulings and the smell sweep.

Live (G-01 placeholder): <https://pal-123456789.github.io/chronotary/>. There is no
release tag yet. The repository is <https://github.com/pal-123456789/chronotary>.

## License

MIT OR Apache-2.0; see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
