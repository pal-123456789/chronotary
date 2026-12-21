# Kubernetes / robfig

The Kubernetes dialect is the five-field syntax accepted by robfig/cron as
used by Kubernetes `CronJob`. The dialect name is `k8s`; `robfig` is an alias
that also selects the `robfig` runtime.

## Fields and ranges

`minute hour day-of-month month day-of-week`. Steps, ranges, lists and names
are accepted. A weekday step after a name is allowed: `MON-FRI/2` means Monday,
Wednesday and Friday, and its next firing after Friday 2026-12-18 is Monday
2026-12-21 at 09:00 UTC.

<!--run exit=0-->
```console
$ chronotary next "0 9 * * MON-FRI/2" --dialect k8s --runtime k8s --tz UTC --now 2026-12-18T18:00:00Z
2026-12-21T09:00:00Z
```

Weekdays 1–5 run Monday to Friday. With `spec.timeZone: America/New_York` (or
`--tz`), Monday 2026-12-21 at 09:00 EST is 14:00Z.

<!--run exit=0-->
```console
$ chronotary next "0 9 * * 1-5" --dialect k8s --runtime k8s --tz America/New_York --now 2026-12-18T18:00:00Z
2026-12-21T14:00:00Z  2026-12-21T09:00:00-05:00
```

## Day-of-month and day-of-week

Kubernetes follows the robfig star-bit rule: a day field that starts with `*`
turns the pair into AND, while two restricted day fields are OR. `*/2` in the
day-of-month is a starred field, so `0 0 */2 * 1` is AND and fires on an odd
day that is Monday. The first such day after Friday 2026-12-18 is Monday
2026-12-21 — but the next firing of `0 0 */2 * 1` in Kubernetes is Saturday
2026-12-19, because in Kubernetes the step set is ORed with Monday.

<!--run exit=0-->
```console
$ chronotary next "0 0 */2 * 1" --dialect k8s --runtime k8s --tz UTC --now 2026-12-18T18:00:00Z
2026-12-19T00:00:00Z
```

The same text is therefore not equal across runtimes; the witness is the first
date on which the right side fires and the left side does not.

<!--run exit=1-->
```console
$ chronotary eq "0 0 */2 * 1" "0 0 */2 * 1" --left-dialect vixie --left-runtime cronie --right-dialect k8s --right-runtime k8s --tz UTC --now 2026-12-18T18:00:00Z
NOT EQUAL
evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
witness:  2026-12-19 00:00 UTC (2026-12-19T00:00:00Z)  right fires, left does not
          certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
```

## Names and numbering

Month names are `JAN`–`DEC`, weekday names `SUN`–`SAT`. Day-of-week 0 is
Sunday; `7` is refused as `E010`. The robfig parser accepts `?` (flagged as
non-portable by `CP016`) and the anchored `@every` interval; `L`, `W`, `#` and
`~` are refused in this dialect. A `TZ=` or `CRON_TZ=` prefix is accepted by
the dialect but is an error (`CP010`) inside a Kubernetes `spec.schedule`; use
`spec.timeZone` instead. The prefix still works in the expression form:

<!--run exit=0-->
```console
$ chronotary next "TZ=America/New_York 0 9 * * *" --dialect k8s --runtime k8s --now 2026-12-18T18:00:00Z
2026-12-19T14:00:00Z
```

## Clock changes

The `k8s` row in [DST_POLICY.md](../DST_POLICY.md) skips a wall time in a gap
and fires both occurrences of a repeated hour. On 2027-03-14 in New York the
02:30 run is skipped; the next firing is the following day.

<!--run exit=0-->
```console
$ chronotary replay "30 2 * * *" --dialect k8s --runtime k8s --tz America/New_York --around 2027-03-14 --runtimes k8s --now 2026-12-18T18:00:00Z
zone: America/New_York
transition: 2027-03-14T07:00:00Z
runtimes:
  k8s (k8s) citations: CIT-ROBFIG-06
wall                  class  k8s
2027-03-14 02:30      Gap    Skipped
first divergence: none
```

## What Chronotary refuses

`?` is accepted by robfig but is not portable (`CP016`); `L` and `W` are
`E015`, `#` and `~` are `E014`, and weekday `7` is `E010`. A wrong field
count is `E005`. Kubernetes `CronJob` manifests
without `spec.timeZone` get `CP009` (warning), and `TZ=` inside
`spec.schedule` gets `CP010` (error). The code table is
[ERROR_CODES.md](../ERROR_CODES.md).

## Traps

- `*/n` in a day field is OR here but AND in cronie (the `CP004` portability
  trap). `MON-FRI/2` is valid here; Quartz refuses the same text (`E045`).
- A `CronJob` without `spec.timeZone` runs in the controller manager's local
  zone, not UTC; `CP009` warns about it.
- `spec.timeZone` needs Kubernetes 1.25+ (beta, on by default; GA in 1.27);
  older API servers drop the field.

## Edge cases

`EC-K8S-001` (basic schedule), `EC-K8S-002` (step is OR), `EC-K8S-003` (star
step AND), `EC-K8S-004`–`EC-K8S-006` (robfig quirks with `CP016`) and the rest
of the `EC-K8S-` rows are in [EDGE_CASES.md](../EDGE_CASES.md).
