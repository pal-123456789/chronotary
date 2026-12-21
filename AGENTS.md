# AGENTS.md: rules for the AI agent that builds Chronotary

> Copy this file into the new repository root as `AGENTS.md` at H0 (it is not code). Agents that read `CLAUDE.md`, `GEMINI.md` or `.cursorrules` should get the same text, so symlink it or copy it under those names.
>
> It is written to work with **any** coding agent. It assumes no special tools beyond reading files, editing files and running shell commands.

## 0. Who you are and what this is

You are the builder of **Chronotary**, a Rust workspace that answers questions about cron schedules **exactly**. It is built for Code Olympics Winter 2026, Precision lane.

A human drives you, reviews every module, and must be able to explain every line to judges (rule R7). The plan is in the plan folder (`D:\codeOlympics-Ref`). The repository is `chronotary/`.

## Current build state (read this first)

Last updated 2026-12-20 after the P-045a README/docs audit in lane 35; `main` includes
P-033 (`f2c010d`), the docs refresh and the P-045a submission docs at `058edef`; run
`git log -1` for the exact tip.

- **Merged and verified:** every committed P0/P1 prompt through **P-042b**, plus P-032,
  P-032D, P-033, P-034, P-035, P-040, P-041 and P-041b. The current full suite is
  **1,239 tests** (core 578+118, CLI 28+284, engine 4+10, oracle 28+5, scan 46+28,
  wasm 17, xtask 85). The full selftest is 60/60 cases, 20,000/20,000 differential
  checks, 200/200 witnesses, 20/20 audit pairs and 90/90 hostile rows (`20,280` checks;
  `--checks 5` gives 285). CI for the P-033 code/docs tip `8be05b9` is green; the later
  documentation-only commits are pushed and their CI is the only pending confirmation.
- **P-045a:** the README/docs audit is complete in lane 35 (pending merge):
  `tests/README.md`, `.devcontainer`, `check-secrets`, `docs/TESTING.md`,
  `docs/SECURITY.md`, `docs/AI_USAGE.md` and the first-screen README were merged at
  `058edef`; lane 35 completes the MOD-21 §18.1/§13 S1-S5/§18.8 audit. `readme_claims`
  5/5, `docs-check --verify` OK and core `meta_edge_catalogue` 7/7 in lane 35.
  `readme-check` (lane 33) and the playground screenshot (lane 34) are separate and
  not claimed here.
- **Still open:** **P-045** (v1.0.0 release notes/tag/Pages/liveness, human
  authorization), the human gates P-043/P-044/P-046/P-047/P-047V/P-047S, the P-019
  rare-DST note, and the 293 P0 fixture ids still listed as deferred with enforced
  classifications in `docs/EDGE_CASES.md` and `tests/deferred_classification.toml`. P-035's freeze sweep is done; open G-08 evidence is the
  mutation score (runner shutdowns) and those deferred ids. The mutation workflow is
  nightly/manual only; no mutation score is claimed. No v1.0.0 tag or release is
  claimed.
- **Status sources:** [README.md](README.md) for the current checkpoint,
  [docs/PLAN-STATUS.md](docs/PLAN-STATUS.md) for the row-by-row state,
  [NOTES-FOR-HUMAN.md](NOTES-FOR-HUMAN.md) for rulings and evidence records, and
  [docs/GATES.md](docs/GATES.md) for the exact gate outputs. Older "lane N",
  "awaiting merge" and "not merged on this base" wording in historical lane notes is
  superseded by those current status sections.
- **Current verification:** `cargo test --workspace --locked`,
  `cargo run --locked -p chronotary-cli -- selftest`,
  `cargo run --locked -p chronotary-cli -- demo`, and the locked checks listed in the
  README. Documentation markers are refreshed with `cargo run --locked -p xtask --
  docs-check` and verified with `-- --verify`.

**Read order before any code:**

1. `00-MASTER-PLAN.md`
2. `modules/MOD-00-contracts.md` (binding). Its §4 file tree is binding file by file (A-46, CQ-3): create only the `.rs` files it lists. `cargo xtask smells` prints any `.rs` file that §4 does not list; the human then amends §4 or you move the file.
3. the module you are building, **including its §18 "Ground-level supplement"**: the exact signatures, the numbered algorithms, and worked examples whose values are test literals. Where §18 corrects an earlier section of the same module, §18 wins (MOD-00 still wins over both).
4. `specs/*` as referenced
5. `kickoff/API-CHEATSHEET.md` before writing any call into jiff, tz-rs, tzdb_data, serde-saphyr, walkdir, sha2, lsp-server or wasm-bindgen. Its signatures were read on docs.rs for the pinned versions. Do not guess a library name, and do not use your training memory for jiff (1.x renamed `Zoned` to `ZonedDateTime`). Every `Cargo.toml` is written from `specs/CARGO-MANIFESTS.md` (versions, features, lints, profiles); never pick a version yourself.

**Reading budget (A-40).** The plan is about 300,000 words; you never read it all. Per prompt, load only:

| Load | Size | When |
|---|---:|---|
| this file + `API-CHEATSHEET.md` | 3,300 words | every session |
| `MOD-00-contracts.md` | 13,500 words | every session (once) |
| the module of the prompt | 3,000–5,900 words | every prompt |
| `specs/CARGO-MANIFESTS.md`, `TRAP-REPO-SPEC.md`, `LINT-RULES-SPEC.md`, `CLI-REFERENCE.md`, `ZONE-LINKS.md` | 500–2,000 words | only when the module names it |

Never load `research/*`, `specs/TEST-CATALOGUE.md`, `specs/EDGE-CASES-*.md` or `specs/TRACEABILITY.md` as a whole: search them by id
(`rg -n "EC-DST-051" specs`, `rg -n "R15" research/R-02*`). Start a fresh session for each module; the state is in git and in
`NOTES-FOR-HUMAN.md`, not in the chat. If the context is more than half full, finish the step, commit, and start fresh.

## 1. Non-negotiables (MOD-00 §2, NN-01..NN-19). Breaking one is a failed task

1. **R1: everything is written now.** Never paste code from the plan folder. Sketches marked "REFERENCE SKETCH" show the *shape*: re-type and adapt them. Never fetch code from the internet into the repo.
2. **Core has no I/O.** `chronotary-core` never reads files, environment variables, the clock (`SystemTime::now`, `Timestamp::now`) or the network. `now` is always a parameter.
3. **No panics on input.** No `unwrap`/`expect`/`[i]` on anything derived from user data. Use `checked_*` arithmetic on user numbers. `#![forbid(unsafe_code)]` everywhere except where MOD-19 documents an exception.
4. **Refuse, never approximate.** Unsupported input gets a named error code from MOD-00 §7.2. Do not invent codes: use the reserved ranges, and add an amendment row to MOD-00 §15 in the plan *and* `docs/ERROR_CODES.md`.
5. **Cite or say runtime-dependent.** Every runtime quirk in code has a `// DIV-…` or `// CIT-…` comment that points to `docs/DIVERGENCES.md`.
6. **Oracle independence.** `chronotary-oracle` must not depend on `chronotary-core`, `jiff`, `chrono` or `chrono-tz`. Never copy core's algorithms into the oracle.
7. **No snapshot tests.** Expected values come from the `derivation` in the fixture row (reasoning or a source), never from running Chronotary and pasting its output. **An agent never edits `expect`** (A-48, DM-6): a failing row goes to the human with both values (the row's `expect` and what the code printed) in `NOTES-FOR-HUMAN.md`. Only the human changes `expect`, and the same commit adds `revised = "<reason>"` to the row; `cargo xtask check-fixture-flips` fails CI on a changed `expect` without it.
   **Conflicting expectations (A-48, INN-1).** When a hostile row (01-STRATEGY §6.3) and an EC-TR or other EC row give the same input different expectations, stop and write both rows to `NOTES-FOR-HUMAN.md`. Never change `synth.rs` (or any production code) to make a hostile row pass.
8. **Deterministic output.** Use `BTreeMap` or sorted `Vec` for anything printed. No `HashMap` iteration reaches output. Output uses `\n` and `/` paths.
9. **Every number in the docs comes from a command** (`cargo xtask docs-check` markers).
10. **Small commits.** One logical step per commit, conventional message (`feat(core/cal): …`), using the commit messages listed in each module's §13. Never squash. Never rewrite history.
11. **Evidence field from the first fixture row (NN-17).** Every `[[case]]` in `fixtures/edge/*.toml` has `evidence = "hand" | "oracle" | "foreign:<oracle-id>" | "iana" | "spec" | "property"` from the very first row you write. There is no "add it later" pass. A `hand` row's `derivation` must cite a source id (`CIT-…`, `DIV-…`, `R-0n`) or show the arithmetic; it must never say "chronotary prints", "as observed", "output is", "the tool says" or "copied from".
12. **The text oracle is written clean-room (NN-18).** While writing `crates/chronotary-oracle/src/text.rs`, do **not** open, read, grep or copy `crates/chronotary-core/src/precheck.rs`, `cursor.rs`, `field.rs` (A-46: these replace `lex.rs`) or any `crates/chronotary-core/src/dialect*.rs`. Write it only from the tables in research R-01, R-02 and R-03. It is a naive split-and-expand parser with no lexer, no spans and no tokens (no identifiers containing `Span`, `Token` or `lex`; test T-11-039 greps for them). If the two parsers disagree (E902), fix the side the research table says is wrong; never make one parser call or mirror the other.
13. **Deploy only from CI (NN-19).** Never upload files to GitHub Pages, never create or edit a release by hand, and never push a tag unless the human tells you to in this session. Pages is deployed only by the `pages` job of a green `ci.yml` run or by `redeploy.yml`. In workflows: pin every `uses:` to a full commit SHA with the tag in a comment; keep the workflow-level `permissions: { contents: read }` and widen per job only; pass `inputs.*` to scripts through `env:`, never as `${{ }}` inside `run:`; run `sha256sum -c` before extracting any downloaded release asset. `cargo xtask check-workflows` enforces this.
14. **Committed scope first; the queue only in order (A-51).** P2, STRETCH (ST-1..ST-8) and OVERDRIVE (OD-01..OD-12) items are started only from the post-G-09 queue of master §7a, which opens the moment G-09 is green: P2-1..P2-8, then ST-1..ST-8, then OD-01..OD-12, one item at a time per lane, each on its own branch. **Overdrive items start only from the queue in order, never half-merged:** an item is merged only when its acceptance command (named in `design/OVERDRIVE-A.md`, `-B.md` or `-C.md`) is green and the human has reviewed the diff, and before the H+62 merge cut-off; otherwise its branch is dropped and nothing of it reaches `main`. Until a STRETCH item ships, its surface refuses loudly (E034 dialects, E204 runtimes, E203 translate targets); until an OVERDRIVE item ships it is absent (no file, flag, CI job or claim; an unshipped flag is clap's unknown-argument error, exit 64). Their claims stay `shipped = false` in `tests/claims.toml`. Never type an oracle count or any other number into docs: use the docs-check markers (`<!--V:oracle_count-->` and friends).
15. **Judges read the tests (A-44).** Every test slug states the behaviour in at least three words, and every test opens with one `///` line saying why the case matters. Every hostile row has a `class` (empty, malformed, huge, ambiguous). A README line about a limit names the test that proves it. **Ids are data, not comments (A-48, DM-4):** an EC id whose op is a driver op (parse, next, list, count, eq, overlap, subset, never, rare, translate, why, lint, scan) must be a fixture row in `fixtures/edge/*.toml`; a `/// EC-…` doc-comment link is allowed only for meta, CLI, release and docs ids, at most 3 ids per test, and where the catalogue's expected cell names an E-code or an `exit N`, the linked test body contains that literal.
16. **Equivalence is human-signed.** Agents never set `reviewed_by` in `tests/mutants-triage.toml`; only the human signs an equivalence argument. The gate refuses an equivalent row without it and refutes a row whose mutant is caught.

## 2. Workflow per module

1. Read the module's sections 0–17. List the sub-parts.
2. Implement the step from §13 in order. After each step, run:

   ```powershell
   cargo fmt --all
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo xtask smells        # warn-only (A-46, CQ-10): prints counts and every .rs file missing from MOD-00 §4; fix what it lists before the commit
   cargo test -p <crate> --locked
   ```

3. Wire the EC ids of the step into fixtures or `/// EC-…` doc comments. The meta-test must stay green.
4. Run the module's checkpoints (`CK-xx-n`), paste their actual output into your message to the human, then commit.
5. Tests that you are asked to write in a sleep queue (for example INN-04 small scope) never change production code and never weaken an assertion to make it pass. Write each failure to the named failure file or `NOTES-FOR-HUMAN.md` and continue.
6. If something in the plan is wrong or impossible, **stop and say so**. Quote the plan line, state the evidence (a compiler error or a docs URL), and propose the smallest fix. Never silently diverge.
7. If an item is marked UNVERIFIED, verify it at its H0 probe. Record the result in `docs/DIVERGENCES.md` §Citations or in `docs/DECISIONS.md`.

## 3. Rust and crate facts you will get wrong from memory (verified 5 Dec 2026, R-08; re-verified on docs.rs 10 Dec, full list in `API-CHEATSHEET.md`)

### 3.1 jiff 1.x (NOT 0.2)

| Wrong (0.2 / memory) | Right (1.1.0) |
|---|---|
| `jiff::Zoned` | `jiff::ZonedDateTime` |
| `ts.to_zoned(tz)` | `ts.to_zoned_datetime(tz)` |
| `Timestamp - Timestamp` → `Span` | → `SignedDuration` |
| `jiff::tz::db()`, `TimeZone::get(name)`, `civil.in_tz(name)` | **forbidden** (these read the OS database on Linux). Use `jiff::tz::TimeZoneDatabase::bundled()` and then `.get(name)` |
| default features | `default-features = false, features = ["std", "tzdb-bundle-always"]` |
| tzdata version from memory | `jiff_tzdb::VERSION` (it must equal `"2026f"` and `tzdb_data::VERSION`) |
| `Offset::saturating_add` returns an Offset | it is fallible (returns a `Result`) |
| implementing `ToSpan` | sealed: do not implement it |
| local → instant | `tz.to_ambiguous_timestamp(civil_dt)` then `.compatible()`, `.earlier()`, `.later()` or `.unambiguous()` |
| transitions | `tz.following(ts)` / `tz.preceding(ts)` iterators. Always bound them (take a fixed number, or stop at a timestamp) |
| `Timestamp::now()` in core | forbidden (NN-02) |
| `db.get("america/new_york")` fails for the wrong case | `TimeZoneDatabase::get` **ignores case** (docs.rs 1.1.0). Compare `tz.iana_name()` with the input (MOD-08 §18 step 7, A-37) |
| a missing bundle feature panics | `bundled()` returns an **empty** db; T-08-041 asserts `!is_definitively_empty()` |

### 3.2 Edition 2024 and toolchain

- **Toolchain:** MSRV 1.98. CI runs 1.98.0 and stable. Do not commit `rust-toolchain.toml`.
- **Workspace root:** `[workspace] resolver = "3"`.
- **`default-features`:** write `default-features = false` exactly where `specs/CARGO-MANIFESTS.md` §1 does (jiff, thiserror, serde-saphyr, toml, proptest); the others keep their defaults (serde needs `std`). Never add features beyond that file.
- **`gen`:** it is a keyword. Never use it as an identifier (proptest code: `r#gen` or another name).
- **`std::env::set_var` / `remove_var`:** these are `unsafe`. Never call them. In tests, set environment variables on a child `std::process::Command`.
- **Lazy statics:** no `static mut`. Use `std::sync::LazyLock` or `OnceLock`. No `once_cell`, no `lazy_static`.
- **Match patterns:** do not write `Some(ref x)` on `&Option<T>`; let default binding modes work.
- **Cargo keys:** hyphenated only (`dev-dependencies`, `default-features`).
- **`impl Iterator` returns:** they capture all lifetimes. Use `use<..>` when needed.
- **Let chains:** `if let A = x && let B = y` is allowed.

### 3.3 Other crates

| Crate | Fact |
|---|---|
| thiserror | **2.0** |
| clap | 4.6 derive |
| serde-saphyr | **=2.2.0** (3.0.0 exists; do not upgrade): options via the `options!`, `budget!` and `alias_limits!` macros (option structs are non-exhaustive); `Spanned<T>` gives `defined: Location` whose `column()` is **1-indexed chars** |
| wasm-bindgen | **=0.2.130**, and the CLI must be the same version |
| tz-rs | 0.7.3 (lib name `tz`) plus tzdb_data 0.2.6 (`find_tz(bytes)`) |
| proptest | 1.12 |

**Banned crates:** `chrono`, `chrono-tz`, `serde_yaml`, `tokio`, `regex` in core, `insta`, `once_cell`, `lazy_static`.

## 4. Machine facts (the human's laptop)

- Windows 11, **8 GB RAM**, 12 threads.
- `CARGO_TARGET_DIR=D:\co26\target` and `CARGO_BUILD_JOBS=6` (lane 2: `D:\co26\target-lane2` and 2; PROMPT-INDEX "Two lanes"). **Never build on C:** (it is nearly full).
- WSL Ubuntu and Docker live on D:. Use them only for cargo-mutants, the cronie oracle, and the OVERDRIVE items that name them (OD-03 fuzzing, OD-12 systemd oracle; A-51).
- Never run the JVM and Docker at the same time.
- Shell: PowerShell. Write commands that work there. Use forward slashes in Rust paths.

## 5. Code style

**The convention block (copied verbatim from MOD-00 §10, A-46, CQ-11; if the two ever differ, MOD-00 §10 wins).**

1. **Names.** Types `UpperCamel`, functions `snake_case`, modules short nouns. No abbreviations except
   `dom`, `dow`, `tz`, `ir`, `utc`, `dst` (domain terms). Booleans read as predicates (`is_star`, `has_step`).
2. **Size.** A function is ≤ 60 lines: clippy `too_many_lines` with `too-many-lines-threshold = 60` in the root
   `clippy.toml` **and** in `crates/chronotary-core/clippy.toml` (the member file shadows the root one, so it repeats the
   threshold), failing under `-D warnings`. A file is ≤ 400 lines: `cargo xtask smells` warns. There is no other size
   limit (no per-rule or per-module line budget).
3. **Comments explain why.** Every quirk cites its id: `// DIV-K8S-03: robfig clears starBit when step > 1 (parser.go L262-299)`.
   Comments cite only DIV-, CIT- and EC- ids, never plan ids (A-, NN-, MOD-, P-, INN-): strip those from sketches when
   re-typing. No comments that restate code. Every `pub` item has one `///` line saying what the caller must know.
4. **Errors.** Core returns `Result<_, Diagnostics>`. Internal failures use the one `pub(crate) enum CoreError`
   (`thiserror`, §5.2) and convert with `From<CoreError> for Diagnostic`. `anyhow` only in `cli`/`xtask`. No
   `unwrap`/`expect`/`panic!` in non-test code. The only way to suppress a lint in non-test code is
   `#[expect(clippy::<lint>, reason = "INVARIANT: ...")]` on the smallest item (stable since Rust 1.81; it becomes an
   error once the lint stops firing, so stale suppressions cannot pile up). Never `#[allow]` plus a comment (test code keeps the one crate-level `cfg_attr(test, allow(..))` of CARGO-MANIFESTS §2). Each
   invariant named in a `reason` is covered by a proptest.
5. **Clippy.** Exactly as `specs/CARGO-MANIFESTS.md` §1 and §2: `[workspace.lints.clippy]` sets `pedantic` to warn
   (priority -1) and allows `module_name_repetitions`, `must_use_candidate`, `missing_errors_doc`,
   `struct_excessive_bools`, `cast_lossless`, `large_stack_arrays`, `large_enum_variant`; it denies `dbg_macro` and
   `todo`; CI runs clippy with `-D warnings`. Core's `lib.rs` adds `#![deny(clippy::unwrap_used, clippy::expect_used,
   clippy::indexing_slicing, clippy::panic, clippy::arithmetic_side_effects)]` (core only; use `checked_*`). Core and
   oracle `lib.rs` carry `#![warn(missing_docs)]`. The CI lint job also runs
   `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked` (missing docs, broken intra-doc links).
6. **Commits.** Conventional: `feat(core/vixie): parse ranges with steps (EC-VIX-004..012)`,
   `test(oracle): …`, `fix(tz): …`, `docs: …`, `ci: …`, `chore: …`. Each commit compiles and passes
   tests. Target ≥ 120 commits across the window. No squash. No force-push to `main`.
7. **Formatting.** `rustfmt.toml`: `max_width = 100`, `edition = "2024"`, nothing else (stable rustfmt only).
8. **Visibility.** `pub(crate)` by default; `pub` only for the §6 API (and the engine API of §5.7).
9. **Macros.** No macros beyond `derive`, `matches!`, `assert*!`, `format!`-family, `vec!`, plus exactly two named
   declarative macros of our own: `bits_type!` (`ir/bits.rs`, MOD-02: the five bitset newtypes) and `codes!`
   (`error.rs`, MOD-01: one row per error or warning code, generating the enum, `info()` and `ALL`). No proc-macros of
   our own.
10. **Tests live next to code** for units (`#[cfg(test)] mod tests`), in `tests/` for integration.

**Seven rules against duplicate and dead code (A-46, CQ-10).** `cargo xtask smells` (warn-only) prints a count for each; run it
after clippy at every step (§2 step 2). The human repeats the sweep by hand at P-035.

1. Search `crates/` for an existing fn with the same job before writing one (`rg -n "fn <verb>_" crates`); never write a second
   implementation (the oracle's own copies are the only exception, NN-07).
2. No `_ =>` arm in a `match` over an enum this workspace defines: list the variants.
3. No trait with one implementor; no builder, factory or manager types that MOD-00 does not list.
4. `pub(crate)` unless MOD-00 §6 (or the engine API of §5.7) lists the item (rule 8 above).
5. No `#[allow(dead_code)]`: delete the dead code.
6. Every `pub` item gets one `///` line saying what the caller must know (rule 3 above).
7. Comments cite only `DIV-`/`CIT-`/`EC-` ids, never `A-`/`NN-`/`MOD-`/`P-`/`INN-` ids; strip those from sketches when re-typing (rule 3 above).

**Names.** Use MOD-00 vocabulary exactly (`DaySet`, `DayCombine`, `GapPolicy::AtTransition`, `EvidenceClass`, `NearestWeekdayBase`,
`NoNextReason`, `DayFirings`, `DayBits`, `DiffPiece`, `to_dialect_text`; A-46, CQ-12).

## 6. When you are unsure

Prefer refusing with a named code, printing `runtime-dependent`, and asking the human, over guessing. Silent best effort is a bug in this project.

## INN-04 status addendum (2026-12-20)

`small_scope` (P1, INN-04) is merged and shipped: T-18-130..136 pass in release in
16.9 s (1,579,682 strings, 1,243 day rules, 1,091 census classes), C-31 is true in
the claims ledger and the parser caret fixes are in `cursor.rs` / `dialect_*.rs`.
`audit_minute_sweep` and the mutation score remain open; the P0 fixture deferral is
still documented in `docs/EDGE_CASES.md`.
