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
- **P-012 (query generation):** with tzdata 2026f, the 2024-2030 stable-zone list has 168
  transitions (14 in each of the twelve zones) and `Pacific/Apia` has **three** transitions
  in 2011, not the one the plan's §18.2 estimated. The `dst` grid is therefore 4,104 rows;
  `cargo xtask gen-queries --seed 20261218` prints 4,112 `dst` rows after the 4 EC extras
  and the 4 witness rows. The comparator asserts the manifest count, never the plan number.
- **P-012 (Python probes, U-03 and U-15 closed):** CPython 3.14.6 with cronsim 2.9,
  croniter 7.0.0, python-dateutil 4.0.0 and tzdata 2026.6 (`IANA_VERSION` 2026f). Both
  oracles' `next`/`prev` are strictly after/before a matching anchor. croniter `match`
  defaults to 60 s precision for five fields; six/seven-field expressions are read
  seconds-first with 1 s precision. On the 2027-11-07 New York fold, cronsim repeats
  `0 * * * *` and runs `0 0-23 * * *` once (its fixed-job rule); croniter 7.0.0 repeats
  both expressions. croniter is only a cross-check of Vixie OR and Quartz extras, never
  a DST authority for a Chronotary runtime row; the committed croniter answers record
  this measured behaviour.
- **P-012 (EC-QZ-079 query):** the quartz set carries the P-014-measured
  `0 0 9 15W,LW * ?` query (from `2027-01-01T00:00:00Z`, `next` 24). The pinned Quartz
  2.5.2 jar gives 23 firings in 2027 and none on 2027-05-31; the 24th is in 2028. This
  is the `DIV-QZ-32` case; the Java harness answer is committed with S4, not here.

## DIV-GHA-TAB — GitHub Actions TAB separator

- **Rule:** TAB is a field separator in vixie (+ its runtimes), posix, quartz, spring and
  k8s/robfig; it is **E003** in gha and aws/systemd.
- **Why:** GitHub Actions workflow syntax is YAML; a TAB inside the cron scalar is not a
  supported field separator. The dialect gate refuses it rather than guessing.
- **Evidence:** MOD-01 §18.4; A-52 Q-08 (corrected 18 Dec 16:20 UTC); research R-02 on
  GitHub Actions cron parsing.
- **Test:** EC-LEX / MOD-01 §18.4 TAB rows.
