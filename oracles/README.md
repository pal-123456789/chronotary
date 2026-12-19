# Foreign oracle harnesses (MOD-17)

These harnesses answer the committed MOD-00 §8.3 query files with the real
upstream code. `cargo test` never runs them: it reads the committed answer
files under `fixtures/oracle/answers/`. The harness files are original code
(repository licence); the pinned upstream projects keep their own licences.

| Oracle id | Pin | Licence | Harness |
|---|---|---|---|
| `robfig-v3.0.1` | `github.com/robfig/cron/v3 v3.0.1`, `h1:WdRxkvbJztn8LMz/QEvLN5sBU+xKpSqwwUO1Pjr4qDs=`, go.mod `h1:eQICP3HwyT7UooqI/z+Ov+PtYAWygg1TEWWzGIFLtro=` | MIT | `oracles/go/main.go` |
| `quartz-2.5.2` | Maven `org.quartz-scheduler:quartz:2.5.2`, SHA-256 `452e418739c0da1bff255f7c1343dd3a92e1fdd3ceb126b185939edae9922091` (`oracles/java/PINS.txt`) | Apache-2.0 | `oracles/java/QuartzOracle.java` |

Neither upstream source tree nor the Quartz jar is committed. Go verifies the
module by `go.sum`; the Java pin is checked by the human before a run. The
harness source, its SHA-256 and the query-file SHA-256 are recorded in the
manifest line that starts every answer file.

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
