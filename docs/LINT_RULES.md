# Lint rules

The shipped rule registry. `chronotary lint` reports these ids; the full metadata is in `crates/chronotary-core/src/lint/registry.rs`.

| Rule | Name | Severity | Area | What it reports | Help |
|---|---|---|---|---|---|
| CP001 | `dst-gap` | Warning | dst | Schedule has a run time that falls in a DST gap | Move the job outside 01:00-03:59 local, or schedule in UTC. The finding names the first affected date and the runtime row. |
| CP002 | `dst-fold` | Warning | dst | Schedule has a run time inside a repeated (fall-back) hour | Move the job outside the repeated hour, or schedule in UTC. |
| CP003 | `dom-dow-or-trap` | Warning | semantics | Day-of-month and day-of-week are combined with OR | Restrict only one day field, or check `chronotary explain`. |
| CP004 | `star-step-quirk` | Warning | portability | `*/n` in a day field means AND in cronie but OR in Kubernetes | Write `1-31/2` for OR everywhere, or drop one day field. |
| CP005 | `never-fires` | Error | semantics | Schedule never fires | Fix the day/month combination (e.g. `30 2` does not exist). |
| CP006 | `rare-fires` | Note | semantics | Schedule fires very rarely | Check this is intended. The finding shows the density and the next run. |
| CP007 | `gha-min-interval` | Error | github-actions | GitHub Actions schedule runs more often than every 5 minutes | Use an interval of 5 minutes or more. |
| CP008 | `gha-top-of-hour` | Note | github-actions | GitHub Actions schedule at minute 0 (high-load time) | Pick an off-peak minute such as 7 or 23. |
| CP009 | `k8s-no-timezone` | Warning | kubernetes | CronJob without spec.timeZone | Set `spec.timeZone` (e.g. `Etc/UTC`). spec.timeZone needs Kubernetes 1.25+ (beta, on by default; GA in 1.27); on 1.24 only with the alpha CronJobTimeZone gate, and older API servers drop the field. There, write the schedule in the controller's zone or convert it to UTC. |
| CP010 | `k8s-tz-in-schedule` | Error | kubernetes | TZ= or CRON_TZ= inside spec.schedule | Move the zone to `spec.timeZone`. |
| CP011 | `month-end-skip` | Note | semantics | Day 29/30/31 skips months that lack it | Use `L` (Quartz) or a different day if a run every month is needed. |
| CP012 | `weekday-numbering-paste` | Warning | quartz | Weekday numbers may use another dialect's numbering | Use names (`MON-FRI`). |
| CP013 | `collision` | Note | semantics | Two schedules fire at the same instant | Offset one job if they compete for resources. |
| CP014 | `runtime-portability` | Warning | portability | A field has runtime-specific behaviour in another vixie runtime | Name the runtime explicitly when the text is meant for another runtime, or rewrite the field to the portable form. |
| CP015 | `cron-tz-ignored` | Warning | crontab | CRON_TZ= is ignored by Debian and vixie4 | Use cronie for a CRON_TZ line, pass --tz-crontab to the scan, or set the zone in the environment. |
| CP016 | `robfig-quirk-accepted` | Warning | kubernetes | Kubernetes accepts non-portable cron syntax here | Write the standard form shown. |
| CP017 | `quartz-year-horizon` | Note | quartz | Quartz will not compute runs this far ahead | Use explicit near years, or accept that the run will not be scheduled. |
| CP018 | `nondeterministic-field` | Note | crontab | Schedule includes random delay or a random value | Remove the randomness if exact times matter. |
| CP019 | `systemd-timer-jitter` | Note | portability | systemd timer adds randomized delay or accuracy slack | Set AccuracySec=1s if exact times matter. |
| CP020 | `anchor-dependent` | Note | semantics | Interval schedule depends on its start time | Use a calendar expression if fixed times are needed. |
| CP021 | `dst-runtime-dependent` | Warning | dst | DST behaviour of this runtime is undocumented here | Avoid local times in DST transition hours. |
| CP022 | `crontab-format` | Warning | crontab | Crontab file format problem | Convert to LF, add a final newline, and rename without dots. |
| CP023 | `percent-in-command` | Warning | crontab | Unescaped % in the crontab command | Escape it as `\\%`. |
| CP024 | `k8s-starting-deadline` | Note | kubernetes | startingDeadlineSeconds below 10 | Use 10 or more. |
| CP026 | `hours-not-minutes` | Warning | semantics | Runs every minute for a whole hour | Use `0 3 * * *` for once at 03:00. |
| CP027 | `uneven-step` | Note | semantics | Step does not divide the field, so the last gap is uneven | Use a divisor of the field span (e.g. 5, 10, 15). |
| CP028 | `either-day-trap` | Warning | semantics | Runs when the day of month or the weekday matches, not both | Restrict one day field. Check the date inside the job. |
| CP029 | `k8s-concurrency-allow` | Note | kubernetes | CronJob may start a second copy while the previous run is still going | Set `concurrencyPolicy: Forbid` (or `Replace`) if two runs must not overlap. |

Unshipped rules (CP025 and the P2 queue) are absent from the registry. CP014/CP015 ship with Debian/vixie4 and CP019 with systemd.
