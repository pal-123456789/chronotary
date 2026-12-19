# Foreign oracle harnesses

These harnesses answer the seeded query files in `fixtures/oracle/queries/` with the
foreign implementations named in `research/R-06-foreign-oracles.md`. They are not part
of Chronotary's production code: `cargo test` reads only the committed answers, so it
needs no foreign runtime.

## Pinned environment

The Python harness uses the already-created environment at `D:\co26\venvs\oracles`:

```powershell
D:\co26\venvs\oracles\Scripts\python.exe --version
D:\co26\venvs\oracles\Scripts\python.exe -I oracles\python\run.py --self-test
```

Install or repair it only with the hash-pinned lockfile (never a guessed version):

```powershell
D:\co26\venvs\oracles\Scripts\python.exe -m pip install `
    --cache-dir D:\co26\cache\pip --require-hashes -r oracles\python\requirements.txt
```

`run.py` refuses to run unless all four distributions are exactly the pinned versions
and `tzdata.IANA_VERSION` is `2026f`. The installed environment was verified as
CPython 3.14.6, cronsim 2.9, croniter 7.0.0, python-dateutil 4.0.0 and tzdata 2026.6.

| Distribution | Pin | Wheel SHA-256 | Licence | Provenance |
|---|---|---|---|---|
| cronsim | 2.9 | `fcee664c9a206ac06913d8fc4b41b5fc1bd9c38b8242b0d5cb14d21f142b8bda` | BSD-3-Clause | PyPI, source commit `8cb25991fc011510f681d8ddb1ebb6b2b903f8ba` |
| croniter | 7.0.0 | `92090bce3cef195a037a46b78430c4cdd6250e90671d9d7dcd9e486147daaca4` (wheel), `a0b2568303c774f6a4ea2d4ce2e72b1ee911029c7070d64a1befe05cdb107f5a` (sdist) | MIT | PyPI, source commit `d409aa546f8305740c7f107fe1d28fa785c12fc7` |
| python-dateutil | 4.0.0 | `a5e246f79eb80475e691bf93862cead98decd8a498cf53ba0516fcdc0f50dc1c` | Apache-2.0/BSD | PyPI |
| tzdata | 2026.6 | `0a10eec6e13ef16b627fabed9a5f2ba61a62b1c67f327305f4e7e412a70b4aec` | Apache-2.0 | PyPI; reports `IANA_VERSION` 2026f |

The wheel hashes, licences and source commits are from R-06 §2.1. The packages are
environment tooling only and are never committed into this repository. Nothing is
downloaded by the harness or by `cargo xtask`.

## Python harness

`oracles/python/run.py` is the one-file Python harness (MOD-17 §3.2). It reads query
JSONL from stdin or from the file paths given as arguments, and writes:

1. one `{"kind":"manifest", ...}` line per selected oracle, then
2. one answer line per query and oracle profile, in query order.

It never writes files, never makes network calls and uses no clock for an answer; the
only clock use is the manifest's `generated_utc`. A parse failure, an unknown zone, a
horizon exhaustion or any other exception becomes a status record and never aborts the
run. `err` is truncated to 200 ASCII-escaped characters.

```powershell
# All queries for both oracles (stdout is answer JSONL; --stats writes timings to stderr)
D:\co26\venvs\oracles\Scripts\python.exe -I oracles\python\run.py --stats `
    fixtures\oracle\queries\accept.jsonl fixtures\oracle\queries\dst.jsonl `
    fixtures\oracle\queries\k8s.jsonl fixtures\oracle\queries\quartz.jsonl `
    fixtures\oracle\queries\rare.jsonl fixtures\oracle\queries\vixie.jsonl
```

Options: `--oracle cronsim-2.9|croniter-7.0.0` (repeatable, default both),
`--limit N` (process only the first N queries; the manifest hash still covers the whole
input), `--stats`, and `--self-test`. The self-test checks 12 pinned behaviours
including the DOM/DOW star rules, the cronsim gap/fold cells, croniter's seconds-first
6-field mode, match precision, parse refusals and unknown-zone handling.

Oracle ids and profiles in answer records:

- `cronsim-2.9`, profile `cronsim`: five-field (or seconds-first six-field) Debian/cronie
  model. `next`/`prev` use `CronSim(..., reverse=True)`; `match` is emulated as
  `next(CronSim(expr, instant - 1 s)) == instant`.
- `croniter-7.0.0`, profiles `croniter:day_or=1,cron_bug=1` and
  `croniter:day_or=1,cron_bug=0`: `day_or=True` in both; `implement_cron_bug` is the
  profile bit. Six- and seven-field expressions are read seconds-first with
  `second_at_beginning=True`; match uses 60-second precision for five fields and
  1-second precision for longer expressions.

Answer fields follow MOD-00 §8.3: `qid`, `oracle`, `profile`, `status`, `result`,
`local`, `err`, `oracle_tzdata`. `result` is a list of whole-second UTC instants
(`...Z`) for `next`/`prev`, a list of booleans for `match`, and `[]` for `parse`;
`local` carries the matching wall times with offsets (or `[]`). Status is one of `ok`,
`parse_error`, `no_result` or `crashed`.

## Query files and hashes

`cargo xtask gen-queries --seed 20261218` writes the six files; a rerun is
byte-identical. The canonical combined input order is alphabetical by set:
`accept`, `dst`, `k8s`, `quartz`, `rare`, `vixie`. `queries_sha256` in every manifest
line is the SHA-256 of those file bytes concatenated in that order. At seed `20261218`
the combined digest is:

```
f2c62737cb43becafccef290dfed50cb85f8fa8854145661463511b1d3ae9984
```

The committed `fixtures/oracle/answers/<oracle-id>.jsonl` files were produced with the
same order:

```powershell
$sets = 'accept','dst','k8s','quartz','rare','vixie' |
    ForEach-Object { "fixtures\oracle\queries\$_.jsonl" }
D:\co26\venvs\oracles\Scripts\python.exe -I oracles\python\run.py `
    --oracle cronsim-2.9 $sets > fixtures\oracle\answers\cronsim-2.9.jsonl
D:\co26\venvs\oracles\Scripts\python.exe -I oracles\python\run.py `
    --oracle croniter-7.0.0 $sets > fixtures\oracle\answers\croniter-7.0.0.jsonl
```

`fixtures/oracle/manifest.json` aggregates the first manifest line of each answer file
with its answer-file hash and the six query-file hashes. It is built by reading the
first line of each `answers/*.jsonl`, checking that `queries_sha256` equals the combined
digest, and adding `answer_file`, `answer_lines` and `answers_sha256`. The query files
carry `evidence`, `derivation` and optional `cites` keys for provenance; the expected
values are never copied from Chronotary output.

## Licence and provenance notes

- The harness is original code written in-window; the R-06 sketches were used only as
  API-call references (rule R1).
- The answer files are outputs of the pinned foreign packages, not copies of their
  source. They are committed as fixture data so the comparator needs only Rust.
- No oracle source, wheel or jar is committed. Cronie's source (P1/P2) is never committed
  either; only its harness and answers would be.
- The Python tzdata pin is the 2026f data on Windows, where the system has no tzdb; the
  oracle answers record `oracle_tzdata: "2026f"`.
