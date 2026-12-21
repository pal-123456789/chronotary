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

## Fixes (OD-01)

`chronotary lint --fix` is a certified autofix, not a formatter. A candidate is
shown or applied only after `chronotary_engine::fix::prove_fix` passes the proof
gate: both the original and the candidate are cross-parsed by the clean-room text
parser, `decide_eq` returns EQUAL with `exact (period proof; ...)`, the oracle's
146,097-day audit agrees for UTC and fixed offsets, and re-linting the candidate
adds no finding and hides no warning or error other than the rule being fixed.
Any divergence is E902/E903 (exit 7) and no file in that run is written.

### Design rule (binding)

1. **A fix never changes when a job runs.** If B is EQUAL to A under runtime R,
   A and B fire at exactly the same instants under R. Every rule whose trigger
   depends only on the firing set (CP001, CP002, CP005, CP006, CP007, CP008,
   CP011, CP013, CP021, and CP029 together with the unchanged
   `concurrencyPolicy`) therefore gives the same answer for B; `--fix` cannot
   clear a behaviour finding, and it does not try.
2. **Two kinds of findings have candidates.**
   - **Portability findings** (CP004 star-step-quirk, CP016 robfig-quirk-accepted):
     the runtime reads the text one way and other tools read it another way. The
     candidate keeps the runtime's own reading and spells it so every reader
     agrees. When proved EQUAL it is applied.
   - **Intent findings** (CP003, CP012, CP026, CP028): the candidate is the
     rule's own suggestion. It describes a *different* schedule, so the proof
     refuses it and prints the certified witness. A Suggestion candidate is
     never applied, even when the rare case is proved EQUAL (outcome
     `suggestion-equal`: "the suggested text means the same; edit by hand if you
     prefer it"); the finding and exit code do not change.
3. **No silencing rewrites.** Chronotary never invents an equal spelling only to
   make an intent warning disappear.

With the rules shipped in OD-01, only Kubernetes and robfig schedules receive
applied fixes. Under cronie, posix and gha a `*/n` day field already reads as
AND, so the CP004 candidate is not equal there and is refused with a witness.
The crontab and GitHub Actions splice paths exist and apply as soon as a rule
yields equal candidates for those runtimes.

### Candidates

| Rule | Candidate | Kind |
|---|---|---|
| CP004 star-step-quirk | the `*/n` day field becomes `1-31/n` (DOM) or the dialect's `0-6/n`/`1-7/n` (DOW); every other field keeps its original text | Portable |
| CP016 robfig-quirk-accepted | the canonical IR rendered in the same dialect, with a full k8s field written `*` | Portable |
| CP003 dom-dow-or-trap | the And form with the redundant side starred (for `0 0 1-31 * 1`, `0 0 * * 1`) | Suggestion |
| CP012 weekday-numbering-paste | the weekday names of the Vixie reading (`1-5` becomes `MON-FRI`) | Suggestion |
| CP026 hours-not-minutes | `0 HH * * *` (the rule's hint) | Suggestion |
| CP028 either-day-trap | the cronie And line when one exists (`0 9 */31,2-7 * 1`); none for k8s | Suggestion |
| every other rule | none | - |

### Outcomes

`fixed`, `would-fix`, `not-equal`, `not-exact`, `no-candidate`,
`changes-findings`, `suggestion-equal`, `quoting`, `not-addressable`,
`skipped-symlink`, `file-changed`, `write-failed`.

- `quoting`: the proven text cannot be spelled in the original style (for
  example `* * * * *` would start a YAML plain scalar, so it needs quotes by
  hand). Nothing is written.
- `not-addressable`: the value is a block scalar, an alias, or its decoded raw
  bytes differ from the extracted value, or splicing changed a re-extraction
  result. Nothing is written.
- `skipped-symlink`: a symlink is never followed or replaced.
- `file-changed`: E304; the file changed between analysis and write and the
  other writer's bytes stay. The re-read is a detection, not a lock; the window
  between the final re-read and the rename remains a documented limit.
- `write-failed`: E303 (including a read-only target); the temp file is removed.

The summary grammar is binding: `fixes: A applied, B would apply, C refused (not
equal), D skipped; F files changed; tzdata V`, where `skipped` counts every
other non-written outcome and write failures are reported as errors, not in the
line.
