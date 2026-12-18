# Contributing to Chronotary

The binding coding convention block is copied verbatim from `MOD-00` §10. Where this
file and the plan differ, `MOD-00` §10 wins.

**The convention block (A-46, CQ-11).** Rules 1-10 below are copied verbatim into `kickoff/AGENTS.md` §5; if the two ever
differ, this section wins.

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
