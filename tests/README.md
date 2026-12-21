# How to read these tests

Each layer answers a different question. The table names the folder that owns it.

| Layer | Where | What it proves |
|---|---|---|
| Edge-case fixtures | `fixtures/edge/` and `crates/*/tests/it/edge_driver.rs` | a written input and expected value are driven through the public API |
| Hostile suite | `fixtures/edge/hostile.toml`, `crates/chronotary-cli/tests/it/hostile.rs` | 80 hostile inputs per class are refused or handled without a panic or non-printable output |
| Properties | `crates/chronotary-core/tests/it/props.rs`, `props_metamorphic.rs` | metamorphic round trips, MR-03/07/09/10, anti-laws and calendar invariants |
| Oracle differential | `crates/chronotary-core/tests/it/oracle_differential*.rs` | the core and the independent oracle agree, or a ruled divergence explains the difference |
| Differential fuzzing | `fuzz/`, `crates/chronotary-engine/tests/support/diffkit.rs`, `crates/chronotary-engine/tests/it/fuzz_replay.rs` | three libFuzzer targets compare parse, next and eq with the oracle; every kept input replays in `cargo test` |
| Meta-test | `crates/chronotary-core/tests/it/meta_edge_catalogue.rs` | every shipped edge id has a test and every test names a known id |
| Claims | `tests/claims.toml`, `crates/chronotary-cli/tests/it/readme_claims.rs` | every README claim names real tests and unshipped claims are absent |
| LSP protocol | `crates/chronotary-lsp/tests/it/protocol.rs` | the in-memory server over `Connection::memory()`: diagnostics, hover, code actions and limits |

## Read these first

Start with the tests that show the contract rather than the machinery.

1. `t_09_010_cronie_gap_job_runs_at_the_transition` — the DST gap policy for a fixed cronie job.
2. `t_09_008_cronie_wildcard_fires_both_fold_hours` — the fall-back fold policy for a wildcard job.
3. `t_09_036_four_hundred_year_count_window_cap` — the 400-year period bound and E120.
4. `t_10_001_ck_10_2_cronie_wildcard_differs_at_the_fold` — a certified counterexample.
5. `t_05_053_quartz_third_friday_of_december_2026_is_the_18th` — a Quartz `#` trap and its real date.
6. `t_18_020_hostile_row_01_empty_input_is_refused` — an empty hostile input.
7. `t_18_025_hostile_row_06_c1_csi_is_escaped_e004` — a malformed/control hostile input.
8. `t_18_047_hostile_row_28_ten_kilobytes_is_e002` — a huge hostile input.
9. `t_18_066_hostile_row_47_ambig_fold_is_e112` — an ambiguous hostile input.
10. `t_18_200_claims_ledger_matches_readme_markers_and_existing_tests` — the claims meta-test.

Run the whole `hostile` filter to see every row and its class.

## How a fixture row reads

A row has `id`, `op`, the input fields, `expect`, a `derivation`, and `evidence`.
The derivation explains why the expected value is right (a cited source or the
arithmetic), never "ran Chronotary". `evidence` is `hand`, `oracle`,
`foreign:<oracle>`, `iana`, `spec` or `property`. `cargo xtask check-fixture-flips`
fails if an `expect` changes without a `revised` reason.

## Rerun one row

`CHRONOTARY_CASE` filters the driver; use PowerShell's `$env:` form on Windows.

```powershell
$env:CHRONOTARY_CASE = 'EC-DST-058'
cargo test -p chronotary-core --test it edge
Remove-Item Env:CHRONOTARY_CASE
```

A judge's own rows in `fixtures/edge/judges.toml` need only `id`, `op`, the inputs
and `expect`; they never count in the published number of cases.
