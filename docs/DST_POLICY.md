# DST policy rows

The shipped policy table is `crates/chronotary-core/src/tz/policy.rs` (`ROWS`).
A question uses the row selected by its runtime and zone form; `--policy` can
select a row by id or build a synthetic `what-if` row. An uncited cell is reported
as runtime-dependent rather than guessed.

| Row | Runtime | Gap (small / large) | Wildcard gap | Fold | Fold large |
|---|---|---|---|---|---|
| `utc` | GHA | none / none | none | none | none |
| `cronie.sys` | cronie | at-transition / skip | skip | first-fixed-both-wildcard | both |
| `debian.sys` | Debian | at-transition / skip | skip | first-fixed-both-wildcard | both |
| `vixie4.sys` | vixie4 | at-transition / skip | skip | first-fixed-both-wildcard | both |
| `cronie.tz` | cronie | skip / skip | none | both | none |
| `k8s` | Kubernetes/robfig | skip / skip | none | both | none |
| `gha-tz` | GitHub Actions | at-transition / at-transition | none | none | none |
| `quartz` | Quartz | skip / skip | none | second | none |
| `systemd` | systemd | skip / skip | none | first | none |
| `eb-scheduler` | EventBridge Scheduler | skip / skip | none | second | none |
| `spring` | Spring | skip / skip | none | none | none |

EventBridge rules (`eventbridge-rule`) run in UTC and use the `utc` row;
EventBridge Scheduler uses `eb-scheduler`.

`cronie.sys` and `vixie4.sys` treat a gap of up to 179 minutes as small and a fold of 182 minutes
or more as large; `debian.sys` treats a fold of 181 minutes or more as large. A gap at the transition runs the job at the transition instant;
a skipped time does not run. `--policy gap=...[,fold=...]` is a what-if selection
and is not a documented runtime; the CLI prints that note on stderr in text mode.

The independent oracle and the audit use the same row table. A fold or gap cell
that is not cited produces runtime-dependent evidence (exit 9, or E205 with
`--strict`), never a silent choice. See `docs/SOUNDNESS.md` for the soundness
argument and `docs/DIVERGENCES.md` for the earned rulings.
