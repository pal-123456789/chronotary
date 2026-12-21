# Command-line reference

One main binary (`chronotary`) plus the separate `chronotary-verify` certificate
checker; no runtime dependencies, no network. Every command takes the shared
options (`--format text|json|sarif|github` for `lint` and `scan`, `--color`, `--now`, `--since`, `--tz`,
`--runtime`, `--dialect`, `--strict`, `--policy`, `--no-config` where applicable).
`--now` is the fixed clock for deterministic output; an expression may be read from
stdin with `-` (4,097 bytes maximum, one trailing line break stripped).

## Commands

| Command | What it does |
|---|---|
| `parse EXPR` | parse and print the canonical form, flags and IR |
| `next` / `prev` / `list` / `count` | occurrences in a window, with explicit horizon and caps |
| `eq A B` | equal firing sets, with a certified counterexample when not equal |
| `overlap A B` | whether the two schedules share an instant |
| `subset A B` | whether every firing of A is a firing of B |
| `never EXPR` | whether the schedule never fires after the domain start |
| `rare EXPR` | density per 400 years, next run and longest gap |
| `translate EXPR --from D --to D` | proved dialect translation or a certified refusal |
| `diff A B` | exact set difference; each part is written back as a cron line when one line can express it |
| `pin EXPR --at T --id EC-JDG-nnn` | one TOML `[[case]]` row for `fixtures/edge/judges.toml`, printed only when core `why` and the oracle agree; never writes files |
| `explain EXPR` / `why EXPR` | English sentence, traps, next runs and field trace |
| `replay EXPR --tz Z` | one schedule through a DST transition under several runtimes, with the first divergence |
| `lint EXPR` | the shipped CP rules with stable ids and help |
| `scan PATH` | bounded repository scan with SARIF/JSON/text output |
| `policies` | the shipped DST policy rows and citations |
| `selftest` | judge cases, differential checks, witnesses, audit and hostile suite |
| `demo` | the six-beat guided tour with a fixed clock |
| `version` | version, tzdata, pinned libraries and commit |
| `completions bash\|zsh\|fish\|powershell` | the shell completion script on stdout; an unknown shell is a usage error |
| `man [SUBCOMMAND]` | roff `chronotary(1)` or `chronotary-<sub>(1)` on stdout; an unknown subcommand lists the valid names |

`completions` and `man` are listed under `Setup:` in `chronotary --help` after
`version`. Both read no input, no config and no clock and come from the same
`args::command()` definition as the parser. `--format json` (or `sarif`) is
refused by both with `error: completions prints a shell script; --format does
not apply` / `error: man prints a roff page; --format does not apply`, exit 64,
stdout empty. A closed pipe on the first write is quiet success (status 0);
any other write failure is E303, status 74. Man pages carry the fixed
`MAN_DATE` of the package version, never the build commit; `man eq` is titled
`chronotary-eq`. The generated files live under `dist/` and are checked by
`cargo xtask dist --check`.

`eq`, `overlap`, `subset`, `never` and `rare` accept `--audit` (UTC or one shared
fixed offset, no year field and no anchor; other questions get W008) and `--timing`
(prints `elapsed: <ms> ms` on stderr only). `translate` takes `--from` and `--to`;
`--to-tz` and the GHA `timezone:` note are documented in the translate tests.
`diff` accepts `--left-dialect`/`--right-dialect` (and the other `--left-*`/`--right-*`
overrides) and `--to` for the synthesis target (default: the right side's dialect); it
exits 0 when the schedules are equal, 1 when they differ, and 8 with E206 for a zoned
side or two different fixed offsets. `--format json` emits `chronotary/diff/v1`.
`lint` accepts `--rules` and `--disable` and `--fail-on`; `scan` accepts
`--fail-on`, `--exclude`, `--runtime-crontab`, `--tz-crontab`,
`--assume-k8s-zone`, `--collision-limit` and atomic `--output FILE`.

`eq`, `subset` and `never` accept `--emit-cert FILE`: the run writes a
`chronotary/cert/v1` certificate of the UTC or fixed-offset answer, prints
`certificate written: FILE` on stderr, and leaves stdout byte-identical to the run
without the flag. A zoned side, two different fixed offsets, or text the oracle
cannot read refuses with E207, exit 8, and writes no file. The flag exists only on
those three commands; elsewhere clap reports a usage error, exit 64.

## Pinning a judge row

`chronotary pin EXPR --at T --id EC-JDG-nnn [--dialect D] [--runtime R] [--tz Z]`
runs core `why` and the independent oracle's `fires_at`. It prints one TOML
`[[case]]` row in the `why` schema only when they agree: `op = "why"`, the effective
`dialect`, `runtime` and `tz`, `at` as UTC, `expect = { fired = true|false }`,
`evidence = "oracle"`, `source = "oracle:chronotary-oracle"` and a derivation that
names the policy row. `--id` must be `EC-JDG-` plus exactly three digits (clap value
parser, exit 64). Exit 0 prints the row; parse, zone and instant errors keep exits
2, 4 and 5; E200–E202 exit 8; a runtime-dependent instant is E205, exit 8; a
disagreement is E900, exit 7, with both traces in the diagnostic and no row on
stdout. `--format json` emits `chronotary/pin/v1` with keys `schema`, `chronotary`,
`tzdata`, `command`, `row` (the same TOML text) and `agree`; `command` is `pin`
followed by the arguments as given with the expression double-quoted. `pin` never
writes files; the human appends the row to `fixtures/edge/judges.toml`.

## Certificate checker (`chronotary-verify`)

`chronotary-verify CERT` (or `chronotary-verify -` for stdin) re-checks a
`chronotary/cert/v1` file using only `chronotary-oracle`. It parses both sides from
the original text, recomputes the 146,097-day day set and the time set, compares
`counts`, checks the claim (`equal`/`not_equal`, `subset`/`not_subset`,
`never`/`fires`) and re-evaluates the witness at `utc + offset_s`. A success prints
`verified: <question> <claim> (146097-day audit; tzdata 2026f)`; a false claim,
wrong count, wrong tzdata, unreadable text, different offsets or bad witness prints
`rejected: ...`. A missing file exits 66; a file over 64 KiB, invalid JSON, a wrong
schema or an unknown key prints `error: not a chronotary/cert/v1 file` and exits
64; bad usage exits 64. Exit codes: 0 verified, 1 rejected, 64 bad file or usage,
66 missing file.

## Exit codes

| Code | Meaning |
|---:|---|
| 0 | equal / yes / no finding / success |
| 1 | not equal / finding / refused translation |
| 2 | parse or input error |
| 3 | never fires |
| 4 | invalid limit or window |
| 5 | bad time, zone or clock input |
| 6 | resource/input cap (for example E002, E009, E120) |
| 7 | internal, certification or audit failure (E900, E902, E903) |
| 8 | runtime-dependent question (E205, also under `--strict`) or a certificate refusal (E207) |
| 9 | UNDECIDED: runtime-dependent verdict without `--strict` |
| 64 | usage, configuration, missing required argument or a bad certificate file |
| 66 | scan path missing (E300) or missing certificate file |
| 74 | output failure (E303) |

Precedence is 7 > 74 > 6 > 66 > 2/4/5 > 9 > 1 > 0. `--strict` turns a
runtime-dependent decision into E205 exit 8; an unsupported dialect is E034 exit 2
and an unsupported translation target is E203 exit 8. `--emit-cert` on a zoned
question or one the oracle cannot read is E207 exit 8. Error and warning codes are
generated in `docs/ERROR_CODES.md`; the lint ids are in `docs/LINT_RULES.md`.

## Configuration and policies

`.chronotary.toml` is searched from the current directory upward, stopping at
`.git`; `--no-config` skips it. Invalid configuration is E301 exit 64. The
`[defaults]`, `[lint]`, `[scan]` and `[gha]` keys are documented in
`crates/chronotary-cli/src/config.rs`; CLI flags win by argv presence.

`--policy` accepts a shipped row id or `gap=skip|shift|at-transition|shift-back`
with an optional `fold=first|second|both`. The synthetic what-if row is local and
prints a note in text mode; real-runtime evidence strings are unchanged.

## DST replay

`chronotary replay EXPR --tz Z [--runtimes LIST] [--around next|YYYY-MM-DD]` shows one
calendar schedule through a gap or fold under several runtimes side by side. `--tz` is
required. `--runtimes` defaults to `cronie.sys,k8s,gha-tz,quartz`; each item is a policy
row id from `policies` or a runtime alias such as `cronie`. `--around` defaults to
`next`, the first offset transition at or after `--now`; a local date selects the
transition touching that date. With `--format json` the document is
`chronotary/replay/v1` with keys `schema`, `chronotary`, `tzdata`, `zone`, `transition`,
`runtimes[{runtime, policy_row, citation}]`, `rows[{wall, class, cells[]}]` and
`first_divergence`. A cell is `{"kind":"fires","at":[...]}`, `{"kind":"skipped"}`,
`{"kind":"moved","to":"..."}`, `{"kind":"runtime_dependent","reason":"..."}` or
`{"kind":"refused","reason":"..."}`; the row class is `gap` or `fold`. Text output
prints the same table with `Moved -> HH:MMZ`, `Fires [...]`, `Skipped` and
`RuntimeDependent (...)` cells, then `first divergence: <instant>` (or `none`) and the
certifier line. A schedule with no affected wall time prints `no affected runs` and
`first divergence: none`. When the zone has no transition within two years of `--now`,
the command warns `W009` and exits 0. The first divergence is the earliest instant
fired by one decided runtime and not by another; the oracle certifies that instant when
certification is enabled (`--no-certify` leaves it uncertified).


## Scan paths and GitHub annotations

`chronotary scan [PATH]...` accepts zero or more paths inside the current folder
and merges them into one sorted report. With two or more distinct paths the JSON
report adds `roots` after `root`; every printed path is relative to the current
folder. A path outside the current folder is E305 (exit 64); a missing path is
E300 (exit 66) while the other paths are still scanned. `--format github` emits
one `::error`/`::warning`/`::notice` workflow command per finding, ordered by
severity, file, position and rule, followed by the text summary; `lint EXPR
--format github` omits the file and position. The repository ships
`.pre-commit-hooks.yaml`; install with `pre-commit` and `id: chronotary`.
