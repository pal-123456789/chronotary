# POSIX

The POSIX dialect is the strict five-field syntax: numbers, ranges, lists and
`*` only. It is deliberately smaller than Vixie; a construct that POSIX does not
define is refused rather than accepted with a warning.

## Fields and ranges

`minute hour day-of-month month day-of-week`. Only digits, `*`, ranges and
comma-separated lists are allowed. Names, steps (`*/5`, `1-10/2`) and macros are
`E021` (`NOT_IN_DIALECT`). Weekday numbers are 0–6; `7` is an extension and is
refused as `E021`. The next Monday after Friday 2026-12-18 is 2026-12-21.

<!--run exit=0-->
```console
$ chronotary next "0 0 * * 1" --dialect posix --runtime posix --now 2026-12-18T18:00:00Z
2026-12-21T00:00:00Z
```

Weekday 0 is Sunday; the next Sunday after Friday 2026-12-18 is 2026-12-20.

<!--run exit=0-->
```console
$ chronotary next "0 0 * * 0" --dialect posix --runtime posix --now 2026-12-18T18:00:00Z
2026-12-20T00:00:00Z
```

## Day-of-month and day-of-week

POSIX uses the OR rule when both day fields are restricted, with no star-bit
exception. `0 0 1,15 * 1` runs on the 1st, the 15th and every Monday; after
Friday 2026-12-18 the next such day is Monday 2026-12-21.

<!--run exit=0-->
```console
$ chronotary next "0 0 1,15 * 1" --dialect posix --runtime posix --now 2026-12-18T18:00:00Z
2026-12-21T00:00:00Z
```

## Names and numbering

The POSIX dialect has no month or weekday names (`E021`), no steps (`E021`) and
no macros (`E021`). Months are 1–12 and weekdays are 0–6 with 0 = Sunday. The
full refusal table is in [ERROR_CODES.md](../ERROR_CODES.md); the POSIX edge
rows are `EC-POSIX-001`–`EC-POSIX-005` in [EDGE_CASES.md](../EDGE_CASES.md).

## Clock changes

The shipped DST policy table has no `posix` row: the table in
[DST_POLICY.md](../DST_POLICY.md) lists `cronie.sys`, `debian.sys`,
`vixie4.sys`, `cronie.tz`, `k8s`, `gha-tz`, `quartz`, `systemd`, `eb-scheduler`
and `spring`, not `posix`. Chronotary does not invent a row for POSIX: a zoned
POSIX question currently stops with `E901` (`internal invariant: no policy row
for posix`) rather than guessing. Keep POSIX examples in UTC or name the
runtime whose row applies.

## What Chronotary refuses

Names (`E021`), steps (`E021`), `7` as a weekday (`E021`), macros such as
`@daily` (`E021`), `?`, `L`, `W`, `#` (`E020`) and a wrong field count (`E005`).
These are refusals, not warnings. A caller that needs names or steps must use
the Vixie, Kubernetes or other dialect chapter.

## Traps

- `0 0 * * 7` is a Vixie extension; POSIX weekdays stop at 6.
- `*/5 * * * *` is a step; POSIX has no step syntax.
- The OR rule still surprises: `0 0 1,15 * 1` is not "the 1st and 15th when
  they are Mondays".

## Edge cases

`EC-POSIX-001` (names), `EC-POSIX-002` (steps), `EC-POSIX-003` (weekday 7),
`EC-POSIX-004` (`@daily`) and `EC-POSIX-005` (OR) are listed in
[EDGE_CASES.md](../EDGE_CASES.md). Counting a window uses the same half-open
window as every other dialect: January 2027 has four Mondays.

<!--run exit=0-->
```console
$ chronotary list "0 0 * * 1" --dialect posix --runtime posix --from 2027-01-01T00:00:00Z --to 2027-02-01T00:00:00Z --count 3 --now 2026-12-18T18:00:00Z
2027-01-04T00:00:00Z
2027-01-11T00:00:00Z
2027-01-18T00:00:00Z
```

The leap-day schedule is rare but not never: 29 February 2028 is the next
firing and the 400-year density is 97 runs with a longest gap of 2,921 days.

<!--run exit=0-->
```console
$ chronotary rare "0 0 29 2 *" --dialect posix --runtime posix --now 2026-12-18T18:00:00Z
RARE
evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
firings:  97 per 400 years
longest gap: 2921 days
next:     2028-02-29 00:00 UTC (2028-02-29T00:00:00Z)
```
