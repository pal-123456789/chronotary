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

- **Rule:** TAB is a field separator in vixie (+ its runtimes), posix, quartz and
  k8s/robfig; in Spring only space separates (a TAB between fields changes the field
  count and is E005, while a TAB at a token edge is trimmed); it is **E003** in gha and
  aws/systemd.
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

## DIV-STEP-01 — step on a single value

- **Rule:** cronsim 2.9 and croniter 7.0.0 accept `N/step` as `N-max/step`; Chronotary's
  vixie and posix parsers refuse it with E013. robfig/k8s accepts it and core k8s follows.
- **Why:** the runtimes differ in their parser; the profile picks the parser (cronie
  refuses `5/15`, robfig accepts it).
- **Evidence:** R-06 §2.1 table (N/step: cronsim 2.9 since #11 and croniter 7.0 accept it);
  MOD-03 E013; P-013 core k8s accepts the robfig form.
- **Test:** comparator, `outcomes = ok_vs_error, codes = E013` for cronsim/croniter.

## DIV-SIX-01 — six- and seven-field expressions

- **Rule:** cronsim 2.9, croniter 7.0.0, cron-parser 5.10.7 and croner 11.0.1 read
  seconds-first six/seven-field expressions; Chronotary's vixie/cronie and posix profiles
  are five-field and refuse them with E005 (or, on an oracle `no_result`, the same
  six-field answer is a no_result_vs_error).
- **Why:** the foreign harnesses are cross-checks over the vixie-family five-field syntax;
  they also expose the Quartz-style seconds field. The core profile mapping is the
  five-field vixie/posix grammar.
- **Evidence:** `oracles/README.md` Python and Node harness sections; R-06 §2.1/§2.2;
  MOD-03 five-field rule; the committed Node answers (`Q-quartz-000001`,
  `Q-accept-000009`, `Q-accept-000010`).
- **Test:** comparator, `outcomes = ok_vs_error, no_result_vs_error, codes = E005` for
  cronsim, both croniter profiles, cron-parser and croner.

## DIV-CRONITER-01 — croniter default accepts names and DOW 7

- **Rule:** croniter `day_or=1,cron_bug=0` accepts month/Day names, DOW 7 and other Vixie
  forms; the strict POSIX core profile refuses them with E021.
- **Why:** the croniter default profile is the exact-star DOM/DOW cross-check in UTC,
  not a POSIX grammar authority. Core's `posix` dialect is the strict POSIX grammar.
- **Evidence:** MOD-03 posix E021 rows; R-06 §2.1 (croniter supports names and DOW 0-7);
  the croniter profile table in MOD-17 §3.3.
- **Test:** comparator, `outcomes = ok_vs_error, no_result_vs_error, codes = E021` for
  croniter `cron_bug=0`.

## DIV-RANGE-01 — equal range `a-a`

- **Rule:** croniter reads `5-5` as the whole field; core vixie reads it as the single
  value 5, so the oracle's instants are not members of core's DaySet x TimeSet.
- **Why:** R-06 EC-RANGE-01 records the croniter whole-field rule and the cronie single
  value rule; the core vixie parser follows cronie.
- **Evidence:** R-06 EC-RANGE-01 (`README.rst:501-514`); MOD-03 equal-range rule.
- **Test:** comparator, `membership_fail`, tag `ec:EC-RANGE-01`, both croniter profiles.

## DIV-RANGE-02 — reversed range wraps

- **Rule:** croniter and Quartz wrap a reversed range; core vixie/posix refuses it with
  E011 (robfig and cronsim also reject it).
- **Why:** the family rule differs; Chronotary's vixie/posix grammar follows cronie.
- **Evidence:** R-06 EC-RANGE-02; MOD-03 E011.
- **Test:** comparator, `ok_vs_error, codes = E011` for croniter.

## DIV-EXTRAS-01 — Quartz extras in a five-field answer

- **Rule:** cronsim 2.9 accepts `L`, `W` and `#`; croniter accepts those and `?`;
  cron-parser 5.10.7 accepts `L`, `#` and `?` in every field; croner 11.0.1 accepts
  `L`, `W`, `#` and `?`. Core vixie/posix refuses all of them with E020. The core k8s
  dialect accepts `?` and the robfig quirks by design (DIV-ROBFIG-01).
- **Why:** these are Quartz-ish extras in the cross-check libraries, not vixie syntax.
- **Evidence:** R-06 §2.2 table (cronsim/croniter extras; cron-parser/croner rows);
  MOD-03 foreign-token rule; EC-DOMDOW-03 for `?`; `Q-accept-000008` and
  `Q-accept-000886` in the committed Node answers.
- **Test:** comparator, `ok_vs_error, codes = E020` for cronsim, croniter, cron-parser
  and croner.

## DIV-CRONSIM-01 — NBSP is accepted by cronsim 2.9

- **Rule:** cronsim 2.9 accepts U+00A0 between fields; core refuses it with E004.
- **Why:** R-01's separator rule allows only space and tab (EC-VIX-24/Q18); R-06 §5 says
  non-ASCII digits and whitespace are refused by all four oracles. The committed cronsim
  answer `Q-accept-000015` is `ok`, so this is a measured oracle bug.
- **Evidence:** R-01 §2.2 and Q18; R-06 §5; `fixtures/oracle/answers/cronsim-2.9.jsonl`.
- **Test:** comparator, `ok_vs_error, codes = E004` for cronsim.

## DIV-CRONSIM-02 — impossible day-of-month is a parse error

- **Rule:** cronsim raises `Bad day-of-month` when the DOM cannot exist in the selected
  month (for example `31 FEB`, `31 JUN`, `30 FEB`); Chronotary parses the expression and
  answers never (exit 3).
- **Why:** cronsim checks calendar impossibility at parse time; Chronotary's decider
  proves never from the empty day set.
- **Evidence:** R-06 EC-DOMDOW-07 (`cronsim.py:184-189`); MOD-03 accepts the syntax and
  the decider handles empty sets.
- **Test:** comparator, `parse_error_vs_ok`, expressions without `@`, cronsim.

## DIV-CRONSIM-03 — cronsim has no @ macros

- **Rule:** cronsim 2.9 answers `Wrong number of fields` for `@daily`, `@weekly`, `@yearly`
  and the other macros; core vixie supports them.
- **Why:** the macros are part of the cronie parser; the Python library does not expand
  them.
- **Evidence:** R-06 §2.1 @-macro row; the committed cronsim answers for `@daily` and
  `@weekly`; MOD-03 macro table.
- **Test:** comparator, `parse_error_vs_ok`, expressions containing `@`, cronsim.

## DIV-CRONSIM-04 — cronsim runs fixed jobs across a large gap

- **Rule:** for the 24-hour `Pacific/Apia` gap, cronsim 2.9 runs a fixed job at the first
  existing minute after the gap (the transition instant `2011-12-30T10:00:00Z`), while
  the `cronie.sys` row skips gaps of 180 minutes or more.
- **Why:** cronsim has no cronie 179-minute threshold; its fixed-job gap rule is the
  first existing minute after the gap.
- **Evidence:** R-06 §2.4 DST matrix (cronsim); MOD-08 cronie threshold 179 (A-52 Q-09).
- **Test:** comparator, `membership_fail`, set `dst`, zone `Pacific/Apia`, cronsim. The
  9 rows are Q-dst-004081, 004082, 004086, 004093, 004094, 004098, 004102, 004103 and
  004108; EC-ORX-008's "agree" wording does not hold for cronsim on this large gap
  (recorded in NOTES-FOR-HUMAN.md).

## DIV-DOMDOW-01 — croniter star test on the expanded expression

- **Rule:** croniter with `implement_cron_bug=True` tests the expanded expression for
  `*`, so `*/4` is not a star; cronie/core vixie treat a field whose first character is
  `*` as AND. The k8s/robfig first-character rule with step 1 is a separate family.
- **Why:** the DOM/DOW combination differs by runtime; the profile picks the family.
- **Evidence:** R-06 §2.3 table; `croniter.py:511-513`; cronie `entry.c:230-273`.
- **Test:** comparator, `membership_fail`, tag `dom-star-step`, croniter.

## DIV-QZ-16 — Quartz W base earlier than the walk day

- **Rule:** Quartz 2.5.x's `W` handling checks a base earlier than the walk day
  (QZ-Q16/QZ-Q17), so its `getTimeBefore` binary search returns `prev` instants that are
  not documented firings for `nW`/`LW`/`L-nW` schedules. Chronotary uses the documented
  W meaning and reports the 17 rows as ruled.
- **Why:** the upstream W bugs are not Chronotary's semantics; the oracle answers stay
  committed and are labelled `prev_kind = derived`.
- **Evidence:** R-03 QZ-Q16/QZ-Q17; MOD-05 §6; `fixtures/oracle/answers/quartz-2.5.2.jsonl`.
- **Test:** comparator, `membership_fail`, `prev`, expressions containing `W`, quartz.
  The DIV-QZ-32 list case (`EC-QZ-079`) is checked by
  `quartz_ec_qz_079_loses_may_31_per_div_qz_32` and switched into the list comparator at
  P-018.

### Seed rulings for the list and DST half (P-018)

These rules are in the plan's DIVERGENCES seed table; their selectors become active when
the `next` list and DST comparisons are switched on at P-018 (the P-015 half does not
produce list mismatches):

- **DIV-DOMDOW-02:** `*,1` DOW text: cronie AND (first character `*`) vs exact-star
  libraries OR; by design (R-06 §2.3, EC-DOMDOW-04).
- **DIV-DST-C1:** cronnext steps absolute instants; not a DST authority for the
  `cronie.sys` row (cron.c L412-499).
- **DIV-DST-01:** cron-parser shifts a gap job by the gap length; not a Chronotary row.
- **DIV-DST-02:** croniter/croner move a gap job by their own rule; croniter is compared
  only in the UTC subset here and cronsim is compared with `cronie.sys`.
- **DIV-HOR-01:** robfig gives up after 5 years, cronsim/croniter after 50 years, Quartz
  at year 2299; a `no_result` is unknown beyond the horizon, never `never`.
- **DIV-K8S-30:** robfig v3.0.1 loses or moves runs around a non-whole-hour or
  non-on-the-hour clock change; allowed only where `engine_bug()` is true.
- **DIV-QZ-30:** Quartz 2.5.2 runs no wildcard-hour job on the day after a midnight gap.
- **DIV-QZ-31:** Quartz 2.5.2 loses the first hour after a gap longer than 60 minutes.
- **DIV-QZ-32:** Quartz 2.5.2 keeps only the first run of a day when `W` moves forward
  (two `NearestWeekday` items or more than one time per day); EC-QZ-079 is the measured
  `0 0 9 15W,LW * ?` case. P-014 confirms the jar loses 2027-05-31.
- **DIV-PREV-01:** Quartz `getTimeBefore` is a binary search (derived); its `prev`
  answers are compared and labelled `prev_kind = derived`.
- **DIV-TZ-01:** an oracle with tzdata other than 2026f skips DENY-list zones; at P-015
  this is the 198 quartz `Europe/Dublin` queries (`skipped_tzdata`).
- **DIV-Q1:** Quartz `main` has unreleased DST fixes vs 2.5.2; pin 2.5.2.
- **DIV-ROBFIG-01:** robfig accepts non-portable syntax; core k8s accepts the same
  (DIV-GHA-01/02 and DIV-ROBFIG-01 above).
- **DIV-QZ-01..14:** the Quartz strict-grammar refusals above; the quartz query set has
  only inputs Quartz accepts, so none is exercised by the P-015 comparator.
- **DIV-SP-01:** Spring's docs say DOW `L` alone means the last day of the week, but
  its code refuses it (QuartzCronField: "No day-of-week before 'L'"). Chronotary follows
  the code and refuses it with E044.
- **DIV-SP-02:** Spring accepts `L-n` with an offset at or beyond the month length and
  its derived code rolls into the previous month (R-03 SP-Q02, U09). Chronotary keeps
  the documented meaning (no firing in that month) and caps `L-n` at 30 with E030.
- **DIV-SP-03:** Spring parses `d#n` with n > 5 and then never fires it (R-03 SP-Q03).
  Chronotary refuses it with E029 and the hint "Spring accepts this and never fires".
- **DIV-SP-04:** Spring's `nW` has no month-end guard: a Sunday on the last day moves
  to Monday in the next month and the month does not fire (R-03 SP-Q01, EC-SP-001).
  Quartz backs the same wall day up to Friday; the IR keeps the two rules distinct.
- **DIV-SP-05:** Spring DOW `5-1` is refused (reverse range, R-03 SP-Q10) while
  `SUN-FRI` becomes `0-5` and `7-1` becomes `0-1` because a range starting at SUN
  treats the minimum as 0 unless the range ends at SUN (`SUN-SUN`).

- **Test:** EC-LEX / MOD-01 §18.4 TAB rows.

## ST-2 — Node cross-checks (cron-parser 5.10.7 and croner 11.0.1)

`oracles/node/run.mjs` answers the six query sets with the pinned npm packages
(`cron-parser` 5.10.7 and `croner` 11.0.1, lockfile committed at
`oracles/node/package-lock.json`). The comparator maps both profiles to core's strict
POSIX row in the UTC subset: cron-parser as `cronparser` and croner with
`domAndDow=false` as `cronerjs:domAndDow=0`. They are cross-checks of the exact-star
DOM/DOW family and calendar math, not runtime authorities and not POSIX grammar
authorities. The answer manifest records Node 24.14.1 / ICU 78.2 with `oracle_tzdata`
2025c, so non-UTC rows and DENY-zone rows are counted as out-of-scope or
`skipped_tzdata`, never silently compared. The committed answers still record the
measured library gap and fold behaviour below.

### DIV-NODE-01 — Node libraries accept Vixie syntax beyond strict POSIX

- **Rule:** cron-parser 5.10.7 and croner 11.0.1 accept names, star-step forms, DOW 7
  and `@` macros (cron-parser also `@minutely`, `@secondly`, `@weekdays`, `@weekends`;
  croner refuses numeric-prefix steps by default, EC-STEP-03), while core's strict
  POSIX profile has no names, steps, DOW 7 or macros and refuses them with E021.
- **Why:** the Node profiles are library cross-checks mapped to the POSIX exact-star
  row, not a POSIX grammar authority (MOD-17 §3.3).
- **Evidence:** R-06 §2.1/§2.2 field matrix; MOD-03 EC-POSIX-001..004; measured in
  `fixtures/oracle/answers/cron-parser-5.10.7.jsonl` and
  `croner-11.0.1.jsonl` (`Q-vixie-000002`, `Q-accept-000013`, `Q-accept-000017`).
- **Test:** comparator, `ok_vs_error`/`no_result_vs_error`, code E021, both Node
  profiles.

### DIV-NODE-02 — Node libraries accept NBSP as a field separator

- **Rule:** both Node libraries accept U+00A0 between fields, while core refuses it
  with E004.
- **Why:** R-01 §2.2 allows only space and tab between fields; R-06 §5 expects
  non-ASCII whitespace to be refused by all four oracles. The Node libraries split
  fields with JavaScript `\s`, which includes NBSP, so this is a measured oracle bug.
- **Evidence:** R-01 §2.2; R-06 §5; cron-parser 5.10.7 `CronExpressionParser.js:126`
  (`split(/\s+/)`); croner 11.0.1 `CronPattern` (`match(/\S+/g)`); both committed
  answers for `Q-accept-000015` are `ok` while core answers E004 (21 cron-parser and
  18 croner rows in the corpus).
- **Test:** comparator, `ok_vs_error`, code E004, both Node profiles.

### DIV-CRONPARSER-01 — cron-parser refuses duplicate list values

- **Rule:** cron-parser 5.10.7 expands every field to values and rejects duplicates at
  parse time (`CronField.js:207`, "duplicate values found", for day-of-month,
  day-of-week, hour, minute and month); core POSIX lists are sets and accept the same
  expression, giving the same firing set.
- **Why:** POSIX list syntax is a set of values, and core's parser canonicalises the
  set; cron-parser's validation error is a library input-policy difference, not a
  Chronotary runtime row.
- **Evidence:** cron-parser 5.10.7 `dist/fields/CronField.js:207`; committed answer
  `Q-accept-000137` (`11-38 5 17-18,17 * *`, parse_error), `Q-k8s-000665`,
  `Q-vixie-000035`; measured 84 rows in the accept/k8s/vixie sets.
- **Test:** comparator, `parse_error_vs_ok`, cron-parser, sets accept/k8s/vixie.

### DIV-CRONPARSER-02 — cron-parser refuses an impossible day-of-month

- **Rule:** cron-parser 5.10.7 rejects at parse time a day-of-month that cannot exist
  in the selected month ("Invalid explicit day of month definition"); POSIX accepts
  the syntax and Chronotary answers never.
- **Why:** the same calendar-impossibility rule as cronsim 2.9 (DIV-CRONSIM-02);
  Chronotary's decider proves never from the empty day set instead of refusing.
- **Evidence:** R-06 EC-DOMDOW-07; committed answers `Q-rare-000003` (`0 0 31 2 *`),
  `Q-rare-000159` (`0 0 30 2 *`) and three more rare rows.
- **Test:** comparator, `parse_error_vs_ok`, tag `rare`, cron-parser.

### DIV-DOMDOW-02 — measured Node exact-star DOW text

- **Rule:** when the DOW text starts with `*` but is not exactly `*` (for example
  `*,1`), croner with `domAndDow=false` treats the field as non-wildcard and combines
  DOM/DOW with OR, while core POSIX uses the first-character star flag and AND.
- **Why:** R-06 §2.3: the exact-star family (cron-parser raw `*`/`?`, croner raw `*`)
  differs from the leading-`*` cronie rule by design; the profile picks the family.
- **Evidence:** R-06 §2.3; croner `pattern.rs:172-176`; committed answers
  `Q-vixie-000006` and `Q-vixie-002944` (croner first firing 2026-12-19, OR) against
  core POSIX AND; the same seed rule was already measured for cronsim.
- **Test:** comparator, `list_mismatch`/`membership_fail`, tag `dom-star-text`,
  cronsim/croner.

### DIV-DST-01 — cron-parser shifts a gap job by the gap length

- **Rule:** on a one-hour spring gap, cron-parser 5.10.7 moves `30 2 * * *` from the
  missing 02:30 to 03:30 (07:30Z in New York), not to the first valid minute 03:00.
- **Why:** this is a library DST model, not a Chronotary runtime row; the Node profile
  is compared only in the UTC subset (MOD-17 §3.3), so these rows are counted as
  out-of-scope rather than ruled by a Chronotary row.
- **Evidence:** R-06 §2.4 matrix and EC-DST-06; committed answer `Q-dst-004105`
  (`30 2 * * *`, America/New_York, from 2027-03-13T00:00:00Z) is
  `2027-03-13T07:30Z`, `2027-03-14T07:30Z`, `2027-03-15T06:30Z`.
- **Test:** the committed Node answer files; comparator counts the non-UTC row as
  out-of-scope.

### DIV-DST-02 — croner moves a gap job to the first valid second after the gap

- **Rule:** on the same spring gap, croner 11.0.1 moves `30 2 * * *` to 03:00 (07:00Z
  in New York), the first valid second after the gap, while croniter moves a gap job
  by its own rule.
- **Why:** library DST models are not Chronotary runtime rows; the Node profile is
  UTC-only in the comparator, so the measured row is out-of-scope, not silently
  agreed.
- **Evidence:** R-06 §2.4 matrix and EC-DST-06; committed answer `Q-dst-004105` is
  `2027-03-13T07:30Z`, `2027-03-14T07:00Z`, `2027-03-15T06:30Z`.
- **Test:** the committed Node answer files; comparator counts the non-UTC row as
  out-of-scope.

## Citations

The citation ids used by the DST policy table in `crates/chronotary-core/src/tz/policy.rs`:

| Id | Source |
|---|---|
| CIT-CRONIE-01 | cronie `src/entry.c` L227-279 and L638-644 (star flags, DOW x-0 wrap), L688-705 (step warning) |
| CIT-CRONIE-03 | cronie `src/cron.c` L412-499 (time-jump handling) |
| CIT-CRONIE-04 | cronie `src/cron.c` L613-616 (wildcard flags) |
| CIT-CRONIE-05 | cronie `src/cron.c` L551-597 + `man/crontab.5` L184-188 (`CRON_TZ`) |
| CIT-DEBIAN-01 | Debian cron `src/cron.c` L189-273 + `man/crontab.5` L182-196 (time-jump handling) |
| CIT-DEBIAN-02 | Debian cron `src/entry.c` L356-590 (silent-empty reversed ranges, token junk skipping) |
| CIT-DEBIAN-03 | Debian cron has no `CRON_TZ` (grep; `man/crontab.5` L331-350) |
| CIT-VIXIE-01 | vixie-cron `cron.c` L160-246 (time-jump handling); `entry.c` L221-234 and L641-642 (`$`, step fill) |
| CIT-VIXIE-03 | vixie-cron has no `CRON_TZ` (grep of the pinned source) |
| CIT-ROBFIG-06 | robfig `spec_test.go` L113-147 (DST skip/both) |
| CIT-GHA-02 | GitHub docs, "schedule events use UTC" |
| CIT-GHA-05 | GitHub docs for `timezone:` ("advance to the next valid time") |
| CIT-QUARTZ-10 | R-03 D-QZ-10, §2.9 |
| CIT-SPRING-10 | R-03 D-SP-03, §5.4; SP-T L1340-1386 |
| CIT-AWS-02 | R-04 D-R04-02 |
| CIT-SYSTEMD-01 | R-04 D-R04-07 and §4.6: systemd skips gaps and fires the first (earlier) fold instance |
| CIT-TZ-01 | tzdata `backward` links, generated as the 146-row W004 table |
