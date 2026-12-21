# Vixie / cronie

Vixie cron is the five-field crontab syntax implemented by cronie, Debian cron
and vixie-cron 4.x. This chapter uses the `cronie` runtime; the Debian and
Vixie 4 runtimes share the dialect but differ in their DST and crontab-file
rules (see [DIVERGENCES.md](../DIVERGENCES.md) and
[DST_POLICY.md](../DST_POLICY.md)).

## Fields and ranges

`minute hour day-of-month month day-of-week`, in that order. Minutes run 0–59,
hours 0–23, day-of-month 1–31, month 1–12 and day-of-week 0–7. Steps, ranges and
lists are accepted in every field. A star bit in a day field changes the
day-combination rule (below), so `*/2` in the day-of-month is not the same as
listing the odd days.

The first odd day that is also a Monday after Friday 2026-12-18 is Monday
2026-12-21: 19 December is odd but Saturday, 20 December is even, 21 December is
both odd and Monday.

<!--run exit=0-->
```console
$ chronotary next "0 0 */2 * 1" --dialect vixie --runtime cronie --now 2026-12-18T18:00:00Z
2026-12-21T00:00:00Z
```

Weekdays 1–5 run Monday to Friday. On Monday 2026-12-21 at 09:00 New York
(EST, UTC−05:00) the UTC instant is 14:00Z.

<!--run exit=0-->
```console
$ chronotary next "0 9 * * 1-5" --dialect vixie --runtime cronie --tz America/New_York --now 2026-12-18T18:00:00Z
2026-12-21T14:00:00Z  2026-12-21T09:00:00-05:00
```

## Day-of-month and day-of-week

When both day fields are restricted and neither has a star bit, cronie runs the
job when the day-of-month **or** the day-of-week matches. When a day field starts
with `*` (the star bit), the two fields are **anded**. That is why
`0 0 */2 * 1` above needs an odd date that is a Monday, and why `0 9 1-7 * 1`
runs on the 1st–7th of the month and on every Monday — 124 days in 2027, not 12.
The lint rule `CP028` reports that trap; see [LINT_RULES.md](../LINT_RULES.md).

## Names and numbering

Month names are `JAN`–`DEC` and weekday names are `SUN`–`SAT`; names and numbers
can be mixed. Day-of-week `0` and `7` both mean Sunday and canonicalise to `0`.
The next Sunday after Friday 2026-12-18 is 2026-12-20.

<!--run exit=0-->
```console
$ chronotary next "0 0 * * 7" --dialect vixie --runtime cronie --now 2026-12-18T18:00:00Z
2026-12-20T00:00:00Z
```

## Clock changes

The policy row is `cronie.sys` for the system zone and `cronie.tz` for a zone
set with `--tz`/`CRON_TZ`. In a repeated (fall-back) hour a wildcard-hour job
runs on both passes, while a fixed-hour job runs once. The next occurrence is
computed under the same rows. See the `cronie.sys` and `cronie.tz` rows in
[DST_POLICY.md](../DST_POLICY.md).

On 2027-11-07 in New York the `0 * * * *` job fires again at 01:00 EST while
`0 0-23 * * *` does not; the witness is certified by `chronotary-oracle`.

<!--run exit=1-->
```console
$ chronotary eq "0 * * * *" "0 0-23 * * *" --tz America/New_York --runtime cronie --now 2026-12-18T18:00:00Z
NOT EQUAL
evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
witness:  2027-11-07 01:00 EST (2027-11-07T06:00:00Z)  left fires, right does not
          certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
```

## What Chronotary refuses

The dialect refuses a wrong field count (`E005`), Quartz-only tokens such as
`?`, `L`, `W` and `#` (`E020`), a reversed range (`E011`) and a zero step
(`E012`); the exact code table is [ERROR_CODES.md](../ERROR_CODES.md). `@reboot`
parses as a macro but time questions about it return `E201`; cronie's `~`
random-delay field is refused on time questions with `E200`.

## Traps

- `0 9 1-7 * 1` looks like "the first Monday" but is an OR of days 1–7 and every
  Monday. `lint` reports `CP028` (warning, exit 1).

<!--run exit=1-->
```console
$ chronotary lint "0 9 1-7 * 1" --dialect vixie --runtime cronie --now 2026-12-18T18:00:00Z
warning  CP028  runs on 124 days in 2027, not 12: cron runs this when the day of month OR the weekday matches.
    help: Restrict one day field. Check the date inside the job.
1 findings (0 errors, 1 warnings, 0 notes)
```

- A star step in one day field (`*/n`) silently switches the combination to AND;
  see `CP004` in [LINT_RULES.md](../LINT_RULES.md) and the `CP003` OR-trap rule.

## Edge cases

The catalogue's Vixie area is [EDGE_CASES.md](../EDGE_CASES.md): `EC-VIX-003`
(both day fields restricted is OR), `EC-VIX-004` and `EC-VIX-006` (star step is
AND), `EC-VIX-001` (all-star is AND), plus the `EC-VIX-` rows for names,
ranges, macros and the cronie-specific refusals.
