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
- **P-014 (Quartz jar, EC-QZ-079):** `quartz-2.5.2.jar` (SHA-256
  `452e418739c0da1bff255f7c1343dd3a92e1fdd3ceb126b185939edae9922091`) with JDK 25.0.4
  (tzdb 2026b) on `0 0 9 15W,LW * ?`, UTC, from `2027-01-01T00:00:00Z`, n=24 gives 23
  firings in 2027 and no `2027-05-31T09:00:00Z`; the 24th is
  `2028-01-14T09:00:00Z`. Query `Q-quartz-000004` (`ec:EC-QZ-079`) and the committed
  answer are the evidence. The jar loses 2027-05-31, so the second half of
  `weekday_forward_bug` stays (DIV-QZ-32). The Go harness used a 2026f zip built from
  Python tzdata 2026.6; Go 1.27.4's own `lib/time` is 2026c. Quartz's JDK tzdb is 2026b;
  the comparator skips DENY-list zones only when it differs.

## DIV-GHA-TAB — GitHub Actions TAB separator

- **Rule:** TAB is a field separator in vixie (+ its runtimes), posix, quartz, spring and
  k8s/robfig; it is **E003** in gha and aws/systemd.
- **Why:** GitHub Actions workflow syntax is YAML; a TAB inside the cron scalar is not a
  supported field separator. The dialect gate refuses it rather than guessing.
- **Evidence:** MOD-01 §18.4; A-52 Q-08 (corrected 18 Dec 16:20 UTC); research R-02 on
  GitHub Actions cron parsing.
- **Test:** EC-LEX / MOD-01 §18.4 TAB rows.
