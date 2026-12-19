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

## DIV-GHA-01 — GitHub Actions day-field combine rule

- **Rule:** Chronotary applies the POSIX/Vixie "first character is `*`" reading to the
  day-of-month and day-of-week fields of a GitHub Actions expression.
- **Why:** GitHub links POSIX cron semantics (R-02 G19) but its scheduler is closed
  source and does not state the DOM/DOW combination for `*/n` forms.
- **Evidence:** R-02 G19; A-GHA-01; MOD-04 §3.
- **Test:** EC-GHA-001, EC-GHA-009, EC-GHA-011; T-04-063 compares the combine with robfig.

## DIV-GHA-02 — bare `UTC`, empty and `Local` timezone values

- **Rule:** The `timezone:` value `""`, `UTC` in any letter case and `Local` in any
  letter case is refused with E101 and hint `Etc/UTC`. `Etc/UTC` is accepted as an IANA
  name.
- **Why:** actionlint validates the key with Go `time.LoadLocation` after refusing those
  forms (R-07 D-07-02); the docs name IANA strings.
- **Evidence:** R-07 D-07-02 and §F1; R-02 G3; MOD-04 §3 MOD-04.2.
- **Test:** T-04-014 covers the zone forms in core.

## DIV-ROBFIG-01 — robfig accepts non-portable syntax

- **Rule:** The k8s/robfig parser accepts `*-5` and `?-3` as full ranges, a leading `+`
  in a number, dropped empty list items, `?` in any field and Unicode White_Space
  separators, exactly as robfig v3.0.1 does. It records CP016 notes for these quirks.
- **Why:** Kubernetes runs robfig's `ParseStandard`; refusing a schedule Kubernetes
  accepts would give a different answer from the deployed system (R-02 R10, R12, R13,
  R15, R17). The parser never reads the filesystem for zones.
- **Evidence:** R-02 §2.3 R10/R12/R13/R15/R17; MOD-17 DIV-ROBFIG-01.
- **Test:** EC-K8S-004..009; T-04-023..028, T-01-072.
