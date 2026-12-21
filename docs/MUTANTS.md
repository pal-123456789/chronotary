# Mutation testing

Status: no full mutation run has completed in this tree, so no score is claimed. The workflow, merge, gate, report and triage machinery is present; the committed summary is written only from a completed full run.

| Total | Caught | Missed | Timeout | Unviable | Score | Equivalent | Commit | Run |
|---:|---:|---:|---:|---:|---:|---:|---|---|
| <!--V:mutants_total-->0<!--/V--> | 0 | 0 | 0 | 0 | <!--V:mutation_kill-->not recorded<!--/V--> | <!--V:mutants_equivalent-->0<!--/V--> | <!--V:mutants_as_of-->not recorded<!--/V--> | - |

Scope: calendar, decider, occurrence, `tz/resolve.rs`, the dialect parsers, `precheck.rs` and `cursor.rs`, as listed in `examine_globs` of `.cargo/mutants.toml`. Score: `floor(1000 * caught / (caught + missed + timeout))`; unviable mutants are outside the denominator and timeouts count as not caught.

## Survivors

| Key | Line at that commit | Outcome | Kind | Argument |
|---|---:|---|---|---|

## Closed by a new test

| Key | Test | First seen |
|---|---|---|

## Reproduce one row locally

```sh
PROPTEST_CASES=32 cargo mutants -p chronotary-core -f <file> -j 1
```

Run `cargo xtask mutants-merge`, then `cargo xtask mutants-gate --fresh`, then `cargo xtask mutants-report docs/mutants/summary.json --out docs/MUTANTS.md` after a successful full `mutants.yml` run.
