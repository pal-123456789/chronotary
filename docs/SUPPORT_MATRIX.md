# Support matrix: dialect x construct

Generated from `specs/README-CLAIMS-LEDGER.md` section 3. Each cell is
`supported` (S or S*), `refused(Ecode)`, or `n/a` (different syntax).
A shipped column renders its real cell; `aws` ships with ST-3 and `systemd` with ST-7. `T-18-010` feeds a minimal example per cell and asserts the outcome; a blank cell fails `T-18-011`.

A STRETCH column (`systemd`) renders every cell as
`refused (not shipped): E034` until that item ships; `aws` ships with ST-3.
`T-18-010` feeds a minimal example per cell and asserts the outcome; a blank
cell fails `T-18-011`.

A shipped column renders its real cell; `aws` ships with ST-3 and `systemd` with ST-7. `T-18-010` feeds a minimal example per cell and asserts the outcome; a blank cell fails `T-18-011`.

| Construct | vixie (cronie) | posix | gha | k8s / robfig | quartz | aws (ST-3, shipped) | systemd (ST-7, shipped) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `*` | S | S | S | S | S | S | S |
| `a-b` | S | S | S | S | S | S | S (`..`) |
| `/n` step | S | E021 | S | S | S | S (W006 for `*/n`) | S (`/n`) |
| list `a,b` | S | S | S | S* (empty item: CP016) | S | S | S |
| names JAN/MON | S | E021 | S* (lowercase: W002) | S | S | S | S (weekday names) |
| `?` | E020 | E020 | E020 | S* (any field, CP016) | S (day fields only) | S (day fields only) | n/a |
| `L` | E020 | E020 | E020 | E015 | S | S | n/a |
| `L-n` | E020 | E020 | E020 | E015 | S | refused(E038) | n/a |
| `LW` / `W` | E020 | E020 | E020 | E015 | S | S* (nW only; LW E038) | n/a |
| `#` | E020 | E021 | E020 | E014 | S | S | n/a |
| year field | E005 | E005 | E005 | E005 | S (optional 7th, 1970-2199) | S (required 6th, 1970-2199) | S |
| seconds field | E005 | E005 | E005 | E005 | S (required 1st) | refused(E005) | S |
| `@daily` and similar macros | S | E021 | E023 | S | E023 | refused(E035) | S (`daily`) |
| `@reboot` | S at parse; time questions E201 | E021 | E023 | E022 | E023 | refused(E035) | n/a |
| `@every d` | E020 | E021 | E020 | S (anchored; eq/never E202) | E023 | refused(E035) | n/a |
| `~` (cronie random) | S (time questions E200) | E021 | E006 | E014 | E006 | refused(E006) | n/a |
| `H`, `R` (Jenkins/hash) | E040 | E040 | E020 | E015 | E015 | refused(E015) | n/a |
| `TZ=` / `CRON_TZ=` prefix | E005 | E005 | E021 | S* (CP010 in k8s) | E015 | refused(E005) | n/a |
| `$` (last day, Vixie 4) | E024 under cronie/debian; S under vixie4 | E024 | E024 | E014 | E006 | refused(E006) | n/a |
| DOW `7` | S (= Sunday) | E021 | E010 | E010 | S (= Saturday) | S (= Saturday) | n/a |
| DOW `0` | S | S | S | S | E027 | refused(E027) | n/a |
| `rate()` / `at()` | E005 | E005 | E005 | E005 | E005 | S (at needs eventbridge-scheduler) | n/a |
| DOM and DOW both restricted | S (OR rule) | S (OR) | S (OR, A-GHA-01) | S (OR unless star bit) | E025 | refused(E025) | S (AND) |
| `OnCalendar` forms | n/a | n/a | n/a | n/a | n/a | n/a | S |
