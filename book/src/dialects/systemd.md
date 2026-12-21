# systemd

systemd timer calendars are `OnCalendar=` expressions, not five-field crontab
lines: a weekday prefix, a date pattern and a time, with macros such as `daily`.
The example `Mon *-*-* 09:00:00` is Monday at 09:00:00; the next one after
Friday 2026-12-18 is Monday 2026-12-21.

## Fields and ranges

An `OnCalendar` expression is `[weekday] date time`: the weekday prefix is
optional, the date has year-month-day with `*` wildcards, and the time is
`HH:MM[:SS]`. `daily` is a macro for `*-*-* 00:00:00`, so its next firing after
2026-12-18 is 2026-12-19 at midnight.

<!--run exit=0-->
```console
$ chronotary next "Mon *-*-* 09:00:00" --dialect systemd --runtime systemd --now 2026-12-18T18:00:00Z
2026-12-21T09:00:00Z
```

<!--run exit=0-->
```console
$ chronotary next "daily" --dialect systemd --runtime systemd --now 2026-12-18T18:00:00Z
2026-12-19T00:00:00Z
```

Weekday ranges use `..`: `Mon..Fri 09:00` is Monday to Friday at 09:00. With
`--tz Europe/Berlin` the Monday 2026-12-21 09:00 local time is 08:00Z.

<!--run exit=0-->
```console
$ chronotary next "Mon..Fri 09:00" --dialect systemd --runtime systemd --tz Europe/Berlin --now 2026-12-18T18:00:00Z
2026-12-21T08:00:00Z  2026-12-21T09:00:00+01:00
```

## Day-of-month and day-of-week

The weekday prefix and the date part are matched together, so a run happens only
when both match. `Mon *-*-13 09:00:00` is Monday the 13th; the next one after
2026-12-18 is 13 September 2027. `~` is the last day of the month:
`*-*~1` fires on 2026-12-31, the last day of December.

<!--run exit=0-->
```console
$ chronotary next "Mon *-*-13 09:00:00" --dialect systemd --runtime systemd --now 2026-12-18T18:00:00Z
2027-09-13T09:00:00Z
```

<!--run exit=0-->
```console
$ chronotary next "*-*~1" --dialect systemd --runtime systemd --now 2026-12-18T18:00:00Z
2026-12-31T00:00:00Z
```

## Names and numbering

Weekdays are named (`Mon`–`Sun`) and month days are numbers; systemd does not
use a numeric day-of-week numbering in `OnCalendar`. A weekday range must be in
week order: `Fri..Mon` is refused as `E054`. A range that wraps the week is not
a range.

## Clock changes

The `systemd` row in [DST_POLICY.md](../DST_POLICY.md) skips a gap and fires the
first occurrence of a repeated hour. On 2027-03-14 in New York the 02:30 run is
skipped; the next firing is on the following day.

<!--run exit=0-->
```console
$ chronotary replay "*-*-* 02:30:00" --dialect systemd --runtime systemd --tz America/New_York --around 2027-03-14 --runtimes systemd --now 2026-12-18T18:00:00Z
zone: America/New_York
transition: 2027-03-14T07:00:00Z
runtimes:
  systemd (systemd) citations: CIT-SYSTEMD-01
wall                  class  systemd
2027-03-14 02:30      Gap    Skipped
first divergence: none
```

## What Chronotary refuses

A five-field crontab line is not systemd syntax (`E051`); `*/15:00` is `E052`
with the hint `0/15`; `Fri..Mon` is `E054`; `*-*~29` is `E055` (day 29 is not
the last day in every month). Use `~29` only where 29 is the month end.
The codes are in [ERROR_CODES.md](../ERROR_CODES.md).

## Traps

- `daily` is midnight, not "sometime today".
- `~` is the last calendar day, not the last weekday; `*-*~1` is 31 December in
  December, not "the last Monday".
- systemd timers have `AccuracySec` and randomized delay by default; `CP019`
  notes that a timer can fire later than the calendar says.
- `Mon..Fri 09:00` is a weekday range; `Fri..Mon` is refused (`E054`).

## Edge cases

`EC-SD-001` (weekdays with a zone), `EC-SD-002` (`daily`), `EC-SD-003`
(`*-*~1`), `EC-SD-004` (`*-*~29`), `EC-SD-005` (`*/15:00`) and `EC-SD-006`
(`Fri..Mon`) are in [EDGE_CASES.md](../EDGE_CASES.md).
