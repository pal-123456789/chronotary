# Support matrix: dialect x construct

Generated from `specs/README-CLAIMS-LEDGER.md` section 3. Each cell is
`supported` (S or S*), `refused(Ecode)`, or `n/a` (different syntax).
STRETCH columns (`aws`, `systemd`) render every cell as
`refused (not shipped): E034` until that item ships. `spring` (ST-6) has shipped
and its column carries the real Spring `CronExpression` outcomes. `T-18-010`
feeds a minimal example per cell and asserts the outcome; a blank cell fails
`T-18-011`.

| Construct | vixie (cronie) | posix | gha | k8s / robfig | quartz | spring (ST-6) | aws (ST-3, once shipped) | systemd (ST-7, once shipped) |
|---|---|---|---|---|---|---|---|---|
| `*` | S | S | S | S | S | S | refused (not shipped): E034 | refused (not shipped): E034 |
| `a-b` | S | S | S | S | S | S | refused (not shipped): E034 | refused (not shipped): E034 |
| `/n` step | S | E021 | S | S | S | S (step > span allowed) | refused (not shipped): E034 | refused (not shipped): E034 |
| list `a,b` | S | S | S | S* (empty item: CP016) | S | S | refused (not shipped): E034 | refused (not shipped): E034 |
| names JAN/MON | S | E021 | S* (lowercase: W002) | S | S | S (3 letters) | refused (not shipped): E034 | refused (not shipped): E034 |
| `?` | E020 | E020 | E020 | S* (any field, CP016) | S (day fields only) | S (day fields only; `?` = `*`) | refused (not shipped): E034 | refused (not shipped): E034 |
| `L` | E020 | E020 | E020 | E015 | S | S (DOM; DOW `L` alone E044) | refused (not shipped): E034 | refused (not shipped): E034 |
| `L-n` | E020 | E020 | E020 | E015 | S | S (n >= 1; capped at 30) | refused (not shipped): E034 | refused (not shipped): E034 |
| `LW` / `W` | E020 | E020 | E020 | E015 | S | S (month-end Sunday skips) | refused (not shipped): E034 | refused (not shipped): E034 |
| `#` | E020 | E021 | E020 | E014 | S | S (d#n; n > 5 refused) | refused (not shipped): E034 | refused (not shipped): E034 |
| year field | E005 | E005 | E005 | E005 | S (optional 7th, 1970-2199) | E005 | refused (not shipped): E034 | refused (not shipped): E034 |
| seconds field | E005 | E005 | E005 | E005 | S (required 1st) | S | refused (not shipped): E034 | refused (not shipped): E034 |
| `@daily` and similar macros | S | E021 | E023 | S | E023 | S | refused (not shipped): E034 | refused (not shipped): E034 |
| `@reboot` | S at parse; time questions E201 | E021 | E023 | E022 | E023 | E022 | refused (not shipped): E034 | refused (not shipped): E034 |
| `@every d` | E020 | E021 | E020 | S (anchored; eq/never E202) | E023 | E022 | refused (not shipped): E034 | refused (not shipped): E034 |
| `~` (cronie random) | S (time questions E200) | E021 | E006 | E014 | E006 | E006 | refused (not shipped): E034 | refused (not shipped): E034 |
| `H`, `R` (Jenkins/hash) | E040 | E040 | E020 | E015 | E015 | E015 | refused (not shipped): E034 | refused (not shipped): E034 |
| `TZ=` / `CRON_TZ=` prefix | E005 | E005 | E021 | S* (CP010 in k8s) | E015 | E015 | refused (not shipped): E034 | refused (not shipped): E034 |
| `$` (last day, Vixie 4) | E024 (vixie4 is E204 until ST-4) | E024 | E024 | E014 | E006 | E006 | refused (not shipped): E034 | refused (not shipped): E034 |
| DOW `7` | S (= Sunday) | E021 | E010 | E010 | S (= Saturday) | S (= Sunday) | refused (not shipped): E034 | refused (not shipped): E034 |
| DOW `0` | S | S | S | S | E027 | S (= Sunday) | refused (not shipped): E034 | refused (not shipped): E034 |
| `rate()` / `at()` | E005 | E005 | E005 | E005 | E005 | E005 | refused (not shipped): E034 | refused (not shipped): E034 |
| DOM and DOW both restricted | S (OR rule) | S (OR) | S (OR, A-GHA-01) | S (OR unless star bit) | E025 | S (AND) | refused (not shipped): E034 | refused (not shipped): E034 |
| `OnCalendar` forms | n/a | n/a | n/a | n/a | n/a | n/a | refused (not shipped): E034 | refused (not shipped): E034 |
