# Quartz

Quartz is the six- or seven-field syntax with seconds first and an optional
year: `second minute hour day-of-month month day-of-week [year]`. It has the
richest day vocabulary (`L`, `L-n`, `LW`, `W`, `#`) and the strictest
day-combination rule: exactly one day field must be `?`.

## Fields and ranges

Seconds 0–59, minutes 0–59, hours 0–23, day-of-month 1–31, month 1–12,
day-of-week 1–7, year 1970–2199. The year is optional; when present it fixes the
set of years. `0 0 0 1 1 ? 2027` fires only on 1 January 2027.

<!--run exit=0-->
```console
$ chronotary next "0 0 0 1 1 ? 2027" --dialect quartz --runtime quartz --now 2026-12-18T18:00:00Z
2027-01-01T00:00:00Z
```

`MON#1` is the first Monday of the month. After Friday 2026-12-18 the next
first Monday is 4 January 2027 (January 2027 starts on a Friday).

<!--run exit=0-->
```console
$ chronotary next "0 0 9 ? * MON#1" --dialect quartz --runtime quartz --now 2026-12-18T18:00:00Z
2027-01-04T09:00:00Z
```

## Day-of-month and day-of-week

Exactly one of the two day fields must be `?`; both restricted is `E025`, both
`?` is `E026`. `L` is the last day of the month, `L-n` offsets from it, `LW`
is the last weekday, `nW` is the weekday nearest to day n, and `#` is the nth
weekday. `15W,LW` in December 2026: the 15th is a Tuesday so `15W` fires on the
15th (already past on 18 December), while `LW` is Thursday 31 December.

<!--run exit=0-->
```console
$ chronotary next "0 0 9 15W,LW * ?" --dialect quartz --runtime quartz --now 2026-12-18T18:00:00Z
2026-12-31T09:00:00Z
```

## Names and numbering

Month names are `JAN`–`DEC`, weekday names `SUN`–`SAT`; three-letter names
are canonical. Quartz weekdays are 1–7 with **1 = Sunday** and **7 = Saturday**;
`0` is refused as `E027` because it belongs to Vixie/Spring numbering. A step
after a name is refused: Quartz would ignore the `/2` and run every weekday, so
`MON-FRI/2` is `E045` with the numeric hint `2-6/2`. Use numbers for steps.

## Clock changes

The `quartz` row in [DST_POLICY.md](../DST_POLICY.md) skips a gap and fires only
the second occurrence of a repeated hour. On 2027-11-07 in New York the 01:30
run fires at 06:30Z, not at the first 05:30Z occurrence.

<!--run exit=0-->
```console
$ chronotary replay "0 30 1 * * ?" --dialect quartz --runtime quartz --tz America/New_York --around 2027-11-07 --runtimes quartz --now 2026-12-18T18:00:00Z
zone: America/New_York
transition: 2027-11-07T06:00:00Z
runtimes:
  quartz (quartz) citations: CIT-QUARTZ-10
wall                  class  quartz
2027-11-07 01:30      Fold   Fires [06:30Z]
first divergence: none
```

## What Chronotary refuses

Both day fields restricted (`E025`), both `?` (`E026`), weekday `0` (`E027`),
a step after a name (`E045`), a year outside 1970–2199 (`E032`), a wrong field
count (`E005`) and the other codes in [ERROR_CODES.md](../ERROR_CODES.md).

## Traps

- `0` is not Sunday in Quartz. Use `1` or `SUN`.
- `MON-FRI/2` is not "Monday, Wednesday, Friday" in Quartz; real Quartz ignores
  the step. Chronotary refuses it rather than guessing.
- `lint` reports `CP012` when a numeric or W/L weekday field is likely a
  paste from another dialect's numbering; see [LINT_RULES.md](../LINT_RULES.md).

<!--run exit=1-->
```console
$ chronotary lint "0 0 9 15W,LW * ?" --dialect quartz --runtime quartz --now 2026-12-18T18:00:00Z
warning  CP012  quartz weekday field "15W,LW": requires Quartz >= 2.5.0.
    help: Use names (`MON-FRI`).
1 findings (0 errors, 1 warnings, 0 notes)
```

- Real Quartz 2.5.2 can drop later runs when a nearest-weekday date moves
  forward in UTC; `W011` warns and `--strict` turns it into `E205`
  (`DIV-QZ-32` in [DIVERGENCES.md](../DIVERGENCES.md)).

## Edge cases

`EC-QZ-001`–`EC-QZ-003` (out-of-range sentinels), `EC-QZ-007` (step exceeds
span), `EC-QZ-012`/`EC-QZ-013` (long names) and the `EC-QZ-` rows for L/W/#
and the year horizon are in [EDGE_CASES.md](../EDGE_CASES.md).
