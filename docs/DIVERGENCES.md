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
  in 2011, not the one the plan's Â§18.2 estimated. The `dst` grid is therefore 4,104 rows;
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

## DIV-GHA-TAB â€” GitHub Actions TAB separator

- **Rule:** TAB is a field separator in vixie (+ its runtimes), posix, quartz, spring and
  k8s/robfig; it is **E003** in gha and aws/systemd.
- **Why:** GitHub Actions workflow syntax is YAML; a TAB inside the cron scalar is not a
  supported field separator. The dialect gate refuses it rather than guessing.
- **Evidence:** MOD-01 Â§18.4; A-52 Q-08 (corrected 18 Dec 16:20 UTC); research R-02 on
  GitHub Actions cron parsing.
- **Test:** EC-LEX / MOD-01 Â§18.4 TAB rows.

## DIV-GHA-01 â€” GitHub Actions day-field combine rule

- **Rule:** Chronotary applies the POSIX/Vixie "first character is `*`" reading to the
  day-of-month and day-of-week fields of a GitHub Actions expression.
- **Why:** GitHub links POSIX cron semantics (R-02 G19) but its scheduler is closed
  source and does not state the DOM/DOW combination for `*/n` forms.
- **Evidence:** R-02 G19; A-GHA-01; MOD-04 Â§3.
- **Test:** EC-GHA-001, EC-GHA-009, EC-GHA-011; T-04-063 compares the combine with robfig.

## DIV-GHA-02 â€” bare `UTC`, empty and `Local` timezone values

- **Rule:** The `timezone:` value `""`, `UTC` in any letter case and `Local` in any
  letter case is refused with E101 and hint `Etc/UTC`. `Etc/UTC` is accepted as an IANA
  name.
- **Why:** actionlint validates the key with Go `time.LoadLocation` after refusing those
  forms (R-07 D-07-02); the docs name IANA strings.
- **Evidence:** R-07 D-07-02 and Â§F1; R-02 G3; MOD-04 Â§3 MOD-04.2.
- **Test:** T-04-014 covers the zone forms in core.

## DIV-ROBFIG-01 â€” robfig accepts non-portable syntax

- **Rule:** The k8s/robfig parser accepts `*-5` and `?-3` as full ranges, a leading `+`
  in a number, dropped empty list items, `?` in any field and Unicode White_Space
  separators, exactly as robfig v3.0.1 does. It records CP016 notes for these quirks.
- **Why:** Kubernetes runs robfig's `ParseStandard`; refusing a schedule Kubernetes
  accepts would give a different answer from the deployed system (R-02 R10, R12, R13,
  R15, R17). The parser never reads the filesystem for zones.
- **Evidence:** R-02 Â§2.3 R10/R12/R13/R15/R17; MOD-17 DIV-ROBFIG-01.
- **Test:** EC-K8S-004..009; T-04-023..028, T-01-072.
## DIV-QZ â€” Quartz 2.5.2 strict grammar

MOD-05 (P-011) makes the Quartz parser stricter than Quartz 2.5.2. Each row is a
silent acceptance whose meaning is surprising; Chronotary refuses it with the listed
code. The source is research R-03 Â§2.5, Â§3 (QZ-Q01..Q24) and A-41.

- **DIV-QZ-01 â€” literals 99 and 98.** Quartz stores 99 as the `*` sentinel and 98 as
  the `?` sentinel and tests the sentinel before the range check, so a typed `99` or
  `98` leaks through as a wildcard. Chronotary range-checks every literal: E010.
  Tests: EC-QZ-001..003.
- **DIV-QZ-02 â€” step 0.** Quartz treats `*/0` as `*`, `5/0` as {5} and `1-5/0` as {1}.
  Chronotary refuses a zero step: E012. Tests: EC-QZ-004..006.
- **DIV-QZ-03 â€” range-form step limit.** Quartz checks the increment only for `*` and
  `a` forms, not for `a-b/s`. Chronotary applies the per-field limit (59/59/23/31/12/7)
  to every form: E042. Tests: EC-QZ-007, EC-QZ-061.
- **DIV-QZ-04 â€” trailing junk.** Quartz silently ignores trailing bytes after an item
  (inconsistently: `0/5X` fails while `0/15X` parses). Chronotary refuses any junk after
  an item: E006 at the junk column. Tests: EC-QZ-008..011.
- **DIV-QZ-05 â€” full names.** Quartz matches month and day names by their first three
  letters (`MONDAY` = MON). Chronotary accepts exactly the three-letter names and
  refuses full names: E015 with the nearest name hint. Tests: EC-QZ-012/013.
- **DIV-QZ-06 â€” `?` inside a list.** Quartz treats `?,5` as `?` and ignores the rest.
  Chronotary requires `?` to be the whole day field: E043. Test: EC-QZ-014.
- **DIV-QZ-07 â€” `#` or `dL` with other DOW items.** Quartz accepts the list and uses
  only the first weekday. Chronotary requires the special item to be the only DOW
  item: E028. Tests: EC-QZ-016, EC-QZ-019.
- **DIV-QZ-08 â€” `L`/`#` after a DOW range.** Quartz drops the `L` or `#k` after a range
  (`2-6L` = 2-6, `1-5#2` = 1-5). Chronotary refuses the misplaced special: E044.
  Tests: EC-QZ-017/018.
- **DIV-QZ-09 â€” `L` in the wrong field.** Quartz accepts `L` in month/year and leaves
  the set empty (a crash or a never-firing schedule). Chronotary refuses it in
  second/minute/hour/month/year: E044. Test: EC-QZ-020.
- **DIV-QZ-10 â€” `L-W`.** Quartz's regex reads `L-W` as `LW`. Chronotary refuses the
  missing offset: E030 with hint `LW`. Test: EC-QZ-021.
- **DIV-QZ-11 â€” `W` after a day-of-month range.** Quartz drops the `W` (`1-5W` = 1-5).
  Chronotary refuses the misplaced `W`: E044. Test: EC-QZ-022.
- **DIV-QZ-12 â€” reverse range ending in 0.** Quartz lets `5-0` mean 5..31. Chronotary
  refuses the literal 0 in day-of-month/month: E010 (DOW 0 is E027). Test: EC-QZ-023.
- **DIV-QZ-13 â€” year outside 1970..2199 or reversed.** Quartz accepts and never fires
  (or throws for a reversed range). Chronotary refuses: E032. Tests: EC-QZ-024,
  EC-IR-006.
- **DIV-QZ-14 â€” step after a name, or a mixed name/number range.** Measured on Quartz
  2.5.2 (A-41): `MON-FRI/2` runs on all five weekdays, `MON/2` only on Mondays, `JAN/3`
  only in January, and `2-FRI` is rejected. Chronotary refuses all of them with E045
  and prints the numeric form that works (`2-6/2`, `2/2`, `1/3`, `2-6`). Tests:
  EC-QZ-071..074.

The Quartz DST and `W`-bug rulings (W003 horizon note, DIV-QZ-16/17 and DIV-QZ-32) are
recorded when MOD-07/MOD-08/MOD-17 land; the parser only builds `DomItem` and
`DowItem` values.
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
