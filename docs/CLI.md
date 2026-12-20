# Command-line reference

One binary, no runtime dependencies, no network. Every command takes the shared
options (`--format text|json|sarif`, `--color`, `--now`, `--since`, `--tz`,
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
| `explain EXPR` / `why EXPR` | English sentence, traps, next runs and field trace |
| `lint EXPR` | the shipped CP rules with stable ids and help |
| `scan PATH` | bounded repository scan with SARIF/JSON/text output |
| `policies` | the shipped DST policy rows and citations |
| `selftest` | judge cases, differential checks, witnesses, audit and hostile suite |
| `demo` | the six-beat guided tour with a fixed clock |
| `version` | version, tzdata, pinned libraries and commit |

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
| 8 | runtime-dependent question under `--strict` (E205) |
| 9 | UNDECIDED: runtime-dependent verdict without `--strict` |
| 64 | usage, configuration or missing required argument |
| 66 | scan path missing (E300) |
| 74 | output failure (E303) |

Precedence is 7 > 74 > 6 > 66 > 2/4/5 > 9 > 1 > 0. `--strict` turns a
runtime-dependent decision into E205 exit 8; an unsupported dialect is E034 exit 2
and an unsupported translation target is E203 exit 8. Error and warning codes are
generated in `docs/ERROR_CODES.md`; the lint ids are in `docs/LINT_RULES.md`.

## Configuration and policies

`.chronotary.toml` is searched from the current directory upward, stopping at
`.git`; `--no-config` skips it. Invalid configuration is E301 exit 64. The
`[defaults]`, `[lint]`, `[scan]` and `[gha]` keys are documented in
`crates/chronotary-cli/src/config.rs`; CLI flags win by argv presence.

`--policy` accepts a shipped row id or `gap=skip|shift|at-transition|shift-back`
with an optional `fold=first|second|both`. The synthetic what-if row is local and
prints a note in text mode; real-runtime evidence strings are unchanged.
