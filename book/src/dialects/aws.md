# AWS EventBridge

AWS EventBridge cron is wrapped in `cron(...)` and has six fields with a
required year: `minute hour day-of-month month day-of-week year`. EventBridge
rules (`eventbridge-rule`) run in UTC; EventBridge Scheduler
(`eventbridge-scheduler`) takes a zone. This chapter uses the rule runtime
unless it says otherwise.

## Fields and ranges

Minutes 0–59, hours 0–23, day-of-month 1–31, month 1–12, day-of-week 1–7,
year 1970–2199. Seconds are not part of the syntax. `?` is allowed only in a day
field and one of the two day fields must be `?`. `cron(0 12 * * ? *)` is daily
at 12:00 UTC; the next run after Friday 2026-12-18 is Saturday 2026-12-19.

<!--run exit=0-->
```console
$ chronotary next "cron(0 12 * * ? *)" --dialect aws --runtime eventbridge-rule --now 2026-12-18T18:00:00Z
2026-12-19T12:00:00Z
```

The year field is required and fixed to the listed years; `cron(0 0 1 1 ? 2027)`
fires on 1 January 2027 only.

<!--run exit=0-->
```console
$ chronotary next "cron(0 0 1 1 ? 2027)" --dialect aws --runtime eventbridge-rule --now 2026-12-18T18:00:00Z
2027-01-01T00:00:00Z
```

## Day-of-month and day-of-week

One day field is `?` and the other is restricted; both restricted is `E025` and
both `?` is `E026`. `cron(0 12 * * * *)` (both `*`) is refused as `E025`.
`L`, `L-n` and `LW` are not documented EventBridge syntax (`E038`); `nW` is
accepted.

## Names and numbering

Month names are `JAN`–`DEC`, weekday names `SUN`–`SAT`. EventBridge numbers
weekdays **1 = Sunday through 7 = Saturday**; `0` is refused as `E027`.
`cron(0 9 ? * 2 *)` is Monday 09:00 UTC; after Friday 2026-12-18 the next
Monday is 2026-12-21.

<!--run exit=0-->
```console
$ chronotary next "cron(0 9 ? * 2 *)" --dialect aws --runtime eventbridge-rule --now 2026-12-18T18:00:00Z
2026-12-21T09:00:00Z
```

`cron(0 9 ? * 7 *)` is Saturday; the next one is 2026-12-19.

<!--run exit=0-->
```console
$ chronotary next "cron(0 9 ? * 7 *)" --dialect aws --runtime eventbridge-rule --now 2026-12-18T18:00:00Z
2026-12-19T09:00:00Z
```

## Clock changes

EventBridge rules run in UTC and use the `utc` row in
[DST_POLICY.md](../DST_POLICY.md); passing `--tz` to the rule runtime is refused
as `E050` (`EventBridge rules run in UTC`). EventBridge Scheduler accepts a zone
and uses the `eb-scheduler` row (gap skipped, fold second). The next Monday
09:00 New York under the Scheduler runtime is 2026-12-21 at 14:00Z.

<!--run exit=0-->
```console
$ chronotary next "cron(0 9 ? * 2 *)" --dialect aws --runtime eventbridge-scheduler --tz America/New_York --now 2026-12-18T18:00:00Z
2026-12-21T14:00:00Z  2026-12-21T09:00:00-05:00
```

## What Chronotary refuses

A missing `cron(...)` wrapper is `E035`, a bad `rate(...)` is `E036`, `at()`
inside an EventBridge rule is `E037`, undocumented syntax such as `L-n`/`LW` is
`E038`, both day fields restricted is `E025`, both `?` is `E026`, weekday `0`
is `E027`, a year outside 1970–2199 is `E032`, and `--tz` on the rule runtime
is `E050`. See [ERROR_CODES.md](../ERROR_CODES.md).

## Traps

- `1-5` in the day-of-week is Sunday to Thursday, not Monday to Friday.
  `lint` reports `CP012` (warning, exit 1).

<!--run exit=1-->
```console
$ chronotary lint "cron(0 9 ? * 1-5 *)" --dialect aws --runtime eventbridge-rule --now 2026-12-18T18:00:00Z
warning  CP012  aws numbers weekdays SUN=1: "1-5" is Sunday to Thursday, not Monday to Friday.
    help: Use names (`MON-FRI`).
1 findings (0 errors, 1 warnings, 0 notes)
```

- The year field is mandatory; omitting it is a field-count error, not a
  "every year" wildcard.
- `rate(5 minutes)` is an interval, not a calendar schedule; it is anchored and
  `eq`/`never` refuse it (`E202`).

## Edge cases

`EC-EB-001` (daily UTC), `EC-EB-002` (Mon–Fri as `2-6`), `EC-EB-003` (SUN–THU
with `CP012`), `EC-EB-004` (both day fields), `EC-EB-005` (both `?`), `EC-EB-006`
(five fields) and the rest of the `EC-EB-` rows are in
[EDGE_CASES.md](../EDGE_CASES.md).
