# Command-line reference

One main binary (`chronotary`) plus the separate `chronotary-verify` certificate
checker; no runtime dependencies, no network. Every command takes the shared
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
`lint` accepts `--rules` and `--disable` and `--fail-on`; `scan` accepts
`--fail-on`, `--exclude`, `--runtime-crontab`, `--tz-crontab`,
`--assume-k8s-zone`, `--collision-limit` and atomic `--output FILE`.

`eq`, `subset` and `never` accept `--emit-cert FILE`: the run writes a
`chronotary/cert/v1` certificate of the UTC or fixed-offset answer, prints
`certificate written: FILE` on stderr, and leaves stdout byte-identical to the run
without the flag. A zoned side, two different fixed offsets, or text the oracle
cannot read refuses with E207, exit 8, and writes no file. The flag exists only on
those three commands; elsewhere clap reports a usage error, exit 64.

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
| 8 | runtime-dependent question under `--strict` (E205) or a certificate refusal (E207) |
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
