# WASM API

`crates/chronotary-wasm` exposes six functions to the browser. Every call takes a JSON
string and returns a JSON string (except `version`, which takes no argument). The
response schemas are the same `chronotary/<command>/v1` documents as the CLI
`--format json`, so a browser answer and a CLI answer can be compared byte for byte.

## Boundary rules

- The request string is capped at 16 KiB. A larger string returns the `E002`
  `INPUT_TOO_LONG` error document before any parsing.
- Every expression is parsed by `chronotary-core`, which enforces its 4,096-byte limit.
- Malformed JSON, an unknown key, an unknown operation or a missing/extra `right` side
  returns the `E302` `BAD_REQUEST_JSON` error document. Unknown keys are refused with
  `deny_unknown_fields`.
- `now_ms` is milliseconds since the Unix epoch and comes from JavaScript. The core
  never reads a clock. A negative or out-of-range `now_ms` returns `E111`.
- An empty `tz` string means UTC, exactly like omitting the field. A non-empty zone is
  looked up in the bundled tzdata.
- `dialect` and `runtime` use the core kebab-case spellings: `vixie`, `posix`, `gha`,
  `k8s`, `quartz`, and the runtimes `cronie`, `posix`, `gha`, `k8s`, `robfig`,
  `quartz`. `robfig` is a runtime alias; the browser maps its `robfig` selector to
  dialect `k8s` with runtime `robfig`.
- No Rust panic may cross the boundary. The page catches a wasm trap and stops calling
  the exports until reload.

## Errors

Any failed request returns one `{"error":{...}}` document:

```json
{"error":{"code":"E302","name":"BAD_REQUEST_JSON","severity":"error","message":"bad request JSON"}}
```

The fields are those of the CLI error document: `code`, `name`, `severity`, `message`,
and optional `hint`, `span` and `echo`.

## `version()`

Returns `chronotary/version/v1` with `schema`, `chronotary`, `tzdata`, `jiff`,
`tz_rs`, `tzdb_data` and `commit`.

## `decide(req)`

Request:

```json
{"op":"eq","left":{"expr":"*/15 * * * *","dialect":"vixie"},"right":{"expr":"0,15,30,45 * * * *","dialect":"vixie"},"now_ms":1797616800000}
```

- `op` is `eq`, `overlap`, `subset`, `never` or `rare`.
- `left` has `expr`, `dialect` and optional `runtime` and `tz`.
- `right` is required for `eq`, `overlap` and `subset`, and must be absent for `never`
  and `rare`.
- `now_ms` is required.

The response is `chronotary/decide/v1`. Pair questions (`eq`, `overlap`, `subset`) carry
`left`, `right`, `result`, `evidence` and `witness`. `never` carries `subject`, `result`,
`evidence` and `first`. `rare` carries `subject`, `result`, `evidence`, `next`,
`firings_per_400y` and `longest_gap_days`. A runtime-dependent answer keeps the same
schema with `evidence.kind == "runtime-dependent"`; the page shows `RUNTIME-DEPENDENT`
instead of re-deriving a verdict.

## `explain(req)`

Request:

```json
{"expr":"0 9 * * MON-FRI/2","dialect":"k8s","now_ms":1797616800000,"count":5}
```

`runtime` and `tz` are optional. `count` defaults to 5 and is capped at the library
maximum of 1,000. The response is `chronotary/explain/v1` with `text`, `notes`, `next`
and `traps`.

## `lint(req)`

Request:

```json
{"expr":"0 9 1-7 * 1","dialect":"vixie","now_ms":1797616800000}
```

`runtime` and `tz` are optional. The response is `chronotary/lint/v1`; each finding has
`rule`, `slug`, `severity`, `confidence`, `message`, `help`, `span` and `evidence`. A
`span` carries `start`, `end`, `col_utf16` and `col_char`, exactly as the CLI's
`lint --format json` does, so the two documents stay byte-identical.

`lint --fix` is a CLI/file-tree operation (OD-01) and is not exposed over the wasm
boundary: the browser has no file tree to rewrite. The wasm response therefore keeps
the plain `chronotary/lint/v1` document without the additive `fix` key that
`chronotary lint EXPR --fix --format json` carries. The pure candidate generator
(`chronotary_core::fix_candidates`) and the proof gate
(`chronotary_engine::fix::prove_fix`) are ordinary Rust APIs; a future wasm export
would have to add its own request/response schema and is not part of OD-01.

## `translate(req)`

Request:

```json
{"expr":"0 0 9 ? * MON#1","from":"quartz","to":"vixie","now_ms":1797616800000}
```

Optional fields are `from_runtime`, `to_runtime`, `tz` and `to_tz`. The response is
`chronotary/translate/v1` with `from`, `to`, `input`, `outcome` (`translated` or
`refused`), `output`, `notes`, `evidence` and `refusal`. A refusal carries `reason`, a
certified `witness` when one exists, and `no_line` for a day or time proof.

## `occurrences(req)`

Request:

```json
{"left":{"expr":"* * * * *","dialect":"vixie"},"from_ms":1797616800000,"to_ms":1800208800000,"max":2000}
```

`left` is one schedule. The window is the half-open interval `[from_ms, to_ms)`.
`max` defaults to 2,000 and must be between 1 and 2,000; a larger or zero value returns
`E120`. A reversed or too-long window returns the core window error. The response is
`chronotary/occurrences/v1` with `dialect`, `runtime`, `zone`, `policy_row`,
`occurrences` and `truncated`. Each occurrence has `utc`, `local`, `offset` and
`dst_note`.

The playground's 30-day firing timeline and 24x7 heatmap consume this export for each
populated schedule. They add no second boundary call: the page sends one request per
schedule with `from_ms` = the run clock, `to_ms` = the clock plus 30 days and
`max` = 2,000, then bins the returned instants.

The playground's 2D tape also uses only this export. For each populated schedule it
requests a 24-wall-clock-hour window centered on the witness when the answer has one
(the translate refusal witness counts), or the next 24 hours from the run clock when
it does not. For a non-fixed zone it sends one extra `* * * * *` probe over the same
neighborhood (`max` = 2,000) and reads the offset changes from those occurrences; the
strips, folds, gaps and holes are then placed by the pure functions in `web/tape.js`.
The probe adds no export, schema field, response shape or network request. The page
uses the same `chronotary/occurrences/v1` bytes for both the timeline and the tape.

## Demo clock

The six playground examples use `now_ms = 1797616800000` (2026-12-18T18:00:00Z), the
same demo clock as the README. The page never uses `Date.now()` for an example.
