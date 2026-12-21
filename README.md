# Chronotary · Code Olympics Winter 2026 · Discipline: PRECISION

A notary for cron: every answer about when a schedule fires comes with a proof or a certified counterexample.

**Video (2:37):** <https://youtu.be/-d8o9S0wMS8>

[![The playground answering "first Monday": the exact cron line, and the proof that Kubernetes has none](docs/assets/playground.png)](https://pal-123456789.github.io/chronotary/)

**Live:** <!--V:test_count-->1602<!--/V--> tests · <!--V:ec_count-->702<!--/V--> named edge cases · <!--V:oracle_count-->6<!--/V--> foreign oracles · mutation not recorded · <!--V:dep_unsafe-->0<!--/V--> unsafe · [playground](https://pal-123456789.github.io/chronotary/) · [verify](https://pal-123456789.github.io/chronotary/verify.html) · [book](https://pal-123456789.github.io/chronotary/book/) · [releases](https://github.com/pal-123456789/chronotary/releases) · [![liveness](https://github.com/pal-123456789/chronotary/actions/workflows/liveness.yml/badge.svg?branch=main)](https://github.com/pal-123456789/chronotary/actions/workflows/liveness.yml)

## Run the tests
```text
cargo test --workspace --locked                    # the whole suite, one command. Needs Rust >= 1.98 (rustup update stable); the first run downloads crates, later runs are offline
cargo run --locked -p chronotary-cli -- selftest   # the judge set + a differential against the independent oracle, inside the binary
cargo run --locked -p chronotary-cli -- demo       # the guided tour, fixed clock 2026-12-18T18:00:00Z
```
Debug builds run 10 % of the differential lines and 1 in 16 small-scope strings; `cargo test --workspace --release --locked` runs every line (C-31, C-33, C-40).
To type `chronotary` as in the rest of this page: `cargo install --path crates/chronotary-cli --locked`, or use a release binary.
[No Rust here? Codespaces, Docker or a binary](#no-rust-here)

## You wrote 'first Monday'. Cron disagrees. [C-45]
`0 9 1-7 * 1` runs on 124 days in 2027, not 12: cron runs it when the day of month OR the weekday matches (`chronotary lint`, CP028).
<!--run exit=0 contains="*/31,2-7"-->
```text
$ chronotary translate "0 0 9 ? * MON#1" --from quartz --to vixie --now 2026-12-18T18:00:00Z
vixie:  0 9 */31,2-7 * 1
proof: equal - exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
note:  cronie reads */31 as day 1 and logs "Step size 31 higher than possible maximum of 30"
```
<!--run exit=1 contains="2026-12-21"-->
```text
$ chronotary translate "0 0 9 ? * MON#1" --from quartz --to k8s --now 2026-12-18T18:00:00Z
cannot translate: no single Kubernetes cron line can say this
counterexample: 2026-12-21T09:00:00Z (Monday 21st): the rewrite fires, the source does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
no single Kubernetes cron line can say this
  it runs on Mon 2027-01-04, so a line must contain "day 4" or "Monday"
  "day 4" would also run on Thu 2027-02-04
  "Monday" would also run on Mon 2026-12-21
every date above was re-checked by chronotary-oracle
```

## Point it at a repo
<!--run exit=1 trimmed contains="CP009"-->
```text
$ chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z
.github/workflows/backup.yml:4:14  warning  CP021  01:30 on 2027-11-07 is in a fold; gha does not document what happens (row gha-tz): runtime-dependent.
.github/workflows/poll.yml:4:14  error  CP007  runs 3 minutes apart at 2026-12-18T18:03:00Z -> 2026-12-18T18:06:00Z; GitHub's minimum interval is 5 minutes.
.github/workflows/yearly.yml:4:14  error  CP005  never fires: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z).
deploy/k8s/cleanup-cronjob.yaml:6:14  warning  CP009  CronJob has no spec.timeZone: it runs in kube-controller-manager's local time zone.
...
20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f
```

## One more [C-02]
<!--run exit=1 evidence=exact contains="2027-11-07 01:00 EST"-->
```text
$ chronotary eq "0 * * * *" "0 0-23 * * *" --tz America/New_York --runtime cronie --now 2026-12-18T18:00:00Z
NOT EQUAL
evidence: exact (period proof; tzdata 2026f; from 2026-12-18T18:00Z)
witness:  2027-11-07 01:00 EST (2027-11-07T06:00:00Z)  left fires, right does not
          certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
```
cronie runs a job with a `*` hour on both passes of the repeated hour; with `0-23` it is a fixed job, which runs once in that hour. (`eq` compares start times; in March cronie also starts the fixed job twice, 10 s apart: see Limits, W012.)

## Four cron lines that surprise people
| You write | You expect | What happens |
|---|---|---|
| `0 9 1-7 * 1` | the first Monday of the month | cron and Kubernetes run it on days 1 to 7 **and** on every Monday: 124 days in 2027, not 12. `chronotary translate` finds the cron line that really means it, and proves that Kubernetes has none [C-45] |
| `MON-FRI/2` | Monday, Wednesday, Friday | Kubernetes: yes. Quartz 2.5.2 ignores the `/2` and runs all five days [C-44] |
| `0 2,3 * * *` in New York, 14 March 2027 | two runs, an hour apart | cron starts it twice within seconds at 3:00. Kubernetes runs it once |
| `0 9 * * *` in a GitHub workflow, meant as 09:00 New York | 09:00 in New York | GitHub runs it at 09:00 UTC: 04:00 EST in winter and 05:00 EDT from 14 Mar 2027 [C-46] |

The fourth row is a certified refusal rather than a UTC rewrite:

<!--run exit=1 contains="2027-03-14"-->
```text
$ chronotary translate "0 9 * * *" --from vixie --tz America/New_York --to gha --now 2026-12-18T18:00:00Z
cannot translate: same text, different runtime behaviour
counterexample: 2027-03-14T13:00:00Z (Sunday 14th): the source fires, the rewrite does not (certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f))
hint: GitHub Actions runs cron in UTC; set `timezone:` in the workflow or pass `--to-tz`.
```

## What it answers
| Question | Command | Answer and evidence |
|---|---|---|
| eq | `chronotary eq "0 9 * * 1-5" "0 9 * * MON-FRI" --now 2026-12-18T18:00:00Z` | `EQUAL`, exact (period proof) [C-01] |
| overlap | `chronotary overlap "0 9 * * *" "0 10 * * *" --now 2026-12-18T18:00:00Z` | `never overlap`, exact (period proof) |
| subset | `chronotary subset "0 9 * * 1-5" "0 9 * * *" --now 2026-12-18T18:00:00Z` | `SUBSET`, exact (period proof) |
| never | `chronotary never "0 0 30 2 *" --now 2026-12-18T18:00:00Z` | `NEVER FIRES`, exact (period proof), exit 3 |
| rare | `chronotary rare "0 0 29 2 *" --now 2026-12-18T18:00:00Z` | 97 runs per 400 years; next 2028-02-29, exact [C-06] |
| next/list/count | `chronotary next "0 9 * * 1" --now 2026-12-18T18:00:00Z`; `count "0 9 * * *" --from 2026-12-18T18:00:00Z --to 2026-12-19T18:00:00Z` | exact occurrences; `list` takes the same window [C-06] |
| why | `chronotary why "30 2 * * *" --tz America/New_York --at 2027-03-14T07:30:00Z` | the runtime's cited DST rule [C-18] |
| replay | `chronotary replay "30 1 * * *" --tz America/New_York --runtimes cronie,k8s,gha-tz,quartz --around 2027-11-07 --now 2026-12-18T18:00:00Z` | one schedule through a DST fold under four runtimes, each column citing its policy row; first divergence 2027-11-07T05:30:00Z [C-37] |
| diff | `chronotary diff --left-dialect quartz "0 0 9 ? * 1-5" "0 9 * * 1-5" --now 2026-12-18T18:00:00Z` | `left_only: 0 9 * * 0`, `right_only: 0 9 * * 5`, first difference 2026-12-20T09:00:00Z [C-38] |
| pin | `chronotary pin "0 9 * * 1-5" --tz America/New_York --runtime cronie --at 2027-01-04T14:00:00Z --id EC-JDG-001` | one TOML `[[case]]` row for `fixtures/edge/judges.toml`, printed only when core `why` and the oracle `fires_at` agree; a disagreement is E900, exit 7, no row [C-32] |
| translate | `chronotary translate "0 0 9 ? * MON#1" --from quartz --to vixie --now 2026-12-18T18:00:00Z` | proved equal or refused with a certified witness [C-09] |
| lint | `chronotary lint "0 9 1-7 * 1" --now 2026-12-18T18:00:00Z` | CP028, exit 1; 28 shipped rules (P0 + P1 + CP014/CP015 + CP019) [C-19] |
| scan | `chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z` | CP/SC findings, exit 1 on findings |
| since | `chronotary eq "0 12 * * *" "15 6 * * *" --left-tz Asia/Kathmandu --since 1970-01-01T00:00:00Z --now 2026-12-18T18:00:00Z` | `NOT EQUAL`, witness 1970-01-01T06:15:00Z [C-47] |

Kathmandu moved from +05:30 to +05:45 at 1986-01-01 00:00 local = 1985-12-31T18:30:00Z, so before 1986 its noon was 06:30Z:

<!--run exit=1 contains="1970-01-01T06:15"-->
```text
$ chronotary eq "0 12 * * *" "15 6 * * *" --left-tz Asia/Kathmandu --since 1970-01-01T00:00:00Z --now 2026-12-18T18:00:00Z
NOT EQUAL
evidence: exact (period proof; tzdata 2026f; from 1970-01-01T00:00Z)
witness:  1970-01-01 11:45 +0530 (1970-01-01T06:15:00Z)  right fires, left does not
          certified by chronotary-oracle (tz-rs 0.7.3, tzdata 2026f)
```

Exit codes: 0 equal / yes / no finding; 1 not equal / finding / refused translation; 3 never fires; 9 UNDECIDED (runtime-dependent; `--strict` turns it into exit 8); 2, 4, 5, 6, 64, 66, 74 input, usage and output errors; 7 internal or certification failure. Full table and precedence in [docs/CLI.md](docs/CLI.md).

## Why you can trust it
The foreign engines come first: <!--V:oracle_count-->6<!--/V--> foreign implementations
(<!--V:oracle_names-->cronsim 2.9, croniter 7.0.0, robfig/cron v3.0.1, Quartz 2.5.2, cron-parser 5.10.7, croner 11.0.1<!--/V-->) over <!--V:oracle_lines-->71060<!--/V--> committed
answers (agree <!--V:oracle_agree-->20689<!--/V-->, unruled mismatch <!--V:agree_unruled-->0<!--/V-->,
<!--V:div_count-->19<!--/V--> earned rulings) [C-40]. Their committed answers are compared in `cargo test`; each disagreement is ruled in [docs/DIVERGENCES.md](docs/DIVERGENCES.md) with a citation [C-33].

<!--V:oracle_table-->| Oracle | Answers | Agree | Ruled | Unruled | Not computable |
|---|---:|---:|---:|---:|---:|
| cronsim 2.9 | 13312 | 12034 | 1276 | 0 | 2 |
| croniter 7.0.0 | 26624 | 2231 | 1699 | 0 | 22694 |
| robfig/cron v3.0.1 | 2000 | 2000 | 0 | 0 | 0 |
| Quartz 2.5.2 | 2500 | 2271 | 31 | 0 | 198 |
| cron-parser 5.10.7 | 13312 | 1026 | 939 | 0 | 11347 |
| croner 11.0.1 | 13312 | 1127 | 838 | 0 | 11347 |
| **total** | 71060 | 20689 | 4783 | 0 | 45588 |
<!--/V-->

Then the independent oracle crate: it shares no code and no time-zone library with the core [C-08], and re-checks every counterexample before it is printed [C-02]. [docs/SOUNDNESS.md](docs/SOUNDNESS.md) says what it does and does not re-check. The DST table comes from IANA via `zic`, the edge-case catalogue is <!--V:ec_count-->702<!--/V--> named cases with <!--V:ec_fixture_rows-->561<!--/V--> data rows [C-24] and evidence profile <!--V:evidence_profile-->hand=216, oracle=0, foreign=8, iana=2, spec=334, property=1<!--/V--> [C-32]. Mutation testing is scoped to the calendar, decider, occurrence, `tz/resolve.rs` and the dialect parsers, with formula `caught / (caught + missed + timeout)`; the workflow is nightly/manual and no mutation score is claimed until a run completes ([docs/TESTING.md](docs/TESTING.md)).

## Hostile input
The four classes of the brief, three examples each (input, code, exit):

| Class | Input | Code | Exit |
|---|---|---|---|
| Empty | `parse ""` | E001 | 2 |
| Empty | `parse "   "` | E001 | 2 |
| Empty | `parse "* * * *"` | E005 | 2 |
| Malformed | `parse "60 * * * *"` | E010 | 2 |
| Malformed | `parse "* * 0 * *"` | E010 | 2 |
| Malformed | `parse "* * 32 * *"` | E010 | 2 |
| Huge | `parse` with 10 KB of stars | E002 | 6 |
| Huge | `parse` with a 300-item list | E009 | 6 |
| Huge | `next --count 10000000` | E120 | 6 |
| Ambiguous | `parse "CRON_TZ= * * * * *" --dialect k8s` | none | 0 |
| Ambiguous | `eq "@every 1h" "@every 1h" --dialect k8s` | E202 | 8 |
| Ambiguous | `lint "*/1 * * * *" --dialect gha` | CP007 | 1 |

`chronotary selftest --hostile` runs all 90 rows and prints `hostile: OK (90 rows)` [C-04]. The full set is in `fixtures/edge/hostile.toml`; every row asserts its exact exit/code and printable ASCII output.

## Fuzzing [C-53]
Coverage-guided fuzzing compares the engine's parse, next-run and equivalence answers with the independent oracle; all <!--V:fuzz_corpus_files-->13<!--/V--> kept inputs replay in `cargo test`.
The `fuzz/` workspace has three libFuzzer targets (`diff_parse`, `diff_next`, `diff_eq`) driven by `.github/workflows/fuzz.yml`; every kept input is committed under `fixtures/fuzz-corpus/` and replayed by `cargo test -p chronotary-engine --test it fuzz_replay` without nightly Rust. The triage table and the exact CI bound are in [docs/TESTING.md](docs/TESTING.md). No fuzz run is claimed in this tree; the workflow is the surface that produces one. Open findings from the last fuzz runs (21 December), not fixed in this tree: (1) `diff_parse`: under the Debian runtime the engine maps to the oracle's shared Vixie/Debian grammar, which applies vixie4's rule that a step larger than its range fills the range (R-01 Q03); Debian keeps only the start, as the engine does. For such a field (`1-3/3`) the oracle cross-check can refuse to certify (exit 7) instead of answering; no wrong answer is printed. (2) `diff_next`: one input exceeded the 10-second per-input limit in the differential checker.

## Dialects and runtimes
- **Shipped:** vixie/cronie and the Debian and vixie4 runtime switches (`--runtime debian|vixie4`; Debian junk/reversed-range quirks, vixie4 `$` and step fill, CP014/CP015 [C-11]), strict POSIX, GHA (`timezone:` hook, fall-back runtime-dependent [C-13]), Kubernetes/robfig (day-field OR, `TZ=` lookup), Quartz 2.5.2 (strict parser, W/L/#), Spring (six fields, DOM AND DOW, DOW 0-7, `L`/`W`/`#`, macros), the systemd `OnCalendar=` subset (normal form, AND day rule, gap skip, first fold instance, row `systemd`, CP019, `.timer` scanning) and AWS EventBridge (`cron()`, `rate()`, `at()`, `eventbridge-rule`/`eventbridge-scheduler`, the `eb-scheduler` row; the AWS weekday numbering trap is detected [C-15]).
- **Refused:** none of the six dialects; an unshipped translation target (AWS) returns E203. Unsupported constructs get a named code [C-25].
- The full matrix is in [docs/SUPPORT_MATRIX.md](docs/SUPPORT_MATRIX.md).

## Use it in your repo
```yaml
permissions: { contents: read, security-events: write }
steps:
  - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
  - uses: pal-123456789/chronotary@v1.2.0
    with:
      fail-on: error
```

Errors block; warnings appear as code-scanning alerts. Tighten with `fail-on: warning` once clean, or silence a rule with `args: --disable CP009`.
Code-scanning alerts need public repos or GitHub Code Security on private ones; without it set `upload-sarif: false`. The text report is always written to the job summary.
The `version` input defaults to `v1.2.0`, the newest published release; the one consumer line used everywhere is `uses: pal-123456789/chronotary@v1.2.0`. The `annotations` input (default `true`) emits GitHub workflow-command annotations for findings; set it to `false` on private repositories without code scanning.

`chronotary scan --format github` prints one annotation per finding (`::error`, `::warning`, `::notice`) with the rule title, position and help, then the text summary; `lint EXPR --format github` does the same without a file. `chronotary scan PATH...` accepts several paths inside the current folder and merges them into one sorted report. The repository ships `.pre-commit-hooks.yaml`:

```yaml
repos:
  - repo: https://github.com/pal-123456789/chronotary
    rev: v1.4.2
    hooks: [{ id: chronotary }]
```

## What is new
Among the 17 tools surveyed for R-07, none combines these three ideas:

1. **Exact verdicts whose YES is audited and whose NO is witnessed**: a 400-year period proof, a 146,097-day audit and an independent oracle that re-checks every counterexample [C-01] [C-02] [C-41].
2. **One schedule text with different, cited semantics per runtime**: cronie, Kubernetes/robfig, GitHub Actions and Quartz rows, each cited [C-05] [C-12].
3. **Find the line or prove that none exists**: `translate` proves equivalence or refuses with a certified counterexample and the dates that show it [C-09] [C-45].

Executable documentation is prior art (trycmd, cram), never claimed as new; CI hygiene (checksums, attestations, liveness) is not listed as an idea.

## What works now
- **Parsers and core:** vixie/cronie, Debian and vixie4 runtimes, strict POSIX, GHA, robfig/Kubernetes, Quartz, Spring, AWS EventBridge and systemd `OnCalendar=`; Hinnant calendar, 400-year cycle, 146,097-bit DaySet, bundled zones, transition cache, gap/fold classes and the independent oracle with its 146,097-day audit.
- **Commands and reports:** `parse`, `next`/`prev`/`list`/`count`, `eq`/`overlap`/`subset`/`never`/`rare` (with `--audit`), `translate`, `explain`/`why`, `replay`, `diff`, `pin`, `lint`, `scan`, `policies`, `selftest`, `demo`, `version`; 28 shipped CP rules (P0 + P1 + CP014/CP015 + CP019), SC rules, the silence matrix, JSON/SARIF/caret output and the composite Action.
- **Certified autofix (OD-01) [C-49]:** `chronotary lint --path PATH --fix [--dry-run] [--portable]` rewrites a schedule only after `decide_eq` proves the new text equal under the runtime that runs it (an exact period proof, plus the oracle's 146,097-day audit for UTC and fixed offsets). Refused intent suggestions print the first instant where the rewrite would change when the job runs, certified by the independent oracle. Quoting, CRLF, comments and every byte outside the schedule strings are preserved; a read-only target is E303 (exit 74), a source changed under the run is E304 (exit 74), and symlinks are skipped. `--dry-run` writes nothing and prints a unified diff; `--format json` emits `chronotary/lint-fix/v1`; expression mode adds the `fix` key to `chronotary/lint/v1`. The design rule and the outcome list are in [docs/LINT_RULES.md](docs/LINT_RULES.md); the flags and schema are in [docs/CLI.md](docs/CLI.md) and [docs/schemas/lint-fix.json](docs/schemas/lint-fix.json).
- **Pin a judge case:** `chronotary pin EXPR --at T --id EC-JDG-nnn` prints one TOML `[[case]]` row for `fixtures/edge/judges.toml` only when core `why` and the independent oracle's `fires_at` agree; a disagreement is E900, exit 7, and prints no row. It never writes files [C-32].
- **Certificates:** `--emit-cert FILE` on `eq`, `subset` and `never` writes a `chronotary/cert/v1` file for UTC or one fixed offset (a zoned question or a side the oracle cannot read refuses with E207, exit 8); the separate `chronotary-verify` binary re-checks the file using only `chronotary-oracle` and exits 0 verified, 1 rejected, 64 bad file or usage, 66 missing file.
- **Wasm, playground and checks:** `version`, `decide`, `explain`, `lint`, `translate` and `occurrences` over the certified engine; the offline playground with the 2D 24-hour tape, the 30-day firing timeline and the 24x7 heatmap, and the verify page; deploy-smoke runs the six playground examples through the deployed wasm under Node 24 and compares the JSON with the CLI from the same commit; the composite Action runs end to end on Linux, Windows and macOS; `xtask check-deps`, `check-history`, `check-secrets`, `docs-check`, `dogfood`, `facts`, `smells`, `gen-queries`, `check-workflows`, `check-fixture-flips`, `mutants-summary`, `wasm`, `web-check`, `supply-chain`, `sbom-check`, `repro-compare`, `test-all`; 73 errors + 12 warnings in [docs/ERROR_CODES.md](docs/ERROR_CODES.md).

## Limits
- **Runtime-dependent:** when the runtime's behaviour is undocumented, Chronotary says *runtime-dependent* instead of guessing [C-07].
- **cronie and the repeated hour (W012):** `eq` compares start times. In March cronie also starts a fixed job twice, about 10 s apart, when it catches up the skipped hour; `count` and the W012 warning report it (EC-DST-058, T-08-071). cronie runs a job with a `*` hour on both passes of the repeated hour; with `0-23` it is a fixed job, which runs once in that hour [C-10].
- **Templates:** Helm, Kustomize and Ansible files are not rendered. A Kubernetes file that contains `{{` and does not parse gets the note SC012: render it first (`helm template . > out.yaml`) and scan the output (EC-SCAN-026, T-15-026).
- **Large `--count`:** listing is linear in the count and zoned schedules cost more than UTC ones; the maximum of 100,000 results can take tens of seconds.
- **Output files:** an interrupted run never leaves a partial output file; it may leave FILE.chronotary-tmp (EC-CLI-049).
- **GitHub Actions day fields are an assumption:** GitHub does not publish its scheduler. Chronotary reads a day field that starts with `*` (including `*/n`) as cron does, so `eq` and `translate` answers that depend on both day fields rest on that reading ([DIV-GHA-01](docs/DIVERGENCES.md)).
- **Quartz versions:** a translation to Quartz is proved under documented Quartz semantics; `L` or `W` inside a day-of-month list needs Quartz >= 2.5.0, and `chronotary lint` on the output says so (CP012).
- **GitHub Actions platform load is not modelled** (I-17); the schedule is checked against the documented 5-minute minimum [C-20].
- **tzdata bound:** answers name the bundled tzdata version (`2026f`) and every JSON output and `--version` carry it.
- **Built and shipped (INN-04):** the bounded-exhaustive `small_scope` test checks <!--V:small_scope_strings-->1579682<!--/V--> single-field strings, <!--V:day_rules-->1243<!--/V--> day-rule combinations over all 146,097 days and <!--V:census_classes-->1091<!--/V--> census classes; release runs every string in under 20 seconds. The `audit_minute_sweep` deep check is not built. The remaining 293 deferred P0 ids are classified with enforced reasons in `tests/deferred_classification.toml` and listed in [docs/EDGE_CASES.md](docs/EDGE_CASES.md). No mutation score is claimed.
- **Autofix scope (OD-01):** with the rules shipped in OD-01, only Kubernetes and robfig schedules receive applied fixes. Under `cronie`, `posix` and `gha` a `*/n` day field already reads as AND, so the CP004 candidate is not equal there and is refused with a witness. The crontab and GitHub Actions splice paths exist and apply as soon as a rule yields equal candidates for those runtimes. `--fix` does not lock files: a write by another program between the final re-read and the atomic rename is not detected (the E304 check covers the earlier window). Replacing by rename breaks a hard link; on Unix the new file belongs to the user who ran `--fix` (mode bits are copied, owner and ACLs are not).

## Install
Release binaries are on the releases page. The release job for the v1.3.0 to v1.4.2 tags also builds the macOS binaries, and GitHub was short of macOS runners on 21 December; if v1.4.2 is not listed there, the newest published binaries are **v1.2.0**, which the links below use (v1.2.0 lacks `lint --fix`, the SBOM, the book and the coverage report). To run this exact tree, use the G-1 commands above or `cargo install --git https://github.com/pal-123456789/chronotary --tag v1.4.2 --locked chronotary-cli`.

Releases are built by CI from a tag. Each publishes Windows x86_64 MSVC, Linux x86_64 musl, two macOS tarballs, `site-v1.0.0.tar.gz` and `SHA256SUMS`.

| Channel | Command |
|---|---|
| Release binary (P1) | download `chronotary-x86_64-pc-windows-msvc.zip` or `chronotary-x86_64-unknown-linux-musl.tar.gz` and `SHA256SUMS` from the v1.2.0 release; `sha256sum -c --ignore-missing SHA256SUMS` (Linux) or compare `Get-FileHash .\chronotary-x86_64-pc-windows-msvc.zip` with its line (Windows) |
| From source (P0) | `cargo install --git https://github.com/pal-123456789/chronotary --tag v1.4.2 --locked chronotary-cli` |
| `cargo binstall` (OD-11) | from a checkout of the tag, `cargo binstall --manifest-path crates/chronotary-cli/Cargo.toml chronotary-cli --no-confirm` (never compiles from source; the package metadata disables the compile strategy) |
| Scoop, local manifest (OD-11) | download [`chronotary.json`](https://github.com/pal-123456789/chronotary/releases/latest/download/chronotary.json) from the release assets, then `scoop install .\chronotary.json` |
| Homebrew, local formula (OD-11) | download [`chronotary.rb`](https://github.com/pal-123456789/chronotary/releases/latest/download/chronotary.rb), run `brew tap-new --no-git local/chronotary`, copy it into the tap's `Formula/`, then `brew install local/chronotary/chronotary` and `brew test local/chronotary/chronotary` |
| Completions (OD-11) | `chronotary completions bash` (also `zsh`, `fish`, `powershell`) |
| Man pages (OD-11) | `chronotary man` and `chronotary man <command>` |
| GitHub Action (P1) | `uses: pal-123456789/chronotary@v1.2.0` |
| Browser (P1) | <https://pal-123456789.github.io/chronotary/> (no install) |

Shell completions (bash, zsh, fish, PowerShell) and man pages come from the same definition as the parser; bash, fish and PowerShell completion is exercised in real shells in CI. The Homebrew formula and Scoop manifest attached to each release, and the `cargo binstall` metadata, are installed and run in CI. [C-48]

### Verify the binary
From a checkout, for the tag you downloaded:

```bash
tag="$(gh release view --json tagName -q .tagName)"
gh release download "$tag" -p SHA256SUMS -p "chronotary-$tag.cdx.json"
sha256sum -c --ignore-missing SHA256SUMS
gh attestation verify "chronotary-$tag.cdx.json" -R pal-123456789/chronotary
cargo xtask sbom-check "chronotary-$tag.cdx.json"
```

`SHA256SUMS` lists every asset, including the CycloneDX SBOM; `sbom-check` compares its `(name, version)` set with the build graph of the Linux binary. Releases before OD-09 (v1.1.1 and earlier) predate the `.cdx.json` asset.

## Supply chain [C-50]
`cargo deny` and `cargo audit` report <!--V:advisories-->0<!--/V--> open advisories (<!--V:advisories_ignored-->0<!--/V--> ignored, each with a reason in `deny.toml`) for the <!--V:dep_count-->73<!--/V--> crates in the build graph of the binary (as of <!--V:supply_chain_as_of-->2026-12-21<!--/V-->), and every release carries a CycloneDX SBOM checked with `cargo xtask sbom-check`. The Linux musl binary is built twice on fresh `ubuntu-24.04` CI runners and the SHA-256 values are compared by `cargo xtask repro-compare`; the release `repro-check` job repeats the comparison against the tag build. The recorded hash marker reads <!--V:repro_sha256-->not recorded<!--/V--> (no CI hash has been copied into the tree); the exact environment and what is not claimed are in [docs/REPRODUCE.md](docs/REPRODUCE.md).

## Real-world corpus [C-52]
Run on <!--V:corpus_rows-->1394<!--/V--> public schedules from licensed repositories (<!--V:corpus_date-->2026-12-21<!--/V-->), Chronotary finds that <!--V:corpus_gha_minute0-->12.6%<!--/V--> of GitHub Actions schedules start at minute 0 and that <!--V:corpus_gha_never_runs-->0.1%<!--/V--> cannot run at all; details in [docs/CORPUS.md](docs/CORPUS.md). The rows are a short extract of schedule strings, zones and public commit URLs from licensed repositories; `cargo xtask corpus verify` validates them, `cargo xtask corpus stats` recomputes every share offline, and CI does the same on every run.

## Stability
- Chronotary follows SemVer from 1.0.0.
- **Stable in 1.x:** exit codes ([docs/CLI.md](docs/CLI.md)); error, warning, lint (CP) and scanner (SC) ids: never reused, only added; JSON schema names `chronotary/<command>/v1`, whose fields are only ever added; the SARIF `partialFingerprints` formula.
- **Not stable:** human text output wording, except the first verdict line (`EQUAL` / `NOT EQUAL` / `RUNTIME-DEPENDENT`) and the `evidence:` prefix.
- **tzdata updates** are minor releases. The tzdata version is in every JSON output (`"tzdata"`) and in `--version`.
- A breaking change to a JSON schema creates `v2` alongside `v1` for one minor release.
- This tree is prepared as v1.4.2; CI builds the release assets and the root Pages site from the tag (the earlier tags v1.3.0, v1.4.0 and v1.4.1 have no published release: their CI stopped before publishing); `/v1.0.0/` remains the frozen 1.0.0 snapshot.

## Design decisions
- **Rust workspace, no async:** one binary, no runtime dependencies; see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- **No chrono, two independent time paths:** the core uses jiff; the oracle uses tz-rs + tzdb_data and no core code [C-08]; see [docs/SOUNDNESS.md](docs/SOUNDNESS.md).
- **Refuse over approximate:** every unsupported construct gets a named code [C-25]; see [docs/ERROR_CODES.md](docs/ERROR_CODES.md).
- **Per-runtime DST rows:** cronie, Kubernetes/robfig, GHA and Quartz policies are separate and cited [C-05]; see [docs/DIVERGENCES.md](docs/DIVERGENCES.md).
- **Committed oracle answers:** foreign implementations' answers are committed and compared [C-40]; see `fixtures/oracle/manifest.json`.
- **Hand-rolled SARIF 2.1.0:** output accepted by GitHub code scanning [C-21]; see [docs/CLI.md](docs/CLI.md).
- **Core has no I/O and never reads the clock:** `now` is a parameter; see [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and `xtask check-deps`.
- **Evidence on every fixture row:** hand derivations are recomputed by the oracle [C-32]; see [docs/EDGE_CASES.md](docs/EDGE_CASES.md) and [docs/TESTING.md](docs/TESTING.md).

## How AI was used
- The implementation, tests, fixtures and documentation were written with the DeepSeek Harness coding agent under the human owner's direction.
- The plan and the pre-kickoff research were written with Claude (documents only, no code). On the last day Claude (Claude Code) also audited the tree, fixed the defects it found and prepared the release and the video.
- The human set the product, the Precision lane, the binding plan and the deadlines, and makes the plan rulings.
- The AI read the read-only plan folder and the pinned API cheatsheet; it did not copy third-party code; the plan folder is not part of this repository.
- Merged features are covered by tests or fixtures; the gate notes record what was run, and gaps are listed under Limits. No measured claim is invented.
- No percentage of AI involvement is claimed; the human owner is responsible for the submission and final review.
- Read more: [docs/AI_USAGE.md](docs/AI_USAGE.md).

## Claims
Every capability below is a ledger claim in `specs/README-CLAIMS-LEDGER.md` (the read-only plan folder) and is checked by the tests named in `tests/claims.toml`; `readme_claims` rejects a marker for an unshipped claim. Unshipped tiers are absent from this page.

- [C-01] Equivalence, overlap, subset and never-fires are decided **exactly** over all future time: a period proof over the 400-year Gregorian cycle, not a sampled window. [C-02] Every counterexample is re-checked by an independent oracle (different tz library, different civil-date algorithm) before it is printed.
- [C-03] Every answer states its evidence class: exact period proof, exact finite span, checked window, or runtime-dependent. [C-04] No input crashes Chronotary. Every rejection has a stable code and exit status, every rejection of an expression points a caret at the offending character, and a hint appears when exactly one fix is likely.
- [C-05] DST behaviour is modelled per runtime (cronie, Kubernetes/robfig, Quartz, GitHub Actions), each row cited to upstream code or docs; anything uncited is reported as runtime-dependent. [C-06] `next` never gives up: rare schedules (Feb 29 after 2096 -> 2104-02-29, an 8-year gap past robfig's 5-year limit) are found, and 'never again' is proved.
- [C-07] When the runtime's behaviour is undocumented, Chronotary says *runtime-dependent* instead of guessing. [C-08] The oracle shares no code and no time-zone library with the core.
- [C-09] Every translation is either proved equivalent or refused with a certified counterexample. [C-10] `*` and `0-23` are different schedules to cronie during DST; Chronotary keeps that distinction.
- [C-11] The Vixie day-of-month/day-of-week rule is reproduced exactly, including cronie's first-character star flag and the Debian and vixie4 runtime switches (`*x`, `5:30`, reversed ranges, `$` and step fill). [C-12] Kubernetes (robfig) and cronie disagree on `0 0 */2 * 1`; Chronotary decides both and certifies the difference.
- [C-13] GitHub Actions `timezone:` is supported with GitHub's documented spring-forward rule; fall-back is labelled runtime-dependent. [C-14] The Quartz parser refuses 20+ inputs that Quartz itself silently misreads. [C-15] AWS EventBridge weekday-numbering traps are detected. [C-16] AWS Scheduler and systemd disagree at fall-back; Chronotary proves it.
- [C-17] Cron reads `0 0 13 * 5` as the 13th OR any Friday: 24,983 days per 400 years, not the 688 Friday-the-13ths people expect; `rare` and lint CP028 say so. [C-18] `why` explains every fire or no-fire with the runtime's cited DST rule.
- [C-19] Every lint rule has a firing fixture and a silence fixture. [C-20] The GitHub Actions 5-minute minimum is decided over the whole schedule. Example: `0,10,12 9 15 * *` runs twice within 2 minutes; a check that looks only at the first two runs misses it.
- [C-21] SARIF output that GitHub code scanning accepts. [C-22] Hostile repositories (YAML bombs, symlink loops, ANSI in values) never crash the scanner.
- [C-23] One binary, no runtime dependencies, works offline. [C-24] <!--V:ec_count-->702<!--/V--> named edge cases (generated); a meta-test fails if a case has no test or a test names an unknown case; <!--V:ec_fixture_rows-->561<!--/V--> of them are data rows checked against their written expected value.
- [C-25] Every unsupported construct in every dialect is refused with a named code (support matrix). [C-26] The browser playground runs the same core as the CLI, locally.
- [C-27] Every number in this README is regenerated by `cargo xtask docs-check` in CI. [C-28] Diagnostics in your editor appear at the same positions as code scanning: the `chronotary-lsp` binary speaks LSP 3.17 over stdio and republishes the scanner's CP/SC findings with UTF-16 ranges. [C-30] Counterexamples are certified from your original text: a second, independently written parser inside the oracle re-reads every expression, and if it disagrees with the main parser Chronotary stops with exit 7 instead of answering.
- [C-29] In UTC and fixed offsets, every equal, subset, overlap, never and rare answer can be re-derived with `--audit`: the independent oracle recomputes all 146,097 days of the 400-year cycle with its own calendar code and must agree, or Chronotary exits 7; zoned answers are labelled `zoned: not audited`. Among surveyed tools, none independently re-checks its positive answers.
- [C-31] Every single-field string of up to 4 characters over each field's documented alphabet, in every Tier-A dialect (<!--V:small_scope_strings-->1579682<!--/V--> strings), is either refused with a code and caret or accepted with exactly the value set of the oracle's independent parser; <!--V:day_rules-->1243<!--/V--> day-of-month × day-of-week × month rules are checked against the oracle on all 146,097 days of the 400-year cycle.
- [C-32] Every named edge case declares where its expected value came from (hand derivation, oracle, foreign implementation, IANA data, specification or property); every hand-derived value the oracle can compute is recomputed by it in `cargo test` (<!--V:evidence_profile-->hand=216, oracle=0, foreign=8, iana=2, spec=334, property=1<!--/V-->). [C-33] Every disagreement with a foreign implementation is ruled in DIVERGENCES.md with a citation; a test fails if any ruling excuses no real mismatch or any mismatch is excused twice. Unruled mismatches: <!--V:agree_unruled-->0<!--/V-->.
- [C-36] Three documented runtime quirks are pinned as anti-laws: rewrites that look harmless must change the schedule, and Chronotary proves each difference with a certified witness. [C-40] Correctness is graded against <!--V:oracle_count-->6<!--/V--> foreign implementations (<!--V:oracle_names-->cronsim 2.9, croniter 7.0.0, robfig/cron v3.0.1, Quartz 2.5.2, cron-parser 5.10.7, croner 11.0.1<!--/V-->), an independent oracle crate, an IANA-derived DST table and hand derivations.
- [C-41] Chronotary tells you when the scheduler itself gets a clock change wrong: robfig/cron v3.0.1 drops the 09:00 run in Australia/Lord_Howe on changeover day, and Quartz 2.5.2 runs no hourly job at all in America/Nuuk on the Sunday after the spring change. Both are reproduced by `oracles/`. [C-44] Quartz silently ignores a step after a name: `MON-FRI/2` runs every weekday. Chronotary refuses it and prints the form that works.
- [C-43] CI fails any change that drops line coverage of non-test code below 90 % in `chronotary-core` or `chronotary-oracle` (now <!--V:cov_core-->90.07 % (as of 1fb6955d9b39)<!--/V--> and <!--V:cov_oracle-->94.22 % (as of 1fb6955d9b39)<!--/V-->); the line-by-line report is published at `/coverage/` by CI on green `main` runs, and `docs/COVERAGE.md` lists every exclusion (<!--V:cov_exclusions-->1<!--/V-->). The 90 % gate, the 70 % per-file floor and the masking rule are run by `cargo xtask cov-gate` and `cargo xtask cov-site`; `docs/coverage.json` is the committed snapshot of a green `main` run.
- [C-45] If no single line in the target syntax can express a schedule, Chronotary proves it and names the dates that show it. Scope: cronie, Kubernetes, POSIX and Quartz, equal or fixed offsets. [C-46] GitHub runs `0 9 * * *` at 09:00 UTC: 04:00 in New York in winter and 05:00 from 14 March 2027. `chronotary translate --to gha` refuses a New York 09:00 schedule, prints the certified first instant where the UTC line runs at the wrong hour (2027-03-14T13:00:00Z) and points to `timezone:`.
- [C-47] `eq` also looks backwards with `--since`: `0 12 * * *` in Asia/Kathmandu and `15 6 * * *` in UTC are equal today, but not before 1986, when Nepal moved from +05:30 to +05:45 (first difference 1970-01-01T06:15:00Z).
- [C-48] Shell completions (bash, zsh, fish, PowerShell) and man pages come from the same definition as the parser; bash, fish and PowerShell completion is exercised in real shells in CI. The Homebrew formula and Scoop manifest attached to each release, and the `cargo binstall` metadata, are installed and run in CI.
- [C-53] Coverage-guided fuzzing compares the engine's parse, next-run and equivalence answers with the independent oracle, and every kept input replays in `cargo test`; the three targets, the corpus bound and the triage table are in `fuzz/`, `fixtures/fuzz-corpus/` and [docs/TESTING.md](docs/TESTING.md).
- [C-37] `replay` shows one schedule under cronie, Kubernetes, Quartz and GitHub Actions side by side through a DST transition, each column citing its policy row, and certifies the first instant where any two disagree. Among surveyed tools (R-07), none models several runtimes side by side.
- [C-38] `diff` computes the exact set of instants where one schedule fires and the other does not, over all future time, and writes each part back as a cron line when a single line can express it, proved by re-parsing. Among surveyed tools (R-07), none computes the difference of two schedules.
- [C-39] Every command shown in this README runs in `cargo test` (like trycmd) and must return its documented exit code.
- [C-51] The [Chronotary Book](https://pal-123456789.github.io/chronotary/book/) has a chapter per dialect, the soundness proofs, the DST policy, the edge-case catalogue and the error codes; its <!--V:book_commands-->45<!--/V--> commands are run by `cargo test` with their documented exit codes.

## In your editor [C-28]
Build the server with `cargo install --path crates/chronotary-lsp --locked`, then point any LSP client at `chronotary-lsp`. It speaks LSP 3.17 over stdio: diagnostics from the same scanner on open, change and save; hover with the explanation and the next five runs; and quick fixes only after their equality proof is exact. Limits: 1 MiB per document, 200 open documents, no filesystem walk and no network. Setup snippets for Neovim, Helix and VS Code are in [docs/EDITORS.md](docs/EDITORS.md).

## Live, verify, releases
- Playground: <https://pal-123456789.github.io/chronotary/> (auto-runs example 1 with the demo clock).
- Verify: <https://pal-123456789.github.io/chronotary/verify.html> recomputes the served WASM SHA-256 and compares it with `build.json`; `facts.json` records the same CI run's measurements.
- Releases: <https://github.com/pal-123456789/chronotary/releases>; the liveness badge is in the first-screen badge row. `/v1.0.0/` and `/v0.9.0/` are frozen snapshots.
- Status: this tree includes P-035, P-045a, `readme-check`, the executable README tests (`readme_commands`), the agreement matrix, release notes, P2-0 2D tape in the playground, the P2-1 `replay`, P2-2 `diff`, P2-4 metamorphic law tests, P2-5 `pin`, P2-6 certificates (`--emit-cert`, `chronotary-verify`), P2-7 Quartz text specials, P2-8 deploy-smoke Node 24 parity and the three-OS Action end-to-end matrix, OD-01 certified `lint --fix`, OD-02 real-world corpus, OD-03 differential fuzzing (three libFuzzer targets, stable corpus replay and `fuzz.yml`), OD-06 coverage gate and its `/coverage/` report job, OD-07 GitHub annotations/multi-path scan/pre-commit, OD-09 supply chain (cargo-deny, cargo-audit, CycloneDX SBOM, reproducibility jobs and `docs/REPRODUCE.md`), OD-10 the Chronotary Book under `/book/`, OD-11 distribution (completions, man pages, cargo-binstall metadata, Scoop manifest and Homebrew formula), all merged prompts through P-042b, and the v1.4.2 release. P-046 human rows (video and submission) and the remaining OVERDRIVE items (OD-04, OD-05, OD-08, OD-12) are not claimed.

## No Rust here?
1. **Codespaces:** open the repository, then `cargo test --workspace --locked`.
2. **Docker:** `docker run --rm -v "${PWD}:/w" -w /w -e CARGO_TARGET_DIR=/tmp/t rust:1.98 cargo test --workspace --locked` (PowerShell or bash; in cmd.exe write `%cd%` instead of `${PWD}`).
3. **Windows with Rust:** install the Visual Studio C++ Build Tools (the linker), then use the G-1 block above.
4. **Windows binary:** `curl.exe -LO https://github.com/pal-123456789/chronotary/releases/download/v1.2.0/chronotary-x86_64-pc-windows-msvc.zip; Expand-Archive chronotary-x86_64-pc-windows-msvc.zip -DestinationPath .; .\chronotary.exe selftest` (the zip is unsigned; verify it against `SHA256SUMS`).
5. **Linux binary:** `curl -LO https://github.com/pal-123456789/chronotary/releases/download/v1.2.0/chronotary-x86_64-unknown-linux-musl.tar.gz; tar xzf chronotary-x86_64-unknown-linux-musl.tar.gz; ./chronotary selftest`.
6. **macOS binary:** `tar xzf chronotary-aarch64-apple-darwin.tar.gz` (or `chronotary-x86_64-apple-darwin.tar.gz`), then `xattr -d com.apple.quarantine ./chronotary 2>/dev/null; ./chronotary selftest` (unsigned binary). This binary is unsigned, so use the source route if your policy requires signatures.

The release page is <https://github.com/pal-123456789/chronotary/releases>. The first run of `cargo test` downloads crates; later runs are offline.

## Not shipped (STRETCH)
The following are not shipped and no claim is made for them: OD-04, OD-05, OD-08 and OD-12 (the remaining OVERDRIVE items). OD-01 certified `lint --fix` ships [C-49]; OD-02 real-world corpus ships: `cargo xtask corpus verify|stats`, the committed rows under `fixtures/corpus/` and [docs/CORPUS.md](docs/CORPUS.md) [C-52]; OD-03 differential fuzzing ships: `fuzz/` has three libFuzzer targets, `fixtures/fuzz-corpus/` keeps every input and `cargo test` replays it [C-53]; OD-06 coverage gate ships: `cargo xtask cov-gate` enforces 90 % product-line coverage and a 70 % per-file floor in core and oracle, and `cargo xtask cov-site` publishes the line-by-line report under `/coverage/` [C-43]; OD-07 GitHub annotations, multi-path scan and the pre-commit hook ship; OD-09 supply chain ships: `deny.toml`, the supply-chain and reproducibility CI jobs, the CycloneDX SBOM asset and [docs/REPRODUCE.md](docs/REPRODUCE.md) [C-50]; OD-10 the Chronotary Book under `/book/` ships [C-51]; OD-11 distribution ships: completions, man pages, `cargo binstall` metadata and the Scoop and Homebrew manifests attached to releases [C-48]. All six dialects and runtimes, Debian/Vixie4, AWS EventBridge, Spring, systemd, `replay`, `diff`, `pin`, the executable README tests (`readme_commands`), the LSP, the certificates (`--emit-cert` and `chronotary-verify`) and the playground 2D tape and timeline/heatmap ship. Translation into AWS remains an unshipped target. The shipped surfaces refuse loudly; `translate` to an unshipped target returns E203/exit 8. The v1.4.2 tag, its release assets, Pages and liveness dispatch are live.

---

License: MIT OR Apache-2.0; see [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
