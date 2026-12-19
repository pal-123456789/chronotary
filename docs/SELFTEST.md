# The selftest judge set

`chronotary selftest` checks three groups on a fixed clock (`2026-12-18T18:00:00Z`):

1. `cases:` 60 embedded cases (50 committed `fixtures/edge/*.toml` rows plus 10
   in-code `explain`/`why` cases listed below);
2. `differential:` 20,000 random `(expression, zone, runtime, instant)` checks of
   core's occurrence engine against the independent oracle's `fire_set`, from
   seed `0xC0FFEE2026` (the first firing strictly after each instant);
3. `witnesses:` 200 random unequal UTC `eq` pairs, each with a certified witness.

The plan's judge-set rows are the 50 fixture rows below. In-code cases exist
because the `explain`/`why` driver rows arrive with P-033; their expectations
come from the committed core T-13 tests. Every case carries its verification in
the selftest implementation: parse rows compare ok/code/canonical, decide rows
compare verdict/evidence/witness/certification, lint rows compare the exact rule
set, translate rows compare the line or the certified refusal, and explain/why
rows compare the published sentences and DST effects.

## Fixture rows (50)

| Id | Area | Fixture | What it checks |
|---|---|---|---|
| EC-VIX-001 | vixie | parse.toml | plain five-field parse |
| EC-VIX-004 | vixie | parse.toml | `*/2` DOM and `sun` |
| EC-VIX-010 | vixie | parse.toml | E010 day 0 |
| EC-VIX-013 | vixie | parse.toml | E011 reversed range |
| EC-VIX-016 | vixie | parse.toml | E015 full month name |
| EC-MAC-001 | macros | parse.toml | `@daily` |
| EC-MAC-003 | macros | parse.toml | `@hourly` |
| EC-MAC-004 | macros | parse.toml | E022 `@Daily` |
| EC-MAC-005 | macros | parse.toml | `@reboot` accepted |
| EC-MAC-006 | macros | parse.toml | E020 `@every` in vixie |
| EC-LEX-001 | lexer | parse.toml | E001 empty input |
| EC-LEX-002 | lexer | parse.toml | E001 whitespace only |
| EC-LEX-003 | lexer | parse.toml | E002 input too long |
| EC-LEX-004 | lexer | parse.toml | trailing spaces accepted |
| EC-LEX-006 | lexer | parse.toml | E003 control character |
| EC-POSIX-001 | posix | parse.toml | E021 names |
| EC-POSIX-002 | posix | parse.toml | E021 steps |
| EC-POSIX-003 | posix | parse.toml | E021 DOW 7 |
| EC-POSIX-004 | posix | parse.toml | E021 macro |
| EC-POSIX-005 | posix | parse.toml | POSIX OR days accepted |
| EC-GHA-001 | gha | parse.toml | plain GHA expression |
| EC-GHA-003 | gha | parse.toml | E010 DOW 7 |
| EC-GHA-004 | gha | parse.toml | E023 macro |
| EC-GHA-012 | gha | parse.toml | gap-time expression parses |
| EC-GHA-014 | gha | parse.toml | E101 `Local` timezone |
| EC-K8S-001 | k8s | parse.toml | `*/10` accepted |
| EC-K8S-004 | k8s | parse.toml | `*-5` quirk accepted |
| EC-K8S-010 | k8s | parse.toml | E010 DOW 7 |
| EC-K8S-021 | k8s | parse.toml | E022 `@Daily` |
| EC-K8S-042 | k8s | parse.toml | E100 unknown prefix zone |
| EC-QZ-001 | quartz | quartz.toml | E010 minute 99 |
| EC-QZ-007 | quartz | quartz.toml | E042 step over span |
| EC-QZ-033 | quartz | quartz.toml | month step |
| EC-QZ-041 | quartz | quartz.toml | wrapped DOM range |
| EC-QZ-070 | quartz | quartz.toml | lowercase `l` accepted |
| EC-DEC-007 | decide | decide.toml | equal quarter-hour pair |
| EC-DEC-008 | decide | decide.toml | `1-5` equals `MON-FRI` |
| EC-DEC-011 | decide | decide.toml | never fires |
| EC-DEC-030 | decide | decide.toml | cronie fold witness `2027-11-07T06:00:00Z` |
| EC-DEC-043 | decide | decide.toml | not equal with witness |
| EC-LINT-001 | lint | lint.toml | CP001 gap |
| EC-LINT-003 | lint | lint.toml | CP003 OR trap |
| EC-LINT-007 | lint | lint.toml | CP007 + CP008 companion |
| EC-LINT-009 | lint | lint.toml | CP009 from CronJob metadata |
| EC-LINT-028 | lint | lint.toml | CP028 either-day trap |
| EC-TR-027 | translate | translate.toml | first Monday to vixie |
| EC-TR-028 | translate | translate.toml | first Monday to k8s refused with witness |
| EC-VIX-042 | vixie | parse.toml | E204 unshipped runtime |
| EC-LINT-036 | lint | lint.toml | CP028 124 days in 2027 |
| EC-QZ-071 | quartz | quartz.toml | E045 name step |

## In-code explain/why cases (10)

| Id | What it checks |
|---|---|
| EC-EXP-001 | quarter-hour office sentence |
| EC-EXP-002 | CP003 trap and Monday suggestion |
| EC-EXP-006 | CP011 month-end note |
| EC-EXP-007 | wildcard DST note in New York |
| EC-EXP-008 | month list names |
| EC-WHY-001 | k8s gap trace (did not fire) |
| EC-WHY-002 | cronie fixed fold runs first pass only |
| EC-WHY-004 | GHA fold is runtime-dependent |
| EC-WHY-007 | cronie wildcard fold fires on both passes |
| EC-WHY-008 | never-firing trace has no neighbours |

## Totals and deferred groups

On this base the text report is:

```text
chronotary 0.1.0; tzdata 2026f (jiff-tzdb) = 2026f (tzdb_data)
cases:        60/60 ok
differential: 20000/20000 agree (seed 0xC0FFEE2026)
witnesses:    200/200 certified
selftest: OK (20260 checks)
```

`--checks N` replaces the differential count (for example `--checks 5` gives
`differential: 5/5 agree` and `selftest: OK (265 checks)`). The `audit:` line
and its 20 checks are P-041 (INN-03); without that merged base the plan's
20,280/285 totals drop to 20,260/265 (MOD-16 18.3). `--hostile` and its 80 rows
belong to P-033; the flag is absent on this base and is a clap usage error
(exit 64), not a silent pass.
