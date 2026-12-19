# DST truth-table fixtures

Two files live here.

## `truth_table.jsonl`

The transition rows of the 2024-2030 table in R-05 §2.6.2. Each line has the
MOD-00 §8.3 shape:

```json
{"zone":"America/New_York","utc":"2024-03-10T07:00:00Z","offset_before":-18000,"offset_after":-14400,"kind":"gap","delta":3600,"source":"tzdata 2026f northamerica:346-351 (Zone); Rule US northamerica:193-194"}
```

Provenance of the values (R-05 §2.6.1): IANA tz 2026f (`eggert/tz` commit
`a6cb1a1cebcc96269a02b25323c1a9424e3349a8`) compiled with `zic -b fat` and
dumped with `zdump -v`; re-derived independently with CPython 3.14.6
`zoneinfo` (15-minute UTC scan, then bisection to the second). The 2026
abbreviation-only rows of `America/Vancouver`, `America/Edmonton` and
`America/Winnipeg` are the hand-corrected `no_offset_change` rows described
in R-05 §2.6.1; the core drops them because `delta` is 0.

`kind` is `gap`, `fold` or `no_offset_change`. `offset_before` and
`offset_after` are seconds east of UTC. The 14 zones with transitions are the
ones printed in R-05 §2.6.2; the four controls with no transition in
2024-2030 (`Asia/Kathmandu`, `Asia/Tehran`, `America/Sao_Paulo`,
`Pacific/Apia`) are asserted empty by the core test.

`VERSION` is `2026f`, the same string as `jiff_tzdb::VERSION`,
`tzdb_data::VERSION` and `tz::TZDATA`.

The fixture was transcribed from R-05 §2.6.2 (the committed zic/zdump table);
no value was produced by running Chronotary. `T-08-051` and `T-17-020` read
this file and compare it with `TransitionCache`, which is jiff's independent
parse of the same tzdata.

## `policy_cells.toml`

The DST policy truth table of the six shipped runtime rows: `utc`,
`cronie.sys`, `cronie.tz`, `k8s`, `gha-tz` and `quartz`.

- `[[row]]` repeats the literal cells of MOD-08 §18.5 (gap and fold
  policies, thresholds and citations). The test compares each row with
  `policy::row(id)`.
- `[[case]]` records a zone, a local wall time, a cronie job class
  (`fixed`/`wildcard`), the cell being exercised and the exact `Resolved`
  value. The expected instant is always written as `wall - offset` or as the
  transition instant `T`, with the tzdata offsets and the policy cell in
  `derivation`; `source` names the R-05 table row or citation id.

The expected instants are the worked examples X1-X17 of MOD-08 §18.4 and the
EC-DST rows of MOD-08 §18.6. Two cases go past those rows: `P017-010` uses
the 180-minute `Antarctica/Casey` gap of 2018-10-06T20:00Z (so G = 180 is
large for cronie, whose threshold is 179) and `P017-014`/`P017-015` use the
7-hour `Antarctica/Vostok` fold of 1994-01-31T17:00Z, where the isdst-only
rule wins before the `fold_large` cell.

The test in `crates/chronotary-core/tests/it/dst_truth.rs` resolves every
case through the P-016 core (`resolve`, `TransitionCache`, `policy::row`) and
fails on any difference. It also checks that all six rows and every non-None
cell of each row has a case.
