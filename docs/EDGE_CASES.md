# EDGE_CASES: named edge cases

Generated from `specs/EDGE-CASES-*.md`, `fixtures/edge/*.toml`, the `/// EC-...` doc comments in `crates/*/tests/` and `xtask/src/supply_chain.rs`, and `tests/tiers.toml`.
The main table is the shipped catalogue; the appendix lists ids whose tier is not shipped and is not counted.
Shipped ids: 702. Fixture rows: 561. Integration doc-linked ids: 257.

| ID | Source | Case | Expected | Test |
|---|---|---|---|---|
| EC-CLI-001 | MOD-16 | `chronotary` (no args) | help, exit 64 | T-16-001 |
| EC-CLI-008 | MOD-16 | `--format json` on every command | valid JSON with `schema`, `version`, `tzdata` | T-16-008 |
| EC-CLI-009 | MOD-16 | `NO_COLOR=1` | no ANSI bytes in output | T-16-009 |
| EC-CLI-010 | MOD-16 | output piped (not TTY) | no ANSI by default | T-16-010 |
| EC-CLI-012 | MOD-16 | `scan /does/not/exist` | E300 exit 66 | T-16-012 |
| EC-CLI-015 | MOD-16 | `version --format json` | `{chronotary, tzdata:"2026f", jiff, tz_rs}` | T-16-015 |
| EC-CLI-016 | MOD-16 | Windows console: Unicode arrows in output | only ASCII fallback when the console can't render (anstream) — test: output bytes are valid UTF-8 | T-16-016 |
| EC-CLI-021 | MOD-16 | any command's stdout **and stderr** over the whole EC-CLI suite (A-48: stderr added) | every byte is in 0x20..=0x7E or is `\n` (tests run piped, so no colour) · spec (A-34) | T-16-016 |
| EC-CLI-022 | MOD-16 | `selftest --checks 5` | `differential: 5/5 agree`, total 285 · spec | T-16-107 |
| EC-CLI-025 | MOD-16 | the first worked pin | the row above byte for byte, exit 0 · hand (calendar) | T-16-110 |
| EC-CLI-026 | MOD-16 | the second and third worked pins | `fired = true` / `fired = false` · iana + policy rows | T-16-111 |
| EC-CLI-027 | MOD-16 | every printed row, loaded by the MOD-18 driver | deserialises (`deny_unknown_fields`) and passes `run_case` · spec | T-16-112 |
| EC-CLI-028 | MOD-16 | `--id JDG-1` | usage error, exit 64 · spec | T-16-113 |
| EC-CLI-029 | MOD-16 | test-only certifier injection makes the oracle disagree | E900, exit 7, no row printed · spec | T-16-114 |
| EC-CLI-034 | MOD-16 | Windows `cmd.exe`: `chronotary eq '0 * * * *' '0 0-23 * * *'` (arrives as ten arguments, the first is `'0`) | exit 64 and `hint: cmd.exe does not treat ' as a quote; write chronotary eq "0 * * * *" ...` · spec (A-42, tried on 12 Dec) | T-16-119 |
| EC-CLI-037 | MOD-16 | `parse "-1 * * * *"` without `--` | exit 64 and the `put --` hint; with `--`: E014, exit 2 · spec (A-43) | T-16-122 |
| EC-CLI-040 | MOD-16 | `chronotary` (no arguments) | help on stderr, stdout empty, exit 64 (A-46) · spec (MOD-16.4 table) | T-16-001 (extended) |
| EC-CLI-041 | MOD-16 | `chronotary --help` and `chronotary eq --help` | help on stdout, stderr empty, exit 0 (A-46) · spec (MOD-16.4 table) | T-16-001 (extended) |
| EC-CLI-042 | MOD-16 | `chronotary -V` and `chronotary --version` | the `version` line on stdout, stderr empty, exit 0 (A-46) · spec (MOD-16.4 table) | T-16-015 (extended) |
| EC-CLI-043 | MOD-16 | one argument that is not valid Unicode: on Unix the byte `0xFF` (`std::os::unix::ffi::OsStrExt::from_bytes`), on Windows a lone surrogate `0xD800` (`std::os::windows::ffi::OsStringExt::from_wide`) | clap error on stderr, exit 64, no panic (A-46) · spec (clap `ErrorKind::InvalidUtf8`) | T-16-002 (extended) |
| EC-CLI-044 | MOD-16 | debug build, `CHRONOTARY_TEST_PANIC=1 chronotary version` | exit 7; stderr contains `E901` and does not contain `panicked at`; stdout empty. The test returns early when `!cfg!(debug_assertions)` (the release binary has no trigger) (A-49) · spec (MOD-16.4) | T-16-121 (extended) |
| EC-CLI-049 | MOD-16 | `scan examples/trap-repo --format sarif --output out` where `out` is an existing **directory** (the rename over it fails) | E303 on stderr, exit 74; no `out.chronotary-tmp` remains; `out` unchanged (A-49) · spec (MOD-16.4 atomic output) | T-16-124 (extended) |
| EC-DEC-007 | MOD-10 | `eq '*/15 * * * *' '0,15,30,45 * * * *'` vixie | equal, exact | T-10-007 |
| EC-DEC-008 | MOD-10 | `eq '0 0 * * 1-5' '0 0 * * MON-FRI'` | equal | T-10-008 |
| EC-DEC-010 | MOD-10 | `eq @daily '0 0 * * *'` all vixie runtimes | equal | T-10-010 |
| EC-DEC-011 | MOD-10 | `never '0 0 30 2 *'` | never, exact → exit 3 | T-10-011 |
| EC-DEC-012 | MOD-10 | `never '0 0 30 2 1'` (OR) | not never; first = next Monday in Feb | T-10-012 |
| EC-DEC-020 | MOD-10 | aws `cron(0 0 1 1 ? *)` vs vixie `0 0 1 1 *` | equal on 1970–2199 + horizon note · spec | T-10-020 |
| EC-EB-001 | MOD-06 | `cron(0 12 * * ? *)` | daily 12:00 UTC · spec | T-06-001 |
| EC-EB-002 | MOD-06 | `cron(0 9 ? * 2-6 *)` | Mon–Fri · spec | T-06-002 |
| EC-EB-003 | MOD-06 | `cron(0 9 ? * 1-5 *)` | SUN–THU + CP012 · spec | T-06-003 |
| EC-EB-004 | MOD-06 | `cron(0 9 * * * *)` | E025 · spec | T-06-004 |
| EC-EB-005 | MOD-06 | `cron(0 9 ? * ? *)` | E026 · spec | T-06-005 |
| EC-EB-006 | MOD-06 | `cron(0 9 * * ?)` | E005 · spec | T-06-006 |
| EC-EB-007 | MOD-06 | `cron(0 0 9 * * ? *)` | E005 hint "no seconds" · spec | T-06-007 |
| EC-EB-008 | MOD-06 | `cron(0/15 * * * ? *)` | every 15 min · spec | T-06-008 |
| EC-EB-009 | MOD-06 | `cron(*/15 * * * ? *)` | ok + W006 · spec | T-06-009 |
| EC-EB-010 | MOD-06 | `cron(0 22-2 * * ? *)` | hours {22,23,0,1,2} (wrap) · spec | T-06-010 |
| EC-EB-011 | MOD-06 | `cron(0 0 L-2 * ? *)` | E038 · spec | T-06-011 |
| EC-EB-012 | MOD-06 | `cron(0 0 ? * 2#1,3 *)` | E028 · spec | T-06-012 |
| EC-EB-013 | MOD-06 | `cron(0 0 ? * MON/2 *)` | E038 · spec | T-06-013 |
| EC-EB-014 | MOD-06 | `cron(0 0 1 1 ? 1969)` | E032 · spec | T-06-014 |
| EC-EB-015 | MOD-06 | `0 12 * * ? *` (no wrapper) | E035 · spec | T-06-015 |
| EC-EB-016 | MOD-06 | `rate(1 minutes)` | E036 · spec | T-06-016 |
| EC-EB-017 | MOD-06 | `rate(5 minutes)` | Anchored 300 s; `next` without `--anchor` → E202 · spec | T-06-017 |
| EC-EB-018 | MOD-06 | `rate(0 hours)` | E036 · spec | T-06-018 |
| EC-EB-019 | MOD-06 | `at(2027-02-30T10:00:00)` | E110 · spec | T-06-019 |
| EC-EB-020 | MOD-06 | `at(2027-03-14T02:30:00)` runtime eb-scheduler tz America/New_York | runtime-dependent (gap) · spec | T-06-020 |
| EC-EB-021 | MOD-06 | `cron(30 1 * * ? *)` eb-scheduler tz America/Los_Angeles on 2027-11-07 | one firing at 01:30 PST = 09:30Z (later instance) · spec | T-06-021 |
| EC-EB-022 | MOD-06 | eb-rule with `--tz Europe/Paris` | E050 exit 64 · spec | T-06-022 |
| EC-DEC-014 | MOD-10 | `rare` spring `0 0 0 13 * 5` (AND: Friday the 13th) | 688 per 400 y · spec (A-48) | T-10-014 |
| EC-DEC-042 | MOD-10 | empty vs empty (`0 0 30 2 *` vs `0 0 31 4 *`) | equal, exact (both never) · hand | T-10-038 |
| EC-DEC-043 | MOD-10 | empty vs non-empty | not equal; witness = first firing of the non-empty side · hand | T-10-039 |
| EC-DEC-048 | MOD-10 | `eq "0 9 * * 1-5" "0 10 * * 1-4"`: days and times both differ | not equal; witness 2026-12-21T09:00:00Z, left only; with `--audit` the same, exit 1 · hand (§18.3 B.5) | T-10-044 |
| EC-DEC-051 | MOD-10 | (P1, A-47; wired in P-041b only if `catchup_starts` is merged) cronie NY `eq "0 * * * *" "0 0-23 * * *" --tz America/New_York --runtime cronie --now 2026-12-18T18:00:00Z` | NOT EQUAL, witness 2027-11-07T06:00:00Z, exit 1; stdout unchanged from EC-DEC-001; stderr W012 `right: cronie starts this job 2 times at 2027-03-14T07:00Z` (the range from `from` to the witness contains the spring gap, MOD-08.8) · foreign:cronie-57c2913 | T-10-001 |
| EC-DST-035 | MOD-13 | the gap replay `30 2 * * *` in New York on 2027-03-14 | cells exactly as tabled; first divergence 07:00Z · iana + CIT rows | T-13-040 |
| EC-DST-036 | MOD-13 | the fold replay `30 1 * * *` in New York on 2027-11-07 | cells exactly as tabled; first divergence 05:30Z · iana + CIT rows | T-13-041 |
| EC-DST-037 | MOD-13 | `replay '0 12 * * *' --tz Asia/Tokyo` (no DST since 1951) | W009, exit 0 · iana | T-13-042 |
| EC-DST-038 | MOD-13 | `replay '0 9 * * *' --tz America/New_York` | the rows are empty (09:00 is never in a gap/fold) -> "no affected runs"; first divergence none · hand | T-13-043 |
| EC-DST-039 | MOD-13 | replay cells vs the MOD-17 DST truth table | holds for the 20 table zones · iana (truth table) | T-13-044 |
| EC-DEC-032 | MOD-12 | the worked diff: Quartz `0 0 9 ? * 1-5` vs vixie `0 9 * * 1-5` | left_only `0 9 * * 0` (20,871 per 400 y), right_only `0 9 * * 5` (20,871), first 2026-12-20T09:00:00Z · hand | T-12-042 |
| EC-DEC-033 | MOD-12 | `diff "0,30 9-10 * * *" "0 9 * * *"` | left_only time piece {09:30, 10:00, 10:30} → TimeNotProduct with rectangle 09:30, 10:00, 09:00 · hand | T-12-043 |
| EC-DEC-034 | MOD-12 | zoned input (`--tz America/New_York`) | E206, exit 8 · spec (A-26) | T-12-044 |
| EC-DEC-035 | MOD-12 | `diff A A` | exit 0, no pieces, `first = None` · spec | T-12-045 |
| EC-DEC-036 | MOD-12 | `diff "0 0 1 * *" "0 0 * * 1"` | left_only `0 0 */31 * 0,2-6` with the step-size note; right_only NotSingleLine: day 1 and Sunday are both missing · hand | T-12-046 |
| EC-DEC-037 | MOD-12 | property: `diff(A, B)` pieces ∪ (A ∩ B) == A over the full cycle, via `oracle::audit` | holds · property | T-12-040 |
| EC-DOC-005 | MOD-21 | an annotated block whose command exits 0 when `exit=1` is declared | the test fails, naming the README line · spec | T-21-005 |
| EC-DOC-006 | MOD-21 | an annotation not followed by a `$ chronotary` block | the test fails ("dangling annotation") · spec | T-21-006 |
| EC-DOC-007 | MOD-21 | a `$ chronotary` block without an annotation | allowed only inside `<details>` (illustrative output); elsewhere it fails · spec | T-21-007 |
| EC-DST-049 | MOD-08 | `--runtime debian` | accepted; a zoned job selects row `debian.sys` · spec | T-08-060 |
| EC-GHA-001 | MOD-04 | gha | `30 5 * * 1-5` · ok, UTC, Or rule n/a (DOM `*`) | T-04-001 |
| EC-GHA-002 | MOD-04 | gha | `20/15 * * * *` · minutes 20,35,50 (G9) | T-04-002 |
| EC-GHA-003 | MOD-04 | gha | `0 0 * * 7` · E010 hint | T-04-003 |
| EC-GHA-004 | MOD-04 | gha | `@daily` · E023 (G10) | T-04-004 |
| EC-GHA-005 | MOD-04 | gha | `0 0 ? * MON` · E020 | T-04-005 |
| EC-GHA-006 | MOD-04 | gha | `0 0 L * *` · E020 | T-04-006 |
| EC-GHA-007 | MOD-04 | gha | `0 0 * * * *` · E005 | T-04-007 |
| EC-GHA-008 | MOD-04 | gha | `CRON_TZ=UTC 0 0 * * *` · E021 hint `timezone:` | T-04-008 |
| EC-GHA-009 | MOD-04 | gha | `0 0 * jan mon` · ok + W002 (lowercase) | T-04-009 |
| EC-GHA-010 | MOD-04 | gha | `*/1 * * * *` · ok; lint CP007 | T-04-010 |
| EC-GHA-011 | MOD-04 | gha | `0,3 0 1 1 *` · ok; CP007 (3-min gap; whether actionlint reports it depends on the laptop's time zone, so the README example is `0,10,12 9 15 * *`, A-43) | T-04-011 |
| EC-GHA-012 | MOD-04 | gha+tz | `30 2 * * *` tz America/New_York, 2027-03-14 · fires 03:00 EDT = 07:00Z (doc: "advances to 3:00 AM") | T-04-012 |
| EC-GHA-013 | MOD-04 | gha+tz | `30 1 * * *` tz America/New_York, 2027-11-07 · runtime-dependent (fold undocumented) + CP021 | T-04-013 |
| EC-GHA-014 | MOD-04 | gha | tz `Local` / `""` / `utc` · E101 | T-04-014 |
| EC-GHA-015 | MOD-04 | gha | `0 0 * * SUN-SAT` · DOW 0..6 · spec | T-04-072 |
| EC-GHA-016 | MOD-04 | gha | tab between fields · E003 (GHA YAML strings: spaces only) · spec (§3 MOD-04.1 grammar) | T-04-073 |
| EC-GHA-017 | MOD-04 | gha | `*/5 * * * *` · ok, **no** CP007 (5 minutes is the documented minimum) · spec (R-02 G11) | T-04-074 |
| EC-GHA-018 | MOD-04 | gha | `*/4 * * * *` · ok + CP007 "shorter than GitHub's 5-minute minimum" · spec | T-04-075 |
| EC-HOST-001 | R-07 §3.3 | Non-ASCII decimal digits (`٥`, `０`) | E004 names the code point, caret, exit 2, escaped echo (source: croniter #284) | hostile.rs |
| EC-HOST-002 | R-07 §3.3 | Non-ASCII whitespace separators (U+00A0, U+3000) | E004, exit 2 (source: croniter #288) | hostile.rs |
| EC-HOST-003 | R-07 §3.3 | ASCII control separators `\x1c`-`\x1f` | E003, echo escaped, exit 2 (source: croniter #288 note) | hostile.rs |
| EC-HOST-004 | R-07 §3.3 | DOM `0` in 6-field quartz form | E010 out of range with hint (source: croniter #280) | hostile.rs |
| EC-HOST-005 | R-07 §3.3 | Malformed TZ prefix (`TZ=0`, `CRON_TZ=`, `TZ=Asia/Tokyo` alone; and `CRON_TZ=UTC0 * * * * *`) | E033 exit 2 for the three without a space; E100 exit 4 for the last; never panics (source: robfig parser.go L93-102; k8s parsers.go L57-69) | hostile.rs |
| EC-HOST-006 | R-07 §3.3 | `L` inside a range/step, `L` with `#` (quartz) | named L-misuse code, caret on `L` (source: cron-parser #469) | hostile.rs |
| EC-HOST-007 | R-07 §3.3 | Wildcard as part of a value (`1*`) | E006 bad token (source: cron-parser #475) | hostile.rs |
| EC-HOST-008 | R-07 §3.3 | Hashed/random ranges (`H`, `R`) | E040 unsupported construct (source: croniter #289; JENKINS-22106) | hostile.rs |
| EC-HOST-009 | R-07 §3.3 | DOM none of the months have (`0 0 31 4,6,9,11 *`) | parse OK; `never` exit 3 (source: cron-parser #470) | hostile.rs |
| EC-HOST-010 | R-07 §3.3 | Bidi U+202E / ANSI / NUL inside a YAML `cron:` value | escaped in text, JSON and SARIF message.text (source: MOD-01) | hostile.rs |
| EC-HOST-101 | STRAT §6.3 | `` (empty) | refuse · E001 / 2 | T-18-020 |
| EC-HOST-102 | STRAT §6.3 | `   ` | refuse · E001 / 2 | T-18-021 |
| EC-HOST-103 | STRAT §6.3 | `* * * *` | refuse, "expected 5 fields" · E005 / 2 | T-18-022 |
| EC-HOST-104 | STRAT §6.3 | `* * * * * *` | refuse + hint "try --dialect quartz" · E005 / 2 | T-18-023 |
| EC-HOST-105 | STRAT §6.3 | `60 * * * *` | refuse, caret col 1 · E010 / 2 | T-18-024 |
| EC-HOST-106 | STRAT §6.3 | `0 * * * *\u{9b}31m` (C1 CSI; A-48, DM-14) | refuse; echo shows `\u{9b}`, never the raw character; terminal colour unchanged · E004 / 2 | T-18-025 |
| EC-HOST-107 | STRAT §6.3 | `* * 0 * *` | refuse · E010 / 2 | T-18-026 |
| EC-HOST-108 | STRAT §6.3 | `* * 32 * *` | refuse · E010 / 2 | T-18-027 |
| EC-HOST-109 | STRAT §6.3 | `0\u{200e} * * * *` (LRM; A-48, DM-14) | refuse; echo shows `\u{200e}` · E004 / 2 | T-18-028 |
| EC-HOST-110 | STRAT §6.3 | `* * * * 8` | refuse · E010 / 2 | T-18-029 |
| EC-HOST-111 | STRAT §6.3 | `*/0 * * * *` | refuse · E012 / 2 | T-18-030 |
| EC-HOST-112 | STRAT §6.3 | `*/4294967296 * * * *` | refuse · E008 / 2 | T-18-031 |
| EC-HOST-113 | STRAT §6.3 | `99999999999 * * * *` | refuse · E008 / 2 | T-18-032 |
| EC-HOST-114 | STRAT §6.3 | `-1 * * * *` (passed as `parse -- "-1 * * * *"`; without `--`: exit 64 and a hint, EC-CLI-037) | refuse · E014 / 2 | T-18-033 |
| EC-HOST-115 | STRAT §6.3 | `5/15 * * * *` | refuse + hint `5-59/15` · E013 / 2 | T-18-034 |
| EC-HOST-116 | STRAT §6.3 | `10-5 * * * *` (cronie) | refuse + wrap hint · E011 / 2 | T-18-035 |
| EC-HOST-117 | STRAT §6.3 | `1,,2 * * * *` | refuse · E007 / 2 | T-18-036 |
| EC-HOST-118 | STRAT §6.3 | quartz: `* * * * * ?` + `count --from 2026-01-01T00:00:00Z --to 2126-01-01T00:00:00Z` (UTC; A-46, DM-10) | 3,155,673,600 (36,524 days × 86,400), under 1 s in release · 0 | T-18-037 |
| EC-HOST-119 | STRAT §6.3 | `*x * * * *` | refuse · E006 / 2 | T-18-038 |
| EC-HOST-120 | STRAT §6.3 | `5:30 * * * *` | refuse + "did you mean `30 5 * * *`?" · E006 / 2 | T-18-039 |
| EC-HOST-121 | STRAT §6.3 | `3O * * * *` (letter O) | refuse + "did you mean 30?" · E006 / 2 | T-18-040 |
| EC-HOST-122 | STRAT §6.3 | `٥ * * * *` (Arabic-Indic five) | refuse, names U+0665 · E004 / 2 | T-18-041 |
| EC-HOST-123 | STRAT §6.3 | `０ * * * *` (full-width zero) | refuse · E004 / 2 | T-18-042 |
| EC-HOST-124 | STRAT §6.3 | `0\u00a0* * * *` (NBSP separator) | refuse · E004 / 2 | T-18-043 |
| EC-HOST-125 | STRAT §6.3 | `0 * * * *\u202e` (bidi override) | refuse; echo shows `\u{202e}` · E004 / 2 | T-18-044 |
| EC-HOST-126 | STRAT §6.3 | `\x1b[31m0 * * * *` (ANSI) | refuse; echo escaped; terminal colour unchanged · E003 / 2 | T-18-045 |
| EC-HOST-127 | STRAT §6.3 | `0\0 * * * *` (NUL; library call only, an argument cannot contain NUL) | refuse · E003 / 2 | T-18-046 |
| EC-HOST-128 | STRAT §6.3 | 10 KB of `*` | refuse · E002 / 6 | T-18-047 |
| EC-HOST-129 | STRAT §6.3 | 300 list items | refuse · E009 / 6 | T-18-048 |
| EC-HOST-130 | STRAT §6.3 | `@Daily` | refuse + "did you mean @daily?" · E022 / 2 | T-18-049 |
| EC-HOST-131 | STRAT §6.3 | `@every 5m` (vixie) | refuse · E020 / 2 | T-18-050 |
| EC-HOST-132 | STRAT §6.3 | `@reboot` + `next` | refuse · E201 / 8 | T-18-051 |
| EC-HOST-133 | STRAT §6.3 | `0 0 L * *` (vixie) | refuse + "try --dialect quartz" · E020 / 2 | T-18-052 |
| EC-HOST-134 | STRAT §6.3 | `0 0 ? * MON` (vixie) | refuse · E020 / 2 | T-18-053 |
| EC-HOST-135 | STRAT §6.3 | `H H * * *` | refuse (Jenkins) · E040 / 2 | T-18-054 |
| EC-HOST-136 | STRAT §6.3 | `january` in month | refuse + "JAN?" · E015 / 2 | T-18-055 |
| EC-HOST-137 | STRAT §6.3 | `*/mon` | refuse · E016 / 2 | T-18-056 |
| EC-HOST-138 | STRAT §6.3 | `0 0 30 2 *` + `never` | never fires, exact · — / 3 | T-18-057 |
| EC-HOST-139 | STRAT §6.3 | quartz: `* * * * * ?` + `count --from 2026-01-01T00:00:00Z --to 2126-01-01T00:00:00Z --tz America/New_York` (row quartz; A-46, DM-10) | 3,155,313,600 (row 18 − 100 fall-back days × 3,600 first-pass seconds), under 1 s in release · 0 | T-18-058 |
| EC-HOST-140 | STRAT §6.3 | `0 0 29 2 1` + `rare` | fires (OR rule): every Feb 29 + every Monday in Feb · 0 | T-18-059 |
| EC-HOST-141 | STRAT §6.3 | `0 0 29 2 */7` + `rare` (cronie) | Feb 29 that is a Sunday, 13 per 400 y, longest gap 40 y · 0 | T-18-060 |
| EC-HOST-142 | STRAT §6.3 | `--tz Asia/Kolkatta` | refuse + "Asia/Kolkata?" · E100 / 4 | T-18-061 |
| EC-HOST-143 | STRAT §6.3 | `--tz EST5EDT,M3.2.0,M11.1.0` | refuse · E101 / 4 | T-18-062 |
| EC-HOST-144 | STRAT §6.3 | `--tz "Eastern Standard Time"` | refuse · E101 / 4 | T-18-063 |
| EC-HOST-145 | STRAT §6.3 | `--tz Local` | refuse · E101 / 4 | T-18-064 |
| EC-HOST-146 | STRAT §6.3 | `--at 2027-02-30T00:00Z` | refuse · E110 / 5 | T-18-065 |
| EC-HOST-147 | STRAT §6.3 | `--at 2027-11-07T01:30 --tz America/New_York` | refuse: ambiguous, add offset or `--fold` · E112 / 5 | T-18-066 |
| EC-HOST-148 | STRAT §6.3 | `--at 10000-01-01T00:00Z` | refuse · E111 / 5 | T-18-067 |
| EC-HOST-149 | STRAT §6.3 | `--count 10000000` | refuse · E120 / 6 | T-18-068 |
| EC-HOST-150 | STRAT §6.3 | k8s: `TZ=0 * * * * *` | refuse (unknown zone `0`; robfig rejects it too) · E100 / 4 | T-18-069 |
| EC-HOST-151 | STRAT §6.3 | k8s: `CRON_TZ= * * * * *` | accept as UTC (robfig does); CP010 when linted as a CronJob · 0 (lint 1) | T-18-070 |
| EC-HOST-152 | STRAT §6.3 | k8s: `TZ=Asia/Tokyo` (no fields) | refuse (robfig v3.0.1 panics here) · E033 / 2 | T-18-071 |
| EC-HOST-153 | STRAT §6.3 | k8s: `*-5 * * * *` | accept (robfig fidelity) + CP016 · 0 (lint 1) | T-18-072 |
| EC-HOST-154 | STRAT §6.3 | k8s: `* * * * 7` | refuse (robfig DOW 0–6) · E010 / 2 | T-18-073 |
| EC-HOST-155 | STRAT §6.3 | k8s: `@every 1h` + `eq` | refuse, needs anchor · E202 / 8 | T-18-074 |
| EC-HOST-156 | STRAT §6.3 | quartz: `* * * * * ?` + `list --from 2026-01-01T00:00:00Z --to 2126-01-01T00:00:00Z` (A-46, DM-10) | refuse past 100,000 instants: "use count or a narrower window" · E120 / 6 | T-18-075 |
| EC-HOST-157 | STRAT §6.3 | gha: `@daily` | refuse · E023 / 2 | T-18-076 |
| EC-HOST-158 | STRAT §6.3 | gha: `*/1 * * * *` + lint | CP007 (< 5 min) · 1 | T-18-077 |
| EC-HOST-159 | STRAT §6.3 | quartz: `0 0 12 * * MON` | refuse: both day fields set · E025 / 2 | T-18-078 |
| EC-HOST-160 | STRAT §6.3 | quartz: `0 0 12 ? * 0` | refuse: weekday 0 · E027 / 2 | T-18-079 |
| EC-HOST-161 | STRAT §6.3 | quartz: `0 0 12 ? * MON#6` | refuse · E029 / 2 | T-18-080 |
| EC-HOST-162 | STRAT §6.3 | quartz: `0 0 12 L-31 * ?` | refuse · E030 / 2 | T-18-081 |
| EC-HOST-163 | STRAT §6.3 | quartz: `0 0 12 ? * 2#1,3` | refuse: `#` must be sole · E028 / 2 | T-18-082 |
| EC-HOST-164 | STRAT §6.3 | quartz: `0 0 12 * * ? 2200` | refuse · E032 / 2 | T-18-083 |
| EC-HOST-165 | STRAT §6.3 | `count "0 * * * *" --from 2027-01-01T00:00:00Z --to 2026-01-01T00:00:00Z` (reversed window; A-46, DM-10) | refuse, never a silent 0 · E113 / 5 | T-18-084 |
| EC-HOST-166 | STRAT §6.3 | scan: YAML billion-laughs file | SC005 finding, no OOM · 1 | T-18-085 |
| EC-HOST-167 | STRAT §6.3 | scan: symlink to `/etc` or `C:\Windows` | SC006 note, not followed · 0/1 | T-18-086 |
| EC-HOST-168 | STRAT §6.3 | scan: symlink loop | SC006, terminates · 0/1 | T-18-087 |
| EC-HOST-169 | STRAT §6.3 | scan: 100 MB file | SC002 skipped · 0/1 | T-18-088 |
| EC-HOST-170 | STRAT §6.3 | scan: binary file named `.yml` | SC004/SC007 finding · 1 | T-18-089 |
| EC-HOST-171 | STRAT §6.3 | scan: workflow `cron: * * * * *` unquoted (YAML alias `*`) | SC004 finding, not crash · 1 | T-18-090 |
| EC-HOST-172 | STRAT §6.3 | scan: `on:` parsed as boolean `true` | handled; schedule still found · 0/1 | T-18-091 |
| EC-HOST-173 | STRAT §6.3 | scan: UTF-8 BOM + CRLF crontab | BOM stripped (SC007 note), CRLF → CP022 · 1 | T-18-092 |
| EC-HOST-174 | STRAT §6.3 | scan: nonexistent path | E300 · 66 | T-18-093 |
| EC-HOST-175 | STRAT §6.3 | scan: 20,000 files | SC003 truncation note · 1 | T-18-094 |
| EC-HOST-176 | STRAT §6.3 | SARIF message containing ANSI from a crafted file | escaped in SARIF text · 1 | T-18-095 |
| EC-HOST-177 | STRAT §6.3 | `translate --from quartz --to k8s "0 0 12 ? * 2#1"` (A-48, INN-1) | refused, no Kubernetes line (`NoLine::Days`): runs on 2027-01-04T12:00Z; "day 4" would also run on 2027-02-04, "Monday" on 2026-12-21; equal to EC-TR-028 shifted to 12:00 · — / 1 | T-18-096 |
| EC-HOST-178 | STRAT §6.3 | `eq` of two 256-item lists | answered; the time is measured only in `xtask bench` (A-43) · 0/1 | T-18-097 |
| EC-HOST-179 | STRAT §6.3 | `explain` on `0 0 1-7 * 1` | states the OR-trap explicitly · 0 | T-18-098 |
| EC-HOST-180 | STRAT §6.3 | `chronotary --definitely-not-a-flag` | usage · 64 | T-18-099 |
| EC-IR-006 | MOD-02 | YearSpec with 1969 | refuse (E032 at parse) | T-02-006 (runs at P-005, needs the parser; A-52 R-2) |
| EC-K8S-001 | MOD-04 | k8s | `*/10 * * * *` · ok | T-04-020 |
| EC-K8S-002 | MOD-04 | k8s | `0 0 */2 * 1` · **Or** | T-04-021 |
| EC-K8S-003 | MOD-04 | k8s | `0 0 */1 * 1` · And | T-04-022 |
| EC-K8S-004 | MOD-04 | k8s | `*-5 * * * *` · full minutes + CP016 | T-04-023 |
| EC-K8S-005 | MOD-04 | k8s | `?-3 * * * *` · full + CP016 | T-04-024 |
| EC-K8S-006 | MOD-04 | k8s | `+5 * * * *` · minute 5 + CP016 | T-04-025 |
| EC-K8S-007 | MOD-04 | k8s | `1,,2 * * * *` · {1,2} + CP016 | T-04-026 |
| EC-K8S-008 | MOD-04 | k8s | `, * * * *` · empty minute set → never (exit 3 on `never`) + CP005 | T-04-027 |
| EC-K8S-009 | MOD-04 | k8s | `0 0 * * *` · ok (NBSP separator) + CP016 | T-04-028 |
| EC-K8S-010 | MOD-04 | k8s | `* * * * 7` · E010 | T-04-029 |
| EC-K8S-011 | MOD-04 | k8s | `TZ=0` · E033 (robfig panics) | T-04-030 |
| EC-K8S-012 | MOD-04 | k8s | `CRON_TZ= * * * * *` · accepted: the zone text between `=` and the first space is `""`, which robfig reads as UTC (R5); CP010 error (k8s layer) | T-04-031 |
| EC-K8S-013 | MOD-04 | k8s | `TZ=Asia/Tokyo` · E033 (no space, no fields) | T-04-032 |
| EC-K8S-014 | MOD-04 | k8s | `TZ=Asia/Tokyo 0 9 * * *` · zone Tokyo + CP010 error | T-04-033 |
| EC-K8S-015 | MOD-04 | robfig | same · zone Tokyo, no CP010 | T-04-034 |
| EC-K8S-016 | MOD-04 | k8s | `TZ=Local 0 9 * * *` · E101 | T-04-035 |
| EC-K8S-017 | MOD-04 | k8s | `TZ=../etc/passwd 0 9 * * *` · E100 (no path access ever; bundled db only) | T-04-036 |
| EC-K8S-018 | MOD-04 | k8s | `@every 1h30m` · Anchored 5400 s; `next` needs `--anchor` else E202 | T-04-037 |
| EC-K8S-019 | MOD-04 | k8s | `@every 500ms` · Anchored 1 s (clamp) | T-04-038 |
| EC-K8S-020 | MOD-04 | k8s | `@every -5m` · Anchored 1 s (clamp, R8) + CP020 | T-04-039 |
| EC-K8S-021 | MOD-04 | k8s | `@Daily` · E022 | T-04-040 |
| EC-K8S-022 | MOD-04 | k8s | `@reboot` · E022 (robfig: "unrecognized descriptor") | T-04-041 |
| EC-K8S-023 | MOD-04 | k8s | `0 0 30 2 *` · parses; `never` → exit 3; CP005 notes "K8s accepts, controller emits InvalidSchedule" | T-04-042 |
| EC-K8S-024 | MOD-04 | k8s | `1-2-3 * * * *` · E014 | T-04-043 |
| EC-K8S-025 | MOD-04 | k8s | `*/0 * * * *` · E012 | T-04-044 |
| EC-K8S-026 | MOD-04 | k8s | `5-1 * * * *` · E011 (no wrap) | T-04-045 |
| EC-K8S-027 | MOD-04 | k8s | `0 0 * * sun-sat` · 0..6 | T-04-046 |
| EC-K8S-028 | MOD-04 | k8s | `0 0 * * mon/2` · accepted: a name may be the `N` of `N/s` (R18), so this is `1-6/2` = {Mon, Wed, Fri} | T-04-047 |
| EC-K8S-029 | MOD-04 | k8s | `0 0 * * */mon` · E016 (name as step) | T-04-048 |
| EC-K8S-030 | MOD-04 | k8s | `0 0 0 29 2 ?` (6 fields) · E005 | T-04-049 |
| EC-K8S-031 | MOD-04 | k8s | `0 0 29 2 *` · ok; next from 2026-12-18 is 2028-02-29; robfig finds it (< 5 y) | T-04-050 |
| EC-K8S-032 | MOD-04 | k8s | `0 0 29 2 1` (OR) · every Monday in Feb + Feb 29 | T-04-051 |
| EC-K8S-034 | MOD-04 | k8s | `@every 1.5h` · Anchored 5,400 s · spec (R8) | T-04-064 |
| EC-K8S-035 | MOD-04 | k8s | `@every 1h0.5s` · Anchored 3,600 s (truncated) · spec (R8) | T-04-065 |
| EC-K8S-036 | MOD-04 | k8s | `@every 1d` · E006 hint `24h` · spec (Go ParseDuration units) | T-04-066 |
| EC-K8S-039 | MOD-04 | k8s | `@weekly` · DOM star, DOW {0} → And → Sundays 00:00 · spec (R7) | T-04-069 |
| EC-K8S-040 | MOD-04 | k8s | `*/-5 * * * *` · E014 (Atoi gives a negative step) · spec (R17) | T-04-070 |
| EC-K8S-041 | MOD-04 | k8s | `0 0 * * 0-6/2` · {Sun, Tue, Thu, Sat}; the DOW star bit is not set, but DOM `*` is, so `And` → Sun/Tue/Thu/Sat · spec (R13, R21) | T-04-071 |
| EC-K8S-042 | MOD-04 | k8s | `TZ=0 * * * * *` and `CRON_TZ=UTC0 * * * * *` · E100, exit 4 (robfig: "unknown time zone"; no panic) · foreign:robfig-v3.0.1 | T-04-076 |
| EC-K8S-043 | MOD-04 | k8s | `0 0 *,1 * 1` and `0 0 1,* * 1` · `And`: Mondays only (any `*` item sets the star bit); next after the demo clock 2026-12-21T00:00Z · foreign:robfig-v3.0.1 (closes H0-7) | T-04-077 |
| EC-K8S-044 | MOD-04 | k8s | `0 9 * * MON-FRI/2` · {Mon, Wed, Fri}; next three after the demo clock 2026-12-21, 2026-12-23, 2026-12-25 at 09:00Z. The same text is E045 in Quartz (EC-QZ-071) · foreign:robfig-v3.0.1 | T-04-078 |
| EC-LEX-001 | MOD-01 | `` | refuse · E001/2 | T-01-001 |
| EC-LEX-002 | MOD-01 | `   \t ` | refuse · E001/2 | T-01-002 |
| EC-LEX-003 | MOD-01 | 4097 × `*` | refuse, echo truncated `…` · E002/6 | T-01-003 |
| EC-LEX-004 | MOD-01 | exactly 4096 bytes of a valid list | not E002 (boundary) · parse continues | T-01-004 |
| EC-LEX-006 | MOD-01 | `\x1b[31m0 * * * *` | refuse, echo `\u{1b}[31m…` · E003/2 | T-01-006 |
| EC-LEX-035 | MOD-01 | `0 0 * * *` with NBSP separators under `--dialect k8s` | accepted + CP016 · 0 · spec (R-02 R10) | T-01-072 |
| EC-LINT-001 | MOD-14 | fires: cronie NY `30 2 * * *` | CP001 reported | T-14-001 |
| EC-LINT-002 | MOD-14 | fires: k8s NY `30 1 * * *` (2 runs on 2027-11-07) | CP002 reported | T-14-002 |
| EC-LINT-003 | MOD-14 | fires: `0 0 1-31 * 1` | CP003 reported | T-14-003 |
| EC-LINT-004 | MOD-14 | fires: vixie `0 0 */2 * 1` | CP004 reported | T-14-004 |
| EC-LINT-005 | MOD-14 | fires: `0 0 30 2 *` | CP005 reported | T-14-005 |
| EC-LINT-006 | MOD-14 | fires: `0 0 29 2 *` | CP006 reported | T-14-006 |
| EC-LINT-007 | MOD-14 | fires: gha `*/3 * * * *`; gha `0,3 0 1 1 *`; gha `0,10,12 9 15 * *` | CP007 reported | T-14-007 |
| EC-LINT-008 | MOD-14 | fires: gha `0 * * * *` | CP008 reported | T-14-008 |
| EC-LINT-009 | MOD-14 | fires: CronJob without timeZone | CP009 reported | T-14-009 |
| EC-LINT-010 | MOD-14 | fires: k8s `TZ=UTC 0 0 * * *` | CP010 reported | T-14-010 |
| EC-LINT-011 | MOD-14 | fires: `0 0 31 * *` | CP011 reported | T-14-011 |
| EC-LINT-012 | MOD-14 | fires: quartz `0 0 9 ? * 1-5` | CP012 reported | T-14-012 |
| EC-LINT-013 | MOD-14 | fires: two jobs `0 3 * * *` UTC and `0 4 * * *` Europe/London (they overlap in **summer**: 04:00 BST = 03:00Z; first common instant 2027-03-28T03:00Z; corrected 10 Dec) | CP013 reported | T-14-013 |
| EC-LINT-014 | MOD-14 | fires: debian `*x * * * *` | CP014 reported | T-14-014 |
| EC-LINT-015 | MOD-14 | fires: debian crontab with `CRON_TZ=` | CP015 reported | T-14-015 |
| EC-LINT-016 | MOD-14 | fires: k8s `*-5 * * * *` | CP016 reported | T-14-016 |
| EC-LINT-017 | MOD-14 | fires: quartz `0 0 0 1 1 ? 2150` | CP017 reported | T-14-017 |
| EC-LINT-018 | MOD-14 | fires: cronie `0 6~15 * * *` | CP018 reported | T-14-018 |
| EC-LINT-019 | MOD-14 | fires: `.timer` with `RandomizedDelaySec=1h` | CP019 reported | T-14-019 |
| EC-LINT-020 | MOD-14 | fires: k8s `@every 1h` | CP020 reported | T-14-020 |
| EC-LINT-021 | MOD-14 | fires: gha NY `30 1 * * *` | CP021 reported | T-14-021 |
| EC-LINT-022 | MOD-14 | fires: crontab with CRLF | CP022 reported | T-14-022 |
| EC-LINT-023 | MOD-14 | fires: `0 0 * * * date +%Y` | CP023 reported | T-14-023 |
| EC-LINT-024 | MOD-14 | fires: CronJob deadline 5 | CP024 reported | T-14-024 |
| EC-LINT-026 | MOD-14 | fires: `* 3 * * *` | CP026 reported | T-14-026 |
| EC-LINT-027 | MOD-14 | fires: `*/7 * * * *` | CP027 reported | T-14-027 |
| EC-LINT-028 | MOD-14 | fires: `0 9 1-7 * 1`; `0 0 13 * 5` | CP028 reported | T-14-042 |
| EC-LINT-029 | MOD-14 | CP013 London/UTC pair | first common instant 2027-03-28T03:00:00Z · iana | T-14-035 |
| EC-LINT-030 | MOD-14 | CP027 `0 */5 * * *` | last gap 4 h · hand | T-14-036 |
| EC-LINT-031 | MOD-14 | CP011 `0 0 30 * *` | skips Feb only · hand | T-14-037 |
| EC-LINT-032 | MOD-14 | CP026 `* 3 * * *` message suggests `0 3 * * *` | as §18.2 · hand | T-14-038 |
| EC-LINT-033 | MOD-14 | bare `lint --dialect k8s '0 0 * * *'` without `--tz` | W007, no CP009 · spec (§18.1) | T-14-039 |
| EC-LINT-034 | MOD-14 | CP003 `0 0 1,15 * *` vs `0 0 1,15 * 1`: the second → silent (Mondays add days) | silent · hand | T-14-040 |
| EC-LINT-035 | MOD-14 | `--disable CP008` on gha `0 * * * *` | no findings, exit 0 · spec | T-14-041 |
| EC-LINT-036 | MOD-14 | CP028 vixie `0 9 1-7 * 1`, demo clock | "runs on 124 days in 2027, not 12"; the help prints `0 9 */31,2-7 * 1` for cronie, and for k8s "no single line can say this" (both from `find_line`, MOD-12.2; until P-020 is merged: "check the date inside the job") · foreign:cronie-57c2913 | T-14-043 |
| EC-LINT-037 | MOD-14 | CP028 `0 0 13 * 5` | "runs on 64 days in 2027, not 1" · hand | T-14-044 |
| EC-LINT-038 | MOD-14 | crontab with 20 jobs at `*/5` or `0 * * * *` | no CP013 at all (24 or more starts a day each) · spec (A-42) | T-14-045 |
| EC-LINT-039 | MOD-14 | three jobs `0 4 * * *` in one file | 2 findings, on lines 2 and 3, each naming line 1 · spec (A-42) | T-14-046 |
| EC-LINT-040 | MOD-14 | CP007 on gha `*/3 * * * *` with the demo clock (renumbered by A-43: 028 is the CP028 firing row) | pair 18:03→18:06Z · hand (§18.2) | T-14-034 |
| EC-LINT-041 | MOD-14 | CP007 gha `0,10,12 9 15 * *` | 2 minutes apart at 2027-01-15T09:10Z -> 09:12Z · hand | T-14-047 |
| EC-LINT-042 | MOD-14 | CP004 on `0 0 */2 * *` and `0 0 * * */2` | silent · hand (AND = OR when one day field is open) | T-14-048 |
| EC-LINT-043 | MOD-14 | CP002 on cronie NY `30 1 * * *` | silent; `why` still explains the repeated hour · foreign:cronie-57c2913 | T-14-049 |
| EC-LINT-101 | MOD-14 | silent: cronie NY `30 3 * * *` | CP001 not reported | T-14-001 |
| EC-LINT-102 | MOD-14 | silent: UTC `30 1 * * *`; cronie NY `30 1 * * *` (runs once) | CP002 not reported | T-14-002 |
| EC-LINT-103 | MOD-14 | silent: `0 0 * * 1` | CP003 not reported | T-14-003 |
| EC-LINT-104 | MOD-14 | silent: `0 0 1-31/2 * 1`; vixie `0 0 */2 * *` | CP004 not reported | T-14-004 |
| EC-LINT-105 | MOD-14 | silent: `0 0 28 2 *` | CP005 not reported | T-14-005 |
| EC-LINT-106 | MOD-14 | silent: `0 0 1 * *` | CP006 not reported | T-14-006 |
| EC-LINT-107 | MOD-14 | silent: gha `*/5 * * * *` | CP007 not reported | T-14-007 |
| EC-LINT-108 | MOD-14 | silent: gha `7 * * * *` | CP008 not reported | T-14-008 |
| EC-LINT-109 | MOD-14 | silent: with `timeZone: Etc/UTC` | CP009 not reported | T-14-009 |
| EC-LINT-110 | MOD-14 | silent: robfig same | CP010 not reported | T-14-010 |
| EC-LINT-111 | MOD-14 | silent: `0 0 31 1,3,5,7,8,10,12 *` | CP011 not reported | T-14-011 |
| EC-LINT-112 | MOD-14 | silent: quartz `0 0 9 ? * MON-FRI` | CP012 not reported | T-14-012 |
| EC-LINT-113 | MOD-14 | silent: `0 3 * * *` vs `30 3 * * *` | CP013 not reported | T-14-013 |
| EC-LINT-114 | MOD-14 | silent: cronie `* * * * *` | CP014 not reported | T-14-014 |
| EC-LINT-115 | MOD-14 | silent: cronie crontab with `CRON_TZ=` | CP015 not reported | T-14-015 |
| EC-LINT-116 | MOD-14 | silent: k8s `* * * * *` | CP016 not reported | T-14-016 |
| EC-LINT-117 | MOD-14 | silent: quartz `0 0 0 1 1 ? *` | CP017 not reported | T-14-017 |
| EC-LINT-118 | MOD-14 | silent: `0 6 * * *` | CP018 not reported | T-14-018 |
| EC-LINT-119 | MOD-14 | silent: `.timer` without jitter options | CP019 not reported | T-14-019 |
| EC-LINT-120 | MOD-14 | silent: k8s `@hourly` | CP020 not reported | T-14-020 |
| EC-LINT-121 | MOD-14 | silent: gha UTC `30 1 * * *` | CP021 not reported | T-14-021 |
| EC-LINT-122 | MOD-14 | silent: LF | CP022 not reported | T-14-022 |
| EC-LINT-123 | MOD-14 | silent: `date +\%Y` | CP023 not reported | T-14-023 |
| EC-LINT-124 | MOD-14 | silent: deadline 60 | CP024 not reported | T-14-024 |
| EC-LINT-126 | MOD-14 | silent: `0 3 * * *` | CP026 not reported | T-14-026 |
| EC-LINT-127 | MOD-14 | silent: `*/5 * * * *` | CP027 not reported | T-14-027 |
| EC-LINT-128 | MOD-14 | silent: `0 0 1,15 * 1`; cronie `0 9 */31,2-7 * 1` | CP028 not reported | T-14-042 |
| EC-MAC-001 | MOD-03 | `@daily` | cronie · `0 0 * * *`, flags DOM\ | DOW star, Fixed class |
| EC-MAC-002 | MOD-03 | every macro × runtime | `eq` to its expansion (exact) | T-03-041 |
| EC-MAC-003 | MOD-03 | `@hourly` | cronie · Wildcard DST class | T-03-042 |
| EC-MAC-004 | MOD-03 | `@Daily` | cronie · E022 hint `@daily` | T-03-043 |
| EC-MAC-005 | MOD-03 | `@reboot` | cronie · Trigger::Reboot; `next` → E201 | T-03-044 |
| EC-MAC-006 | MOD-03 | `@every 5m` | cronie · E020 hint k8s | T-03-045 |
| EC-ORX-015 | MOD-17 | INN-06: a ruling that excuses no mismatch | the comparator fails "dead ruling DIV-…" · spec (A-21) | T-17-024 |
| EC-ORX-016 | MOD-17 | INN-06: one mismatch excused by two rulings | fails "double excuse", naming both · spec (A-21) | T-17-025 |
| EC-ORX-017 | MOD-17 | INN-06: `links.ec` names an id that does not exist | fails "broken link" · spec (A-21) | T-17-026 |
| EC-ORX-018 | MOD-17 | INN-06: a `runtime-dependent` ruling without an RD policy row | fails · spec (A-21) | T-17-027 |
| EC-POSIX-001 | MOD-03 | `0 0 * * mon` | posix · E021 (no names) | T-03-050 |
| EC-POSIX-002 | MOD-03 | `*/5 * * * *` | posix · E021 (no steps) | T-03-051 |
| EC-POSIX-003 | MOD-03 | `0 0 * * 7` | posix · E021 (POSIX weekday is 0–6; `7` is an extension, MOD-00 §7.2) | T-03-052 |
| EC-POSIX-004 | MOD-03 | `@daily` | posix · E021 | T-03-053 |
| EC-POSIX-005 | MOD-03 | `0 0 1,15 * 1` | posix · Or (POSIX rule) | T-03-054 |
| EC-QS-002 | MOD-05 | quartz `0 0 9 ? * 1-5` | SUN–THU + **CP012** "in Vixie/Spring this means MON–FRI" | T-05-070 |
| EC-QS-005 | MOD-05 | quartz `0 0 9 ? * 6#3` | 3rd Friday + CP012 (Spring: 3rd Saturday) | T-05-071 |
| EC-QS-010 | MOD-05 | quartz `0 0 0 13 * FRI` | E025 + hint `--dialect spring` | T-05-072 |
| EC-SP-001 | MOD-05 | spring `0 0 0 31W * *` | skips months where the 31st is a Sunday · hand (R-03 SP-Q01) | T-05-080 |
| EC-SP-006 | MOD-05 | spring DOW `*/2` | MON, WED, FRI, SUN · hand (R-03 SP-Q06) | T-05-081 |
| EC-QZ-001 | MOD-05 | `0 99 * * * ?` | E010 (sentinel) | T-05-001 |
| EC-QZ-002 | MOD-05 | `0 0 0 98 * MON` | E010 | T-05-002 |
| EC-QZ-003 | MOD-05 | `0 99-5 * * * ?` | E010 | T-05-003 |
| EC-QZ-007 | MOD-05 | `0 0-59/120 * * * ?` | E042 | T-05-007 |
| EC-QZ-012 | MOD-05 | `0 0 0 ? * MONDAY` | E015 hint `MON` | T-05-012 |
| EC-QZ-013 | MOD-05 | `0 0 0 1 JANUARY ?` | E015 hint `JAN` | T-05-013 |
| EC-QZ-014 | MOD-05 | `0 0 0 ?,5 * MON` | E043 | T-05-014 |
| EC-QZ-015 | MOD-05 | `0 0 0 ? * L` | Saturdays + note | T-05-015 |
| EC-QZ-016 | MOD-05 | `0 0 0 ? * 6#3,2` | E028 | T-05-016 |
| EC-QZ-017 | MOD-05 | `0 0 0 ? * 2-6L` | E044 | T-05-017 |
| EC-QZ-018 | MOD-05 | `0 0 0 ? * 1-5#2` | E044 | T-05-018 |
| EC-QZ-019 | MOD-05 | `0 0 0 ? * 5L,MON` | E028 | T-05-019 |
| EC-QZ-020 | MOD-05 | `0 0 0 ? L MON` | E044 | T-05-020 |
| EC-QZ-021 | MOD-05 | `0 0 0 L-W * ?` | E030 hint `LW` | T-05-021 |
| EC-QZ-022 | MOD-05 | `0 0 0 1-5W * ?` | E044 | T-05-022 |
| EC-QZ-023 | MOD-05 | `0 0 0 5-0 * ?` | E010 | T-05-023 |
| EC-QZ-024 | MOD-05 | `0 0 0 1 1 ? 1969` | E032 | T-05-024 |
| EC-QZ-025 | MOD-05 | `0 0 0 1 1 ? *` | ok + W003 | T-05-025 |
| EC-QZ-026 | MOD-05 | `0 0 12 14W * ?` from 2026-06-14T13:00Z | Mon 2026-06-15 12:00 (documented) — DIV-QZ-16 vs Quartz ≥ 2.5 | T-05-026 |
| EC-QZ-028 | MOD-05 | `0 0 0 31W * ?` in April | no April firing (master meaning) + lint | T-05-028 |
| EC-QZ-029 | MOD-05 | `0 0 0 L-30 * ?` | never in Feb | T-05-029 |
| EC-QZ-031 | MOD-05 | `0 0 0 ? * 2#5` | only months with 5 Mondays | T-05-031 |
| EC-QZ-033 | MOD-05 | `0 0 0 1 */12 ?` | months {1} + note | T-05-033 |
| EC-QZ-034 | MOD-05 | `@daily` | E023 | T-05-034 |
| EC-QZ-035 | MOD-05 | `0 0 0 5C * ?` | E020 | T-05-035 |
| EC-QZ-041 | MOD-05 | `0 0 0 28-3 * ?` | DOM {28..31,1,2,3} | T-05-041 |
| EC-QZ-042 | MOD-05 | `0 0 0 1 7/6 ?` | months {7} + note | T-05-042 |
| EC-QZ-043 | MOD-05 | `0 * * * *` | E005 hint Vixie | T-05-043 |
| EC-QZ-044 | MOD-05 | `0 0 12 * * MON` | E025 | T-05-044 |
| EC-QZ-045 | MOD-05 | `0 0 12 ? * ?` | E026 | T-05-045 |
| EC-QZ-046 | MOD-05 | `0 0 12 ? * 0` | E027 | T-05-046 |
| EC-QZ-047 | MOD-05 | `0 0 0 1W * ?` from 2025-01-15 | 2025-02-03 | T-05-047 |
| EC-QZ-055 | MOD-05 | `0 0 22-2 ? * *` | hours {22,23,0,1,2} | T-05-055 |
| EC-QZ-056 | MOD-05 | `0 0 0 ? NOV-FEB MON` | months {11,12,1,2} | T-05-056 |
| EC-QZ-061 | MOD-05 | `0 */60 * * * ?` | E042 · spec (QZ-Q03, §18.1) | T-05-093 |
| EC-QZ-062 | MOD-05 | `0 0 0 ? * */7` | {SUN} + note "fires once a week" · spec (§18.1) | T-05-094 |
| EC-QZ-063 | MOD-05 | `0 0 0 ? * FRI-MON` | ISO {Fri, Sat, Sun, Mon} · hand (§18.3) | T-05-095 |
| EC-QZ-064 | MOD-05 | `0 0 0 1 1 ? 2027/3` | 58 years; last 2198 · hand | T-05-096 |
| EC-QZ-065 | MOD-05 | `0 0 12 14W * ?` June 2026 (the 14th is a Sunday) | Mon 15th · hand | T-05-097 |
| EC-QZ-066 | MOD-05 | `0 0 0 31W * ?` May 2026 (the 31st is a Sunday) | Fri 29th · hand | T-05-098 |
| EC-QZ-067 | MOD-05 | `0 15 10 L-5W * ? 2010`, Sep 2010 (the 25th is a Saturday) | Fri 24th · hand | T-05-099 |
| EC-QZ-068 | MOD-05 | `0 0 0 ? * 2#5` count per cycle | 1,671 months (MOD-07 EC) · hand | T-05-100 |
| EC-QZ-069 | MOD-05 | `0 0 0 ? * 6#3` vs spring `0 0 0 ? * 6#3` | Quartz: the 3rd Friday; Spring: the 3rd Saturday (`6` = SAT in Spring); CP012 note · spec (R-03 §5) | T-05-101 |
| EC-QZ-070 | MOD-05 | lower case `0 0 0 l * ?` | upper-cased first → `L` (Quartz) · spec (D-QZ-01) | T-05-102 |
| EC-QZ-071 | MOD-05 | `0 0 9 ? * MON-FRI/2` | E045, hint `2-6/2`; text: "Quartz ignores the step after a name: this would run every weekday" · foreign:quartz-2.5.2 | T-05-103 |
| EC-QZ-072 | MOD-05 | `0 0 9 ? * MON/2` | E045, hint `2/2` · foreign:quartz-2.5.2 | T-05-104 |
| EC-QZ-073 | MOD-05 | `0 0 9 1 JAN/3 ?` | E045, hint `1/3` · foreign:quartz-2.5.2 | T-05-105 |
| EC-QZ-074 | MOD-05 | `0 0 9 ? * 2-FRI` | E045, hint `2-6` (Quartz rejects it too) · foreign:quartz-2.5.2 | T-05-106 |
| EC-QZ-075 | MOD-05 | `0 0 9 ? * 2-6/2` | {Mon, Wed, Fri}; next three after the demo clock 2026-12-21, 2026-12-23, 2026-12-25 · foreign:quartz-2.5.2 | T-05-107 |
| EC-QZ-076 | MOD-05 | `0 0 9 ? * MON,WED-FRI` | {Mon, Wed, Thu, Fri} · foreign:quartz-2.5.2 | T-05-108 |
| EC-QZ-077 | MOD-05 | `0 0 9 1 1 ? 2190` | accepted; W003: "Quartz stops at its own start year + 100, so this would never run there" · foreign:quartz-2.5.2 | T-05-109 |
| EC-QZ-079 | MOD-05 | `count "0 0 9 15W,LW * ?"` over 2027 UTC | 24 by the documented rule, with W011; Quartz 2.5.2 is expected to lose 2027-05-31. P-014 measures it; if the jar gives 24, delete the second half of `weekday_forward_bug` · foreign:quartz-2.5.2 | T-05-111 |
| EC-TR-010 | MOD-12 | vixie NY cronie → gha UTC `0 9 * * *` | refused; best candidate is the offset at `from` (`0 14 * * *`), which differs at the next DST change: witness 2027-03-14T13:00Z (source fires 09:00 EDT, candidate doesn't) + hint `timezone:` | T-12-010 |
| EC-TR-011 | MOD-12 | same with `--to-tz America/New_York` | gha `0 9 * * *` + `timezone: America/New_York` proved (09:00 is never in a gap/fold) | T-12-011 |
| EC-TR-012 | MOD-12 | cronie NY → k8s NY `30 2 * * *` | refused (rows differ), witness 2027-03-14T07:00Z | T-12-012 |
| EC-TR-013 | MOD-12 | cronie NY → k8s NY `0 9 * * *` | proved equal (no DST effect at 09:00) | T-12-013 |
| EC-TR-014 | MOD-12 | spring→quartz `0 0 9 1-7 * MON` | `0 0 9 ? * 2#1` proved · spec (R-03 5.6) | T-12-014 |
| EC-TR-015 | MOD-12 | any → systemd before Tier C | E203 exit 8 | T-12-015 |
| EC-TR-027 | MOD-12 | quartz→vixie `0 0 9 ? * MON#1` | `0 9 */31,2-7 * 1` proved, with the step-size note · foreign:cronie-57c2913 | T-12-049 |
| EC-TR-028 | MOD-12 | quartz→k8s `0 0 9 ? * MON#1` | refused, `NoLine::Days`: runs on 2027-01-04; "day 4" adds 2027-02-04; "Monday" adds 2026-12-21 · hand (Lemma E) | T-12-050 |
| EC-TR-031 | MOD-12 | vixie Asia/Kolkata→gha UTC `0 3 * * 1-5` | `30 21 * * 0-4` proved (the weekday moves too) · hand | T-12-053 |
| EC-TR-032 | MOD-12 | vixie Asia/Kolkata→quartz UTC `0 3 1 * *` | `0 30 21 L * ?` proved; to k8s UTC: refused with `NoLine::Days` · hand | T-12-054 |
| EC-TR-033 | MOD-12 | vixie Asia/Kolkata→k8s UTC `0 3,9 * * 1-5` | refused, `NoLine::Times`: 2026-12-20T21:30Z and 2026-12-25T03:30Z run, 2026-12-20T03:30Z does not · hand | T-12-055 |
| EC-TR-037 | MOD-12 | quartz Asia/Kolkata→quartz UTC `0 0 9 L-3W * ?` | `0 30 3 L-3W * ?` proved · hand (same day after the shift) | T-12-059 |
| EC-TR-040 | MOD-12 | a refusal in JSON | `refusal.no_line.parts[]` has one entry per form; every `date` is confirmed by `oracle::fires_at` · property | T-12-062 |
| EC-TST-019 | MOD-18 | INN-05: a row without `evidence` | loading fails, naming the id · spec (NN-17) | T-18-140 |
| EC-TST-020 | MOD-18 | INN-05: a hand derivation with a transcript phrase ("the program prints") | the lint fails · spec (NN-17) | T-18-141 |
| EC-TST-021 | MOD-18 | INN-05: a `hand` row whose expected value the oracle contradicts | triangulation fails and prints both values · property | T-18-142 |
| EC-TST-022 | MOD-18 | INN-05: an area with 5 or more rows, all `hand` | the area floor fails · spec | T-18-143 |
| EC-VIX-001 | MOD-03 | `* * * * *` | cronie · ok; all bits; And (both star) | T-03-001 |
| EC-VIX-002 | MOD-03 | `*/15 9-17 * * 1-5` | cronie · min {0,15,30,45}; hrs 9..17; And; Mon–Fri | T-03-002 |
| EC-VIX-003 | MOD-03 | `0 0 1,15 * 5` | cronie · Or | T-03-003 |
| EC-VIX-004 | MOD-03 | `0 0 */2 * sun` | cronie · And; DOM odd days; DOW Sun | T-03-004 |
| EC-VIX-005 | MOD-03 | `0 0 1-31 * 1` | cronie · Or (no star flags) | T-03-005 |
| EC-VIX-006 | MOD-03 | `0 0 */1 * 1` | cronie · And | T-03-006 |
| EC-VIX-007 | MOD-03 | `0 0 5,* * 1` | cronie · Or | T-03-007 |
| EC-VIX-008 | MOD-03 | `0 0 *,5 * 1` | cronie · And | T-03-008 |
| EC-VIX-009 | MOD-03 | `0 0 * * 7` | cronie · DOW Sun | T-03-009 |
| EC-VIX-010 | MOD-03 | `0 0 0 * *` | cronie · E010 (DOM 0; code not man page) | T-03-010 |
| EC-VIX-011 | MOD-03 | `0 0 * 0 *` | cronie · E010 | T-03-011 |
| EC-VIX-012 | MOD-03 | `0 0 * * fri-sun` | cronie · Fri, Sat, Sun (wrap `x-0`→`x-7`) | T-03-012 |
| EC-VIX-013 | MOD-03 | `0 0 * * sat-mon` | cronie · E011 | T-03-013 |
| EC-VIX-014 | MOD-03 | `0 0 * * MON-FRI` | cronie · case-insensitive names | T-03-014 |
| EC-VIX-015 | MOD-03 | `0 0 * jan-mar *` | cronie · months 1..3 | T-03-015 |
| EC-VIX-016 | MOD-03 | `0 0 * january *` | cronie · E015 hint `JAN` | T-03-016 |
| EC-VIX-017 | MOD-03 | `0 0 * * mon/2` | cronie · E013 | T-03-017 |
| EC-VIX-018 | MOD-03 | `0 0 * * */mon` | cronie · E016 | T-03-018 |
| EC-VIX-019 | MOD-03 | `5/15 * * * *` | cronie · E013 hint `5-59/15` | T-03-019 |
| EC-VIX-020 | MOD-03 | `*/0 * * * *` | cronie · E012 | T-03-020 |
| EC-VIX-021 | MOD-03 | `1-234/5678 * * * *` | cronie · E010 (upper bound checked) | T-03-021 |
| EC-VIX-022 | MOD-03 | `0 */100 * * *` | cronie · hour {0} + CP014 note | T-03-022 |
| EC-VIX-023 | MOD-03 | `*x * * * *` | cronie · E006 | T-03-023 |
| EC-VIX-024 | MOD-03 | `*x * * * *` | debian · accepted as `*` + CP014 | T-03-024 |
| EC-VIX-025 | MOD-03 | `5:30 * * * *` | cronie · E006 hint `30 5 * * *` | T-03-025 |
| EC-VIX-026 | MOD-03 | `5:30 * * * *` | debian · accepted as `5` + CP014 | T-03-026 |
| EC-VIX-027 | MOD-03 | `10-5 * * * *` | debian · empty minute set (never fires) + CP014 + CP005 | T-03-027 |
| EC-VIX-028 | MOD-03 | `0 0 $ * *` | vixie4 · DOM_LAST (not DOM_STAR); `$` with a restricted DOW uses OR, and `$ * *` fires on the last day | T-03-028 |
| EC-VIX-029 | MOD-03 | `0 0 $ * *` | cronie · E024 | T-03-029 |
| EC-VIX-030 | MOD-03 | `0 */100 * * *` | vixie4 · all hours from 0 (step > stop fills) | T-03-030 |
| EC-VIX-031 | MOD-03 | `05 08 * * *` | cronie · leading zeros ok | T-03-031 |
| EC-VIX-032 | MOD-03 | `0 0 29 2 */7` | cronie · And; DOW {Sun}; Feb 29 | T-03-032 |
| EC-VIX-033 | MOD-03 | `0\t0\t*\t*\t*` | cronie · ok (TAB separator) | T-03-033 |
| EC-VIX-034 | MOD-03 | `0 0 * * * *` | cronie · E005 hint seconds/Quartz | T-03-034 |
| EC-VIX-035 | MOD-03 | `0 0 L * *` | cronie · E020 hint quartz | T-03-035 |
| EC-VIX-040 | MOD-03 | `0 9 * * fri-sun` | debian · empty DOW → never fires; CP014 + CP005 | T-03-067 |
| EC-VIX-041 | MOD-03 | `*/60 * * * *` | cronie · minute {0} + CP014 note | T-03-068 |
| EC-VIX-042 | MOD-03 | `*/60 * * * *` | vixie4 · all minutes (step > stop fills) | T-03-069 |
| EC-WASM-007 | MOD-19 | the same request through the CLI JSON and through wasm `decide` | identical JSON except `"chronotary"` build metadata | T-19-007 (`crates/chronotary-cli/tests/it/wasm_parity.rs`, A-43) |
| EC-WASM-014 | MOD-19 | the §18.2 request in CLI and wasm | identical bytes · spec | T-19-007 (literal) |
| EC-WHY-005 | MOD-13 | `--at 2027-11-07T01:30 --tz America/New_York` (no offset) | E112 + hint | T-13-014 |
| EC-WHY-006 | MOD-13 | Y2 | did not fire; previous 05:30Z; next 2027-11-08T06:30Z · iana | T-13-015 |
| EC-WHY-007 | MOD-13 | `why` with `--at` inside the fold, `Z` given, schedule `30 * * * *` cronie | **fired** (wildcard → both passes) · hand | T-13-016 |
| EC-WHY-008 | MOD-13 | `why` for a never-firing schedule `0 0 30 2 *` | every field explained, day ✗; prev/next None; note "never fires (exact)" · hand | T-13-017 |
| EC-DEC-029 | repo | fixture or test row | see test sources | fixture row |
| EC-DEC-030 | repo | fixture or test row | see test sources | fixture row |
| EC-DEC-031 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-004 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-005 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-006 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-008 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-009 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-010 | repo | fixture or test row | see test sources | fixture row |
| EC-QZ-011 | repo | fixture or test row | see test sources | fixture row |
| EC-CLI-011 | MOD-16 | invalid config file | E301 exit 64; `--no-config` ignores it · hand | T-16-011 |
| EC-CLI-014 | MOD-16 | embedded trap repository demo | beat 5 scans the temporary copy from any cwd · hand | T-16-014 |
| EC-CLI-045 | MOD-16 | 4,097-byte stdin and empty stdin | E002 exit 6 / E001 exit 2 · hand | T-16-122 |
| EC-CLI-046 | MOD-16 | stdin with one trailing line break | exactly one trailing `\n` or `\r\n` stripped · hand | T-16-122 |
| EC-CLI-047 | MOD-16 | terminal on stdin | refused with exit 64 and the pipe hint · hand | T-16-122 |
| EC-ORA-021 | MOD-11 | Quartz L/W audit rows | no W010; the L/W pairs are certified from the text oracle; audited 146097 days · spec | T-16-100; T-16-125/126 |
| EC-ORA-035 | MOD-11 | the Mon–Fri `equal` certificate | `verified: eq equal ...`, exit 0 · hand (5/7 of 146,097) | T-11-050 |
| EC-ORA-036 | MOD-11 | the same file with `claim` changed to `not_equal` and no witness | rejected (missing witness), exit 1 · spec | T-11-051 |
| EC-ORA-037 | MOD-11 | the same file with `counts.left_days` = 104354 | `rejected: counts.left_days is 104354, recomputed 104355`, exit 1 · hand | T-11-052 |
| EC-ORA-038 | MOD-11 | the `not_equal` certificate | verified, exit 0 · hand (2026-12-25 is a Friday) | T-11-053 |
| EC-ORA-039 | MOD-11 | that certificate with the witness moved to 2026-12-26T00:00:00Z (Saturday) | `rejected: witness: neither side fires ...`, exit 1 · hand | T-11-054 |
| EC-ORA-040 | MOD-11 | `tzdata` edited to `2025b` | `rejected: tzdata 2025b != 2026f`, exit 1 · spec | T-11-055 |
| EC-ORA-041 | MOD-11 | `eq A B --tz America/New_York --emit-cert c.json` | E207, exit 8, no file written · spec | T-11-056 |
| EC-ORA-042 | MOD-11 | a certificate with an extra key `"note"` | `error: not a chronotary/cert/v1 file`, exit 64 · spec | T-11-057 |
| EC-TST-016 | INN-04 | MOD-18 | INN-04: every field string of length 1..4 over the documented alphabet, each Tier-A dialect | no panic; refused with a code and a caret inside the field, or the same value set as the oracle text parser, with no oracle skip · property |
| EC-ORA-043 | MOD-11 | Quartz `L`, `L-n`, `LW`, `L-nW`, `nW` day-of-month specials in the text oracle | parsed as ODom and matches the hand dates · spec (R-03 2.3) | T-11-058 |
| EC-ORA-044 | MOD-11 | Quartz `L`, `dL`, `d#k` day-of-week specials | parsed as ODow; L alone is Saturday · spec (R-03 2.3) | T-11-059 |
| EC-ORA-045 | MOD-11 | Quartz `L-31`, `L-W`, `0W`, `6#6`, `6#3,2`, `1-5L` | still refused · spec (R-03 4.2) | T-11-060 |
| EC-TST-017 | INN-04 | MOD-18 | INN-04: every DOM × DOW × month atom combination | bit-equal to the oracle 146,097-day set · property |
| EC-TST-018 | INN-04 | MOD-18 | INN-04: census of equal day sets | `eq` says equal inside each class and not equal between neighbours · property |
| EC-XRT-001 | ST-3+ST-7 | MOD-06 | eq: eb-scheduler `cron(30 1 * * ? *)` vs systemd `*-*-* 01:30` both America/New_York | **not equal**; certified witness 2027-11-07T05:30Z (systemd fires, AWS doesn't) · spec | T-06-050 |
| EC-DEC-025 | ST-3+ST-7 | MOD-10 | eb-scheduler vs systemd NY `01:30` (EC-XRT-001) | not equal, witness 2027-11-07T05:30Z · spec | T-06-050 |
| EC-SD-001 | MOD-06 | `Mon..Fri 09:00` + `--tz Europe/Berlin` | weekdays 09:00; next 2026-12-21T08:00:00Z | T-06-030 |
| EC-SD-002 | MOD-06 | `daily` | `*-*-* 00:00:00` | T-06-031 |
| EC-SD-003 | MOD-06 | `*-*~1` | last day of every month 00:00 | T-06-032 |
| EC-SD-004 | MOD-06 | `*-*~29` | E055 | T-06-033 |
| EC-SD-005 | MOD-06 | `*-*-* */15:00` | E052 hint `0/15` | T-06-034 |
| EC-SD-006 | MOD-06 | `Fri..Mon` | E054 | T-06-035 |
| EC-SD-007 | MOD-06 | `26-01-01` | E039 (2-digit year) | T-06-036 |
| EC-SD-008 | MOD-06 | `*-*-* 00:00:00.5` | E039 | T-06-037 |
| EC-SD-009 | MOD-06 | `Mon 09:00 CET` | E101 | T-06-038 |
| EC-SD-010 | MOD-06 | `Mon 09:00 Asia/Tokyo` | zone Tokyo | T-06-039 |
| EC-SD-011 | MOD-06 | `Sat *-*-1..7 18:00` | first Saturday of each month (AND) | T-06-040 |
| EC-SD-012 | MOD-06 | `*-*-* 01:30` tz America/New_York on 2027-11-07 | one firing at 01:30 EDT = 05:30Z (first instance) | T-06-041 |
| EC-SD-013 | MOD-06 | `%H:00` | E056 | T-06-042 |
| EC-LSP-001 | MOD-22 | open a workflow with `30 2 * * *` and NY `timezone:` | CP001 diagnostic at the same range as SARIF | T-22-001 |
| EC-LSP-002 | MOD-22 | hover over the cron value | markdown with next 5 | T-22-002 |
| EC-LSP-003 | MOD-22 | 2 MiB document | one diagnostic "file too large" (SC002), no crash | T-22-003 |
| EC-LSP-004 | MOD-22 | emoji before the value | UTF-16 range correct | T-22-004 |
| EC-LSP-005 | MOD-22 | malformed JSON-RPC | server logs and continues | T-22-005 |
| EC-LSP-006 | MOD-22 | didClose | diagnostics `[]` published · spec (LSP 3.17) | T-22-006 |
| EC-LSP-007 | MOD-22 | the 201st document opened | not stored; one Information diagnostic "document limit reached" · spec | T-22-007 |
| EC-LSP-008 | MOD-22 | hover outside any cron value | `null` · spec | T-22-008 |
| EC-LSP-009 | MOD-22 | CP004 code action: `0 0 */2 * 1` in a CronJob manifest; and the same text in a crontab | manifest: action offered, edit `0 0 1-31/2 * 1`; crontab: diagnostic only, no action · hand (MOD-14 CP004 message) | T-22-009 |
| EC-LSP-010 | MOD-22 | an unknown request method | MethodNotFound error response, server continues · spec | T-22-010 |
| EC-CLI-013 | MOD-16 | `selftest` | exit 0, last line `selftest: OK` | T-16-013 |
| EC-CLI-018 | MOD-16 | `--now 2026-12-18T18:00:00Z` vs `CHRONOTARY_NOW=2026-12-18T18:00:00Z` | identical output · spec | T-16-017 |
| EC-CLI-023 | MOD-16 | `--timing` on `eq` | `elapsed:` on stderr only; stdout identical to a run without it · spec (NN-13) | T-16-108 |
| EC-CLI-039 | MOD-16 | `--output` into a read-only folder | E303 on stderr, exit 74 · spec (A-43) | T-16-124 |
| EC-CLI-048 | MOD-16 | `CHRONOTARY_NOW=yesterday chronotary next "* * * * *"`; and a `CHRONOTARY_NOW` that is not valid Unicode (Unix) | E110 naming `CHRONOTARY_NOW`, exit 5, both times (A-49) · spec (MOD-16 §10) | T-16-017 (extended) |
| EC-DEC-001 | MOD-10 | cronie NY `eq '0 * * * *' '0 0-23 * * *'` from 2026-12-18 | not equal; witness 2027-11-07T06:00Z (wildcard fires second pass, fixed doesn't); certified | T-10-001 |
| EC-DEC-002 | MOD-10 | NY with Shift policy (what-if) `eq '30 2,3 * * *' '30 3 * * *'` | not equal; witness first day after `from` at 02:30 local, e.g. 2026-12-19T07:30Z | T-10-002 |
| EC-DEC-005 | MOD-10 | `eq '15 * * * *' (UTC) '0 * * * *' (Asia/Kathmandu)` from 2026 | **equal**, exact | T-10-005 |
| EC-DEC-006 | MOD-10 | same `--since 1970-01-01` | not equal; witness 1970-01-01T00:15Z (Kathmandu was +05:30 until 1986) | T-10-006 |
| EC-DEC-009 | MOD-10 | vixie `0 0 */2 * 1` vs k8s same text | not equal; witness = first odd date ≥ from that is not a Monday (2026-12-19T00:00Z: Sat 19th, odd) | T-10-009 |
| EC-DEC-013 | MOD-10 | `rare '0 0 13 * 5'` vixie (OR!) | not rare (13th or Fridays) + CP028 | T-10-013 |
| EC-DEC-015 | MOD-10 | `rare '0 0 29 2 *'` | 97 per 400 y; `longest_gap_days` = 2,921 (firing-to-firing distance 2096-02-29 → 2104-02-29; MOD-07's zero-run length is 2,920 = this − 1) | T-10-015 |
| EC-DEC-016 | MOD-10 | `overlap '0 * * * *' UTC '0 * * * *' Asia/Kathmandu` | no overlap (+05:45 never aligns minute 0), exact | T-10-016 |
| EC-DEC-017 | MOD-10 | `subset '0 9 * * 1' '0 9 * * 1-5'` | subset | T-10-017 |
| EC-DEC-018 | MOD-10 | `subset '0 9 * * 1-5' '0 9 * * 1'` | not subset; witness next Tue 09:00 | T-10-018 |
| EC-DEC-019 | MOD-10 | quartz `0 0 0 1 1 ? 2027` vs vixie `0 0 1 1 *` | not equal; witness 2028-01-01T00:00Z | T-10-019 |
| EC-DEC-021 | MOD-10 | gha-tz NY `30 1 * * *` vs k8s NY `30 1 * * *` | runtime-dependent: the only difference could be on fold days, where the gha cell is uncited (01:30 is never in a gap); stdout `RUNTIME-DEPENDENT`, exit = 9 (UNDECIDED, A-46) | T-10-021 |
| EC-DEC-022 | MOD-10 | gha-tz NY `30 2 * * *` vs k8s NY `30 2 * * *` | not equal; witness 2027-03-14T07:00Z (gha advances 02:30 to 03:00 EDT = the transition instant; k8s skips); certified | T-10-022 |
| EC-DEC-027 | MOD-10 | `eq` Quartz `*/20 * * * * ?` vs vixie `* * * * *` | not equal; witness first `:20` second ≥ from | T-10-027 |
| EC-DEC-038 | MOD-10 | D4 counts per 400 y | vixie 10,640; k8s 84,728 · hand (`calendar` count) | T-10-034 |
| EC-DEC-049 | MOD-10 | `eq "30 1 * * *" "30 1 * * *" --dialect gha --tz America/New_York` | equal, exit 0 (identity rule), also with `--strict` · spec (A-43) | T-10-045 |
| EC-DOC-003 | MOD-21 | overclaim wording | claims test fails | T-18-202 |
| EC-DOC-009 | MOD-21 | the README contains the private email or a local path `C:\Users\` | the claims test fails · MOD-21 §9 | T-21-010 |
| EC-DOC-011 | MOD-21 | the README has no video link, or contains a literal `<video link>`, `<owner>` or `<user>` placeholder | a missing video link is allowed; any of the three literal placeholders fails the claims test (A-47, FN-9) · MOD-21 §18.1 | T-21-010 |
| EC-DST-011 | MOD-08 | same, `0,30 2 * * *` | AtTransition: one instant 07:00Z (dedup) | T-08-011 |
| EC-DST-012 | MOD-08 | Lord_Howe 2026-10-04 gap, `0 2 * * *` | Shift 2026-10-03T15:30Z | T-08-012 |
| EC-DST-015 | MOD-08 | Troll 2026-03-29 120-min gap, `30 2 * * *`, cronie.sys fixed | AtTransition 01:00Z (G = 120 ≤ 179) | T-08-015 |
| EC-DST-020 | MOD-08 | NY 2026-11-01 fold, `30 1 * * *` | First 05:30Z; Second 06:30Z; Both both; cronie fixed → 05:30Z | T-08-020 |
| EC-DST-021 | MOD-08 | same, `30 * * * *` cronie | wildcard → both 05:30Z and 06:30Z | T-08-021 |
| EC-DST-022 | MOD-08 | same, `30 0-23 * * *` cronie | fixed → 05:30Z only (**differs from EC-DST-021**) | T-08-022 |
| EC-DST-023 | MOD-08 | Lord_Howe 2026-04-05 30-min fold, `45 1 * * *` | First 14:45Z, Second 15:15Z | T-08-023 |
| EC-DST-025 | MOD-08 | Casablanca 2026-09-20 abolition fold, `30 1 * * *` | First 00:30Z, Second 01:30Z | T-08-025 |
| EC-DST-026 | MOD-08 | Vancouver 2026-11-01, `30 1 * * *` | one instant 08:30Z for every policy | T-08-026 |
| EC-DST-031 | MOD-08 | quartz NY 2026-11-01, `0 30 1 * * ?` | Second: **06:30Z** only (confirmed on Quartz 2.5.2, A-40) | T-08-031 |
| EC-DST-032 | MOD-08 | systemd NY 2027-11-07 01:30 | First 05:30Z | T-08-032 |
| EC-DST-033 | MOD-08 | eb-scheduler LA 2027-11-07 01:30 | Second 09:30Z | T-08-033 |
| EC-DST-042 | MOD-08 | X4: gha-tz gap → 07:00Z | 07:00Z · spec (CIT-GHA-05) | T-08-053 |
| EC-DST-044 | MOD-08 | X15: Casablanca fold, k8s Both | 00:30Z and 01:30Z · iana | T-08-055 |
| EC-DST-046 | MOD-08 | X10: Lord Howe 30-minute fold, k8s | 14:45Z and 15:15Z (Apr 4) · iana | T-08-057 |
| EC-DST-050 | MOD-08 | quartz NY `0 30 * * * ?` after 2027-11-07T04:00Z, 4 results | 04:30Z, 06:30Z, 07:30Z, 08:30Z (the first 01:30 is not run, wildcard included) · foreign:quartz-2.5.2 | T-08-061 |
| EC-DST-051 | MOD-08 | k8s Lord_Howe `0 9 * * *` after 2027-04-03T12:00Z | 2027-04-03T22:30:00Z + W011 (DIV-K8S-30) · iana | T-08-062 |
| EC-DST-052 | MOD-08 | k8s Chatham `45 2 * * *` after 2027-09-25T00:00Z | 2027-09-26T13:00:00Z (the 26th is skipped) + W011 · iana | T-08-063 |
| EC-DST-053 | MOD-08 | quartz Nuuk `0 0 * * * ?` count from 2027-03-28T01:00Z to 2027-03-29T01:00Z | 24 + W011 (DIV-QZ-30) · iana | T-08-064 |
| EC-DST-054 | MOD-08 | quartz Troll `0 0 * * * ?` after 2027-03-28T00:30Z | 2027-03-28T01:00:00Z + W011 (DIV-QZ-31) · iana | T-08-065 |
| EC-DST-055 | MOD-08 | k8s and quartz NY, London, Santiago, `0 9 * * *` across the 2027 changes | no W011 (ordinary one-hour changes on the hour) · spec (MOD-08.7) | T-08-066 |
| EC-DST-056 | MOD-08 | k8s Santiago `30 0 * * *` after 2026-09-05T12:00Z | 2026-09-07T03:30:00Z (midnight gap skipped), no W011 · foreign:robfig-v3.0.1 | T-08-067 |
| EC-DST-057 | MOD-08 | EC-DST-051 with `--strict` | E205, exit 8 · spec (MOD-08.7) | T-08-068 |
| EC-DST-058 | MOD-08 | cronie.sys NY `0 2,3 * * *` after 2027-03-13T12:00Z | 2027-03-14T07:00Z once in the list, W012 with 2 starts · foreign:cronie-57c2913 | T-08-071 |
| EC-DST-059 | MOD-08 | cronie.sys NY `30 2 * * *`, same day | 07:00Z, no W012 (one start) · foreign:cronie-57c2913 | T-08-072 |
| EC-DST-060 | MOD-08 | cronie.sys NY `0,30 2 * * *`, same day | 07:00Z, W012 with 2 starts · foreign:cronie-57c2913 | T-08-073 |
| EC-DST-061 | MOD-08 | cronie.sys NY `0 * * * *`, same day | 05, 06, 07, 08:00Z, no W012 (wildcard jobs are not caught up) · foreign:cronie-57c2913 | T-08-074 |
| EC-K8S-033 | MOD-04 | k8s | `0 0 29 2 *` `--now 2097-01-01T00:00:00Z` · next 2104-02-29T00:00Z + W005 (robfig gives up after 5 y; 2100 not leap) | T-04-052 |
| EC-K8S-037 | MOD-04 | k8s | `0 0 29 2 *` `--now 2099-01-01T00:00:00Z` · next 2104-02-29T00:00Z, **no** W005 · hand (§18.3) | T-04-067 |
| EC-K8S-038 | MOD-04 | k8s | `0 0 */2 * 1` day count · 84,728 per cycle · hand | T-04-068 |
| EC-LEX-005 | MOD-01 | `\0 * * * *` | refuse at col 1, echo `\u{0}` · E003/2 | T-01-005 |
| EC-LEX-007 | MOD-01 | `0 * * * *\x7f` | refuse at col 10 · E003/2 | T-01-007 |
| EC-LEX-008 | MOD-01 | `٥ * * * *` | refuse, names `U+0665 ARABIC-INDIC DIGIT FIVE` · E004/2 | T-01-008 |
| EC-LEX-009 | MOD-01 | `０ * * * *` | refuse, `U+FF10 FULLWIDTH DIGIT ZERO` · E004/2 | T-01-009 |
| EC-LEX-010 | MOD-01 | `0 * * * *` | refuse, `U+00A0 NO-BREAK SPACE` · E004/2 | T-01-010 |
| EC-LEX-011 | MOD-01 | `0 * * * *‮` | refuse, `U+202E RIGHT-TO-LEFT OVERRIDE` · E004/2 | T-01-011 |
| EC-LEX-012 | MOD-01 | `0​ * * * *` | refuse, zero-width space · E004/2 | T-01-012 |
| EC-LEX-013 | MOD-01 | `0 * * * *　` | refuse, ideographic space · E004/2 | T-01-013 |
| EC-LEX-014 | MOD-01 | `0\t*\t*\t*\t*` (vixie) | accepted (TAB is a separator in cronie: R-01 §2.3) · 0 | T-01-014 |
| EC-LEX-015 | MOD-01 | `0\t* * * *` (gha) | refuse: GitHub documents space-separated fields only, so TAB is a control char in this dialect (ruled DIV-GHA-TAB) · E003/2 | T-01-015 |
| EC-LEX-016 | MOD-01 | 11-digit number | refuse · E008/2 | T-01-016 |
| EC-LEX-017 | MOD-01 | 10-digit number `9999999999` | E010 (range), not E008 · E010/2 | T-01-017 |
| EC-LEX-018 | MOD-01 | 257 list items | refuse · E009/6 | T-01-018 |
| EC-LEX-019 | MOD-01 | 256 list items (valid values) | accepted · 0 | T-01-019 |
| EC-LEX-020 | MOD-01 | `3O * * * *` | E006 + hint `30` · E006/2 | T-01-020 |
| EC-LEX-021 | MOD-01 | `5:30 * * * *` | E006 + hint `30 5 * * *` · E006/2 | T-01-021 |
| EC-LEX-022 | MOD-01 | month `janaury` | E015 + hint `JAN` · E015/2 | T-01-022 |
| EC-LEX-023 | MOD-01 | month `ju` | E015, no hint (tie: `JUN` and `JUL` are both at distance 1; corrected 10 Dec: `ja` has the unique best `JAN`) · E015/2 | T-01-023 |
| EC-LEX-024 | MOD-01 | `0 0 ? * MON` in vixie | E020 + hint `--dialect quartz` · E020/2 | T-01-024 |
| EC-LEX-025 | MOD-01 | `H H * * *` | E040 · E040/2 | T-01-025 |
| EC-LEX-026 | MOD-01 | 200-char garbage word for a name | E015, no hint (length bound) · E015/2 | T-01-026 |
| EC-LEX-027 | MOD-01 | mixed: NUL at byte 3 and non-ASCII at byte 1 | first by position wins → E004 at col 2 · E004/2 | T-01-027 |
| EC-LEX-028 | MOD-01 | CRLF at end `0 * * * *\r\n` (CLI arg) | E003 at `\r`; scanner strips line endings before (MOD-15) · E003/2 | T-01-028 |
| EC-LEX-029 | MOD-01 | `1 2 3 4 ５` (U+FF15) | E004 `U+FF15 FULLWIDTH DIGIT FIVE` at col 9 · E004/2 · hand | T-01-066 |
| EC-LEX-030 | MOD-01 | `0 0 * * mon−fri` (U+2212) | E004 `U+2212 MINUS SIGN` · E004/2 · hand | T-01-067 |
| EC-LEX-031 | MOD-01 | `l5 * * * *` (letter l in the minute field) | E006 + hint `15` · E006/2 · hand (§18.3) | T-01-068 |
| EC-LEX-032 | MOD-01 | `17:05 * * * *` | E006 + hint `5 17 * * *` · E006/2 · hand | T-01-069 |
| EC-LEX-033 | MOD-01 | month `ju` | E015, no hint · E015/2 · hand (tie) | T-01-070 |
| EC-LEX-034 | MOD-01 | DOW `thrusday` (vixie) | E015 + hint `THU` · E015/2 · hand | T-01-071 |
| EC-OCC-001 | MOD-09 | `* * * * *` UTC, after 2026-12-18T18:00:30Z | 18:01:00Z (strictly after; truncation) | T-09-001 |
| EC-OCC-002 | MOD-09 | `0 0 29 2 *` UTC after 2026-12-18 | 2028-02-29T00:00Z | T-09-002 |
| EC-OCC-003 | MOD-09 | `0 0 29 2 *` UTC after 2096-03-01 | 2104-02-29 (2100 skipped) | T-09-003 |
| EC-OCC-004 | MOD-09 | `0 0 31 2 *` | None(EmptySet) → exit 3 | T-09-004 |
| EC-OCC-005 | MOD-09 | Quartz `* * * * * ? 2010` after 2026 | None(SpanExhausted) | T-09-005 |
| EC-OCC-006 | MOD-09 | Quartz `0 30 2 ? 3 1#2` NY row quartz, after 2026-12-18 | None(HorizonProof) | T-09-006 |
| EC-OCC-007 | MOD-09 | same in UTC | 2027-03-14T02:30:00Z | T-09-007 |
| EC-OCC-008 | MOD-09 | cronie `30 * * * *` NY after 2026-11-01T04:00Z, 4 results | 04:30, 05:30, 06:30, 07:30 Z | T-09-008 |
| EC-OCC-009 | MOD-09 | cronie `30 0-23 * * *` same | 04:30, 05:30, 07:30, 08:30 Z | T-09-009 |
| EC-OCC-010 | MOD-09 | cronie `30 2 * * *` NY after 2026-03-08T00:00Z | 07:00Z (AtTransition) with note | T-09-010 |
| EC-OCC-011 | MOD-09 | k8s `30 2 * * *` NY same | 2026-03-09T06:30Z (skip) | T-09-011 |
| EC-OCC-012 | MOD-09 | cronie `0,30 2 * * *` NY 2026-03-08 | one firing 07:00Z (dedup), next 2026-03-09T06:00Z | T-09-012 |
| EC-OCC-015 | MOD-09 | `prev` of EC-OCC-002 result | 2024-02-29T00:00Z | T-09-015 |
| EC-OCC-016 | MOD-09 | `count '0 * * * *' --from 2027-01-01 --to 2028-01-01` UTC | 8,760 | T-09-016 |
| EC-OCC-017 | MOD-09 | same in America/New_York cronie (wildcard) | 8,760 (gap hour lost, fold hour doubled) | T-09-017 |
| EC-OCC-018 | MOD-09 | `count '0 0-23 * * *'` 2027 UTC-year window, NY, rows cronie.sys and k8s | **cronie.sys 8,759 start times (8,760 starts, W012); k8s 8,760** (derivation below; A-40, A-41) | T-09-018 |
| EC-OCC-020 | MOD-09 | `@every 90m` k8s, anchor 2026-12-18T18:00Z, after 2026-12-18T19:00Z | 19:30Z | T-09-020 |
| EC-OCC-023 | MOD-09 | Quartz `0 0 0 ? * 6#3` after 2026-12-01 | 2026-12-18T00:00Z (EC-QZ-053) | T-09-023 |
| EC-OCC-025 | MOD-09 | Lord_Howe cronie.sys `0,30 2 * * *` 2026-10-04 (30-min gap) | 02:00 → AtTransition 15:30Z; 02:30 exists = 15:30Z → one instant (dedup) | T-09-025 |
| EC-OCC-026 | MOD-09 | Quartz seconds `*/20 * * * * ?` after 10:00:00.500Z | 10:00:20Z | T-09-026 |
| EC-OCC-027 | MOD-09 | N10 list | Dec 21–25 09:00Z · hand | T-09-034 |
| EC-OCC-028 | MOD-09 | N11 count | 35,040 · hand | T-09-035 |
| EC-OCC-030 | MOD-09 | `next` at the edge of the TimeSet: `59 23 31 12 *` after 2026-12-31T23:59:00Z | 2027-12-31T23:59:00Z · hand | T-09-037 |
| EC-OCC-031 | MOD-09 | `prev('0 0 1 1 *', before = 1970-01-01T00:00:00Z)` | None: the domain starts in 1970 (NN-03) → exit 3 with the reason "before the supported range" · spec | T-09-038 |
| EC-OCC-033 | MOD-09 | `next` with a fractional `after` (18:00:00.999Z) on `* * * * * ?` Quartz seconds | 18:00:01Z · spec (R-03 QZ-Q28) | T-09-039 |
| EC-OCC-034 | MOD-09 | `iter(from)` is inclusive: `iter('0 18 * * *', 2026-12-18T18:00:00Z).next()` | 2026-12-18T18:00:00Z · spec (MOD-00 §6) | T-09-040 |
| EC-OCC-036 | MOD-09 | Fixed `+05:45` `0 0 * * *` after the demo clock | 2026-12-18T18:15:00Z (local midnight Dec 19) · hand | T-09-042 |
| EC-ORA-031 | MOD-11 | `parse_text(Cronie, '0 0 */2 * 1').combine` | `And` with DOM = odd days · spec (R-01 cronie entry.c) | T-11-046 |
| EC-ORA-032 | MOD-11 | `parse_text(K8s, '0 0 */2 * 1').combine` | `Or` · spec (R-02 robfig parser.go getRange) | T-11-047 |
| EC-ORA-033 | MOD-11 | `parse_text(Quartz, '0 0 9 ? * 1')` DOW | Sunday (ISO 7) · spec (R-03) | T-11-048 |
| EC-ORX-001 | MOD-17 | `0 0 */2 * 1`: robfig vs cronsim | differ, ruled DIV-DOMDOW-01; Chronotary k8s = robfig, cronie = cronsim | T-17-001 |
| EC-QZ-048 | MOD-05 | `0 0 0 31W * ?` from 2026-05-01 | 2026-05-29 | T-05-048 |
| EC-QZ-049 | MOD-05 | `0 0 0 LW * ?` from 2027-02-01 | 2027-02-26 | T-05-049 |
| EC-QZ-050 | MOD-05 | `0 15 10 L-2 * ? 2010` from 2010-02-01 | 2010-02-26T10:15 | T-05-050 |
| EC-QZ-051 | MOD-05 | `0 15 10 L-5W * ? 2010` from 2010-09-01 | 2010-09-24T10:15 | T-05-051 |
| EC-QZ-052 | MOD-05 | `0 15 10 2W,16 * ? 2010` from 2010-09-30 | 2010-10-01T10:15 | T-05-052 |
| EC-QZ-053 | MOD-05 | `0 0 0 ? * 6#3` from 2026-12-01 | 2026-12-18 | T-05-053 |
| EC-QZ-054 | MOD-05 | `0 0 0 ? * 6L` from 2026-12-01 | 2026-12-25 | T-05-054 |
| EC-QZ-058 | MOD-05 | `59 59 23 L * ?` from 2025-11-18 | 2025-11-30T23:59:59 | T-05-058 |
| EC-QZ-059 | MOD-05 | `0 0 0 29 2 ? *` from 2026-03-01 | 2028-02-29 | T-05-059 |
| EC-QZ-060 | MOD-05 | `* * * * * ? 2010` from 2026-01-01 | none; `never` exact(finite-span) → exit 3 | T-05-060 |
| EC-QZ-078 | MOD-05 | `count '0 0 9,17 15W * ?'` 2026-01-01 to 2030-01-01 UTC | 96, with W011 (real Quartz: 89; it loses the 17:00 run in the seven months where the 15th is a Sunday) · foreign:quartz-2.5.2 (DIV-QZ-32) | T-05-110 |
| EC-RARE-001 | MOD-13 | `rare '0 0 29 2 *'` | 97 per 400 years; next 2028-02-29; longest gap 2,921 days | T-13-020 |
| EC-RARE-002 | MOD-13 | quartz `0 0 0 29 2 ? *` `--now 2097-01-01T00:00:00Z` | next 2104-02-29; note "robfig/Kubernetes would give up (next run > 5 years away)" is **not** printed for quartz; the Quartz note (W003, MAX_YEAR = load year + 100) is printed | T-13-021 |
| EC-TR-001 | MOD-12 | vixie→k8s `0 9 * * 1-5` | `0 9 * * 1-5`, proved | T-12-001 |
| EC-TR-002 | MOD-12 | vixie→k8s `0 0 */2 * 1` (cronie AND: odd-dated Mondays) | **refused**: robfig ANDs only when a day field has the star bit, so no k8s text restricts both sides with AND; witness 2026-12-19T00:00Z (odd Saturday: candidate fires, source doesn't) | T-12-002 |
| EC-TR-003 | MOD-12 | k8s→vixie `0 0 */2 * 1` (OR in robfig) | vixie `0 0 1-31/2 * 1` (no leading `*` → OR) proved | T-12-003 |
| EC-TR-004 | MOD-12 | vixie→quartz `0 9 * * 1-5` | `0 0 9 ? * 2-6` | T-12-004 |
| EC-TR-005 | MOD-12 | vixie→quartz `0 0 1,15 * 5` (OR) | refused; witness first Friday not 1st/15th ≥ from | T-12-005 |
| EC-TR-006 | MOD-12 | quartz→vixie `0 0 9 ? * 6#3` | refused: no line exists (third Friday: needs day 1 or Sunday for AND, Lemma F) | T-12-006 |
| EC-TR-007 | MOD-12 | quartz→vixie `30 0 9 * * ?` | refused (seconds ≠ 0); witness **2026-12-19T09:00:00Z** (the lossy rewrite fires, the source fires 30 s later; same as §18 X7) | T-12-007 |
| EC-TR-008 | MOD-12 | quartz→gha `0 0 22-2 ? * MON-FRI` | `0 0-2,22-23 * * 1-5` proved (the hour wrap stays on the same date in both dialects) | T-12-008 |
| EC-TR-009 | MOD-12 | vixie→gha `@daily` | `0 0 * * *` | T-12-009 |
| EC-TR-016 | MOD-12 | k8s→vixie `*-5 * * * *` (quirk) | `* * * * *` proved | T-12-016 |
| EC-TR-017 | MOD-12 | vixie `* * * * 7` → k8s | `* * * * 0` proved | T-12-017 |
| EC-TR-018 | MOD-12 | X2 witness | 2026-12-25T00:00:00Z · hand | T-12-018 |
| EC-TR-019 | MOD-12 | X7 witness | 2026-12-19T09:00:00Z (rewrite side) · hand | T-12-019 |
| EC-TR-020 | MOD-12 | vixie→quartz `0 9 * * *` | `0 0 9 * * ?` (DOW `?`, DOM `*`) · hand (MOD-02 §18.4 last row) | T-12-020 |
| EC-TR-021 | MOD-12 | gha→k8s `0 0 * * 0` | `0 0 * * 0` proved · hand | T-12-021 |
| EC-TR-022 | MOD-12 | vixie→gha `0 0 * * 7` | `0 0 * * 0` (gha DOW 0–6) · spec (R-02 G7) | T-12-022 |
| EC-TR-023 | MOD-12 | quartz→vixie `0 0 0 L * ?` | refused (`L`); witness from the lossy rewrite `0 0 28-31 * *`: **2026-12-28T00:00:00Z** (the rewrite fires, the source fires only on the 31st) · hand | T-12-023 |
| EC-TR-025 | MOD-12 | vixie→quartz `0 0 1-31 * 1` (OR with a full side) | `0 0 0 * * ?` proved · hand (Lemma E) | T-12-047 |
| EC-TR-026 | MOD-12 | vixie→quartz `0 0 30 2 1` (30 February never comes) | `0 0 0 ? 2 2` proved · hand (Lemma E) | T-12-048 |
| EC-TR-029 | MOD-12 | quartz→k8s `0 0 0 L 1,3,5,7,8,10,12 ?` | `0 0 31 1,3,5,7,8,10,12 *` proved · hand | T-12-051 |
| EC-TR-030 | MOD-12 | quartz→vixie `0 0 9 ? * SUN#2` | `0 9 8-14 * */7` proved · foreign:cronie-57c2913 | T-12-052 |
| EC-TR-036 | MOD-12 | quartz→k8s `0 0 9 ? 1 MON#1` (one month) | refused, union part: runs on 2027-01-04; "day 4" adds 2028-01-04; "Monday" adds 2027-01-11. Every date is in January · hand (MOD-12.2) | T-12-058 |
| EC-TR-038 | MOD-12 | vixie→quartz `0 0 1,15 * 5` | refused; counterexample 2026-12-25T00:00:00Z; weekday part: runs on 2027-02-01, "Monday" adds 2026-12-21, "MON#1" adds 2027-01-04; day part: runs on 2026-12-25, hit by 6 day atoms: `25`, `L-6`, `25W`, `L-6W` add 2027-01-25; `26W`, `L-5W` add 2027-01-26 · hand (MOD-12.2) | T-12-060 |
| EC-TR-039 | MOD-12 | quartz→vixie `0 0 9 ? * FRI#3` | refused; union part: runs on 2027-01-15, "day 15" adds 2027-02-15, "Friday" adds 2026-12-25; AND part: "with day 1" adds 2027-01-01, "with Sunday" adds 2026-12-20 · hand (Lemma F) | T-12-061 |
| EC-TST-001 | MOD-18 | an EC id is documented but has no fixture | meta-test fails, naming the id | T-18-002 (negative test using a temp catalogue) |
| EC-TST-002 | MOD-18 | a fixture id is not documented | fails | T-18-003 |
| EC-TST-003 | MOD-18 | a README claim has no test | fails | T-18-201 |
| EC-TST-004 | MOD-18 | the README makes an absolute-promise claim | fails | T-18-202 |
| EC-TST-005 | MOD-18 | output differs under `TZ=Asia/Kolkata` | fails | T-18-301 |
| EC-TST-006 | MOD-18 | a support-matrix cell is blank | fails | T-18-011 |
| EC-TST-007 | MOD-18 | a fixture row without `derivation` | the driver fails loading, naming the id · spec | T-18-004 |
| EC-TST-008 | MOD-18 | a derivation containing "pasted" | fails · spec (NN-08) | T-18-005 |
| EC-TST-009 | MOD-18 | `EC-DST-0123` (4 digits) in a doc | not counted as an id · hand (§18.2 scanner) | T-18-006 |
| EC-TST-010 | MOD-18 | determinism command 9 under `TZ=Asia/Kolkata` | identical bytes · spec | T-18-302 |
| EC-TST-011 | MOD-18 | README line with the rejected absolute promise | T-18-202 fails · spec | T-18-203 |
| EC-TST-012 | MOD-18 | an unknown key in a fixture row (`expct`) | loading fails (deny_unknown_fields) · spec | T-18-007 |
| EC-TST-015 | MOD-18 | a row in `judges.toml` without `derivation` | loads; the same row in any other file fails to load · spec (A-41) | T-18-146 |
| EC-TZ-001 | MOD-08 | `--tz Asia/Kolkatta` | E100 + "did you mean `Asia/Kolkata`?" | T-08-001 |
| EC-TZ-002 | MOD-08 | `--tz EST5EDT,M3.2.0,M11.1.0` | E101 | T-08-002 |
| EC-TZ-003 | MOD-08 | `--tz 'Eastern Standard Time'` | E101 + hint `America/New_York` | T-08-003 |
| EC-TZ-004 | MOD-08 | `--tz US/Eastern` | ok + W004 canonical `America/New_York` | T-08-004 |
| EC-TZ-005 | MOD-08 | `--tz +05:30`, `UTC-03:00`, `Z` | Fixed / Fixed / Utc | T-08-005 |
| EC-TZ-008 | MOD-08 | `--tz GMT` | Utc + W004 (link) · spec (tzdata `backward`) | T-08-043 |
| EC-TZ-009 | MOD-08 | `--tz +26:00` | E101 "offset out of range" · hand | T-08-044 |
| EC-TZ-010 | MOD-08 | `--tz america/new_york` | E100 "did you mean `America/New_York`?" · hand | T-08-045 |
| EC-TZ-011 | MOD-08 | zone string of 65 bytes | E101 · hand (§9 limit) | T-08-046 |
| EC-TZ-012 | MOD-08 | `--tz Local` | E101 "name the zone" · hand | T-08-047 |
| EC-TZ-014 | MOD-08 | `--tz UTC`, `--tz Etc/UTC`, `--tz Z` | no W004 · spec (ZONE-LINKS rule 2) | T-08-070 |
| EC-VIX-037 | MOD-03 | `0 0 1,15 * 5` | cronie · Or; 29,097 days per cycle · hand (§18.3) | T-03-064 |
| EC-VIX-038 | MOD-03 | `0 0 */2 * sun` | cronie · And; 10,644 days per cycle · hand | T-03-065 |
| EC-VIX-039 | MOD-03 | `0 0 29 2 */7` next after the demo clock | cronie · 2032-02-29T00:00:00Z · hand | T-03-066 |
| EC-VIX-043 | MOD-03 | `1//2 * * * *` | cronie · E014 · hand (state S4) | T-03-070 |
| EC-VIX-044 | MOD-03 | `0 0 * * Mon` | cronie · ok (case-insensitive name) · spec | T-03-071 |
| EC-VIX-045 | MOD-03 | `0 0 * * mond` | cronie · E015 hint `mon` · hand (state S0) | T-03-072 |
| EC-VIX-046 | MOD-03 | `00000000001 * * * *` (11 digits) | cronie · E008 · hand | T-03-073 |
| EC-VIX-047 | MOD-03 | `0 0 * * 8-sun` | cronie · E010 (after the `x-0` wrap the start is above the top of the field; real cronie refuses it) · foreign:cronie-57c2913 | T-03-074 |
| EC-WHY-001 | MOD-13 | k8s NY `30 2 * * *` at 2027-03-14T07:30Z | as §3.3 example | T-13-010 |
| EC-WHY-002 | MOD-13 | cronie NY `30 1 * * *` at 2027-11-07T06:30Z | fold; fixed job → first only → did not fire; cites CR-cron 613-616 | T-13-011 |
| EC-WHY-003 | MOD-13 | vixie `0 0 1,15 * 5` at a Friday 2027-01-08 00:00Z | dom ✗, dow ✓, combine OR → fired | T-13-012 |

| EC-REL-024 | OD-11 | `chronotary completions tcsh` | unknown shell lists bash, zsh, fish, powershell on stderr; stdout empty | T-16-210 |
| EC-REL-025 | OD-11 | `chronotary completions bash \| head -1` | first line printed with no error text; status 0 | T-16-200 |
| EC-REL-026 | OD-11 | two builds at different commits, same version | man output has only MAN_DATE and no 12-hex commit | T-16-212 |
| EC-REL-027 | OD-11 | `chronotary man nosuch` | unknown subcommand lists every valid name on stderr; status 64 | T-16-213 |
| EC-REL-028 | OD-11 | a new subcommand is added without running `xtask dist` | dist --check diff names dist/completions/* and a missing dist/man/chronotary-<new>.1 | T-20-036 |
| EC-REL-029 | OD-11 | SHA256SUMS lacks the macOS assets | formula has only on_linux and prints note: macOS assets absent | T-20-031 |
| EC-REL-030 | OD-11 | SHA256SUMS lacks the Windows zip | xtask fails with no Windows asset in SHA256SUMS: cannot write the Scoop manifest | T-20-032 |
| EC-REL-031 | OD-11 | formula for v0.9.0 (old archive layout) | archive layout 1 omits man1.install and completion install lines | T-20-033 |
| EC-REL-032 | OD-11 | binstall URL template expanded for every release target | expansion equals each release asset name | T-20-034 |
| EC-REL-033 | OD-11 | cargo binstall against a missing release | disabled-strategies is quick-install, compile | T-20-034 |
| EC-REL-034 | OD-11 | committed dist/sums copy differs from the live release | dist-install compares the committed sums copy with the live tag asset | T-20-039 |
| EC-REL-035 | OD-11 | `$PWD` has files named eq and otherfile and bash completes `chronotary e` | dist-shells creates files named eq and otherfile and never offers otherfile | T-20-037 |
| EC-REL-036 | OD-11 | `chronotary completions powershell --format json` | completions --format json prints the fixed message on stderr and leaves stdout empty | T-16-211 |
| EC-REL-037 | OD-11 | `chronotary man eq` | man eq title is chronotary-eq in TH and NAME | T-16-212 |
| EC-REL-038 | OD-11 | writer returns BrokenPipe on the first write | writer returning BrokenPipe returns Ok without panic | T-16-200 |
| EC-REL-039 | OD-09 | a PR adds `chrono = "0.4"` to `chronotary-scan` | `cargo deny check bans` fails naming `chrono` and `chronotary-scan -> chrono`; `xtask check-deps` fails too | T-20-045 |
| EC-REL-040 | OD-09 | `deny.toml` ignores one advisory | `--print-audit-ignores` prints `--ignore <id>` for every deny.toml ignore; both readers receive the same list | T-20-046 |
| EC-REL-041 | OD-09 | a dependency's licence becomes `GPL-3.0-only` | `cargo deny check licenses` fails naming the crate and the licence; the allow list holds only licences present in the graph | T-20-046 |
| EC-REL-042 | OD-09 | cargo-deny reports RUSTSEC-X and cargo-audit does not | `xtask supply-chain` fails with `advisory sets differ: deny={RUSTSEC-X} audit={}` | T-20-043 |
| EC-REL-043 | OD-09 | a git dependency `foo = { git = "https://github.com/x/foo" }` | `cargo deny check sources` fails because `unknown-git = "deny"` | T-20-045 |
| EC-REL-044 | OD-09 | a workspace path dependency has no version and is `publish = false` | passes because `allow-wildcard-paths = true`; flipping the crate to `publish = true` is meant to fail | T-20-045 |
| EC-REL-045 | OD-09 | the same tag's SBOM is generated twice | `serialNumber` and timestamp differ; `sbom-check` passes both because it compares component sets | T-20-041 |
| EC-REL-046 | OD-09 | `repro-b` is built with `CARGO_PROFILE_RELEASE_OPT_LEVEL=2` | `repro-compare` fails printing both hashes and the commit/toolchain hint | T-20-042 |
| EC-REL-047 | OD-09 | `unsafe` appears only in comments, strings or `unsafe_code` | the lexical census and geiger both report 0 for our crates | T-20-044 |
| EC-REL-048 | OD-09 | cargo-geiger fails to build or run | `xtask supply-chain` falls back to the lexical census and writes `"tool":"lexical-census"` | T-20-048 |
| EC-REL-049 | OD-09 | the SBOM lists a dev-dependency (`proptest`) | `sbom-check` fails naming `proptest` as "in SBOM, not in the build graph of the shipped binary" | T-20-041 |
| EC-REL-050 | OD-09 | `docs/supply-chain.json` is older than `Cargo.lock` | `xtask supply-chain --verify` fails with `stale: deps.normal 41 != 42` | T-20-049 |
| EC-REL-051 | OD-09 | the runner image changes between `repro-a` and `repro-b` | `repro-compare` reports both image versions when the hashes differ | T-20-050 |
| EC-REL-052 | OD-09 | cargo-audit reports RUSTSEC-Y for a crate only `aarch64-linux-android` would build | dropped from the audit side with `note: RUSTSEC-Y affects <crate>, which no shipped target builds`; sets equal | T-20-043 |
| EC-REL-053 | OD-09 | `deny.toml` ignores RUSTSEC-Z but cargo-audit runs without the mirrored `--ignore` | sets differ (`deny={} audit={RUSTSEC-Z}`); `--print-audit-ignores` exists to prevent exactly this | T-20-043 |
| EC-ORX-030 | OD-03 | every committed differential-fuzz corpus input | replays as `Agree` or `Skip`, never `Mismatch` · spec (OD-03.T1) | T-18-205 |
| EC-ORX-031 | OD-03 | arbitrary byte strings passed to `decode` | `None` or a valid `DiffInput`; no panic · property (OD-03.T2) | T-18-206 |
| EC-ORX-032 | OD-03 | `check_next_with` and a `next` that adds 60 s | `Mismatch` on E5 and E10 · hand (OD-03.T3) | T-18-207 |

## Planned, not shipped (not counted)

| ID | Tier | Source | Case | Expected |
|---|---|---|---|---|


## Deferred fixture wiring (P0, not counted in this tree)

These ids are documented in the plan but not yet wired as fixture rows or integration doc links in this tree; they are classified with an enforced reason in `tests/deferred_classification.toml` and are not counted.

| ID | Area | Planned test |
|---|---|---|
| EC-CAL-001 | CAL | T-07-001 |
| EC-CAL-002 | CAL | T-07-002 |
| EC-CAL-003 | CAL | T-07-003 |
| EC-CAL-004 | CAL | T-07-004 |
| EC-CAL-005 | CAL | T-07-005 |
| EC-CAL-006 | CAL | T-07-006 |
| EC-CAL-007 | CAL | T-07-007 |
| EC-CAL-008 | CAL | T-07-008 |
| EC-CAL-009 | CAL | T-07-009 |
| EC-CAL-010 | CAL | T-07-010 |
| EC-CAL-011 | CAL | T-07-011 |
| EC-CAL-012 | CAL | T-07-012 |
| EC-CAL-013 | CAL | T-07-013 |
| EC-CAL-014 | CAL | T-07-014 |
| EC-CAL-017 | CAL | T-07-017 |
| EC-CAL-018 | CAL | T-07-018 |
| EC-CAL-019 | CAL | T-07-019 |
| EC-CAL-020 | CAL | T-07-020 |
| EC-CAL-021 | CAL | T-07-021 |
| EC-CAL-022 | CAL | T-07-022 |
| EC-CAL-023 | CAL | T-07-023 |
| EC-CAL-024 | CAL | T-07-024 |
| EC-CAL-025 | CAL | T-07-025 |
| EC-CAL-026 | CAL | T-07-026 |
| EC-CAL-027 | CAL | T-07-027 |
| EC-CAL-028 | CAL | T-07-028 |
| EC-CAL-029 | CAL | T-07-029 |
| EC-CAL-030 | CAL | T-07-033 |
| EC-CAL-031 | CAL | T-07-034 |
| EC-CAL-032 | CAL | T-07-035 |
| EC-CAL-033 | CAL | T-07-036 |
| EC-CAL-034 | CAL | T-07-037 |
| EC-CLI-002 | CLI | T-16-002 |
| EC-CLI-003 | CLI | T-16-003 |
| EC-CLI-004 | CLI | T-16-004 |
| EC-CLI-005 | CLI | T-16-005 |
| EC-CLI-006 | CLI | T-16-006 |
| EC-CLI-007 | CLI | T-16-007 |
| EC-CLI-017 | CLI | T-16-020..099 |
| EC-CLI-019 | CLI | T-16-018 |
| EC-CLI-020 | CLI | T-16-019 |
| EC-CLI-024 | CLI | T-16-109 |
| EC-CLI-030 | CLI | T-16-115 |
| EC-CLI-031 | CLI | T-16-116 |
| EC-CLI-032 | CLI | T-16-117 |
| EC-CLI-033 | CLI | T-16-118 |
| EC-CLI-035 | CLI | T-16-120 |
| EC-CLI-036 | CLI | T-16-121 |
| EC-CLI-038 | CLI | T-16-123 |
| EC-DEC-003 | DEC | T-08-040 |
| EC-DEC-023 | DEC | T-10-023 |
| EC-DEC-024 | DEC | T-10-024 |
| EC-DEC-026 | DEC | T-10-026 |
| EC-DEC-028 | DEC | T-10-028 |
| EC-DEC-039 | DEC | T-10-035 |
| EC-DEC-040 | DEC | T-10-036 |
| EC-DEC-041 | DEC | T-10-037 |
| EC-DEC-044 | DEC | T-10-040 |
| EC-DEC-045 | DEC | T-10-041 |
| EC-DEC-046 | DEC | T-10-042 |
| EC-DEC-047 | DEC | T-10-043 |
| EC-DEC-050 | DEC | T-10-046 |
| EC-DOC-001 | DOC | T-21-001 |
| EC-DOC-002 | DOC | T-21-002 |
| EC-DOC-004 | DOC | T-21-004 |
| EC-DOC-008 | DOC | T-21-009 |
| EC-DOC-010 | DOC | T-20-003 |
| EC-DOC-012 | DOC | T-21-012 |
| EC-DOC-013 | DOC | T-21-011 |
| EC-DST-010 | DST | T-08-010 |
| EC-DST-014 | DST | T-08-014 |
| EC-DST-017 | DST | T-08-017 |
| EC-DST-030 | DST | T-08-030 |
| EC-DST-034 | DST | T-08-034 |
| EC-DST-040 | DST | T-08-048 |
| EC-DST-041 | DST | T-08-049 |
| EC-DST-043 | DST | T-08-054 |
| EC-DST-045 | DST | T-08-056 |
| EC-DST-047 | DST | T-08-058 |
| EC-DST-048 | DST | T-08-059 |
| EC-EXP-001 | EXP | T-13-001 |
| EC-EXP-002 | EXP | T-13-002 |
| EC-EXP-003 | EXP | T-13-003 |
| EC-EXP-004 | EXP | T-13-004 |
| EC-EXP-005 | EXP | T-13-005 |
| EC-EXP-006 | EXP | T-13-006 |
| EC-EXP-007 | EXP | T-13-007 |
| EC-EXP-008 | EXP | T-13-022 |
| EC-EXP-009 | EXP | T-13-023 |
| EC-EXP-010 | EXP | T-13-024 |
| EC-EXP-011 | EXP | T-13-025 |
| EC-EXP-012 | EXP | T-13-026 (ST-3 branch) |
| EC-EXP-013 | EXP | T-13-045 |
| EC-INC-001 | INC | incidents.rs |
| EC-INC-002 | INC | incidents.rs |
| EC-INC-003 | INC | incidents.rs |
| EC-INC-004 | INC | incidents.rs |
| EC-INC-005 | INC | incidents.rs |
| EC-INC-006 | INC | incidents.rs |
| EC-INC-007 | INC | incidents.rs |
| EC-INC-008 | INC | incidents.rs |
| EC-INC-009 | INC | incidents.rs |
| EC-INC-010 | INC | incidents.rs |
| EC-INC-011 | INC | incidents.rs |
| EC-INC-012 | INC | incidents.rs |
| EC-INC-013 | INC | incidents.rs |
| EC-INC-014 | INC | incidents.rs |
| EC-INC-015 | INC | incidents.rs |
| EC-INC-016 | INC | incidents.rs |
| EC-INC-017 | INC | incidents.rs |
| EC-INC-018 | INC | (none: motivation) |
| EC-INC-019 | INC | incidents.rs |
| EC-INC-020 | INC | incidents.rs |
| EC-INC-021 | INC | incidents.rs |
| EC-IR-001 | IR | T-02-001 |
| EC-IR-002 | IR | T-02-002 |
| EC-IR-003 | IR | T-02-003 |
| EC-IR-004 | IR | T-02-004 |
| EC-IR-005 | IR | T-02-005 |
| EC-IR-007 | IR | T-02-007 |
| EC-IR-008 | IR | T-02-008 |
| EC-IR-009 | IR | T-02-009 |
| EC-IR-010 | IR | T-02-010 |
| EC-IR-011 | IR | T-02-011 |
| EC-IR-012 | IR | T-02-012 |
| EC-IR-013 | IR | T-02-013 |
| EC-IR-014 | IR | T-02-014 |
| EC-IR-015 | IR | T-02-015 |
| EC-IR-016 | IR | T-02-016 |
| EC-IR-017 | IR | T-02-017 |
| EC-IR-018 | IR | T-02-018 |
| EC-IR-019 | IR | T-02-034 |
| EC-IR-020 | IR | T-02-035 |
| EC-IR-021 | IR | T-02-036 |
| EC-IR-022 | IR | T-02-037 |
| EC-IR-023 | IR | T-02-038 |
| EC-IR-024 | IR | T-02-039 |
| EC-IR-025 | IR | T-02-040 |
| EC-IR-026 | IR | T-02-041 |
| EC-IR-027 | IR | T-02-042 |
| EC-IR-028 | IR | T-02-043 |
| EC-LEX-036 | LEX | T-01-073 |
| EC-LINT-025 | LINT | T-14-025 |
| EC-LINT-125 | LINT | T-14-025 |
| EC-OCC-013 | OCC | T-09-013 |
| EC-OCC-014 | OCC | T-09-014 |
| EC-OCC-019 | OCC | T-09-019 |
| EC-OCC-021 | OCC | T-09-021 |
| EC-OCC-022 | OCC | T-09-022 |
| EC-OCC-024 | OCC | T-09-024 |
| EC-OCC-029 | OCC | T-09-036 |
| EC-OCC-032 | OCC | T-09-033 |
| EC-OCC-035 | OCC | T-09-041 |
| EC-ORA-001 | ORA | T-11-001 |
| EC-ORA-002 | ORA | T-11-002 |
| EC-ORA-003 | ORA | T-11-003 |
| EC-ORA-004 | ORA | T-11-004 |
| EC-ORA-005 | ORA | T-11-005 |
| EC-ORA-006 | ORA | T-11-006 |
| EC-ORA-007 | ORA | T-11-007 |
| EC-ORA-008 | ORA | T-11-008 |
| EC-ORA-009 | ORA | T-11-009 |
| EC-ORA-010 | ORA | T-11-010 |
| EC-ORA-011 | ORA | T-11-011 |
| EC-ORA-012 | ORA | T-11-012 |
| EC-ORA-013 | ORA | T-11-013 |
| EC-ORA-014 | ORA | T-11-014 |
| EC-ORA-027 | ORA | T-11-042 |
| EC-ORA-028 | ORA | T-11-043 |
| EC-ORA-029 | ORA | T-11-044 |
| EC-ORA-030 | ORA | T-11-045 |
| EC-ORA-034 | ORA | T-11-049 |
| EC-ORX-002 | ORX | T-17-002 |
| EC-ORX-003 | ORX | T-17-003 |
| EC-ORX-004 | ORX | T-17-004 |
| EC-ORX-005 | ORX | T-17-005 |
| EC-ORX-006 | ORX | T-17-006 |
| EC-ORX-007 | ORX | T-17-007 |
| EC-ORX-008 | ORX | T-17-008 |
| EC-ORX-009 | ORX | T-17-009 |
| EC-ORX-010 | ORX | T-17-010 |
| EC-ORX-011 | ORX | T-17-011 |
| EC-ORX-012 | ORX | T-17-012 |
| EC-ORX-013 | ORX | T-17-013 |
| EC-ORX-014 | ORX | T-17-014 |
| EC-ORX-020 | ORX | T-17-028 |
| EC-ORX-021 | ORX | T-17-029 |
| EC-ORX-022 | ORX | T-17-030 |
| EC-ORX-023 | ORX | T-17-031 |
| EC-ORX-024 | ORX | T-17-032 |
| EC-ORX-025 | ORX | T-17-033 |
| EC-ORX-026 | ORX | T-17-034 |
| EC-ORX-027 | ORX | T-17-014 (literal) |
| EC-ORX-028 | ORX | T-17-035 |
| EC-ORX-029 | ORX | T-17-036 |
| EC-REL-001 | REL | T-20-001 (unit with a fake log) |
| EC-REL-002 | REL | T-20-002 |
| EC-REL-003 | REL | T-20-003 |
| EC-REL-004 | REL | T-20-004 (shell test in CI) |
| EC-REL-005 | REL | T-20-005 |
| EC-REL-006 | REL | T-20-006 |
| EC-REL-007 | REL | manual check on a clean VM, if available; otherwise cite the Rust reference |
| EC-REL-008 | REL | T-20-008 |
| EC-REL-009 | REL | T-20-014 |
| EC-REL-010 | REL | T-20-014 |
| EC-REL-011 | REL | T-20-015 |
| EC-REL-012 | REL | T-20-020 |
| EC-REL-013 | REL | manual P-046 |
| EC-REL-014 | REL | T-20-015 |
| EC-REL-015 | REL | T-20-016 |
| EC-REL-016 | REL | T-20-011 |
| EC-REL-017 | REL | T-20-001 |
| EC-REL-018 | REL | T-20-022 |
| EC-REL-019 | REL | T-20-023 (CI shell test; passes `version` explicitly) |
| EC-REL-020 | REL | T-20-024 |
| EC-REL-021 | REL | T-20-025 |
| EC-REL-022 | REL | T-20-026 |
| EC-REL-023 | REL | T-20-027 |
| EC-SCAN-001 | SCAN | T-15-001 |
| EC-SCAN-002 | SCAN | T-15-002 |
| EC-SCAN-003 | SCAN | T-15-003 |
| EC-SCAN-004 | SCAN | T-15-004 |
| EC-SCAN-005 | SCAN | T-15-005 |
| EC-SCAN-006 | SCAN | T-15-006 |
| EC-SCAN-007 | SCAN | T-15-007 |
| EC-SCAN-008 | SCAN | T-15-008 |
| EC-SCAN-009 | SCAN | T-15-009 |
| EC-SCAN-010 | SCAN | T-15-010 |
| EC-SCAN-011 | SCAN | T-15-011 |
| EC-SCAN-012 | SCAN | T-15-012 |
| EC-SCAN-013 | SCAN | T-15-013 |
| EC-SCAN-014 | SCAN | T-15-014 |
| EC-SCAN-015 | SCAN | T-15-015 |
| EC-SCAN-016 | SCAN | T-15-016 |
| EC-SCAN-017 | SCAN | T-15-017 |
| EC-SCAN-018 | SCAN | T-15-018 |
| EC-SCAN-019 | SCAN | T-15-019 |
| EC-SCAN-020 | SCAN | T-15-020 |
| EC-SCAN-021 | SCAN | T-15-021 |
| EC-SCAN-022 | SCAN | T-15-022 |
| EC-SCAN-023 | SCAN | T-15-023 |
| EC-SCAN-024 | SCAN | T-15-024 |
| EC-SCAN-025 | SCAN | T-15-025 |
| EC-SCAN-026 | SCAN | T-15-026 |
| EC-SCAN-027 | SCAN | T-15-020 (literal) |
| EC-SCAN-028 | SCAN | T-15-034 |
| EC-SCAN-029 | SCAN | T-15-035 |
| EC-SCAN-030 | SCAN | T-15-036 |
| EC-SCAN-031 | SCAN | T-15-037 |
| EC-SCAN-032 | SCAN | T-15-038 |
| EC-SCAN-033 | SCAN | T-15-039 |
| EC-SCAN-034 | SCAN | T-15-040 |
| EC-SCAN-035 | SCAN | T-15-041 |
| EC-SCAN-036 | SCAN | parsed as `0 0 * * *`; no E003; note "position approximate" · spec (YAML 1.2 §8.1; A-40) |
| EC-SCAN-037 | SCAN | T-15-043 |
| EC-SCAN-038 | SCAN | T-15-044 |
| EC-SCAN-039 | SCAN | T-15-045 |
| EC-SCAN-040 | SCAN | T-15-046 |
| EC-SCAN-041 | SCAN | T-15-047 |
| EC-SCAN-042 | SCAN | T-15-048 |
| EC-SCAN-043 | SCAN | T-15-049 |
| EC-SCAN-044 | SCAN | T-15-050 |
| EC-SCAN-045 | SCAN | T-15-051 |
| EC-SCAN-046 | SCAN | T-15-052 |
| EC-SCAN-047 | SCAN | T-15-053 |
| EC-SCAN-048 | SCAN | T-15-022 (extended; the test function exists on every OS so test counts match (§11), its body is `#[cfg(unix)]`, elsewhere it prints `skipped: non-UTF-8 file names need Unix`) |
| EC-TR-024 | TR | T-12-024 |
| EC-TR-034 | TR | T-12-056 |
| EC-TR-035 | TR | T-12-057 |
| EC-TST-014 | TST | T-18-145 |
| EC-TZ-006 | TZ | T-08-006 |
| EC-TZ-007 | TZ | T-08-007 |
| EC-TZ-013 | TZ | T-08-069 |
| EC-VIX-036 | VIX | T-03-036 |
| EC-WASM-001 | WASM | T-19-001 (xtask unit) |
| EC-WASM-002 | WASM | T-19-002 |
| EC-WASM-003 | WASM | T-19-003 (native test of `run`) |
| EC-WASM-004 | WASM | T-19-004 |
| EC-WASM-006 | WASM | T-19-006 (native test plus a manual check) |
| EC-WASM-008 | WASM | T-19-008 (CI) |
| EC-WASM-009 | WASM | T-19-009 (web-check asserts the guard string) + deploy-smoke |
| EC-WASM-010 | WASM | manual M-19-3 |
| EC-WASM-011 | WASM | deploy-smoke (T-20-015) |
| EC-WASM-012 | WASM | manual M-19-4 |
| EC-WASM-013 | WASM | manual M-19-5 |
| EC-WASM-015 | WASM | T-19-010 |
| EC-WASM-016 | WASM | manual M-19-1 |
| EC-WASM-017 | WASM | manual M-19-2 |
| EC-WASM-018 | WASM | T-19-011 |
| EC-WASM-019 | WASM | T-19-012 |
| EC-WASM-020 | WASM | T-19-013 |
| EC-WASM-021 | WASM | T-19-009 (extended: web-check also asserts the guard string `internal error (E901); reload the page` in `app.js`) + manual M-19-7 |
| EC-WHY-004 | WHY | T-13-013 |
