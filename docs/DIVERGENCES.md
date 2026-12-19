# Divergences

This file records every deliberate difference between Chronotary and a runtime or
library, with a citation. Rows are added as modules merge; every `DIV-` id in code
points here.

## H0 probe log

- **H0-1:** crates resolve to the pinned versions; `jiff 1.1.1` exists but the pin stays
  `=1.1.0` (A-37/API-CHEATSHEET).
- **H0-8:** action pins resolve; codeql upload-sarif v4.39.5 full SHA
  `915412ff23e8b7659517e607487dbeae018f2934`; attest-build-provenance v4.2.2 full SHA
  `4d101475d8b20a2381f78447822ac1eab6504dd8`.
- **H0-9:** actionlint has a SARIF template; the "no SARIF among surveyed tools" claim is
  dropped.
- **H0-9b:** actionlint v1.7.12 does not flag `0,10,12 9 15 * *`, but does flag
  `0,3 0 1 1 *` and `5,10,58,59 * * * *`.
- **H0-10:** Python tzdata 2026f.

## DIV-GHA-TAB — GitHub Actions TAB separator

- **Rule:** TAB is a field separator in vixie (+ its runtimes), posix, quartz, spring and
  k8s/robfig; it is **E003** in gha and aws/systemd.
- **Why:** GitHub Actions workflow syntax is YAML; a TAB inside the cron scalar is not a
  supported field separator. The dialect gate refuses it rather than guessing.
- **Evidence:** MOD-01 §18.4; A-52 Q-08 (corrected 18 Dec 16:20 UTC); research R-02 on
  GitHub Actions cron parsing.
- **Test:** EC-LEX / MOD-01 §18.4 TAB rows.

## Citations

The citation ids used by the DST policy table in `crates/chronotary-core/src/tz/policy.rs`:

| Id | Source |
|---|---|
| CIT-CRONIE-03 | cronie `src/cron.c` L412-499 (time-jump handling) |
| CIT-CRONIE-04 | cronie `src/cron.c` L613-616 (wildcard flags) |
| CIT-CRONIE-05 | cronie `src/cron.c` L551-597 + `man/crontab.5` L184-188 (`CRON_TZ`) |
| CIT-ROBFIG-06 | robfig `spec_test.go` L113-147 (DST skip/both) |
| CIT-GHA-02 | GitHub docs, "schedule events use UTC" |
| CIT-GHA-05 | GitHub docs for `timezone:` ("advance to the next valid time") |
| CIT-QUARTZ-10 | R-03 D-QZ-10, §2.9 |
| CIT-AWS-02 | R-04 D-R04-02 |
| CIT-TZ-01 | tzdata `backward` links, generated as the 146-row W004 table |
