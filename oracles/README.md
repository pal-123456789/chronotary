# Foreign oracle harnesses (MOD-17)

These harnesses answer the committed MOD-00 §8.3 query files with the real
upstream code. `cargo test` never runs them: it reads the committed answer
files under `fixtures/oracle/answers/`. The harness files are original code
(repository licence); the pinned upstream projects keep their own licences.

| Oracle id | Pin | Licence | Harness |
|---|---|---|---|
| `robfig-v3.0.1` | `github.com/robfig/cron/v3 v3.0.1`, `h1:WdRxkvbJztn8LMz/QEvLN5sBU+xKpSqwwUO1Pjr4qDs=`, go.mod `h1:eQICP3HwyT7UooqI/z+Ov+PtYAWygg1TEWWzGIFLtro=` | MIT | `oracles/go/main.go` |
| `quartz-2.5.2` | Maven `org.quartz-scheduler:quartz:2.5.2`, SHA-256 `452e418739c0da1bff255f7c1343dd3a92e1fdd3ceb126b185939edae9922091` (`oracles/java/PINS.txt`) | Apache-2.0 | `oracles/java/QuartzOracle.java` |
| `cronsim-2.9` | PyPI `cronsim==2.9`, source `8cb25991fc011510f681d8ddb1ebb6b2b903f8ba`, `tzdata 2026.6` (IANA 2026f) | BSD-3-Clause | `oracles/python/run.py` |
| `croniter-7.0.0` | PyPI `croniter==7.0.0`, source `d409aa546f8305740c7f107fe1d28fa785c12fc7`, `tzdata 2026.6` (IANA 2026f) | MIT | `oracles/python/run.py` |
| `cron-parser-5.10.7` | npm `cron-parser@5.10.7`, integrity `sha512-ST6Y7vq40qyah/5sGTKpj2DpABiRL9khy8xC+amICUXbwAWXzzzWs11wxyV/hG+SVQHMLyUKRxBZpqElsJo8+Q==`, `luxon@3.7.2`; Node 24.14.1 ICU 78.2, tz 2025c | MIT | `oracles/node/run.mjs` |
| `croner-11.0.1` | npm `croner@11.0.1`, integrity `sha512-/fmHcoczPy5cMcmJ6ex7J7LAwb545V1dNmRrdDGP3hwStg/06IYP56YgBySCSdWGDz2PJYQyDukaR8b8R5o2HA==`; Node 24.14.1 ICU 78.2, tz 2025c | MIT | `oracles/node/run.mjs` |

Neither upstream source tree nor the Quartz jar is committed. Go verifies the
module by `go.sum`; the Java pin is checked by the human before a run; the Node
packages are installed from the integrity-pinned `package-lock.json` with
`--ignore-scripts` into the git-ignored `oracles/node/node_modules/`. The
harness source, its SHA-256 and the query-file SHA-256 are recorded in the
manifest line that starts every answer file; the Node line also records
`package_lock_sha256`.

## Input and output

All harnesses read the query JSONL of MOD-00 §8.3 on stdin and write answer
JSONL on stdout. The first line is

```json
{"v":1,"kind":"manifest","oracle":"robfig-v3.0.1","oracle_version":"v3.0.1","runtime":"go1.27.4 windows/amd64","oracle_tzdata":"2026f","script":"oracles/go/main.go","script_sha256":"...","queries_sha256":"...","generated_utc":"2026-12-19T..."}
```

Each following line is

```json
{"v":1,"kind":"answer","qid":"Q-k8s-000123","oracle":"robfig-v3.0.1","status":"ok","result":["2026-12-19T00:00:00Z"],"local":["2026-12-19T00:00:00+00:00"],"err":null,"oracle_tzdata":"2026f"}
```

`status` uses the four MOD-00 classes `ok`, `parse_error`, `no_result`,
`crashed`. One bad query emits one bad answer; it never aborts the run.
`result` is the list of UTC instants for `next`/`prev`, booleans for `match`,
and `[]` for `parse`. `local` carries the same instants with the zone offset
for human review and is never compared.

Two derived/unsupported markers are additive to MOD-00 §8.3: robfig has no
reverse search, so `prev` answers `status:"ok", result:null,
prev_status:"unsupported"`; Quartz `getTimeBefore` is a binary search, so its
`prev` answers carry `prev_kind:"derived"`, and `match` answers carry
`match_kind:"native"` (robfig `match` carries `match_kind:"derived"` because
it is `Next(u-1s)==u`). A bad zone is `parse_error`, never a silent UTC/GMT
answer.

## Regenerating

### Go robfig v3.0.1

Toolchain: `go1.27.4 windows/amd64` at `D:\co26\tools\go` (SHA-256 of the
downloaded zip `178ab98950ac69ab25069307dc6ade79f3816e414cce95b4da166a115cde1e7e`).
`GOTOOLCHAIN=local` and `-mod=mod`; `go.sum` must stay equal to the two hashes
above. Do **not** import `_ "time/tzdata"`: the embedded table would duplicate
`ZONEINFO`.

Go 1.27.4's own `lib/time/update.bash` says `CODE=2026c`. To compare against
the repository's 2026f data, the human builds a zip in-window from the pinned
Python `tzdata 2026.6` (IANA 2026f) outside the repository and points `ZONEINFO`
at it:

```powershell
D:\co26\venvs\oracles\Scripts\python.exe -c "import zipfile,tzdata,pathlib; r=pathlib.Path(tzdata.__file__).parent/'zoneinfo'; z=zipfile.ZipFile(r'D:\co26\work\zi2026f\zoneinfo.zip','w',zipfile.ZIP_DEFLATED); [z.write(p,p.relative_to(r).as_posix()) for p in sorted(r.rglob('*')) if p.is_file()]; z.close()"
```

Run:

```powershell
$env:GOROOT='D:\co26\tools\go'; $env:GOPATH='D:\co26\gopath'; $env:GOMODCACHE='D:\co26\gomodcache'; $env:GOCACHE='D:\co26\gocache'
$env:GOTOOLCHAIN='local'; $env:GOFLAGS='-mod=mod'
$env:ZONEINFO='D:\co26\work\zi2026f\zoneinfo.zip'; $env:ORACLE_TZDATA='2026f'
cd oracles\go
go build -o D:\co26\work\p014\robfig.exe .
cd ..\..
Get-Content -Raw fixtures\oracle\queries\k8s.jsonl | & D:\co26\work\p014\robfig.exe > fixtures\oracle\answers\robfig-v3.0.1.jsonl
```

`ORACLE_TZDATA` must be the version of the zip in `ZONEINFO` (`2026f`); without
it the harness reads the `CODE=` line of `update.bash` (`2026c`). The manifest
records whichever value was used.

### Java Quartz 2.5.2

See `oracles/java/PINS.txt`. Run from the repository root:

```powershell
Get-Content -Raw fixtures\oracle\queries\quartz.jsonl |
  & java -Xmx256m -Xshare:off -cp D:\co26\jars\quartz-2.5.2.jar oracles\java\QuartzOracle.java > fixtures\oracle\answers\quartz-2.5.2.jsonl
```

JDK 25.0.4 carries tzdb 2026b; the manifest records `2026b` and the
comparator skips DENY-list zones only when the oracle's tzdb differs.

## EC-QZ-079 probe (measured 2026-12-19)

Quartz 2.5.2, jar above, zone UTC, `0 0 9 15W,LW * ?`, anchor
`2027-01-01T00:00:00Z`. The 2027 firings are the 15W/LW days of each month
except **2027-05-31**: after May's `15W` = 05-14, the next 2027 result is
06-15, so the jar yields 23 firings in 2027 and its 24th result is
2028-01-14T09:00:00Z. The documented rule gives 24 (May's `LW` = 05-31), so
the jar loses 2027-05-31 and the second half of `weekday_forward_bug` stays.
The query and answer are in `queries/quartz.jsonl` and
`answers/quartz-2.5.2.jsonl` (`ec:EC-QZ-079`).

## Python oracles (MOD-17 §13 S2)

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

## Node oracles (STRETCH ST-2)

`oracles/node/run.mjs` is the one-file Node harness for cron-parser 5.10.7 and
croner 11.0.1. It reads query JSONL from stdin or the file paths given as
arguments and writes one manifest line per selected oracle followed by answer
JSONL, in query order. It never writes files, never makes network calls and
never reads the clock for an answer; the only clock use is the manifest's
`generated_utc`. A bad query becomes a status record and never aborts the run.
`err` is truncated to 200 ASCII-escaped characters.

Environment: Node v24.14.1, npm 11.11.0, ICU 78.2, `process.versions.tz` =
2025c. Install from the lockfile only:

```powershell
Push-Location oracles\node
npm ci --ignore-scripts --cache D:\co26\cache\npm
Pop-Location
node oracles\node\run.mjs --self-test
```

`run.mjs` refuses a wrong installed version. The packages and their `luxon`
dependency are not committed; `package.json`, `package-lock.json` and the
integrity hashes are. The lockfile pins cron-parser 5.10.7
(`sha512-ST6Y7vq40qyah/5sGTKpj2DpABiRL9khy8xC+amICUXbwAWXzzzWs11wxyV/hG+SVQHMLyUKRxBZpqElsJo8+Q==`),
croner 11.0.1
(`sha512-/fmHcoczPy5cMcmJ6ex7J7LAwb545V1dNmRrdDGP3hwStg/06IYP56YgBySCSdWGDz2PJYQyDukaR8b8R5o2HA==`)
and luxon 3.7.2
(`sha512-vtEhXh/gNjI9Yg1u4jX/0YVPMvxzHuGgCm6tC5kZyb08yjGWGnqAjGJvcXbqQR2P3MyMEFnRbpcdFS6PBcLqew==`).

Options: `--oracle cron-parser-5.10.7|croner-11.0.1` (repeatable, default both),
`--limit N` (the manifest hash still covers the whole input), `--stats` and
`--self-test` (29 pinned checks). Profiles in the answer records:

- `cron-parser-5.10.7`, profile `cronparser`: `CronExpressionParser.parse(expr,{currentDate,tz})`,
  `next()`/`prev()`, `includesDate`, parse; parse-time throws become `parse_error`,
  loop-limit and time-span exhaustion become `no_result`, and unknown zones are
  `crashed`.
- `croner-11.0.1`, profile `cronerjs:domAndDow=0`: `new Cron(expr,{timezone,paused:true,mode:'auto',domAndDow:false,alternativeWeekdays:false,fixedTimeRule:'single-value'})`
  with no callback, `nextRuns`, `previousRuns`, `match`; unknown zones are
  `crashed`.

The committed answer files were produced with the canonical set order:

```powershell
cmd /c "node oracles\node\run.mjs --oracle cron-parser-5.10.7 fixtures\oracle\queries\accept.jsonl fixtures\oracle\queries\dst.jsonl fixtures\oracle\queries\k8s.jsonl fixtures\oracle\queries\quartz.jsonl fixtures\oracle\queries\rare.jsonl fixtures\oracle\queries\vixie.jsonl > fixtures\oracle\answers\cron-parser-5.10.7.jsonl"
cmd /c "node oracles\node\run.mjs --oracle croner-11.0.1 fixtures\oracle\queries\accept.jsonl fixtures\oracle\queries\dst.jsonl fixtures\oracle\queries\k8s.jsonl fixtures\oracle\queries\quartz.jsonl fixtures\oracle\queries\rare.jsonl fixtures\oracle\queries\vixie.jsonl > fixtures\oracle\answers\croner-11.0.1.jsonl"
```

Use a binary redirect (`cmd /c` or equivalent) on Windows: PowerShell `>` can
rewrite LF as CRLF or UTF-16. Each file has 13,312 answers and the same combined
query digest `f2c62737cb43becafccef290dfed50cb85f8fa8854145661463511b1d3ae9984`
as the other oracles.

The comparator maps both profiles to core's strict POSIX row in the UTC subset
(`cronparser` and `cronerjs:domAndDow=0`): non-UTC rows are `out_of_scope` and
DENY-zone rows with the 2025c Node tzdata are `skipped_tzdata`. The committed
answers still record the measured library gap and fold behaviour (DIV-DST-01/02):
cron-parser shifts a gap job by the gap length and croner moves it to the first
valid second after the gap. `oracle_tzdata` is 2025c, from `process.versions.tz`;
both libraries use Node's ICU data. The manifest line also records
`package_lock_sha256`. See the ST-2 section of `docs/DIVERGENCES.md` for
DIV-NODE-01/02 and DIV-CRONPARSER-01/02.

## Query files and hashes

`cargo xtask gen-queries --seed 20261218` writes the six files; a rerun is
byte-identical. The canonical combined input order is alphabetical by set:
`accept`, `dst`, `k8s`, `quartz`, `rare`, `vixie`. For the Python and Node
harnesses, `queries_sha256` in every manifest line is the SHA-256 of those file
bytes concatenated in that order. At seed `20261218`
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
