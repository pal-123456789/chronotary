# GitHub Actions

GitHub Actions cron is a five-field schedule with one hard difference from
Vixie: it runs in UTC. A workflow can add a `timezone:` key (the `gha-tz`
runtime); without it the `utc` policy row applies.

## Fields and ranges

`minute hour day-of-month month day-of-week`, five fields. Steps, ranges and
lists are accepted; names are accepted. The minimum interval is five minutes.
Weekdays 1–5 run Monday to Friday; the next weekday run after Friday
2026-12-18 is Monday 2026-12-21 at 05:30 UTC.

<!--run exit=0-->
```console
$ chronotary next "30 5 * * 1-5" --dialect gha --runtime gha --now 2026-12-18T18:00:00Z
2026-12-21T05:30:00Z
```

A schedule without a `timezone:` key runs in UTC. `0 9 * * *` therefore fires at
09:00Z on Saturday 2026-12-19, not at 09:00 New York.

<!--run exit=0-->
```console
$ chronotary next "0 9 * * *" --dialect gha --runtime gha --now 2026-12-18T18:00:00Z
2026-12-19T09:00:00Z
```

## Day-of-month and day-of-week

GitHub Actions uses the OR rule when both day fields are restricted. The
`A-GHA-01` rule and the `CP028` / `CP003` lint ids describe it; the edge rows
are `EC-GHA-` in [EDGE_CASES.md](../EDGE_CASES.md). A `?`, `L`, `W` or `#` token
is a Quartz form and is refused as `E020`.

## Names and numbering

Month names are `JAN`–`DEC`, weekday names `SUN`–`SAT`; lowercase names are
accepted. Day-of-week 0 is Sunday and 6 is Saturday; `7` is refused as `E010`.
The next Sunday is 2026-12-20.

<!--run exit=0-->
```console
$ chronotary next "0 0 * * 0" --dialect gha --runtime gha --now 2026-12-18T18:00:00Z
2026-12-20T00:00:00Z
```

## Clock changes

Without `timezone:` the `utc` row in [DST_POLICY.md](../DST_POLICY.md) applies:
there is no local gap or fold. With `timezone:` the `gha-tz` row applies, and a
fold whose behaviour GitHub does not document is reported as
`runtime-dependent` rather than guessed. On 2027-11-07 at 01:30 New York the
`gha-tz` row says runtime-dependent.

<!--run exit=0-->
```console
$ chronotary replay "30 1 * * *" --dialect gha --runtime gha --tz America/New_York --around 2027-11-07 --runtimes gha-tz --now 2026-12-18T18:00:00Z
zone: America/New_York
transition: 2027-11-07T06:00:00Z
runtimes:
  gha-tz (gha) citations: CIT-GHA-05
wall                  class  gha-tz
2027-11-07 01:30      Fold   RuntimeDependent (gha-tz does not document this DST cell)
first divergence: none
```

## What Chronotary refuses

A six-field expression is `E005` (`WRONG_FIELD_COUNT`), `@daily` is `E023`
(`MACRO_NOT_IN_DIALECT`), `?` and Quartz tokens are `E020`, weekday `7` is
`E010`, and `~` is `E006`. The full table is [ERROR_CODES.md](../ERROR_CODES.md).
A workflow that means 09:00 New York cannot be translated to a plain UTC GHA
line without a timezone; `translate` refuses with a counterexample:

<!--run exit=1-->
```console
$ chronotary translate "0 9 * * *" --from vixie --tz America/New_York --to gha --now 2026-12-18T18:00:00Z
cannot translate: same text, different runtime behaviour
counterexample: 2027-03-14T13:00:00Z (Sunday 14th): the source fires, the rewrite does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
hint: GitHub Actions runs cron in UTC; set `timezone:` in the workflow or pass `--to-tz`.
```

## Traps

- A schedule more frequent than every five minutes is refused by `CP007`
  (error, exit 1). `*/2 * * * *` also hits `CP008` at minute 0.

<!--run exit=1-->
```console
$ chronotary lint "*/2 * * * *" --dialect gha --runtime gha --now 2026-12-18T18:00:00Z
error  CP007  runs 2 minutes apart at 2026-12-18T18:02:00Z -> 2026-12-18T18:04:00Z; GitHub's minimum interval is 5 minutes.
    help: Use an interval of 5 minutes or more.
note  CP008  runs at minute 0; GitHub documents high load at the start of every hour.
    help: Pick an off-peak minute such as 7 or 23.
2 findings (1 errors, 0 warnings, 1 notes)
```

- `timezone:` is a workflow key, not part of the cron text. `TZ=` in the cron
  scalar is `E021`, not a zone.

## Edge cases

`EC-GHA-001` (weekdays in UTC), `EC-GHA-003` (weekday 7), `EC-GHA-004`
(`@daily`), `EC-GHA-005` (`?`) and the remaining `EC-GHA-` rows are in
[EDGE_CASES.md](../EDGE_CASES.md).
