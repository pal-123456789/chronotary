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

## DIV-QZ — Quartz 2.5.2 strict grammar

MOD-05 (P-011) makes the Quartz parser stricter than Quartz 2.5.2. Each row is a
silent acceptance whose meaning is surprising; Chronotary refuses it with the listed
code. The source is research R-03 §2.5, §3 (QZ-Q01..Q24) and A-41.

- **DIV-QZ-01 — literals 99 and 98.** Quartz stores 99 as the `*` sentinel and 98 as
  the `?` sentinel and tests the sentinel before the range check, so a typed `99` or
  `98` leaks through as a wildcard. Chronotary range-checks every literal: E010.
  Tests: EC-QZ-001..003.
- **DIV-QZ-02 — step 0.** Quartz treats `*/0` as `*`, `5/0` as {5} and `1-5/0` as {1}.
  Chronotary refuses a zero step: E012. Tests: EC-QZ-004..006.
- **DIV-QZ-03 — range-form step limit.** Quartz checks the increment only for `*` and
  `a` forms, not for `a-b/s`. Chronotary applies the per-field limit (59/59/23/31/12/7)
  to every form: E042. Tests: EC-QZ-007, EC-QZ-061.
- **DIV-QZ-04 — trailing junk.** Quartz silently ignores trailing bytes after an item
  (inconsistently: `0/5X` fails while `0/15X` parses). Chronotary refuses any junk after
  an item: E006 at the junk column. Tests: EC-QZ-008..011.
- **DIV-QZ-05 — full names.** Quartz matches month and day names by their first three
  letters (`MONDAY` = MON). Chronotary accepts exactly the three-letter names and
  refuses full names: E015 with the nearest name hint. Tests: EC-QZ-012/013.
- **DIV-QZ-06 — `?` inside a list.** Quartz treats `?,5` as `?` and ignores the rest.
  Chronotary requires `?` to be the whole day field: E043. Test: EC-QZ-014.
- **DIV-QZ-07 — `#` or `dL` with other DOW items.** Quartz accepts the list and uses
  only the first weekday. Chronotary requires the special item to be the only DOW
  item: E028. Tests: EC-QZ-016, EC-QZ-019.
- **DIV-QZ-08 — `L`/`#` after a DOW range.** Quartz drops the `L` or `#k` after a range
  (`2-6L` = 2-6, `1-5#2` = 1-5). Chronotary refuses the misplaced special: E044.
  Tests: EC-QZ-017/018.
- **DIV-QZ-09 — `L` in the wrong field.** Quartz accepts `L` in month/year and leaves
  the set empty (a crash or a never-firing schedule). Chronotary refuses it in
  second/minute/hour/month/year: E044. Test: EC-QZ-020.
- **DIV-QZ-10 — `L-W`.** Quartz's regex reads `L-W` as `LW`. Chronotary refuses the
  missing offset: E030 with hint `LW`. Test: EC-QZ-021.
- **DIV-QZ-11 — `W` after a day-of-month range.** Quartz drops the `W` (`1-5W` = 1-5).
  Chronotary refuses the misplaced `W`: E044. Test: EC-QZ-022.
- **DIV-QZ-12 — reverse range ending in 0.** Quartz lets `5-0` mean 5..31. Chronotary
  refuses the literal 0 in day-of-month/month: E010 (DOW 0 is E027). Test: EC-QZ-023.
- **DIV-QZ-13 — year outside 1970..2199 or reversed.** Quartz accepts and never fires
  (or throws for a reversed range). Chronotary refuses: E032. Tests: EC-QZ-024,
  EC-IR-006.
- **DIV-QZ-14 — step after a name, or a mixed name/number range.** Measured on Quartz
  2.5.2 (A-41): `MON-FRI/2` runs on all five weekdays, `MON/2` only on Mondays, `JAN/3`
  only in January, and `2-FRI` is rejected. Chronotary refuses all of them with E045
  and prints the numeric form that works (`2-6/2`, `2/2`, `1/3`, `2-6`). Tests:
  EC-QZ-071..074.

The Quartz DST and `W`-bug rulings (W003 horizon note, DIV-QZ-16/17 and DIV-QZ-32) are
recorded when MOD-07/MOD-08/MOD-17 land; the parser only builds `DomItem` and
`DowItem` values.
