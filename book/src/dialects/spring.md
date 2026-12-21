# Spring

Spring's `@Scheduled` cron has six fields: `second minute hour day-of-month
month day-of-week`. It has no year field, supports `?`, `L`, `W` and `#`, and
uses the **AND** rule for the two day fields.

## Fields and ranges

Seconds 0–59, minutes 0–59, hours 0–23, day-of-month 1–31, month 1–12,
day-of-week 0–7. A step larger than the field span is accepted (Spring extends
the range); the year field does not exist. `0 0 0 31W * *` is the weekday
nearest to the 31st; in December 2026 the 31st is a Thursday, so the next firing
is 2026-12-31.

<!--run exit=0-->
```console
$ chronotary next "0 0 0 31W * *" --dialect spring --runtime spring --now 2026-12-18T18:00:00Z
2026-12-31T00:00:00Z
```

`0 0 0 1 1 ?` is 1 January at 00:00:00; the next one after 2026-12-18 is
2027-01-01.

<!--run exit=0-->
```console
$ chronotary next "0 0 0 1 1 ?" --dialect spring --runtime spring --now 2026-12-18T18:00:00Z
2027-01-01T00:00:00Z
```

## Day-of-month and day-of-week

Spring is the dialect where both day fields are restricted as AND, not OR:
`0 0 0 13 * 5` means Friday the 13th. The next one after Friday 2026-12-18 is
13 August 2027.

<!--run exit=0-->
```console
$ chronotary next "0 0 0 13 * 5" --dialect spring --runtime spring --now 2026-12-18T18:00:00Z
2027-08-13T00:00:00Z
```

When both day fields are `?` the expression is refused; when one is `?` the
other alone decides. This is the same text as the Vixie OR example, and the
opposite result: in Vixie `0 0 13 * 5` would run on the 13th **or** any Friday.
See `DIVERGENCES.md` and `CP028` in [LINT_RULES.md](../LINT_RULES.md).

## Names and numbering

Month and weekday names are the three-letter forms (`JAN`–`DEC`,
`SUN`–`SAT`). Spring uses Vixie numbering for weekdays: 0 and 7 are Sunday,
1 is Monday. `L` is the last day of the month; `L-n` offsets backwards; `nW` is
the nearest weekday and `#` is the nth weekday. `0 0 0 29 2 ?` fires on
29 February, so the next one is 2028-02-29.

<!--run exit=0-->
```console
$ chronotary next "0 0 0 29 2 ?" --dialect spring --runtime spring --now 2026-12-18T18:00:00Z
2028-02-29T00:00:00Z
```

## Clock changes

The `spring` row in [DST_POLICY.md](../DST_POLICY.md) skips a gap and does not
document a fold rule. A 01:30 local run in a repeated hour is therefore
`runtime-dependent`, not a guess; `--strict` turns it into `E205`.

<!--run exit=0-->
```console
$ chronotary replay "0 30 1 * * ?" --dialect spring --runtime spring --tz America/New_York --around 2027-11-07 --runtimes spring --now 2026-12-18T18:00:00Z
zone: America/New_York
transition: 2027-11-07T06:00:00Z
runtimes:
  spring (spring) citations: CIT-SPRING-10
wall                  class  spring
2027-11-07 01:30      Fold   RuntimeDependent (spring does not document this DST cell)
first divergence: none
```

## What Chronotary refuses

A year field or a wrong field count is `E005`. `L` alone in the day-of-week is
`E044`, an nth weekday outside 1–5 is `E029`, a `?` outside the two day fields
is `E043` and an unknown name is `E015`; the full table is
[ERROR_CODES.md](../ERROR_CODES.md). Characters such as `~` (cronie) are foreign
tokens (`E006`).

## Traps

- AND, not OR: the same `0 0 13 * 5` text means "13th or Friday" in Vixie and
  "Friday the 13th" in Spring.
- `31W` moves to the nearest weekday, so in a month whose 31st is a Sunday the
  run moves earlier; it does not skip the month.
- `lint` reports `CP006` for rare schedules such as Friday the 13th, and
  `CP011` for a day-of-month that does not exist in every month.

<!--run exit=0-->
```console
$ chronotary lint "0 0 0 13 * 5" --dialect spring --runtime spring --now 2026-12-18T18:00:00Z
note  CP006  rare: 688 runs per 400 years; next 2027-08-13T00:00:00Z; longest gap 427 days.
    help: Check this is intended. The finding shows the density and the next run.
1 findings (0 errors, 0 warnings, 1 notes)
```

## Edge cases

`EC-SP-001` (`31W` skips months where the 31st is a Sunday) and `EC-SP-006`
(weekday `*/2` gives Monday, Wednesday, Friday and Sunday), plus the other
`EC-SP-` rows, are in [EDGE_CASES.md](../EDGE_CASES.md). The Friday-the-13th
pair is `EC-DEC-014`.
