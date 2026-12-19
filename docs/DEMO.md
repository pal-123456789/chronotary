# Demo script

`chronotary demo` is the guided tour. Every beat runs the real command in-process on
the fixed clock `2026-12-18T18:00:00Z`; a beat whose command is not in the build
(usage error) prints `(skipped: <command> is not in this build yet)` and the tour
continues. Only a beat that exits 7 fails the demo. `--pause` waits for Enter between
beats (`(press Enter for beat N) ` on stdout, a newline on stderr).

The printed command lines use double quotes. The tour runs from any current
directory: the trap repository is embedded in the binary and beat 5 writes it to a
temporary folder that is removed again by a `Drop` guard.

## Beats

| Beat | Printed command | Key output |
|---|---|---|
| 0 | `lint "0 9 1-7 * 1" --now 2026-12-18T18:00:00Z` | `warning  CP028  runs on 124 days in 2027, not 12` |
| 1 | `translate "0 0 9 ? * MON#1" --from quartz --to vixie --now 2026-12-18T18:00:00Z` | `vixie:  0 9 */31,2-7 * 1`, `proof: equal - exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)` |
| 1 | `translate "0 0 9 ? * MON#1" --from quartz --to k8s --now 2026-12-18T18:00:00Z` | `cannot translate: no single Kubernetes cron line can say this`, `2026-12-21T09:00:00Z` |
| 2 | `eq "30 * * * *" "30 0-23 * * *" --tz America/New_York --runtime cronie --now 2026-12-18T18:00:00Z` | `NOT EQUAL`, certified witness `2027-03-14T07:00:00Z` |
| 2 | `why "30 0-23 * * *" --tz America/New_York --runtime cronie --at 2027-11-07T06:30:00Z` | the fold trace at `2027-11-07T06:30:00Z`; `Did not fire. Previous: 2027-11-07T05:30:00Z. Next: 2027-11-07T07:30:00Z.` |
| 3 | `eq --left-dialect vixie --right-dialect k8s "0 0 */2 * 1" "0 0 */2 * 1" --now 2026-12-18T18:00:00Z` | `NOT EQUAL`, certified witness `2026-12-19T00:00:00Z` |
| 4 | `translate --from vixie --to k8s "0 0 */2 * 1" --now 2026-12-18T18:00:00Z` | `cannot translate: no single Kubernetes cron line can say this`, `2026-12-19T00:00:00Z` |
| 5 | `scan examples/trap-repo --now 2026-12-18T18:00:00Z` | `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f` |

Beat 2's real `eq` witness is the spring gap at `2027-03-14T07:00:00Z` under the
shipped `cronie.sys` row; the `why` beat shows the fall-back trace at
`2027-11-07T06:30:00Z`. No output is canned.

## Beat 5: the embedded trap repository

`demo.rs` embeds every schedule file of TRAP-REPO-SPEC section 2 with `include_str!`
and embeds the CRLF `ops/cron/user.crontab` with `include_bytes!`, so its bytes stay
exact. `TRAPS.md` is embedded as well so the file count matches the repository copy.
Beat 5 writes them to `chronotary-demo-<pid>` under the system temp folder, runs the
real `scan` with the same options as
`chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z`, and removes the
folder again through a `Drop` guard (also when writing or scanning fails). Output
paths are root-relative, so the printed findings match a scan of the checkout copy.
If the temporary copy cannot be written, the beat prints a skip note and the tour
continues.

T-16-014 runs `demo` from a temporary current directory (not the repository root),
asserts exit 0, `certified`, `cannot translate`, the exact trap summary line above,
root-relative finding paths and that the temporary demo folder is removed. T-17-037
(witnesses equal committed foreign-oracle answers) is supplied by P-033's claims
tests.
