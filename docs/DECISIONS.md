# Decisions

> **Decision log written during the build.** Each entry records the tree when it was written; the current state is in the README.

> **Current status (2026-12-20):** `main` includes P-033 (`f2c010d`) plus the docs refresh and is pushed (see `git log -1` for the tip). All committed
> P0/P1 prompts through P-033 are merged, together with P-032/P-032D/P-034/P-040/P-041/
> P-041b/P-042/P-042b. The full suite is 1,201 tests; selftest 20,280 checks (60 cases,
> 20,000 differential, 200 witnesses, 20 audit pairs, 90/90 hostile rows). Remaining:
> P-035, P-045a/P-045, the human gates P-043/P-044/P-046/P-047/P-047V/P-047S, the P-019
> rare-DST note and the 293 classified deferred P0 fixture ids (lane 56 closes the
> earlier 527-id gap with 186 newly wired ids and enforced classifications).
> Mutation runs are nightly/manual
> only. "Lane N", "awaiting merge" and "absent on this base" wording below is historical
> lane evidence; the current merge status is in README.md.

## 2026-12-18 — H0 / P-000

### A-52 applied

`kickoff/ANSWERS-18DEC.md` (A-52) is binding over the plan files. The builder applies:

| Q | Decision applied |
|---|---|
| Q-01 | G-02 is Sat 19 Dec 00:30 UTC / 06:00 IST. |
| Q-02 | P-000 creates `crates/chronotary-engine` as an empty workspace member; bridge/textcheck/ask arrive at P-016T. |
| Q-03 | r = actual reported minutes of completed lane-1 prompts / estimates; tie-breaks per A-52; wall-clock also logged. |
| Q-04 | All P0+P1 first; post-G-09 queue in order; MOD-23 out of the window. |
| Q-05 | A cut removes its items from every gate checklist; log it; never report a cut item green. |
| Q-06 | R-5 allows extra files in the named places; tiers follow header + A-16 + A-51 + PROMPT-INDEX. |
| Q-07 | Create rows where described; drop `EC-HOST-011..021`; each T id maps to its own EC row; `manual = "<doc path>"` for HOST/INC/WASM/REL. |
| Q-08 | E003 = C0 + DEL; C1 = E004. TAB is a separator in vixie (+ runtimes), posix, quartz and k8s/robfig; it passes the gate in spring, whose tokenizer still splits on spaces only (a TAB between fields changes the field count); E003 in gha (`DIV-GHA-TAB`) and aws/systemd. New `EC-IR-016` = `0 * * * *` vs `0 0-23 * * *` (different, T-02-016); old pair is `EC-IR-028` (equal, T-02-043). CK-02-2 `"and"`; T-02-006 at P-005; Feb-29 count 13; POSIX E021 via a POSIX-only pre-pass. |
| Q-09 | Cronie threshold 179 (timeDiff = G+1; G<=179 medium, G>=180 large); W004 §18; `ensure` may return `Result<_, E901>`; count/list RD exit 9; `iter` ceil; `prev` SpanExhausted; add `contains`/`next_with_reason`; count window 100 years/E120; no bench gate before OD-08; merge duplicate `Bits60`; MOD-04 `@every` at P-016; CP009 follows A-33; Spring ST-6/MOD-06; MOD-07 index bound; MOD-06 per R-8. |
| Q-10 | `decide/v1` JSON and `NotCertified` follow MOD-00; CK-10-4 at OD-08; E900 raw WhyStep before P-021 then English; `relate(a,b,from)`; `explain_at`; `CertifyError::RuntimeDependent { row }`; `Tried` variants; `best_refusal(.., &DecideCtx)`; L-nW template; ASCII templates; `sentence` pub(crate); `LintCtx.peers`; `SourceMeta.command`; CP007 strict-after `next`. |
| Q-11 | Non-string cron SC004; `rules()` accessor; suppress only if specified; A-49 classify; EC-CLI-008 `chronotary`; completions OD-11; 60-row judge set in docs/SELFTEST.md; hostile 80; T-16-050 renumber; MOD-17 S7 ST-2; MOD-18 paths under `tests/it/`, hostile 80, determinism 20x3, `firings_per_400y`, `prev`. |
| Q-12 | Wasm `--profile wasm`, `out/site/pkg`, CK-19-1 serves `out/site`, referrer meta, M-19-7/M-19-8, `occurrences(...)`, robfig is k8s; Action inputs via `env:`, DEPLOY-PLAN full SHAs plus codeql/attestation, CK-20-4 after v0.9.0, check-secrets in CI lint, release scope DEPLOY-PLAN; README heading above byte-identical G-1. |
| Q-13 | 22 traps with CP029; 72 codes; E039 ST-7; `class` in §8.3; P2-0 first; 146 zone links closed; drop SARIF-among-surveyed wording; completions OD-11; `--audit` on overlap/rare; queue 114.65 h; docs/TESTING.md P0; SECURITY.md in submission docs; DEPLOY-PLAN pins win; deny.toml OD-09. |

The plan's generated totals are now **948 EC / 1,184 T** (planning numbers only; the
repository README measures its own via docs-check, R-6).

### H0 probes

| Probe | Result |
|---|---|
| H0-1 crate versions | `jiff 1.1.1` available; pin stays `=1.1.0` per A-37/API-CHEATSHEET. `serde-saphyr 2.2.0`, `wasm-bindgen 0.2.130`, `tz-rs 0.7.3`, `tzdb_data 0.2.6`, `jiff-tzdb 1.0.0` resolve. |
| H0-2..H0-7 | Closed by A-40; no change. |
| H0-8 action pins | All DEPLOY-PLAN pins resolve. `codeql-action/upload-sarif v4.39.5` = `915412ff23e8b7659517e607487dbeae018f2934`; `actions/attest-build-provenance v4.2.2` = `4d101475d8b20a2381f78447822ac1eab6504dd8`. The plan's `dtolnay/rust-toolchain` SHA `df2a88e9fe4098bad09cb42c3dec7187f15861fc` is a valid historical commit; keep it. |
| H0-9 actionlint SARIF | actionlint v1.7.12 has a SARIF template via `-format`; the "no SARIF template / SARIF among surveyed tools" wording is stale and is dropped. |
| H0-9b actionlint 5-minute | `0,10,12 9 15 * *` is not flagged; `0,3 0 1 1 *` and `5,10,58,59 * * * *` are flagged. R-07's `5,10,58,59` false-negative example is wrong; use `0,10,12`. |
| H0-10 Python tzdata | `tzdata 2026.6` installed in the oracle venv; `IANA_VERSION` = 2026f. |
| H0-11 Pages | Source is set to GitHub Actions; workflow permissions are read-only by default. G-01 placeholder deploy is recorded in docs/GATES.md. |
| G-01 | GREEN at 2026-12-18 18:11 UTC / 23:41 IST, H+0:11. CI run 50357120546 green; Pages live; `build.json.commit` = `4745107...`; `probe.wasm` is `application/wasm`. |

### P-000 decisions

- `crates/chronotary-engine` and `crates/chronotary-scan` are created at P-000 because
  the root workspace and CLI reference both; the CLI's `chronotary-wasm` dev-dependency
  is omitted until P-009.
- `Cargo.lock` is generated before the first `--locked` command; the first locked command
  is `cargo test --workspace --locked`.
- `too_many_lines = "warn"` is added to `[workspace.lints.clippy]`. The member
  `clippy.toml` shadows the root threshold (probed), but `clippy::too_many_lines` is not
  enabled by `pedantic`; without the explicit warn the 60-line rule is not enforced.
- The minimal `Dialect`/`Runtime`/`ZoneSpec` types live in `core/src/dialect.rs` and
  `core/src/tz/zone.rs`; parsers and zone lookup are filled at their owning prompts.
- The first commit contains `.gitattributes` (A-38). The G-01 CI/placeholder site is the
  second commit.
- The plan README still shows 947/1,183 and "next free A-52"; the repository README is
  measured by docs-check and A-52 remains binding. This is plan prose, not a repo fact.

### P-001 — diagnostics and input safety

- `error.rs` holds one `codes!` table: 72 `ErrorCode` rows and 12 `WarningCode` rows,
  sorted and unique (T-01-064). Templates, names and exit classes come from MOD-00 §7.2/§7.3.
- `E003` is C0 + DEL 0x7F; all C1 code points are E004. TAB is a separator in vixie (+ its
  runtimes), posix, quartz and k8s/robfig; it passes the gate in spring, whose tokenizer
  splits on spaces only; it is E003 in gha and aws/systemd.
- `cursor.rs` and `field.rs` are prepared for the P-005 parsers but not referenced by
  P-001 code yet. They carry a temporary `#[expect(dead_code, reason = "used by the
  dialect parsers in P-005")]`; `CoreError` carries the same expectation until the IR and
  parser construct it. The expectations must be removed when the parsers land, because a
  stale `#[expect]` is a hard error.
- The `P-001` tests cover T-01-001..019, 060..062 and 064; T-01-004/014/016/017 are
  already green at P-001 (precheck/cursor), which is early but does not weaken a later claim.
- The parser-dependent T-01-020..028, 063, 065 and 066..074 remain for P-004/P-005; the
  `missing_tests.py 01` report shows 23 of 44 committed ids found, all missing ids are later
  prompts.

### P-003 — schedule IR and canonical key

- `ir/{bits,day,year,origin,mod,canon}.rs` implements the MOD-02 S1-S3 IR. `to_text.rs`
  (S4) is lane 2's P-003B and is not in this commit.
- `SyntaxFlags` derives `serde::Serialize` only (`macro_name` is `Option<&'static str>`;
  MOD-02 §2 asks for JSON output, not input). `Trigger` and `CalendarSpec` derive both
  directions. `Schedule`'s P-003 `Serialize` derive was later replaced by the manual
  parse/v1 `ir` shape (P-005). The IR's public types are re-exported at the crate root.
- `EC-IR-016` is the new pair (`0 * * * *` vs `0 0-23 * * *`, T-02-016); the old pair is
  `EC-IR-028` (T-02-043). T-02-036 and T-02-041 are also covered. `T-02-006` remains at
  P-005 under R-2.
- `YearSpec::new_set` is `pub(crate)` because it returns `CoreError`; the parser maps its
  range failure to E032. `LintId` (CP001..CP030) lives in `ir/origin.rs` for `ParseNote`.
- Temporary `#[expect(dead_code)]` items: the bitset helpers, `LintId::from_number` and
  `YearSpec::new_set`. They are consumed by P-005/P-011/P-030; remove each expectation when
  the consumer lands, because a stale expectation is a hard error.
- `Schedule::canonical` follows the MOD-02 §18.3 layout for `Calendar`. For the unshipped
  ST-3 `Once` trigger it records only trigger kind 3; the local instant is added when ST-3
  is reached. `Reboot` is kind 1; `Anchored` is kind 2 followed by its period.
- `missing_tests.py 02` shows 17 of 32 committed ids found: the rest are S4 (P-003B) and
  T-02-006 (P-005). The P-003 check is `cargo test -p chronotary-core ir`.

### P-004 — typo, lookalike and dialect hints

- `hint.rs` implements the bounded Damerau-Levenshtein distance, the month/day
  candidate tables (three-letter and full names), wrong-field detection, lookalike digit
  repair, `H:MM` repair, Quartz dialect guessing and the Jenkins `H` marker. All lookups
  cap input at 64 characters and the distance at 3; there is no quadratic blow-up.
- `Cursor::read_name` accepts only the three-letter names. A wrong-field name gets the
  field hint first; otherwise the unique nearest candidate (distance <= 2) becomes the
  uppercase hint. Full names are hint candidates only, not accepted spellings.
- T-01-020..026, 065 and 068..071 are unit-tested; T-01-022/023/026/071 also run through
  `Cursor::read_name`. The full parser paths for E006/E020/E040 are P-005.
- `hint.rs` carries a temporary `#[expect(dead_code)]` for the parser/zone consumers
  (P-005 and P-016); remove it when those callers land.
- The CLI caret renderer (MOD-01 S5) is part of P-004B and is not in this commit.
- `missing_tests.py 01` shows 35 of 44 committed ids found; the remaining nine are P-005
  (T-01-027/028, 030..050, 063, 066/067, 072/073/074).

### P-003B — IR to dialect text

- `ir/to_text.rs` implements `to_dialect_text`, the MOD-02 §18.4 combine × target table,
  the Quartz renderer, `RenderError`, and the weekday-numbering helpers. T-02-009..014,
  033, 035, 037..040 and 042 are covered; T-02-030 is now covered by the parser round-trip
  property. T-02-006 remains open (see P-005 below).
- CQ-12 found no old names in the tree: `NearestWeekdayBase` was already used and there is
  no `render.rs`; only the `to_text` file and function were added.
- `to_text.rs` is 968 lines including tests (683 production). `xtask smells` is not yet
  available, so the warn-only 400-line smell is recorded here for the freeze sweep.
- Plan inconsistency recorded for P-020: MOD-02 §3.7/§6 says runs of two values are listed
  (`22,23`), while MOD-12 EC-TR-008 expects a two-value range (`22-23`). The renderer
  follows MOD-02; P-020 needs a plan ruling before the EC-TR-008 expectation is used.

### P-005 — vixie/cronie parser (core half)

- `dialect_vixie.rs` implements the field splitter, the item state machine, validation
  order, `x-0` DOW wrap, the step-larger-than-span CP014 note, macros and their per-runtime
  flag table, and the `Schedule` construction. `dialect.rs` adds `ParseOptions` and the
  public `parse` dispatch. `Posix`, `Gha`, `K8s`, `Quartz`, `Aws`, `Spring` and `Systemd`
  return E034 until their prompts; `Debian`/`Vixie4` return E204 until ST-4.
- T-03-001..023, 025, 029, 031..035, 040..042, 043..045, 068, 070, 071, 073, 074 and
  T-01-063/066/067/068/069/070/071/073/074 (first half) are covered. The T-01-074 second
  half, the `eq` side assertion, needs P-008's `eq` command. T-01-072 is the K8s NBSP row
  (P-013). T-01-030..050 is the hostile row suite.
- `T-03-072` says the `mond` hint is `mon`, but MOD-01's `T-01-071` says `THU` and the
  shared `Cursor` uppercases hints. The parser therefore emits `MON`; this needs a plan
  ruling before the lower-case expectation is used.
- `T-03-024/026/027/028/030/036` are P1/P2 runtime rows (ST-4) and `T-03-064..067/069`
  need `next`/count; they stay red-listed for their prompts.
- `T-02-006` (YearSpec 1969 → E032 at parse) is not reachable from the vixie parser: the
  vixie dialect has no year field. It belongs to the Quartz/AWS parser (P-011); the
  `YearSpec::new_set` constructor itself rejects 1969 and still carries its temporary
  `#[expect(dead_code)]` until that parser uses it.
- `T-02-030` is now a proptest over valid vixie IRs: `to_dialect_text` either returns a
  `RenderError` or re-parses to the same canonical key. The `missing_tests.py 02` report
  shows 31 of 32 committed ids found (only T-02-006).
- `Schedule`'s P-003 `Serialize` derive is replaced by a manual implementation of the
  MOD-02 §5 `ir` object (`trigger`, `seconds`, `minutes`, `hours`, `day`, `months`, `years`,
  `flags`). The IR JSON is the parse/v1 `ir` shape, not the raw `Schedule` fields.
  Macro flag strings come from the canonical expansion text because the field spans point
  into the expansion, not into `@daily`. `Trigger::Reboot` serializes as
  `{"trigger":"reboot"}`; `Anchored`/`Once` carry their period/local.
- The P-005 final commit connects the `parse` command to `chronotary_core::parse` and adds
  the 40 parse rows (30 EC-VIX, 5 EC-MAC, 5 EC-LEX). The CLI text prints the canonical
  form, canonical-key, flags, notes and IR; the JSON document has the parse/v1 `ir` object.
  The fixture comparison test is enabled and the 40 rows pass.
- G-02 checks observed: CK-02-2 prints the §5 `ir` object; CK-03-1 prints
  `combine=and` with the odd DOM days; CK-03-2 is 48 `dialect_vixie` tests (>=45);
  CK-03-3 is E022 with the `@daily` hint and exit 2; CK-01-2 prints the escaped
  `\u{1b}` echo with exit 2; the fixture count and evidence count are both 40.
- `docs/ERROR_CODES.md` is generated from the `codes!` table: 72 errors, 12 warnings,
  and the A-16 STRETCH note. T-01-064 now checks that every code appears in it. The
  cronie `$` refusal EC-VIX-029 is a committed P0 parse refusal; vixie4 acceptance stays
  ST-4.

### P-004B — CLI shell, clap exit mapping and the parse seam

- `chronotary-cli` now has `main.rs`, `args.rs`, `render.rs`, `exit.rs` and
  `commands/{mod,parse,version}.rs`. `Cli::try_parse()` maps help and version to stdout
  with exit 0, the bare invocation to help on stderr with exit 64, and every other clap
  error to stderr with exit 64 (never clap's default 2). The A-42 and A-43 hints are
  appended after the clap message.
- `main` installs the panic hook first; it prints only
  `error[E901]: internal error; please report it with the command line`, and
  `catch_unwind` returns exit 7. The debug-only `CHRONOTARY_TEST_PANIC=1` trigger runs
  after argument parsing.
- `exit.rs` implements the precedence 7 > 74 > 6 > 66 > 2/4/5 > 9 > 1 > 0 and maps
  `ExitClass::Undecided` to 9. The 2/4/5 tie keeps the first diagnostic.
- `render.rs` renders the caret layout from `Diagnostic.message`, `hint`, `echo`, `span`
  and `side`, using `char_col` for the human caret and `utf16_col` for the JSON span.
  Colour is off when `NO_COLOR` is set, off on a non-TTY by default, and follows
  `--color auto|always|never`. Every rendered byte is printable ASCII or `\n`.
- P-004B landed `parse` as a stub that exited 7 with E901 `the parser is not connected in
  this build`; the P-005 final commit replaces the seam
  `commands/parse.rs::parse_schedule(&str, Dialect, Runtime, Option<&ZoneSpec>)` with
  `chronotary_core::parse` and `Limits::default()`. The stub constant and its test are
  removed; `parse_connects_and_reports_success` covers the connected command.
- `fixtures/edge/parse.toml` was empty in P-004B so P-005 could add the rows. It now has
  the 40 parse rows. Parse row schema: `id, op, expr, dialect, runtime?, expect,
  derivation, source, evidence, cites?, revised?`; `expect = { ok, code?, span?,
  caret_col?, canonical? }`. The driver
  `crates/chronotary-cli/tests/it/edge_driver.rs` loads every `fixtures/edge/*.toml`,
  keeps `op = "parse"`, validates `evidence`, `derivation` and `expect`, and runs each
  row through the CLI in JSON mode. The comparison test is enabled and passes all 40 rows.
- The CLI side needs no new dependency; all crates come from CARGO-MANIFESTS.

### P-006 — oracle steps S3-S4, check-deps and smells

- `chronotary-oracle` gains `zone.rs` (tz-rs offsets by UTC instant, a four-entry
  cache and second-level transition bisection), `step.rs` (UTC minute/second stepping),
  `adapter.rs` (gap and fold policy application), `rows.rs` (the oracle's own six
  shipped policy rows written from MOD-08 §18.5) and `explain.rs` (deterministic trace).
- **MOD-11 §18.3 C.2 fold-probe sign correction.** The numbered formula reads
  `t' = t + (offset_at(t - 7_200) - o)`, but the same section's worked example O1
  (and the O1/O2/O3/O4 cases) require `t' = t + (o - offset_at(t - 7_200))`, which is
  `wall - offset_at(t - 7_200)`. The implementation uses the worked-example form:
  a second occurrence at 2027-11-07T06:00Z probes back to 05:00Z and finds the fold.
  The wrong sign would make every fold test fail; probes in both directions are still checked.
- **MOD-11 §18.3 C.2 / EC-ORA-028 / T-11-043 fold-width claim is false in tzdata 2026f.**
  The module says there is no fold wider than two hours after 1970. A daily scan of
  `tzdb_data::TZ_NAMES` from 1970-01-01 to 2200-01-01 finds a 7-hour fold at
  `Antarctica/Vostok` (transition 1994-01-31T17:00:00Z, +07:00 to +00:00) and a 3-hour fold
  at `Antarctica/Casey` (2010-03-04T15:00:00Z, +11:00 to +08:00). `FOLD_PROBE_SECONDS` is
  therefore one day and `fold_at` probes at -24 h, -8 h, -2 h, +2 h, +8 h and +24 h.
  T-11-043 asserts the measured widest fold and the Casey fold; two behavioural tests in
  `step.rs` cover cronie's large-fold (Both, 420 min >= 182) and small-fold (First, 180 min
  < 182) cells. The plan-claim question is recorded in `NOTES-FOR-HUMAN.md`.
- The oracle never reads the `isdst` flag; it discovers gaps and folds from offsets
  alone (MOD-11 §16). The cronie/vixie4/debian isdst-only rule therefore stays a core
  policy detail and is not asserted by the oracle.
- `CertifyError` carries `RuntimeDependent { row: &'static str }` per A-52; the engine
  maps the oracle's runtime-dependent error to the static row id from `oracle::ROWS`.
- **T-11-030 (rows drift) is deferred to P-016** (R-2): it compares core's `tz/policy.rs`
  `ROWS`, which MOD-08 S1 builds at P-016. The oracle rows are written now from the
  MOD-08 §18.5 literal table; the comparison test lands with core's table.
- **T-11-046..048 (text parser rows) are deferred to P-016T** and T-11-050..057 to
  P-055, as those prompts build `text.rs` and `chronotary-verify`.
- T-11-043 is a guard test over tzdata 2026f in `zone.rs`; it checks the measured widest
  bundled fold against the one-day probe (see the fold-width finding above).
- `xtask check-deps` enforces the MOD-00 §4 layer rules (including the allowed dev
  edges core→oracle and cli→wasm), the banned-crate normal graphs, the oracle's own
  exclusion of core/jiff/jiff-tzdb/croner/chrono, the tzdata 1.0.0/0.2.6 lockstep and
  `#![forbid(unsafe_code)]` on core, oracle, engine, scan and cli. It prints
  `oracle independent: ok` and `xtask check-deps: OK` on success. For the not-yet-member
  `chronotary-verify` it allows only `chronotary-oracle` as a workspace edge, following
  MOD-00 §4's must-not table (MOD-20 §18.3 also names core; MOD-00 wins by R-1).
- `xtask smells` is warn-only and always exits 0. It prints counts for the RUBRIC-3 §6
  searches, lists files over 400 lines, and prints every `.rs` file not in the MOD-00 §4
  list (the R-5 test helper `crates/chronotary-cli/tests/it/edge_driver.rs`). Files owned
  by other lanes were not edited; the sweep report is in `NOTES-FOR-HUMAN.md`.
- `docs/CONTRIBUTING.md` carries the CQ-11 convention block verbatim from MOD-00 §10.

### P-010 — strict POSIX dialect, proptests and ST-4 refusal

- `dialect_vixie.rs` now has `parse_posix` and `dialect.rs` dispatches `Dialect::Posix`
  to it. The POSIX-only validation pass runs over the raw field before the shared
  `Cursor` and emits E021 with the `--dialect vixie` hint for names, steps, `~` and the
  DOW `7` extension. The DOW value 7 is read with the shared `Cursor` and `STEP` form;
  the main parse uses the shared cursor and `DOW_POSIX`. Macros are refused with E021
  before any field is parsed. The day rule is the shared first-character star rule, so
  `0 0 1,15 * 1` is Or.
- E204 `RUNTIME_NOT_ALLOWED` now carries a hint listing the shipped runtimes for the
  dialect (for vixie: `cronie`). `Debian` and `Vixie4` remain refused; ST-4 is not
  shipped and its debian/vixie4 quirks, `~`, and `$` behavior are not implemented. The
  support-matrix refusal is recorded as EC-VIX-042 (`*/60 * * * *` with `--runtime
  vixie4` → E204). `docs/SUPPORT_MATRIX.md` is generated later (P-033/P-034).
- `T-03-060` and `T-03-061` are proptests: a grammar generator produces valid vixie
  expressions and checks `to_dialect_text` round-trip canonical equality; arbitrary
  lossy byte strings for vixie and posix return only allowed parse codes and never
  panic.
- `T-03-072` is covered with the current upper-case `MON` hint. MOD-03 expects lower-case
  `mon`, while MOD-01/T-01-071 and the shared `Cursor` emit upper-case; production code
  is unchanged and the conflict still needs a plan ruling.
- `fixtures/edge/parse.toml` now has 46 rows: the original 40 plus EC-VIX-042 and
  EC-POSIX-001..005. All rows pass the CLI parse driver.

### P-007 — calendar math (MOD-07)

- `cal/` is `mod.rs` (re-exports only), `civil.rs`, `cycle.rs`, `dayrule.rs`, `dayset.rs`
  (MOD-00 §4, A-28). The module is `pub(crate)`; the §6 public API is unchanged.
- Civil math is Hinnant's algorithm with explicit floor division. On Rust 1.98 the const
  evaluation rules do not allow `From`, `TryFrom` or `Option::unwrap_or` in `const fn`, so
  the public `const fn`s use widening casts and a private `or_zero` const helper; arithmetic
  is `checked_*`/`saturating_*` throughout.
- `DaySetCache` is keyed by `ir::canon::day_key`, a canonical byte key that reuses the IR
  day-field encoding (`combine`, normalised DOM/DOW items) plus the month bits. Years are
  not in the key: a cycle `DaySet` does not depend on them, and `YearSpec::Set` uses
  `days_in_span(rule, months, years)` instead. The cache is bounded at eight entries, LRU
  by move-to-front, and no cache iteration reaches output.
- **MOD-07 §18.4 W5 disagrees with §18.3 A.** W5 prints
  `MonthInfo{start: 9833, year_off: 26, month: 2, len: 28, w1: 1}` for February 2027, but
  §18.3 A defines `year_off = y - 2000`, and the March-first loop has `y = 2027` for that
  month, so `year_off` is **27** (`2027 - 2000`). The other W5 fields (`start 9833`, `w1 1`)
  identify February 2027; February 2026 has `start 9468`, `w1 7`. The table and test use 27.
  Smallest plan fix: change W5's `year_off: 26` to `27`.
- CK-07-2 and CK-07-3 are deferred per A-52 R-2 (recorded in docs/GATES.md): `rare` is not
  built yet, and `cargo bench` has no gate before OD-08.

### P-016T — clean-room text parser and engine cross-parse

- `crates/chronotary-oracle/src/text.rs` is written from R-01, R-02 and R-03 only; no core
  parser source was opened. It is a split-and-expand reader with no diagnostics and no
  source positions. `@reboot`, `@every`, `TZ=`/`CRON_TZ=` prefixes and the Quartz specials
  `L`, `W`, `#`, `L-n`, `LW` are `ParseRejected` (W010 fallback); Quartz numeric forms,
  wrap, `?` and the optional year field are read.
- The oracle model stores a full starred day side as `DomOnly`/`DowOnly` where core's IR
  stores `And` with that side full (MOD-11 §18 O7). `textcheck::cross_parse` therefore
  compares the day sides field by field and compares the *effective* combine after
  normalising full and empty sides; it does not weaken the comparison of the day sets.
  This is what lets every accepted `parse.toml` calendar row agree with core.
- **T-11-035 wording.** `parse.toml` has one accepted non-calendar row, `@reboot`
  (EC-MAC-005), and the accepted K8s zone-prefix rows (`TZ=`/`CRON_TZ=`). A-17 says
  non-calendar triggers and an unmodelled zone are not represented in the oracle model and
  must be `OracleRejected`; the test therefore asserts `Agree` for every accepted calendar
  row without a zone prefix and `OracleRejected` for `@reboot` and the zone-prefixed rows.
  The fixture `expect` is unchanged; T-11-037 covers the K8s `CRON_TZ=UTC` rejection.
- **T-11-034/T-11-037 coverage at this commit.** Core's GHA, K8s and Quartz parsers are
  enabled; the generated bridge-versus-text test now includes them. The GHA combine follows
  DIV-GHA-01's first-character-`*` reading in both core and the text oracle (the hand table
  rows are labelled DIV-GHA-01); K8s accepts Unicode White_Space separators, matching
  robfig's `FieldsFunc` (DIV-ROBFIG-01). T-11-037 uses the EC-ORA-020 `CRON_TZ=UTC`
  expression once K8s is enabled.
- `text.rs` is 577 lines, above the 400-line table target in MOD-11 §18. The extra code is
  the robfig quirks, Quartz wrap and year handling, and the split helpers that keep every
  function under the 60-line limit; `cargo xtask smells` will warn on the file size.

### P-016T remainder — `engine::ask`, `--certify-trace`, `certified_from` and W010/E902

- `crates/chronotary-engine/src/ask.rs` is the one decision path used by the CLI `eq` and
  `never` commands (and available to the wasm exports). CLI `eq.rs` and `never.rs` now pass
  a `PairQuestion` of `SideReq` values and receive a `DecideOut`; they only render text or
  JSON and map exit classes. Each side is parsed by core, then cross-parsed with the
  clean-room text oracle before the core decider runs with `OracleCertifier`.
- **Ask result shape.** `core/src/json.rs` is not present in this branch, and the engine
  manifest (CARGO-MANIFESTS §3a) has no serde dependency, so `ask::decide` returns the
  engine-local `DecideOut`/`SideOut`/`WitnessOut` types (fields mirror MOD-00 §5.7:
  question, sides, result, evidence, witness, first, notes, warnings, trace). The CLI
  renders the existing `chronotary/decide/v1` shape from those fields; when `core/src/json.rs`
  arrives, the two output paths can share those structs without changing the decision logic.
- **Not in this slice.** `ask::explain` is absent until the explain module (P-021), because
  core has no `explain` to call. `Question::Rare`, `PairQuestion.audit` and `SideReq.policy`
  are present in the planned shape but return E901 internal-invariant diagnostics in this
  branch; P-019/P-041/P1 fill them in. `decide`'s `now` argument is the domain start: the
  CLI passes `--since` when present, otherwise `--now`.
- **Certification labels.** Cross-parse `Agree` on every side gives
  `certified_from:"text"` when the witness is certified; any `OracleRejected` side emits
  W010 and gives `certified_from:"ir"`, and the witness is still certified through the
  bridge IR. A `Mismatch` returns E902 with both field sets escaped and exit class 7. The
  P-008 JSON test's `certified_from` assertion changed from `"ir"` to `"text"` for the
  agreed vixie pair; no fixture `expect` was touched.
- **Never JSON.** `never` has no witness object in the P-008 slice, so it has no
  `certified_from` key; its cross-parse, W010 warning and trace are wired through the same
  `ask::decide` path. `--certify-trace` is a per-command flag on `eq` and `never` for now;
  in text mode it prints `certify-trace: ...` lines on stdout, and in JSON mode the single
  document and empty stderr are preserved. W010 warnings are rendered on stderr in text
  mode only.
- **E902 CLI assertion.** `T-11-036` in `crates/chronotary-cli/tests/it/textcheck.rs`
  checks the shifted-bridge path through the binary: exit 7, empty stdout, and an E902
  diagnostic printing both field sets. The trigger is debug-only, like the panic hook:
  `CHRONOTARY_TEST_BRIDGE_SHIFT=1` makes the CLI call the `cfg(debug_assertions)`
  `ask::decide_with_shifted_bridge`, which replaces the left bridge day rule with
  `Last(Tue)` before the cross-parse; release builds have neither the env read nor the
  function.
- `ask.rs` is 725 lines (main code plus the E902/W010 unit tests), above the 400-line
  smells target; `cargo xtask smells` reports it warn-only. No clean-room core file was
  opened and `text.rs` was not edited.
### P-011 — Quartz parser (MOD-05 S1-S4, E045)

- `dialect_quartz.rs` implements the Quartz 2.5.2 strict grammar: ASCII upper-casing first,
  SPACE/TAB tokenizer, 6/7 fields, the shared `Cursor` for every number and name, wrap
  fills with per-field modulus, per-field step limits (59/59/23/31/12/7; year has none),
  `L`/`L-n`/`nW`/`LW`/`L-nW`, `dL`/`d#k`/`L` alone, exactly one `?`, and the year field.
  `dialect.rs` dispatches `Dialect::Quartz` to `parse_quartz`; Spring stayed E034 until
  ST-6 routed it to `parse_spring`.
- E045 is checked after the name shape (E015) and before the value range/step checks
  (`EC-QZ-071..074`); the hint prints the numeric form and `MON-FRI/2` gets the literal
  "Quartz ignores the step after a name: this would run every weekday" message.
- **W003 and the missing warning channel.** MOD-00 §5.3's `Schedule`/`SyntaxFlags` has no
  warning list, so the parser records the unbounded-year W003 as a `ParseNote` with
  `LintId::CP017` ("Quartz stops at its own start year + 100...") and exposes
  `pub(crate) fn year_horizon_warning(schedule, load_year) -> Option<Diagnostic>`
  (`WarningCode::QuartzMaxYear`). The explicit-year case (EC-QZ-077) needs the JVM load
  year, which core cannot read (no clock); P-030's CP017 lint has `now` and covers it.
  This is the one deviation from MOD-05 S3's "year field + W003"; the plan owner should
  say whether a warning field is wanted in the IR.
- **T-05-090 generator restriction.** Full-EBNF generated Quartz expressions round-trip
  through `to_dialect_text` except when minute/hour are full sets written without a
  leading `*` (e.g. `/1` or `0-59`): the canonical key encodes the cronie DST class from
  `first_char_star`, while the Quartz renderer writes a full set as `*`. The property
  generator therefore keeps minute and hour star-headed and generates the rest of the
  EBNF freely. This is a MOD-02 canonical/renderer mismatch, not a parser bug; recorded
  for the plan owner.
- T-05-101 / EC-QZ-069: only the Quartz half (3rd Friday + CP012 note) was tested before
  ST-6 shipped the Spring dialect (T-05-080/081 and the Spring CP012 silence test now
  cover that half).
- EC-QZ-047..054, 058..060, 078, 079 are next/count rows owned by MOD-09 and are not in
  `fixtures/edge/quartz.toml`; parse-level rows (incl. EC-QS-002/005/010 and EC-IR-006)
  are. The CLI edge driver passes all rows.
- Small shared changes: the vixie `bits*` helpers became `pub(crate)` for reuse; the
  stale `#[expect(dead_code)]` on `YearSpec::new_set` and `weekday_from_dialect` was
  removed because the Quartz parser now calls them. `T-02-006` (Quartz year 1969 E032)
  is green in `dialect_quartz` tests.
- CK-05-1 and CK-05-3 are deferred per A-52 R-2 (P-018 and P-032); CK-05-2 is green.
### P-012 — oracle query generation and Python harness (MOD-17 §13 S1-S2)

- Query records follow MOD-00 §8.3 and add the provenance keys `evidence`, `derivation`
  and (optional) `cites`, in the NN-17 spirit. `tags` and `probes` remain as specified.
  The harness and the future comparator ignore unknown keys. All generated rows carry
  `evidence = "spec"` and `cites = ["R-06"]`; their `derivation` says which SplitMix64
  stream row or which EC/DIV reason produced the query, never an expected answer.
- `qid` is `Q-<set>-<6 digits>`. At seed `20261218` the generator prints 3,000 vixie,
  2,000 k8s, 2,500 quartz, 4,112 dst, 1,500 accept and 200 rare rows (13,312 total);
  witness rows are included in those totals. The dst set is 4,104 grid rows plus 4 EC
  extras and 4 witnesses. MOD-17 §18.2 estimated 4,056 because it assumed one
  `Pacific/Apia` transition in 2011; tzdata 2026f has three (two DST changes and the
  skipped day), so the grid is 168 × 24 + 3 × 24 = 4,104. This is recorded in
  `docs/DIVERGENCES.md`; the comparator asserts the manifest count, not the plan number.
- The quartz set includes `EC-QZ-079` at the request of the P-014 work:
  `0 0 9 15W,LW * ?` from `2027-01-01T00:00:00Z`, `next` 24, tagged `ec:EC-QZ-079`
  (qid `Q-quartz-000004`). Its derivation records the Quartz 2.5.2 measurement (23
  firings in 2027, no 2027-05-31; the 24th is in 2028). Its foreign answer arrives with
  the Java harness step; it is not copied from Chronotary.
- The Python harness writes one answer file per binding oracle id under
  `fixtures/oracle/answers/<oracle>.jsonl`. croniter's two profiles share one file and
  are distinguished by the additive `profile` key
  (`croniter:day_or=1,cron_bug=1`, `croniter:day_or=1,cron_bug=0`); cronsim uses
  `profile = "cronsim"`. MOD-00 §8.3 does not list `profile`; adding it was the
  smallest way to keep one file per oracle id while preserving both croniter profiles.
- Each answer file starts with a `kind = "manifest"` line (oracle, version, runtime,
  `oracle_tzdata`, script/requirements/query SHA-256, sets, profiles, `generated_utc`,
  `elapsed_ms`). `fixtures/oracle/manifest.json` is an object with schema
  `chronotary/oracle-manifest/v1`: the six query files with row counts and SHA-256, the
  combined `queries_sha256`, and an `oracles` array that augments each manifest line with
  `answer_file`, `answer_lines` and `answers_sha256`. The combined query digest is taken
  over the six files concatenated in alphabetical set order
  (`accept,dst,k8s,quartz,rare,vixie`); the current value is
  `f2c62737cb43becafccef290dfed50cb85f8fa8854145661463511b1d3ae9984`.
- Probed with the pinned environment (CPython 3.14.6): cronsim 2.9, croniter 7.0.0,
  python-dateutil 4.0.0 and tzdata 2026.6 (`IANA_VERSION` 2026f). Both oracles' `next` and
  `prev` are exclusive at a matching anchor (U-03 closed). croniter `match` uses 60 s
  precision for five fields and 1 s for six/seven fields; six/seven fields are read
  seconds-first. On the 2027-11-07 New York fold, cronsim repeats `0 * * * *` and runs
  `0 0-23 * * *` once; croniter 7.0.0 repeats both (its fixed-job definition does not
  suppress the repeated hour). croniter is a cross-check, not a DST authority; the probe
  is recorded in `docs/DIVERGENCES.md`.
- CK-17-1 (1,000 vixie queries through both Python oracles): cronsim 505 ms for 1,000
  answers, croniter 2,071 ms for 2,000 answers, 2,576 ms total, exit 0. The full run took
  cronsim 4,147 ms (13,312 answers) and croniter 21,815 ms (26,624 answers); the
  committed answer files are about 13.0 MB, within the 30 MB budget. The harness
  self-test prints `oracle self-test: OK (12 checks)`. Answer JSONL is written as LF
  bytes, not through Windows text mode, so the committed file hashes are stable.

### P-013 — GitHub Actions and robfig/Kubernetes parsers (MOD-04 S1-S3)

- `dialect_gha.rs` implements the five-field GitHub Actions grammar: ASCII-space fields,
  names, `N/s` steps, lists, POSIX/Vixie first-character `*` day combine (DIV-GHA-01),
  `?`/`L`/`W`/`#` as E020, `@` macros as E023, TZ prefixes as E021 and the actionlint
  zone refusals as E101 (DIV-GHA-02). The `timezone:` row hook and the DST rows
  EC-GHA-012/013 stay in P-016.
- `dialect_k8s.rs` implements robfig v3.0.1 `ParseStandard`: the descriptor table,
  `FieldsFunc(',')` empty-item dropping, Unicode White_Space splitting, star-head
  range ignoring, Atoi `+` numbers, `N/s` ranges, star-bit clearing for steps > 1,
  bounds/reversed/step checks in robfig's order, DOW 0-6 and the CP016 notes
  (DIV-ROBFIG-01). `parse` dispatches `Dialect::Gha` and `Dialect::K8s`.
- `flags.tz_prefix` records a `TZ=`/`CRON_TZ=` prefix for both `k8s` and the `robfig`
  alias. `--dialect robfig` is `Dialect::K8s` with `Runtime::Robfig`; the K8s CP010
  lint itself belongs to MOD-14. `parse_k8s` keeps the `validate_k8s` parameter for
  the MOD-04 contract; the parser currently has no lint registry to attach CP010 to.
- **Zone lookup is deliberately absent.** A well-formed non-empty, non-`UTC`, non-`Local`
  prefix zone is stored as `ZoneSpec::Iana` without validation, so `TZ=Asia/Tokyo`
  parses and EC-K8S-014/015 are green. The E100 rows EC-K8S-017 and EC-K8S-042, the
  path/`..` zone checks and the `timeZone` regex are P-016 work. `TZ=Local` (E101) and
  missing-space prefixes (E033) do not need the zone table and are implemented here.
- **W002 is not emitted yet.** Lower-case GHA month/day names are accepted (T-04-009),
  but `parse` returns only `Schedule` on success and the IR has no warning channel; the
  W002 observation must be attached when warning plumbing exists.
- **EC-GHA-014 is core-tested, not a parse fixture.** The parse fixture driver has no
  `--tz` field and the CLI is frozen for this prompt, so T-04-014 drives `ParseOptions`
  directly. The fixture file has 95 rows: 31 EC-VIX, 5 EC-MAC, 6 EC-LEX, 5 EC-POSIX,
  15 EC-GHA and 33 EC-K8S.
- CK-04-2 is green: `parse --dialect k8s 'TZ=0'` prints E033 and exits 2. CK-04-1 needs
  the `eq` command, which is not built until P-008; per A-52 R-2 it is deferred and
  recorded in docs/GATES.md.
- Deferred test ids: T-04-012/013 (P-016 S5), T-04-036/076 (P-016 E100 lookup),
  T-04-037..039/064..066 (P-016 `@every`), T-04-052/067/068 (P-018 next/count) and
  T-04-061 (robfig differential fixtures, P-014/P-015).

### P-008 / G-03 — certified UTC/fixed decider, eq/never and selftest skeleton

- The slice is MOD-10 S1-S3 + S7: the decider in `core/src/decide` (evidence, source, UTC
  and fixed-offset signatures, witness, refusals), CLI `eq`/`never` and the `selftest`
  skeleton. It uses the core `Certifier`/`CertifyError` and the engine
  `OracleCertifier`; the certification path is `certified_from:"ir"` in the JSON witness.
- Scope is fixed offsets only: zoned decisions and EC-DEC-005/016 zone variants are
  P-019; S4/S5/S6 (zoned, span, rare) and P-018 `next` are not implemented here. The
  CLI `eq`/`never`/`selftest` are the P-008 vertical slice; `engine::ask` and the
  `--certify-trace`/cross-parse CLI remainder stay P-016T.
- The witness is the first difference at or after `from` on the cyclic 146,097-day grid,
  with the UTC/fixed-offset day signatures; `eq` exact is the period proof. The CLI
  not-equal result is exit 1, `never` is exit 3 and `--no-certify` marks the witness
  uncertified. The JSON key-set test is intentional: `serde_json`'s default map orders
  keys, so the shape check compares the sorted key set, not object order.
- The selftest skeleton reports `chronotary 0.1.0; tzdata 2026f`, `cases: 106/106 ok`,
  `differential: 12/12 agree (seed 0xC0FFEE2026)` and ends `selftest: OK (118 checks)`.
  The full selftest is P-032. The G-03 acceptance commands are recorded in
  `docs/GATES.md`; the gate was reached at 13:13 IST on 2026-12-19 (1 h 43 late).
### P-016S - MOD-04 zone hook and `@every` (P-016 remainder)

- `@every` is parsed in `dialect_k8s.rs::parse_go_duration` and lowers to
  `Trigger::Anchored { period_seconds }` with a CP020 parse note. The grammar follows
  MOD-04 section 18.2: there is no day unit (`1d` is E006 with the `24h` hint), a bare
  number needs a unit, fractions are truncated to whole seconds, the result accumulates
  in `i128` and is E008 above the i64 nanosecond bound, and intervals below one second
  (zero and negative included) clamp to one second.
- GHA zone validation runs the actionlint form check first (`""`, `Local` and bare `UTC`
  in any case are E101 with the `Etc/UTC` hint), then `tz::lookup` (unknown names E100,
  accepted names stored as the canonical `ZoneSpec`). No zone stays
  `Schedule.zone = None`, so `EvalCtx::for_schedule` uses the runtime-default UTC zone
  and selects the `utc` row; a zoned GHA schedule selects `gha-tz` through `default_row`.
  `Etc/UTC` is accepted and, being a fixed zone, resolves to the `utc` row.
- K8s `TZ=`/`CRON_TZ=` zones are validated against the bundled tzdb. `Local` remains E101
  with the `spec.timeZone` hint and a missing ASCII space remains E033. EC-K8S-042 and
  MOD-04.3 require E100 for `TZ=0` and `CRON_TZ=UTC0 * * * * *`; `tz::lookup("UTC0")`
  classifies that shape as a POSIX TZ string (E101) under MOD-08 section 18.3 A.4. The
  K8s prefix path therefore maps every non-`Local` lookup failure to E100 (keeping any
  suggestion hint); it never reads a zone file or the environment.
- The optional `tz` field in the parse fixture driver is an internal test-helper change
  (R-4) so EC-GHA-012/013/014 can be fixture rows. Their DST assertions stay in the core
  tests T-04-012/013 because `next` does not exist yet.
### P-017 - DST truth table

- `fixtures/dst/truth_table.jsonl` is transcribed from the R-05 §2.6.2 table
  (tzdata 2026f; zic -b fat + zdump -v in research, independently re-derived with
  CPython zoneinfo). It has 163 rows: 81 gap, 79 fold and 3 no-offset-change rows
  for the 14 zones with 2024-2030 transitions. The 4 control zones of R-05 §2.6.2
  are asserted empty by T-08-051. No value was produced by running Chronotary.
- `fixtures/dst/policy_cells.toml` carries the six shipped policy rows and 45
  resolve cases. Expected instants are `wall - o0`, `wall - o1` or the transition
  `T`, with the offsets and the policy cell in each `derivation`.
- The jiff-tzdb 2026f bundle is rearguard-form (positive DST for Dublin and
  Casablanca) while R-05 §2.6 uses vanguard negative DST. Offsets agree; the isdst
  bit differs at Casablanca 2026-09-20T01:00Z. Because the policy rule reads jiff
  `is_dst`, `cronie.sys` fixed resolves to FoldFirst (00:30Z) there and case
  P017-017 records that. The alternative (vanguard system tzdata, no flip, hence
  RuntimeDependent) is raised in NOTES-FOR-HUMAN; production code is unchanged.
- The `cronie.sys` fold-large cell (O >= 182, Both) is unreachable in tzdata
  1970-2030: the only such fold, Vostok 1994-01-31T17:00Z, has standard time on
  both sides, so the isdst-only rule returns RuntimeDependent first. The cell is
  pinned by the row table and by unit tests at O = 181 and 182; the Vostok cases
  (P017-014/015) assert RuntimeDependent.
- New boundary unit tests in `tz/resolve.rs` pin cronie G = 179 / 180 and
  O = 181 / 182 (A-52 Q-09). No production behaviour changed in P-017.

### P-019R — release workflow, deploy gates and fixture-flip check

- `release.yml` follows DEPLOY-PLAN §12.2 with the A-45 macOS legs included:
  `aarch64-apple-darwin` native and `x86_64-apple-darwin` cross on `macos-latest`.
  The attestation action is `actions/attest-build-provenance` at the H0-8 pin
  (`4d101475d8b20a2381f78447822ac1eab6504dd8`, `v4.2.2`). No tag or release was created.
- The SBOM is **not** added: CycloneDX SBOM is OVERDRIVE OD-09 (P-078) and A-51 says
  unshipped OVERDRIVE surfaces are absent (no file, job or claim). It is recorded as
  deferred, not green.
- `check-workflows` enforces: every remote `uses:` is a 40-hex SHA with a non-empty tag
  comment (local `./` reusable workflows are allowed); workflow-level permissions are
  exactly `{ contents: read }`; `${{ inputs.* }}` never appears in a `run:` script; an
  archive extraction has an earlier `sha256sum -c` (or `shasum -a 256 -c`) in the same
  job (a checksum step may precede the unpack step, as the planned liveness job does);
  the `pages` job needs test/lint/xtask/selftest/site (and release when present),
  gates every need on success (release may be skipped), requires the push event and the
  `startsWith(github.ref, 'refs/tags/v')` clause, and allows only `refs/heads/main` or a
  tag ref; the `release` caller job is tag-only, needs the five green jobs and has the
  three write permissions; `publish` has the attestation step and exactly the three write
  permissions; `build` does not widen permissions; `release.yml` names all four targets.
- The `pages` job in `ci.yml` was widened to `needs: [test, lint, xtask, selftest, site,
  release]` with release allowed to be skipped, matching DEPLOY-PLAN §12.1. The `site`
  job body is untouched for P-009/P-042.
- `check-fixture-flips` resolves its base as `--base REV`, else on a PR
  (`GITHUB_BASE_REF`) `git merge-base HEAD origin/<base>`, else `HEAD~1`; a first commit
  has no base and prints OK. It reads rows with `git show <base>:<file>`, parses both as
  `toml::Value`, and requires a changed `expect` to carry an added or changed
  `revised = "<reason>"`. Values are shown with `toml::Value`'s Debug form because the
  pinned `toml` features do not enable `Display`.
- The workflow and fixture checks are CI steps in the new `xtask` job; `check-fixture-flips`
  compares against the previous commit on push and the merge base on a pull request.

### P-009 / INN-07 — wasm slice, hashed site layout, boot.js and web-check

- `crates/chronotary-wasm` is the P1 wasm slice: `version()` and `decide(req)` for
  `op = "eq"` and `op = "never"`. The boundary is JSON strings (16 KiB cap → E002;
  malformed JSON, unknown keys or a missing right side → E302; negative `now_ms` → E111),
  schedules parse through core, and `eq`/`never` call the P-008 `decide_eq`/`decide_never`
  with the engine `OracleCertifier`. `engine::ask`, `explain`, `lint`, `translate`,
  `occurrences` and the full page are not part of this slice (P-016T/P-040).
- The decide, never, version and error documents moved to `core/src/json.rs` behind the
  `serde` feature, and the CLI eq/never/version/error paths serialize the same structs.
  The A-43 dev-dependency `chronotary-cli → chronotary-wasm` is added for T-19-007 in
  `crates/chronotary-cli/tests/it/wasm_parity.rs`: the test compares
  `chronotary eq ... --format json` (without the final newline) with
  `chronotary_wasm::decide(REQ)` byte for byte; the never form is checked the same way.
- `cargo xtask wasm --site out/site` checks the `wasm-bindgen` CLI version against
  `Cargo.lock` (EC-WASM-001), builds `chronotary-wasm` with
  `--target wasm32-unknown-unknown --profile wasm`, runs `wasm-bindgen --target web
  --no-typescript`, and writes `b/<asset_hash>/` (first 16 hex chars of SHA-256 over the
  sorted `<sha256>  <path>\n` lines), `build.json` (`chronotary/build/v1`), the stable
  `index.html`, `boot.js` and `_headers`. `web-check` refuses a missing referenced path,
  an external URL in a script/link/img, a CSP/referrer mismatch, the banned DOM sinks in
  any shipped JS, a missing boot guard or unsupported-browser message, and the wasm/site
  size budgets. The `ci.yml` `site` job replaces the G-01 placeholder; until P-042 it
  runs no `facts` and writes the fixed one-line `out/notes.md`.
- **U-D6:** Chrome on `ubuntu-latest` is not verifiable from this Windows lane; the first
  CI deploy-smoke remains the check. **U-D7:** verified locally with Chrome 159 headless
  (`--headless=new --no-proxy-server --virtual-time-budget=15000 --dump-dom` on a local
  server over `out/site`): the DOM contained `<body ... data-ready="1">` and the footer
  filled from `build.json`; the ubuntu-latest run remains the final confirmation.
  **U-D8:** verified by `cargo xtask web-check out/site` on the first build: the
  wasm-bindgen 0.2.130 `--target web` glue contains none of `innerHTML`, `outerHTML`,
  `insertAdjacentHTML`, `document.write`, `eval(`, `new Function`.
- Local deploy-smoke rows 1-4 (a static server over `out/site`) passed: the served
  `build.json` commit equalled local `HEAD`, the served `build.json` equalled the artifact,
  the wasm Content-Type was `application/wasm`, and the served wasm SHA-256 equalled
  `build.json` `wasm_sha256`; every listed artifact asset also matched its recorded hash.
  No push or Pages deploy is done from this lane (NN-19).
- Workspace verification: `cargo test --workspace --locked` passed 509 tests (core 397,
  CLI 27 unit + 38 integration, oracle 22 + 5, engine 2 + 5, wasm 8, xtask 5); clippy,
  `fmt --check`, the doc gate and `xtask check-deps` are green. The wasm build prints a
  non-fatal `wasm-bindgen` warning that the `target_features` section is missing because
  the workspace release profile strips symbols; the size budget and `web-check` pass.
### P-015 — oracle comparator, first half (MOD-17 S5)

- **Commits:** `ee8d44f` (`fix(core/vixie)`), `cd5275b` (`test(core): per-runtime
  differential against foreign oracles`); the docs commit adds this record.
- **Test-only dev-dependencies.** `chronotary-core` gained `serde_json` and `sha2` as
  dev-dependencies (both already workspace-pinned and present in `Cargo.lock` through
  xtask/cli). The integration comparator reads JSONL and checks the committed fixture
  hashes; the plan's literal CARGO-MANIFESTS §2 dev list did not name them. Core's
  normal dependency graph, the parsers' semantics and the committed answers are
  unchanged. The integration-test `main.rs` also allows `clippy::disallowed_methods`
  for its fixture reads; production core remains I/O-free.
- **Manifest aggregation fix.** `fixtures/oracle/manifest.json` gained the
  `robfig-v3.0.1` and `quartz-2.5.2` entries from each answer file's own manifest line
  plus its answer-file hash and line count. P-014 committed the answer files but did not
  add them; the answer files are byte-identical.
- **Membership definition.** The comparator runs core's public `parse` with the profile
  mapping, then checks each oracle `ok` instant under the profile's DST row. A normal
  wall time must be in the parsed DaySet x TimeSet and `tz::resolve` must produce the
  instant; gap answers are also accepted when a matching gap wall time resolves to the
  transition instant under the row (the cronie AtTransition case). The day-rule match
  uses the independent `chronotary-oracle` matcher on the same parsed IR because
  `cal::DaySet` is crate-private at P-015; the TimeSet is the parsed bitsets. This is
  still a membership check, not a `next` generator.
- **Profile scope.** robfig maps to k8s/k8s (row `k8s`), quartz to quartz/quartz (row
  `quartz`), cronsim to vixie/cronie (row `cronie.sys`), croniter `cron_bug=1` to
  vixie/cronie and croniter `cron_bug=0` to posix/posix. Both croniter profiles compare
  only the UTC subset; the 22,690 non-UTC rows (11,345 per profile) are
  `not-computable` (`out_of_scope`), never agreement.
- **Measured result.** 44,436 answer rows: agree 18,551, ruled 2,991, mismatch 0,
  not-computable 22,894 (out-of-scope 22,690; crashed 6; skipped_tzdata 198). Core exit
  classes: 0 = 27,838, 2 = 16,591, 4 = 7. CK-17-2 robfig k8s: 2,000/2,000 agree in full on
  acceptance + UTC membership; 1,998 rows carry a deferred list comparison for P-018.
- **Quartz.** The 17 quartz membership failures are `prev` answers for W schedules
  (Quartz getTimeBefore binary search with the QZ-Q16/QZ-Q17 W bugs), ruled DIV-QZ-16.
  All 198 Europe/Dublin quartz rows are `skipped_tzdata` (JDK tzdb 2026b vs core 2026f),
  per the parent's direction; they are not agreement. `Q-quartz-000004` (EC-QZ-079)
  membership agrees for its 24 returned instants; the jar's missing 2027-05-31 is the
  DIV-QZ-32 list case, asserted by `quartz_ec_qz_079_loses_may_31_per_div_qz_32`.
- **cronsim/croniter rulings.** The measured parse/status differences are documented
  and selected in `fixtures/oracle/divergences.toml`: N/step (DIV-STEP-01), six/seven
  fields (DIV-SIX-01), croniter default vs strict POSIX (DIV-CRONITER-01), equal and
  reversed ranges (DIV-RANGE-01/02), Quartz extras (DIV-EXTRAS-01), cronsim NBSP
  (DIV-CRONSIM-01), impossible DOM (DIV-CRONSIM-02), missing macros (DIV-CRONSIM-03)
  and the 24-hour Apia gap (DIV-CRONSIM-04). Each carries a citation; no mismatch was
  hidden.
- **Core vixie fix.** The comparator found that uppercase `WED` was refused with E020
  because `parse_item` tested the single-letter Quartz `W` before reading a name. R-01
  makes names case-insensitive and EC-VIX-014 expects `MON-FRI` accepted. Fixed in a
  separate `fix(core/vixie)` commit with a unit test for `WED` and `WEDNESDAY`; the 25
  rows are kept as comparator evidence (21 cronsim, 4 croniter `cron_bug=1`). No
  answer was edited.
- **Plan finding (cronsim Apia).** For `0 12 * * *` on 2011-12-30, cronsim 2.9 returns
  the transition instant `2011-12-30T10:00:00Z` (local 2011-12-31 00:00), while the
  cronie.sys row skips gaps of 180 minutes or more. EC-ORX-008's "agree" wording does
  not hold for cronsim on this gap; the 9 dst rows are ruled DIV-CRONSIM-04 and the
  finding is in NOTES-FOR-HUMAN.md.
### P-031 — scanner and reporters (MOD-15 S1-S6)

- **Local types while P-030 is absent.** `chronotary-scan` defines `SourceMeta`,
  `SourceKind`, `LineEnding` and the SARIF rule metadata locally in `meta.rs` because
  core's lint API and `rules()` accessor are not merged. SARIF still lists all shipped
  P0/P1 CP rules plus SC001..SC012 in id order; the rule list will switch to core
  `rules()` when P-030 lands. `scan` emits SC findings only; CP lint findings, CP013
  collisions and CP029 are deferred.
- **A-52 non-string cron.** Followed A-52 Q-11: a non-string `cron:` value is SC004,
  carrying EC-SCAN-037's "expected 5 fields, found 1" text and the quote hint. This
  intentionally differs from EC-SCAN-037's E005 wording because A-52 has precedence.
- **Recheck.** The scan crate implements the MOD-15 `Recheck` trait and keeps its
  production graph on core only. The integration-test double wraps
  `chronotary_engine::cross_parse`; `chronotary-engine` and `chronotary-oracle` are
  dev-dependencies only (MOD-00 section 4 allows `scan` to depend on them "except dev").
  `xtask check-deps`'s `allowed_dev` table was extended to those two dev edges. An
  `Err` from the double becomes `ScanError::Mismatch` (exit 7) and takes precedence over
  findings already collected; `OracleRejected` is the W010 path, not a mismatch. The
  CLI's real implementation arrives in P-032.
- **Trap repo.** `examples/trap-repo` and `examples/clean-repo` are re-typed from
  TRAP-REPO-SPEC; `nightly.yml` places `30` at line 5 column 15 as in MOD-15 section 18.6.
  The exact CP totals (16 at P0, 22/21 with P1) are deferred to P-030.
- **Unknown `CRON_TZ` scoping.** An unknown `CRON_TZ` now withholds every following entry
  until a later assignment gives a known zone (or clears the variable), not only the
  first entry; this matches EC-SCAN-038's "entries below it are not linted".
- **A-49 additions.** Tests cover the 4,096-document cap (4,096 parses, 4,097 is SC005),
  the first `{{` position of a templated Kubernetes file, `spec.concurrencyPolicy`
  extraction on top-level and `List` items, the JSON `fingerprint` and `schedules[]`
  inventory, percent-encoded paths on every OS, and the trap repo's scanner rows.
- **SARIF schema.** `fixtures/schema/sarif-2.1.0.json` is the official 2.1.0 schema
  (OASIS, draft-07); T-15-031 validates the clean report and T-15-049 the trap report.
- **Smells.** `cargo xtask smells` exits 0 and reports the scan files over 400 lines and
  the two R-5 `tests/it` files; `Recheck` is the expected single-implementor trait until
  the CLI implements it.

### P-018 — occurrence engine, CLI next/prev/list/count and oracle next

- `occur/` implements MOD-09 S1-S5: field-jumping `TimeSet`/`SodSet`, constant-offset
  next/prev, zoned next/prev with an ordered buffer, dedup and the Theorem 2 horizon,
  anchored triggers, and exact UTC/fixed/zoned counts. The zoned count uses per-day
  arithmetic on normal days and resolves only the gap/fold wall intervals; N15 is
  3,155,673,600 and N16 is 3,155,313,600.
- `EvalCtx::for_schedule` takes the zone from `Schedule.zone`, the row from `policy` or
  `default_row`, and returns E200/E201/E202 for nondeterministic, reboot and unanchored
  schedules. `next_with_reason`, `contains`, `iter` and `count` are re-exported at the
  core root.
- **Limits:** the library default `max_window_years` is 400 per A-31; the CLI constructs
  its own limits with `max_count = 100,000` and `max_window_years = 100`. The 400-year
  `count` test T-09-036 passes with the CLI limit and the library count exposes 97.
- **`@every` parser:** the k8s/robfig parser now handles `@every` Go durations (MOD-04
  S4, which was missing on this tree). It implements the §18.2 grammar, truncation,
  the 1 s clamp, the negative-duration CP020 note and the E006 hints for `1d`, a missing
  unit and trailing text. This was required for EC-OCC-020/021 and the CLI `--anchor`
  tests.
- **Runtime-dependent count/list:** core `count` returns E205 when a counted instant needs
  an uncited row; the CLI prints RUNTIME-DEPENDENT and exits 9 unless `--strict` (E205,
  exit 8). `list` keeps the occurrences and exits 9; `next`/`prev` print the occurrence
  with `runtime-dependent here: <reason>` and exit 0 (or E205 with `--strict`).
- **CLI text output:** UTC occurrences print the RFC 3339 UTC timestamp; a non-UTC zone
  adds the local timestamp and offset. JSON follows MOD-00 §8.2; `dst_note` is an object
  with `kind` and `row`/`reason`. `--now`, `--from`, `--to` and `--anchor` accept RFC
  3339, local civil times with `--tz` (E112 for gap/fold) and date-only values.
- **Not implemented here:** W012/catchup starts (P-041b), `Once`/ST-3, `--policy` CLI
  what-if (P1 S6), and the MOD-17 foreign-oracle next comparator (P-015 is not merged on
  main). `EC-OCC-013/014` what-if rows are tested through the core policy row.
- **Tests:** T-09-001..042 are present; `missing_tests.py 09` reports 39/39. T-05-047..059
  and T-05-100 are present (`missing_tests.py 05` 68/71; remaining T-05-091 differential
  and T-05-110/111 W011 engine-bug rows belong to P-015/P-041b). T-11-032 is implemented
  as the core oracle differential test instead of editing the unmerged P-008 selftest.
- **Smells:** `occur/mod.rs`, `occur/timeset.rs` and `occur/count.rs` exceed 400 lines
  because their tests or helpers live next to the code; the new R-5 test files are listed
  in `docs/ARCHITECTURE.md`.
### Q-2 b/c/d/e — INN-05 evidence, INN-06 earned divergences, INN-09 anti-laws and SOUNDNESS

- **Lane and base.** Work is only in `D:\co26\lane19`, branch `lane19` at `ee7b134`
  (the main commit at the start of the lane). `CARGO_TARGET_DIR` was
  `D:\co26\target-lane19`. No production code, parser, core behaviour or fixture
  `expect` changed. No plan file was edited.
- **INN-05 files.** `crates/chronotary-core/tests/it/fixture_evidence.rs` carries the
  all-op fixture loader, the evidence-class/citation/derivation lint, the area floor,
  the computed evidence profile, and bounded oracle triangulation of `hand` decision
  rows. `T-18-140..144` have synthetic bad-input tests (temporary TOML for the loader,
  phrase and area-floor cases) and real-fixture checks. `T-18-148`'s
  `foreign:<id>`-must-be-in-the-manifest rule is enforced by the same lint.
- **Triangulation scope.** The plan's `audit::relate` (P-041) is not in this lane, so
  the oracle recomputation of `hand` `eq` rows compares oracle fire sets over a bounded
  400-day window from `now`; a `not_equal` row must differ at its witness. `never` rows
  use the same bounded oracle fire-set window. Current hand decision rows are
  `EC-DEC-007/008/010/042/043/048/011/012` (8 cross-graded). A `hand` row with another
  triangulation op fails loudly until its oracle recomputation is implemented; no such
  row exists today. A mismatch prints the row id, both oracle values and the derivation.
- **Evidence metadata fixes.** Existing expectations were not touched. Four parse rows
  were reclassified from `hand` to `spec` with their existing research citations so
  every area with five or more rows has a non-hand row: `EC-MAC-001` (`R-01 2.5`),
  `EC-LEX-001` (`R-01 2.1`), `EC-POSIX-001` (`R-01 Q53`, `A-52 Q-08`) and `EC-GHA-001`
  (`R-02 G7`, `R-02 G8`). `EC-DEC-029..031` (see INN-09) make area `DEC` non-hand.
  The derivations of `EC-DEC-042` and `EC-DEC-011` gained the citation `R-05 2.1`
  (they already argued from Lemma P); no expected value changed. The computed profile is
  printed by the INN-05 test as
  `rows=178 (foreign:quartz-2.5.2=7, foreign:robfig-v3.0.1=1, hand=158, spec=12); hand cross-graded=8`.
- **INN-06 files.** `crates/chronotary-core/tests/it/oracle_rulings.rs` adds dead-ruling,
  double-excuse and link checks. The P-015 comparator now caches its report
  (`shared_report`) and uses the shared `matching_ruling_ids`/`single_excuse` helper.
  `T-17-024..027` each have a synthetic bad-input test: a ruling with zero uses is a
  "dead ruling"; two selectors matching one key are a "double excuse" naming both; a
  `links.ec` id with no edge fixture row is a "broken link"; a linked `T-…` id in
  `docs/DIVERGENCES.md` with no test function fails; and a `runtime-dependent` ruling
  whose policy row does not print RD fails. `EC-ORX-015..018` are covered. The docs and
  machine files also pass a check that no EC id is expected both accepted and refused.
- **INN-09 files.** `fixtures/edge/decide.toml` gains new rows `EC-DEC-029..031` (no
  existing row changed): `evidence = "spec"`, non-empty `cites`, `now =
  "2026-12-18T18:00:00Z"` and `certified = true`. `crates/chronotary-cli/tests/it/anti_laws.rs`
  adds `T-18-125..127`. AM-01 and AM-03 run through the CLI `eq` path and print the
  expected certified witnesses. AM-02 is proven now by the independent oracle at
  `2027-11-07T06:00:00Z` and by the core wildcard/fixed parse classes; the end-to-end
  CLI `eq` path for a zoned pair is blocked on P-019's zoned decider (`E101` today) and
  is not claimed as green here.
- **T-11-030 exposed by SOUNDNESS.** The oracle's policy rows said `T-11-030` compares
  them "once core's table exists", but the test was absent. This lane adds
  `crates/chronotary-core/tests/it/policy_rows.rs` /
  `t_11_030_policy_rows_agree_between_core_and_oracle`, comparing id, runtime, gap and
  fold cells, thresholds and citations field by field. No policy value changed.
- **P-034 coordination (no duplicate claim).** `xtask/src/docs_check.rs`,
  `xtask/src/check_history.rs`, `xtask/src/main.rs`, README markers and `ci.yml` are
  owned by active P-034 lane 18 and were **not** edited; none of those files/commands
  exists in lane 19 at `ee7b134`. P-034's `cargo xtask docs-check` owns the marker
  registry (`oracle_count`, `oracle_names`, `oracle_table`, `oracle_agree`,
  `oracle_lines`, `div_count`, `agree_unruled`, `evidence_profile`, plus the MOD-21
  counts), marker rewriting/`--verify`, generated `ERROR_CODES.md`, `DST_POLICY.md`,
  `CLI.md`, `SUPPORT_MATRIX.md`, `EXPECT_CHANGES.md`, `check-history`, and the CI job.
  This lane adds no xtask command, writes no marker and claims none of those. The
  INN-05 module computes the evidence profile for tests only and prints it; P-034 can
  reuse that computation if useful, but the marker remains P-034's claim.
- **SOUNDNESS.** `docs/SOUNDNESS.md` carries the MOD-10 soundness argument with the
  current status of each theorem (UTC/fixed implemented; Theorem 2/zoned, finite spans
  and `rare` not in this lane), the required "What certification trusts" paragraph and
  its current INN-02 status, named refusals, the evidence/divergence/anti-law checks,
  and the list of plan items that are not merged here. It is prose for human review; no
  production or plan claim was upgraded.
- **Smells note.** The new files sit under `crates/*/tests/it/`, an R-5 allowed place;
  `cargo xtask smells` will list them as not in MOD-00 §4, like the existing
  `edge_driver.rs`; it is warn-only and exits 0.
- **P-020 EC-TR-008 expected text (R-3).** MOD-12 §8 and EC-TR-008 print
  `0 0-2,22-23 * * 1-5` for quartz→gha `0 0 22-2 ? * MON-FRI`, but MOD-02 §3/§18.4
  fixes the renderer rule: runs are written as ranges only for three or more
  consecutive values and are listed otherwise. The derived value is
  `0 0-2,22,23 * * 1-5` (hours {0,1,2,22,23}, weekday 1-5); the two values differ
  only in the spelling of the two-value run and fire identically. The translator
  keeps `to_dialect_text` unchanged and the test uses the derived value. Both values
  are recorded here for the next gate report.
- **P-020 fixture evidence for EC-TR-027/028.** Both rows are `evidence = "hand"`.
  EC-TR-027's plan cell names `foreign:cronie-57c2913`, but MOD-17.5/cronie-sim
  (Q-2g) is not built in this lane and `T-18-148` rejects a `foreign:<id>` not in
  `fixtures/oracle/manifest.json`. The hand derivation is Lemma F with the 12 first
  Mondays of 2027; the step-size log cites cronie `entry.c:696-698`. EC-TR-028 is
  Lemma E over the same day set. No expected value was copied from a run.
- **P-020 refusal reason and rewrite text.** MOD-12 §18.2 prioritizes `NoLine` over
  `Unsupported`/`Inexpressible`, so EC-TR-023/028/038/039 carry `RefusalReason::NoLine`
  even though the direct render also failed. The CLI prints the reason sentence, the
  certified witness instant and the full no-line proof block. The counterexample text
  says "the rewrite" rather than quoting the rewrite line because
  `TranslateOutcome::Refused` (MOD-00 §5.6) carries only `reason` and `witness`; no
  public contract type was changed to smuggle the text through.
- **P-020 zoned stage blocked on P-019.** CK-12-2 and T-12-010..013/053..055/059 need
  the zoned decider from lane 20, which is not merged into this lane. Core `decide_eq`
  still returns `E101` for an IANA source/target zone, so those checks are not claimed
  green. The fixed-offset shift path is implemented and tested with `+05:30` to UTC
  (the same arithmetic and dates as the Asia/Kolkata rows); CK-12-1 and the UTC/fixed
  rows are green. INN-02 cross-parse is wired for the source and the rendered target;
  a mismatch is E902 (unit-tested), and Quartz `#`/`L` sources are OracleRejected
  (W010), as MOD-00 §5.7 requires until P2-7.


### P-030 — P0 lint rules and the silence matrix

- **P-030 implements all 15 P0 rules in this tree:** CP001, CP002, CP003, CP004,
  CP005, CP006, CP007, CP008, CP009, CP010, CP011, CP012, CP016, CP021 and CP028.
  CP003/CP004/CP011/CP012 (the four P-021 names as "first lints") are fully
  implemented here, including their registry rows, spans, help and tests. P-021
  therefore only adds the MOD-13 explain/why layer and calls the existing `lint`;
  it does not add or replace those registry rows. CP014/CP015 (ST-4) and CP019
  (ST-7) are deliberately absent from `RULES`; CP013, CP017, CP018, CP020, CP022,
  CP023, CP024, CP026, CP027 and CP029 are also absent because they belong to P1/P2
  (P-041b), not P-030.
- **P-030 vs P-021.** The four P-021 rules are not duplicated or left as stubs:
  their `rules/cp00n_*.rs` files and `RuleSpec` rows are the only implementation.
  The public `lint(s, &mut LintCtx)` entry, `LintCtx::for_schedule` and the
  `RuleSpec`/`RULES` table are ready for `explain` to build a context with
  expression metadata and call `lint` without touching the registry.
- **CP014/CP015/CP019 not registered.** `rules()` lists the 15 shipped rules only.
  CP009's help is the UX-11 text naming Kubernetes 1.25+ (beta, on by default; GA
  in 1.27), the 1.24 alpha gate and the "convert it to UTC" fallback. Its first
  sentence says "CronJob has no spec.timeZone..." because `SourceMeta` has no
  metadata name field; the full help is in the finding and registry metadata.
- **CP028 help.** Until the P-020 translator is merged in this tree, the help is
  "Restrict one day field. Check the date inside the job." The full
  `chronotary translate` help from LINT-RULES-SPEC belongs to the tree where
  `translate` exists; P-032/P-045a can tighten the text then.
- **CP007 S `*/5 * * * *` also carries CP008.** CP008's trigger is "gha and the
  minute set contains 0"; `*/5` contains 0. The S row therefore expects CP008 as an
  allowed companion. MOD-14 §18.4's S-companion sentence omits this row; the
  trigger and the no-false-positive rule win, and the companion is recorded in
  `fixtures/edge/lint.toml` with its derivation. CP007 reports the pair with full
  RFC 3339 seconds; the CK-14-2 shorthand writes "09:10Z -> 09:12Z" and the T-14
  tests assert the same instants (`2027-01-15T09:10:00Z -> 09:12:00Z`).
- **CP005/CP006 without `decide_rare`.** P-019 S6 is not merged in this tree, so
  `decide_rare` does not exist. CP006 computes the 400-year day count from the
  existing `DaySet` and the next run through `occur::next`; CP005 computes emptiness
  from the `DaySet`/time set (and finite year spans via `days_in_span`). Both are
  decided over the same exact bitsets; no sampling is used. When the P-019
  `decide_rare`/zoned decider lands, CP006 can call it without changing the rule
  registry or fixtures.
- **CK-14-1 and CK-14-2 are deferred per R-2.** The `lint` CLI subcommand belongs to
  P-032; `cargo run -p chronotary-cli -- lint ...` exits 64 (`unrecognized
  subcommand 'lint'`) and no fake stub was added. CK-14-3
  (`cargo test -p chronotary-core lint::silence_matrix`) is green. The core T-14
  tests cover the same CP003 and CP007 findings and pairs.
- **W007 is a CLI warning, not a lint finding.** CP009 fires only from K8sCronJob
  metadata. A bare `--dialect k8s` expression gets no CP009 from `lint`; W007 is
  emitted by the CLI path in P-032. EC-LINT-033 records the core expectation (no
  CP009) and names W007 in its derivation.
- **Evidence class for EC-LINT-036/037.** `fixtures/oracle/manifest.json` has no
  cronie oracle, so these CP028 rows use `evidence = "hand"` with the arithmetic
  derivations (84+52-12=124 and 53+12-1=64) instead of the plan's
  `foreign:cronie-57c2913`; adding a cronie oracle is P-015/P-016/P-041b work.
- **Type and metadata additions.** `SourceMeta` gains `command: Option<String>`
  (A-52), `SourceKind`/`LineEnding`/`Confidence`/`RuleKind`/`RuleMeta` and
  `rules()` are public in core (the A-52 `rules()` accessor), and `dialect.rs`
  exposes the existing `runtime_name` plus a new `dialect_name` as `pub(crate)`.
  `RuleSpec` carries `full` and `area` in addition to the MOD-14 §18.1 fields so
  the one registry row feeds SARIF/doc metadata. `LintCtx.peers` is not added:
  CP013 is P-041b and no `ScheduleRef` type exists in this tree; the private-field
  `LintCtx` can add it without changing the public constructor.
- **Scanner not edited.** `chronotary-scan` still owns its local `SourceMeta`,
  `SourceKind`, `LineEnding` and `RuleMeta` table; P-032/P-041b should switch the
  SARIF rule list to core `rules()` while wiring the real `lint` call. No scanner
  file, wasm file, xtask docs-check/check-history file or fixture `expect` was
  edited.
- **Deferred tests.** T-14-032 (EC-INC incident regression suite), T-14-035/036/038
  (P1 CP013/CP027/CP026), T-14-041 (CLI `--disable`), T-14-045/046 (P1 CP013) and
  the P1/ST rows T-14-013..017, 018, 020, 022, 023, 024, 026, 027 remain for
  P-032/P-033/P-041b. `missing_tests.py 14` reports 27 of 45 committed tests found.
- **Tests run.** Workspace tests, workspace clippy with `-D warnings`, `cargo fmt
  --all --check`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked`, `cargo xtask check-deps`, `check-workflows`, `check-fixture-flips`,
  `smells` and `docs-check --verify` are green on the lane22 worktree.


### P-021 — explain, why, rare narrative and the first four lints

- **Lane and base.** Work is only in `D:\co26\lane23`, branch `lane23` at `bebe136`.
  `CARGO_TARGET_DIR` was `D:\co26\target-lane23`. No push, merge, rebase, plan edit,
  wasm edit, scanner edit, xtask edit, SOUNDNESS edit or fixture `expect` change.
- **Core files.** `english.rs` (exhaustive deterministic sentences, the §18.2
  templates, ASCII only, `sentence` is `pub(crate)`), `explain.rs` (sentence, the four
  traps, next N, notes, the CP003 suggestion, the wildcard DST note, the Quartz W003
  horizon note and `rare_narrative`), `why.rs` (`WhyTrace`, the field walk, the day
  rule, gap/fold DST steps with the row id and citations, `fired` from
  `occur::contains`, prev/next, the other-runtimes clause) and
  `lint/{mod.rs,registry.rs,rules/cp003_dom_dow_or_trap.rs,
  cp004_star_step_quirk.rs,cp011_month_end_skip.rs,
  cp012_weekday_numbering_paste.rs}`. `json.rs` gains `ExplainOut`, `OccurrenceOut`,
  `DstNoteOut`, `TrapOut`; `lib.rs` exports the new types and the public functions
  `explain`, `why` and `rare_narrative`. `decide/witness.rs`'s E900 `core_trace`
  now prints the why steps and the English sentence for each side.
- **Engine and CLI.** `ask::explain(SideReq, now, n) -> json::ExplainOut` is the one
  explain path; the new CLI commands are `commands/explain.rs` and `commands/why.rs`,
  with `ExplainArgs`/`WhyArgs`, `instant::parse_offset_instant` for `why --at` (E112
  with the offset hint for naive local times), and dispatch in `main.rs`.
- **Lints implemented here, P-030 still owns the rest.** CP003, CP004, CP011 and
  CP012 are implemented with their ids, default severities, confidence, help strings,
  spans and §18.3 first sentences. Because P-030's `RuleSpec` registry is not in
  `main`, `lint/` here is a small isolated registry (`RULES` has only those four rows;
  `RuleSpec` has `id`, `severity`, `confidence`, `help`, `check`). Each rule file
  exports the MOD-14 §18.1 `check(s, cx) -> Result<Vec<LintFinding>, Diagnostics>`
  signature and uses only `LintCtx::for_schedule`/`dayset` and the shared helpers
  `calendar`, `field_text` and `day_fields_span`. P-030 should keep its own
  `lint/mod.rs` and `lint/registry.rs` and merge these four `rules/*.rs` files plus
  their `RULES` rows and its CP005/CP003 precedence; `lint` remains the MOD-00 §6
  public function. No `lint` CLI command, SARIF metadata, silence matrix or P0 rule
  beyond these four is implemented here (P-030/P-032).
- **Rare narrative and P-019 S6.** `explain::rare_narrative` is a public core helper
  that returns the density line, the Quartz W003 note (only for `Dialect::Quartz`) and
  the robfig/Kubernetes note (only for `Runtime::K8s|Robfig`, next > 5 years). It
  composes `DaySet`/`TimeSet` and the occurrence engine; it does not add
  `decide_rare` or a `rare` CLI command. P-019 S6 (`decide_rare`, `RareVerdict`,
  `rare` CLI, zoned `eq`/`never` wiring) stays in lane 20; the merge manager can wire
  the `rare` command to `rare_narrative` or to S6's `RareVerdict`.
- **CK-13-2 wording.** The literal command in MOD-13 §12
  (`why '30 2 * * *' --tz America/New_York --runtime k8s --at ...`) omits
  `--dialect k8s`; under MOD-00 §5.1/§7.2 `--runtime k8s` with the default vixie
  dialect is E204 RUNTIME_NOT_ALLOWED (exit 2), not an E101. The same check passes
  with `--dialect k8s` (and with `--dialect k8s --runtime k8s`), which is how the CLI
  test CK-13-2 runs. The why/explain commands resolve IANA zones through
  `prepare_schedule`/`lookup` and do not use the fixed-zone-only `common_zone`, so
  they do not hit E101; the remaining P-019 S6/CQ-5 wiring for `eq`/`never`/`rare`
  is untouched.
- **Tests.** Core unit tests cover T-13-001..013, T-13-015..019, T-13-022..026,
  T-13-030, T-13-031 and T-13-045 (T-13-014 is the CLI E112 test); CLI integration
  tests are in `crates/chronotary-cli/tests/it/explain_why.rs` with CK-13-1/CK-13-2.
  `missing_tests.py 13` reports 25 of 30: the five absent ids are T-13-040..044, the
  P2-1 replay tests that are not part of P-021 and whose `replay` command is absent
  until the P2 queue opens.
- **Fixtures.** No fixture rows were added or edited. `EC-EXP-*` are not driver ops, so
  the test comments/data are enough; `EC-WHY-*` and `EC-RARE-*` rows are driver rows
  for P-033's driver/meta-test and are left for that prompt. Adding hand `why`/`rare`
  rows now would make the current INN-05 triangulation fail loudly (it has no
  triangulation for those ops) and would change the evidence-profile markers.

## P-021/P-030 merge reconciliation (2026-12-19)

- **One lint engine.** The P-030 lint engine and registry are canonical after the merge;
  P-021's duplicate isolated `lint/` directory and four-rule registry were discarded.
  P-021's `explain` calls the P-030 `lint`/`LintCtx`, so there is one registry and one
  set of spans/help for both `lint` and `explain`.
- **Two published wordings.** MOD-14 §18.2's CP011 message is
  `skips {months}: day {d} does not exist there.` and the CP012 message starts with the
  lowercase `dialect_text`. MOD-13's EC-EXP-006 states the CP011 explain sentence
  `skips months with fewer than 31 days (Feb, Apr, Jun, Sep, Nov)`, and the P-021
  explain test expects the capitalized dialect in the CP012 sentence. `explain::traps`
  therefore rewrites CP011 to the MOD-13 sentence and capitalizes the first character of
  CP012, while `lint` keeps the MOD-14 wording. This keeps both published surfaces and
  their tests exact; no message was changed in the P-030 rules.
- **CK-13-2.** The literal MOD-13 command omits `--dialect k8s`; under MOD-00's runtime
  validation it exits 2/E204. The CLI test and the recorded Y1 trace use
  `--dialect k8s --runtime k8s`; this is the documented deviation, not a silent skip.
- **CQ-5 closure.** P-030's `LintCtx::for_schedule` is the constructor the P-019 CQ-5
  item called for; P-021's explain now uses it. The P-019 row records the closure and
  keeps the remaining CK-10-4/witness/rare/T-10-014/EC-DEC follow-ups open.

### P-040 — full wasm boundary, shared JSON and the offline playground

- **Shared documents.** `crates/chronotary-core/src/json.rs` now also owns the
  `PairDecisionOut`, `NeverOut`, `RareOut`, `DecisionOut`, `TranslateOut`, `LintOut`
  and `OccurrencesOut` documents. `chronotary_engine::ask::DecideOut::document` maps an
  engine answer to the shared `chronotary/decide/v1` document. The CLI `eq`, `overlap`,
  `subset`, `never`, `rare`, `translate` and `list` JSON paths were moved onto those
  shared structs, so the CLI and wasm no longer build parallel copies. The byte-for-byte
  parity test in `crates/chronotary-cli/tests/it/wasm_parity.rs` covers eq, overlap,
  subset, never, rare, explain (success and E045 error), translate (proved and refused)
  and occurrences versus `list --format json` (10 tests).
- **Wasm exports.** `crates/chronotary-wasm` exports `version`, `decide`, `explain`,
  `lint`, `translate` and `occurrences`. `decide` and `explain` call
  `chronotary_engine::ask::decide` / `ask::explain`; `lint` calls core `lint` with the
  expression's zone and runtime; `translate` calls core `translate` with the engine
  `OracleCertifier`; `occurrences` returns at most 2,000 firings with the
  `chronotary/occurrences/v1` schema. There is no bridge copy in the crate. All exports
  use the 16 KiB request cap, `E302` for malformed or unknown request fields, `E111`
  for a negative `now_ms`, and no `jiff` `js` feature or `getrandom` dependency.
- **Request shapes.** `docs/WASM_API.md` records the exact request and response shapes.
  There is no generator for that page yet, so it is maintained by hand in this lane; the
  plan's "generated" label remains a P-042/P-045a follow-up if a generator is added.
- **Playground.** `web/{index.html,app.js,style.css}` is the full plain HTML/JS/CSS page:
  the form, the verdict/evidence/witness/explain/next/lint/translate panels, the `#s=`
  share hash, the six binding example links with `now_ms = 1797616800000`, the
  double-quoted CLI line, the footer from `build.json`, the `computing...` paint wait,
  the try/catch internal-error guard (`internal error (E901); reload the page`,
  sessionStorage restore, Reload button, disabled Go, stale-result clear) and the
  auto-run of example 1 on an empty hash. All output uses `textContent`; there is no
  framework, CDN, server or tracking. The 30-day timeline and the 24x7 heatmap are
  STRETCH ST-5 and are not built.
- **Test-only throw trigger.** `?debug=throw` makes the page wrapper throw before it
  calls the export, so M-19-7 can be exercised headlessly. The query string is not
  state: state remains in `location.hash` only, and the trigger is inert without the
  parameter. The page source uses ASCII HTML entities / JS escapes for the verdict
  icons so the committed source stays ASCII while the rendered text shows the icon.
- **CK-19-1 (local).** `cargo xtask wasm --site out/site` is green and
  `cargo xtask web-check out/site` is green. A local `python -m http.server -d out/site
  8000` plus headless Chrome (CDP) showed the page loaded (`data-ready="1"`), the empty
  hash auto-ran example 1 (`TRANSLATED`, `vixie: 0 9 */31,2-7 * 1`), and an eq from the
  form returned `EQUAL` with the exact-period-proof evidence. All six example links
  rendered their expected lines; a shared hash filled the form without running and Go
  then returned `NOT EQUAL` with the `2026-12-19T00:00:00Z` witness for example 3.
- **M-19-6 / M-19-7.** Headless CDP: the empty hash auto-ran example 1; the
  `?debug=throw` run showed `internal error (E901); reload the page`, disabled Go,
  showed Reload and saved the form in sessionStorage; after reload the form was
  restored, the stale result was gone, sessionStorage was cleared and nothing ran.
- **Deploy.** At code commit `0fe7156`, `xtask wasm` produced asset dir
  `b/604dfb2b903577e3` and wasm `1,321,486` bytes (sha256
  `0fcb50261ba6b27cf1cd1c5d61620c88dbfbeb88aadc158c37f6188d5a73455b`, under the
  2 MB budget; site 1,379,065 bytes). The wasm embeds the short build commit, so a CI
  build at the merge commit will have a different asset dir and wasm hash; the size
  and checks stay the same. No deploy-smoke, Pages deploy, release, tag or push was
  performed from this lane; the live smoke remains P-042 and the human deployment.
  The CI `site` job also checks that `getrandom` is absent from the wasm graph.
- **Deferred.** The CLI `lint` command is P-032 (lane 24), so wasm lint parity against
  `chronotary lint --format json` cannot be compared in this tree; the wasm lint
  schema follows MOD-00 section 8.2 and has native tests for CP028. The page's lint
  CLI line is the future command; the CLI line for `lint` will work when P-032 lands.

## P-032 — CLI lint, scan, full selftest and demo (lane 24, base main `4c858d3`)

- **Base and merge.** Lane 24 started at `569acc5` and fast-forwarded to main at
  `4c858d3` (the P-021 merge `8873641` and its docs), so the explain/why and first-lint
  work is present. No push, merge into main, rebase, reset, plan edit or fixture
  `expect` change.
- **`lint` command.** `commands/lint.rs` parses one expression through core, builds
  `LintCtx::for_schedule` with `SourceKind::Expression` metadata and the fixed `--now`,
  calls `core::lint` once and applies `--rules`/`--disable` before the exit decision.
  Text output prints `severity  CPnnn  first sentence` and the rule help; JSON is
  `chronotary/lint/v1` with `rule, slug, severity, confidence, message, help, span,
  evidence`; SARIF goes through the scanner's `render_lint_sarif` (one run, synthetic
  `chronotary:lint` URI, UTF-16 columns). Unknown rule ids are a usage error (exit
  64). A bare k8s expression prints W007 on stderr and no CP009 (EC-LINT-033).
  `--fail-on` defaults to `warning`; `never` prints findings but exits 0. CK-14-1 and
  CK-14-2 are green (`CP003`, and `CP007` with
  `2027-01-15T09:10:00Z -> 2027-01-15T09:12:00Z`; the plan's shorthand omits seconds,
  as P-030 already recorded). CP028's help keeps the P-030 fallback
  `Check the date inside the job.` on this base; tightening it to the translate
  suggestion remains P-045a.
- **`--format` scope.** The global `--format` accepts `sarif`; `main` rejects it with
  exit 64 for every command except `lint` and `scan`. `github` is absent
  (OVERDRIVE OD-07) and is a clap error. `--output` is implemented for `scan` with
  the A-49 atomic writer in `render.rs` (sibling `.chronotary-tmp`, flush, rename,
  cleanup on failure; E303 exit 74).
- **Scanner lint wiring.** The scanner now runs `core::lint` on every extracted
  schedule, maps lint spans into file positions, and uses core's `SourceMeta`,
  `SourceKind`, `LineEnding`, `Confidence` and `rules()` instead of its local copies.
  The local SC metadata is appended after core's CP metadata in id order, so the SARIF
  rule list and `ruleIndex` stay stable. The trap repo now reports exactly 22
  findings (6 errors, 10 warnings, 6 notes; P0 CP001 x2, CP003, CP004, CP005, CP006,
  CP007, CP008, CP009, CP010, CP011, CP016, CP021, SC004 x2, SC010 plus P1 CP013,
  CP022, CP023, CP026, CP027 and CP029) and the clean
  control stays 0 errors/warnings with one SC012 note; the two P-031 scan tests that
  asserted scanner-only rows were updated to these spec totals (no fixture row was
  changed). The scanner's lint message strips the help suffix that core's
  `LintFinding.message` carries so the text reporter does not print help twice.
- **Scan manifest deviation.** `chronotary-scan` gains a direct `jiff` dependency
  (already pinned in the workspace) to turn `ScanOptions.now` into the `Timestamp`
  that `LintCtx::for_schedule` requires. The plan's scan manifest listed core only;
  `check-deps` allows the edge because jiff is not a workspace member or a banned
  crate. `Cargo.lock` changes by that one dependency line.
- **`scan` command and real Recheck.** `commands/scan.rs` resolves `--now`,
  `--tz-crontab` and `--assume-k8s-zone` (E100/E101 exit 4), refuses unshipped
  crontab runtimes `debian`/`vixie4` with E204 exit 2, passes `ScanOptions` with the
  `--fail-on`, collision limit and excludes, and supplies the production `Recheck`:
  `OracleCertifier` plus `chronotary_engine::cross_parse` for every parsed
  expression. `Agree` and `OracleRejected` continue (the latter is the W010 case, as
  in the P-031 double), `Mismatch` becomes E902/exit 7 with both traces. Text, JSON
  and SARIF use the P-031 reporters; missing paths are E300/exit 66; `--fail-on`
  gates exit 1; notes alone exit 0 under the default warning. T-16-012 and the CLI
  scan tests are green.
- **Selftest.** The full report follows MOD-16 18.3 with the P-041 audit group
  absent: 60 cases (50 committed fixture rows across the P0 areas plus 10 in-code
  explain/why cases from the core T-13 tests; docs/SELFTEST.md lists them), 20,000
  differential checks, 200 certified equality witnesses, and
  `selftest: OK (20260 checks)`; `--checks 5` gives `differential: 5/5 agree` and
  265 checks (the plan's 285 includes 20 audits). The differential draws random
  cases and instants in a seven-day window after the demo clock, uses one occurrence
  iterator per (expression, runtime, zone) case to avoid rebuilding the 146,097-bit
  DaySet per check, and compares the first firing strictly after each instant with
  the oracle `fire_set` over a 61-second window. The 200 witness checks build random
  unequal UTC `eq` pairs and require a `Certification::Certified` witness. `--hostile`
  and its 80 rows are P-033 and are absent (clap exit 64); the audit line is P-041.
- **Demo.** Six beats on the fixed `2026-12-18T18:00:00Z` clock: lint `0 9 1-7 * 1`,
  the quartz first-Monday translate to vixie and k8s, the cronie New York eq plus
  `why` at `2027-11-07T06:30:00Z`, the vixie-vs-k8s eq, the refused vixie-to-k8s
  translate, and `scan examples/trap-repo`. Every beat calls the real command
  in-process; a usage-error beat (exit 64) prints `(skipped: <cmd> is not in this
  build yet)` and the tour continues; only a beat exit 7 fails the demo. Beat 5 scans
  the checkout path; when the current directory has no `examples/trap-repo` (for
  example a temporary directory) it prints a clear P-032D skip note, and the
  embedded temporary-folder trap repository remains P-032D. T-16-014 itself is
  therefore still P-032D scope.
- **Demo beat 2 plan finding.** MOD-16 18.4 says the beat-2 witness is
  `2027-11-07T06:30:00Z`. With the shipped `cronie.sys` row, `30 *` is wildcard
  (`gap_wildcard = Skip`) while `30 0-23` is fixed (`gap_small = AtTransition`), so
  the first difference after the demo clock is the spring gap at
  `2027-03-14T07:00:00Z` (right fires at the transition, left skips). The demo prints
  the real `eq` output (that witness) and then the `why` trace at
  `2027-11-07T06:30:00Z`, so the planned key strings are still present in the tour.
  The plan's beat-2 witness sentence should be corrected in the plan owner's next
  pass (not changed here).
- **Test ids and counts.** New CLI tests are in `tests/it/{lint_cli,scan_cli,
  selftest_cli,demo}.rs`; T-16-013 now asserts the full group lines and the 20260
  total. Workspace: core 542 unit + 75 integration, CLI 28 unit + 128 integration,
  engine 4 + 10, oracle 22 + 5, scan 46 + 27, wasm 8, xtask 34. No fixture `expect`
  changed and the docs-check evidence profile is unchanged.

### P-041b — P1 lint rules, engine bugs and W011/W012

- **Rules.** CP013, CP017, CP018, CP020, CP022, CP023, CP024, CP026, CP027 and
  CP029 are registered in id order (25 shipped rules in total). CP014/CP015 (ST-4),
  CP019 (ST-7) and CP025 (P2) remain absent from `RULES` and from the generated
  SARIF metadata. The new rule text, spans and help come from
  `specs/LINT-RULES-SPEC.md`; the CP004 fixture companion change is recorded in
  [EXPECT_CHANGES.md](EXPECT_CHANGES.md).
- **CP013, A-52 `LintCtx.peers`.** `ScheduleRef` is the borrowed earlier-schedule
  view (`schedule`, optional `name`, optional one-based `line`, optional policy row).
  `LintCtx::with_peers` attaches the earlier schedules of the same file and
  `with_certifier` attaches the independent certifier used for the overlap
  witness. CP013 calls `decide_overlap` for each earlier schedule with fewer than 24
  starts per day, reports one finding per later schedule, names the first earlier
  overlap and adds "and N more" for extra overlaps. The finding carries the first
  common instant and names the oracle when the witness is certified. This is the
  core API the scanner's P-032 (`CLI lint/scan`) wiring must call.
- **CP029.** Fires only for `SourceKind::K8sCronJob`, when
  `k8s_concurrency_policy` is absent or `Allow`, and the exact minimum gap (the
  shared CP007 computation, wall clock in `spec.timeZone`) is at most 900 seconds.
  `Forbid`, `Replace` and daily schedules are silent.
- **CP018 and cronie `~`.** The vixie parser now accepts cronie random ranges
  (`~`, `6~15`, `~15`, `6~`) and sets `CalendarSpec.nondeterministic`; time
  questions refuse E200 as before. CP018 also fires for `RANDOM_DELAY` in
  `SourceMeta.crontab_env`. No Debian/Vixie4 runtime switch was added (ST-4 stays
  refused).
- **Engine bugs and warnings.** `tz/engine_bugs.rs` contains the pure
  `engine_bug`, `weekday_forward_bug` and `catchup_starts` functions plus the
  warning helpers. W011 is emitted once per query for a printed firing, witness or
  window that touches the transition's local date (D-1..D+1), or for all-time
  questions when the zone has such a transition after `from`; the Quartz
  nearest-weekday forward case uses the schedule alone. With `--strict`, W011 is
  E205 (exit 8). W012 reports cronie's repeated start for a `cronie.sys` fixed job
  when the range contains the small spring gap; `eq` tags the warning with the
  side. W012 never changes stdout or the verdict. `count`, `next`, `prev`, `list`
  and the engine decision path emit the warnings; `eq`/`never`/`overlap`/`subset`/
  `rare` reach W011 through the engine.
- **EC-DEC-051.** The `eq` case is wired and tested through the CLI
  (`T-10-001`): stdout is the same NOT EQUAL document, exit 1, and stderr carries
  W012 with `right: cronie starts this job 2 times at 2027-03-14T07:00Z`. A new
  `EC-DEC-051` row in `fixtures/edge/decide.toml` records the expectation with
  `evidence = "spec"` (the manifest has no cronie oracle; no `foreign:cronie-*`
  id was invented).
- **Cronie fold wording.** The judge-panel sentence is added to the README Limits
  section: cronie runs a `*` hour job on both passes of the repeated hour, while a
  `0-23` fixed job runs once there; `eq` compares start times, and in March cronie
  still starts the fixed job twice about 10 s apart (W012).
- **Scanner.** The scanner already extracts `spec.concurrencyPolicy` and the
  crontab command; P-041b adds `command` to the scanner `SourceMeta` and a
  `From<&SourceMeta> for chronotary_core::SourceMeta` conversion. The scan crate
  still does not run `lint` itself: P-032 must call the core rule path per parsed
  schedule, pass earlier `ScheduleRef` peers plus `recheck.certifier()` for CP013,
  enforce `collision_limit` with the "collision analysis skipped" note, and map
  core findings to scanner findings. This is the merge-manager reconciliation for
  the P-032 lane. No scanner rule metadata, CLI command or wasm file was changed
  by this lane.
- **Checkpoints.** CK-14-3 (`cargo test -p chronotary-core lint::silence_matrix`)
  is green and includes the CP029 firing/silence rows. CK-14-1 and CK-14-2 still
  need the `chronotary lint` subcommand, which belongs to P-032; the core T-14
  tests prove the same CP003 and CP007 behaviour. `missing_tests.py 14` reports
  41 of 45 committed ids found; the four remaining ids are T-14-014/015 (ST-4,
  deliberately unregistered), T-14-032 (incident suite, P-033) and T-14-041
  (`--disable`, P-032). `missing_tests.py 08` reports 55 of 59.

### P-032D — embedded trap repository and T-16-014 (lane 28, base main `42a9c38`)

- **Embedding.** `crates/chronotary-cli/src/demo.rs` now embeds the trap repository
  in the binary with `include_str!` for the text files and `include_bytes!` for the
  CRLF `ops/cron/user.crontab`, so its bytes stay exact and `CP022` fires from the
  embedded copy. The list covers all 19 schedule files of TRAP-REPO-SPEC section 2;
  `TRAPS.md` is embedded too so the temp-folder scan reports the same `20 files`
  count as the checkout copy. The printed command stays
  `chronotary scan examples/trap-repo --now 2026-12-18T18:00:00Z`; the real scan
  receives the temporary root and prints root-relative paths.
- **Temporary folder and guard.** Beat 5 writes the files under
  `std::env::temp_dir().join(format!("chronotary-demo-{}", std::process::id()))`.
  `TempTrapRepo` owns that folder and its `Drop` removes it on every exit path,
  including a write failure or a scan that exits 7. If the embedded copy cannot be
  written, the beat prints
  `(skipped: the embedded trap repository could not be written: <escaped error>)`
  and the tour continues (the partial-demo rule still applies; only a beat exit 7
  fails the demo).
- **Beats.** Beats 0-1 were already the first-Monday pair from P-032 and keep their
  real outputs: `lint "0 9 1-7 * 1"` (`CP028` + `124 days`) and the two quartz
  `translate "0 0 9 ? * MON#1"` commands (`0 9 */31,2-7 * 1`; `2026-12-21`).
  Both commands are present in this build, so the W-2 fallback is not triggered and
  no canned output is printed. Beat 2's real `eq` witness remains
  `2027-03-14T07:00:00Z` per the shipped `cronie.sys` row (P-032 plan finding);
  the `why` beat still prints the `2027-11-07T06:30:00Z` trace.
- **T-16-014.** `tests/it/demo.rs` replaces the old P-032D skip test with
  `t_16_014_demo_from_a_temp_dir_scans_the_embedded_trap_repo`: it runs `demo` from a
  temporary current directory (not the repository root), asserts exit 0, `certified`,
  `cannot translate`, the exact summary
  `20 files, 19 schedules, 22 findings (6 errors, 10 warnings, 6 notes); tzdata 2026f`,
  root-relative finding paths, no skip note, no temporary path leak, and that the
  `chronotary-demo-<pid>` folder is removed after the process exits. The existing
  repo-root test now asserts the same exact summary and that every beat runs. No
  fixture `expect` changed; T-17-037 remains P-033 scope.
- **Checks.** Full workspace tests are green: CLI 28 unit + 150 integration, core 575
  + 76 integration, engine 4 + 10, oracle 22 + 5, scan 46 + 27, wasm 17, xtask 36.
  `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D
  warnings`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`,
  `cargo xtask check-deps`, `docs-check --verify`, `check-workflows`,
  `check-fixture-flips` and the warn-only `smells` are green. `docs/DEMO.md` records
  the script.

### P-041 — INN-03 full-cycle audit

- **Oracle API.** `crates/chronotary-oracle/src/audit.rs` exposes
  `cycle_days`, `time_set`, `relate(a, b, from)` and `AuditRelation` (A-52's
  `from` is unix seconds). `cycle_days` walks the 146,097 days incrementally
  with the oracle's own month lengths and the matcher's month-scanning rules
  through the new `day_matches_context` helper; it does not call core or jiff.
  `time_set` is the sorted, deduplicated product of the hour, minute and
  second sets.
- **Relation and counts.** Equality follows MOD-11 §18.3 E:
  `(emptyA && emptyB) || (Da == Db && Ta == Tb)`. Subset, both subset
  directions and overlap compare the per-day products directly; the empty
  product cases are handled explicitly. `firings_per_400y` is
  `popcount(D) * |T|` per side. `differing_days` follows the A-43 rule:
  `popcount(Da xor Db)` when the time sets are equal, otherwise
  `popcount(Da or Db)`.
- **First differing day.** `AuditRelation.first_differing_day` is a **cycle
  day** `0..146096` (as in MOD-11 §18.9's "first differing cycle day 1 =
  1970-01-02"), not an absolute unix day. The search starts at `from`'s cycle
  day (`from.div_euclid(86400).rem_euclid(146097)`), and a difference on the
  start day only counts when a differing time-of-day is at or after `from`'s
  time-of-day; otherwise the search continues to the next differing day
  (wrapping the cycle). This is the fix for `0 9 * * *` against
  `0 10 * * *`, whose day sets match but whose time sets differ.
- **Shared fixed offset.** The engine passes local seconds
  (`from + shared_offset`) to `relate`, so the local civil days and the
  witness-day comparison use the same calendar. Relations and counts are
  offset-invariant. UTC and fixed offsets are the only audited zones.
- **Applicability and W008.** The engine checks, in order: an explicit
  `--anchor` (`anchored`), a year restriction (`year-field`), a non-calendar
  trigger (`anchored`), any IANA zone (`zoned`), and unequal fixed offsets
  (`mixed-offset`). Everything else is audited. The warning is the registered
  W008 (`AUDIT_NOT_APPLICABLE`, exit class `Ok`), with the text
  `<reason>: not audited`; text mode prints it on stderr and leaves the
  verdict and exit code unchanged. JSON mode keeps stderr empty and carries
  `audit: {"not_applicable": "<reason>"}` in the decide/v1 document.
- **Comparison and E903.** For `eq`, `subset`, `overlap` and `never` the
  oracle relation/zero-count must equal the core verdict bit; for `eq` with a
  not-equal verdict, the audit's first differing day must also equal the
  certified witness's local cycle day. For `rare` the core
  `firings_per_400y` must equal the oracle's count; the audit also rejects a
  core `not_rare` when the oracle count is below 12, but it does not
  re-derive the longest-gap criterion, so a core `RARE` with a count of 12 or
  more is allowed. `relation_oracle` is `rare`/`not_rare` from that count
  criterion. Any disagreement returns the registered E903
  (`AUDIT_MISMATCH`, exit 7) with both relation labels, both counts and the
  first differing day in the message and the registry hint.
- **Audit input and trust boundary.** The audit evaluates the bridge
  `OracleSchedule` from core's parse. The text cross-parse already ran before
  the decision: when it agrees the bridge and text readings are identical,
  and when the text parser rejects a construct (for example Quartz `L`, `W`,
  `#` before P2-7) the engine has already emitted W010 and the witness is
  labelled `certified_from: "ir"`. The audit therefore re-derives the
  evaluation over the full cycle, not the parse or the DST policy rows. For
  UTC and fixed offsets no DST policy is used; the shared assumption is the
  400-year Gregorian period, which the JSON states.
- **JSON and text.** The additive `chronotary/decide/v1` key `audit` is
  emitted only with `--audit`. Its key order is schema, mode, days,
  differing_days, first_differing_day, firings_per_400y{left, right},
  relation_oracle, oracle, tzdata, shared_assumptions. `first_differing_day`
  is the cycle-day number or null. Text mode prints
  `audited: 146097 days, <n> differences`, plus
  `audit: first differing day YYYY-MM-DD` when a differing day exists. The
  exact MOD-16 §18.6 literal `146097` is used (no comma) and fixed strings are
  ASCII, as A-34/§18.1 require; the design prose's middle dot and comma are
  not printed. Single-schedule `never`/`rare` audits compare the subject with
  an empty-day schedule, so `firings_per_400y.right` is 0.
- **Timing.** `--timing` is a global switch; `main` measures from just after
  argument parsing and prints `elapsed: <ms> ms` to stderr after dispatch.
  Stdout (including the JSON document) is byte-identical to a run without the
  flag, and the shared elapsed time is never in JSON (NN-13, T-16-108). The
  help/version clap paths return before the measurement.
- **W011/W012 composition.** P-041b's warning code is untouched. The audit
  runs after `decision_warnings`, so W011/W012 are still emitted exactly as
  before; W008 is appended to the same warning list. The audit runs before the
  `--strict` E205 check, so an E903 (exit 7) beats E205 (exit 8), matching the
  exit precedence table. `--audit` does not change verdicts, W012, or the
  certifier.
- **Selftest.** The audit group runs 20 fixed UTC vixie/cronie pairs (8 `eq`,
  3 `subset`, 3 `overlap`, 3 `never`, 3 `rare`) through `engine::ask::decide`
  with `audit = true`; each pair must be applicable and agree, or the group
  fails. The full text total is `60 + 20000 + 200 + 20 = 20280`; `--checks 5`
  gives 285 and `--checks 0` gives 280. The JSON document carries
  `audit: {pairs, agreed}`. This matches MOD-16 §18.3's 20,280 and 285.
- **Tests.** T-11-040/041 are in `crates/chronotary-oracle/src/audit.rs`;
  T-16-100..105, T-16-108, T-16-125 and T-16-126 are in
  `crates/chronotary-cli/tests/it/audit.rs` (with the selftest assertions in
  `selftest_cli.rs` and `decide_cli.rs`). EC-ORA-022/023/024/025/026 are
  covered by the rare/never/mixed/year/mismatch tests; EC-ORA-021 (Quartz
  `L`/`W` pairs) is covered by the bridge-IR audit test with W010. No fixture
  `expect` value, plan file, tag or secret was changed.

---

## P-042b (merged): composite Action, workflows, config/policies and stdin

**Status:** merged into `main` at `68a5740`; the lane work was based on main `42a9c38`.
No tag or release was created by the lane; the lane-base details below are historical.

- **Action version default.** `action.yml` defaults `version` to `latest` until the P-045
  tag-pin commit changes it to `v1.0.0`. This matches MOD-20 §18.5's staged default and
  avoids a snippet that points at a tag which does not exist yet. Every shell test passes
  `version` explicitly.
- **Action shell logic.** The composite Action calls `scripts/action-{download,scan,summary}.sh`
  so the exact shell bodies can be tested by `scripts/action-test.sh` with mock `gh`,
  `tar`/`unzip` and `chronotary`. The Action still uses the pinned
  `github/codeql-action/upload-sarif@915412ff23e8b7659517e607487dbeae018f2934 # v4.39.5`
  (the R-08 v4.39.5 pin), verifies `SHA256SUMS` before extraction, handles both macOS
  assets because `release.yml` ships both mac legs, and uses `continue-on-error: true`
  plus a `::notice::` for the upload. The final exit step alone decides red or green.
- **Action defaults.** `fail-on: error` is the Action default; the CLI default remains
  `warning`. The README notes that errors block, warnings become code-scanning alerts,
  and a private repo without GitHub Code Security sets `upload-sarif: false`.
- **Deep job.** `ci.yml` runs the release tests and `selftest --checks 200000` on main
  with `PROPTEST_CASES=4096`. The `small_scope` step (P-033) and the `audit_minute_sweep`
  step (P-041) are recorded as pending, not faked; `selftest` here still has the 60-case
  judge set, 20,000 differential checks and 200 witnesses.
- **Mutants.** `.github/workflows/mutants.yml` runs eight `cargo mutants -p
  chronotary-core --shard k/8` shards on push to main, nightly and manual dispatch, with
  no fixed `--timeout`, job-level `PROPTEST_CASES=32`, and `.cargo/mutants.toml` for the
  scope. The summary uses `cargo xtask mutants-summary` over the shard outcomes and the
  A-48 formula caught / (caught + missed + timeout), printing timeout and unviable counts.
  No mutation run was performed in this lane, so no score is claimed. `oracles.yml` is
  not added because `cargo xtask oracles` and the Node harness are not present on this
  base; the wasm build remains in the existing `site` job.
- **Config file.** `.chronotary.toml` is searched from the current directory upward and
  stops at the first directory containing `.git`. Unknown keys, malformed TOML, an
  unknown dialect/runtime/rule, a bad zone, `collision_limit = 0` or an empty `gha.ghes`
  are E301 exit 64. A valid config applies `[defaults]` to the schedule commands and
  `[lint]`/`[scan]` defaults to those commands; CLI flags win. `--no-config` skips the
  file entirely. `[gha] ghes` is accepted and validated but CP025 (GHES gating) is P2 and
  remains unshipped.
- **Policies.** `chronotary policies [--runtime R]` prints the shipped rows with
  citations in text mode. `--format json` emits `chronotary/policies/v1` with
  `rows[{id, gap, fold, gap_wildcard, fold_large, citations[]}]`; `gap` is the
  `gap_small` cell and `-` marks an absent cell.
- **`--policy`.** The grammar is a row id from `policies`, or
  `gap=<skip|shift|at-transition|shift-back>[,fold=<first|second|both>]` with fold
  defaulting to `both`. A what-if builds the owned row `what-if` (no citations) and
  borrows it into the decision, occurrence, lint, explain and why paths; nothing is
  leaked. Unknown text is a usage error (exit 64). In text mode the note
  `policy what-if (gap=..., fold=...): not a documented runtime` goes to stderr and the
  evidence string gains `; row what-if`; in JSON the decision `evidence.text` gains the
  same suffix and occurrence documents carry `policy_row: "what-if"`. The core
  `Evidence` enum and its exact strings for real runtimes are unchanged.
- **Stdin.** When an EXPR is `-`, the CLI reads `stdin.lock().take(4097)`: more than
  4,096 bytes is E002 exit 6; exactly one trailing `\n` or `\r\n` is stripped; empty is
  E001 exit 2; a terminal on stdin exits 64 with
  `hint: pipe an expression or pass it as an argument`; invalid UTF-8 is refused rather
  than lossily converted. All expression-taking commands share this path.
- **`CHRONOTARY_NOW`.** Both now-resolution paths already returned E110 exit 5 for a
  bad value; the new tests cover `next` and `eq`, and the Unix non-Unicode case.
- **Atomic output.** P-032's `write_atomic` and T-16-124 (directory target, E303 exit
  74, temp file removed, target untouched) are unchanged and pass.
- **Deferred.** CK-20-3 (`v0.9.0` release with Windows + Linux binaries) is the human
  P-043 tag/release step, and CK-20-4 (composite Action in the demo repo with visible
  code-scanning alerts) needs the demo repository; neither was run here and neither is
  claimed green. P-033's `small_scope` and P-041's `audit_minute_sweep` remain pending.

### P-042 — verify page, facts, deploy-smoke, redeploy and liveness (merged)

- **Facts are collected, not typed.** `cargo xtask facts --site out/site` calls the
  same collectors as `docs-check`: the P-015 comparator supplies the per-oracle
  `queries`/`agree`/`ruled` rows and `unruled`, `test_count` comes from
  `cargo test --workspace --locked -- --list --format terse`, and `ec_count` from
  the `[[case]]` rows in `fixtures/edge/*.toml`. The command refuses to write
  `facts.json` when the README markers disagree with those values (T-20-016). This
  is why `docs-check` now also runs the test-list collector; the extra build time
  is accepted so the marker and the shipped facts have one source.
- **Unavailable values are explicit.** P-033's meta-test, INN-04's small scope and
  P-041's audit group are not on this base. `facts.json` writes `unavailable` for
  `meta_test`, `small_scope` and `audit_selftest`, and `mutation` is
  `{ "score": null, "as_of": null }`; `verify.js` renders the same. The verify page
  lists only the selftest/eq/cargo checks that the current binary supports and says
  that `--hostile` (P-033) and `--audit` (P-041) are not in this build. No unshipped
  flag is presented as working.
- **Verify page safety.** `verify.html` carries the binding CSP and referrer metas
  and loads only `./boot.js`; `verify.js` renders every value with `textContent`,
  never builds HTML, and reports `hash unavailable here; use sha256sum` when
  `crypto.subtle` is absent. `web-check` requires the verify ids, the copy-paste
  commands, the fallback string and the facts schema; it also requires the five
  hashed assets so a build cannot silently drop `verify.js`.
- **Deploy-smoke is real.** `.github/scripts/deploy-smoke.sh` checks the served
  commit, byte equality of `build.json` and `facts.json`, WASM content type, every
  asset on the artifact and on the served site, the CSP meta and the headless
  `data-ready="1"` and `wasm-hash-status>match<` markers. `DEPLOY_SMOKE_LOCAL=1`
  removes only the GitHub compare/snapshot calls. Local runs on this Windows host
  used `HEADLESS_BASE_URL=http://127.0.0.1:...` so Chrome sees a secure context; a
  small local adapter ran Windows Chrome synchronously from WSL because a direct
  WSL call to the Windows executable returns before `--dump-dom` writes. The
  adapter is not committed.
- **Workflows.** `ci.yml` runs `facts` before `web-check` in `site`, unpacks the
  snapshots only after `sha256sum -c` in `pages`, and runs `deploy-smoke` only after a
  successful `pages` job. `redeploy.yml` is dispatch-only, verifies the release
  tarball and snapshots before unpacking and widens only the pages job. `liveness.yml`
  is the read-only `41 */6 * * *` watch with `pages`, `release`, `binary`, warn-only
  `links` and `summary` jobs. Its `binary` job keeps the planned `selftest --hostile`
  call; that call needs P-033 at the first real release, so it is a deliberate
  forward dependency, not a claim about this base. No tag, push, release or Pages
  setting was changed from the lane.
- **Local verification.** `check-workflows` is green; `web-check out/site` is green
  after `wasm` + `facts`; the positive local deploy-smoke passes and the negative runs
  fail with `EC-REL-009`, `EC-REL-014` or `playground did not initialise` as expected.
  The CI `ubuntu-latest` Chrome availability (U-D6) and the live Pages smoke remain
  deferred to the next `main` push / the human deployment.

## P-033 (merged): MOD-18 test arsenal

- The meta-test reads `docs/EDGE_CASES.md`, `tests/tiers.toml`, `fixtures/edge/*.toml` and the `/// EC-...` doc comments of integration test sources under `crates/*/tests/`. Unit-test doc comments in `src` are not catalogue links; they remain module documentation. Driver-op ids in the shipped catalogue are fixture rows; the catalogue's allowed doc-link areas are CAL, EXP, ORA, ORX, WASM (plus TST/CLI/REL/DOC). WHY is also listed for the CLI `--at`/fold trace tests, which include E112 input parsing and are checked by the CLI suite.
- **Support matrix corrections (module wins).** The generated matrix corrects the ledger cells where the shipped parser returns another named code: k8s L/L-n/LW E015, k8s `#` E014, k8s `~` E014, gha H/R E020, k8s/quartz H/R E015, vixie/posix TZ prefix E005, quartz TZ prefix E015, k8s/quartz `$` E014/E006, posix DOW 7 E021, and `rate()`/`at()` E005 for shipped dialects. These follow the ledger's precedence rule ("if a cell conflicts with a module table, the module wins").
- **Hostile rows.** Row 42-45 run `next` with `--tz` (the `parse` command accepts a zone without looking it up); row 70 is a note (exit 0); row 78 runs two full expressions with a 256-item minute list. All 80 strategy rows and EC-HOST-001..010 are in `fixtures/edge/hostile.toml`; every test also asserts DM-14 printable ASCII.
- **Deferred P0 wiring.** 527 documented P0 ids are not yet fixture rows or integration doc links in this lane; they are listed under "Deferred fixture wiring" in `docs/EDGE_CASES.md` and not counted in `ec_count`. The shipped catalogue has 377 ids and 349 fixture rows (meta-test output), above the CK-18-2/3 floors.
- **Dependencies kept explicit.** P-032D (T-16-014 embedded trap repo), P-041 (audit group, T-16-125/126) and P-035 are not implemented or claimed. T-17-037 prints the note for the unshipped cronie-sim witness rows. `tests/claims.toml` marks P1/P2/STRETCH/OVERDRIVE claims without shipped tests as `shipped = false` (C-15, C-16, C-28, C-29, C-31, C-34, C-35, C-37, C-38, C-39, C-42, C-43).

## INN-04 caret spans (2026-12-20)

The bounded-exhaustive small-scope check found two caret shapes that pointed outside
the field: a zero-length span at the field's exclusive end (E006/E007) and a one-byte
span into the separator (E014). `e006_step`, `empty_item` and `e014` now use a shared
`caret_span` that falls back to the last field byte when the span would be empty, so
the caret stays inside the field. No fixture `expect` was changed; the existing
parser, edge-driver and hostile suites pass.

## G-09 — P1 surfaces and v0.9.0 (2026-12-20 14:20 IST)

- `v0.9.0` tag at `31c8b14`; release assets: `chronotary-aarch64-apple-darwin.tar.gz`,
  `chronotary-x86_64-apple-darwin.tar.gz`, `chronotary-x86_64-pc-windows-msvc.zip`,
  `chronotary-x86_64-unknown-linux-musl.tar.gz`, `site-v0.9.0.tar.gz`, `SHA256SUMS`.
  The tag CI's `pages` job failed once; `redeploy.yml -f tag=v0.9.0` (run
  50602325186) succeeded and `/v0.9.0/` serves the release commit. `liveness.yml -f
  tag=v0.9.0` (run 50603224367) is green; `deploy-smoke` on main is green.
- INN-03 audit group and INN-04 small_scope are in release (small_scope 16.9 s,
  exhaustive); verify.html/playground are live from main.
- **Deviation:** the v0.9.0 release binary reports the Cargo package version `0.1.0`,
  not the tag `0.9.0`; `liveness.yml` now accepts the release commit when the version
  line does not name the tag. The compile-time `CHRONOTARY_VERSION` override (used by
  the release and tag-site jobs, with the package version as the local default) lands
  before v1.0.0.
- The public `chronotary-trap-demo` repository was created with the trap example and
  a `chronotary-scan` workflow; it passes using the fixed Action manifest at commit
  `ba421ba` (the v0.9.0 Action manifest had an unquoted colon in the SARIF notice and
  could not load). The workflow pins `version: v0.9.0` and will move to `@v1.0.0` after
  the final tag (CK-20-4).

## ST-2: Node oracles (cron-parser 5.10.7 and croner 11.0.1)

- **Pins and install.** `oracles/node/package.json` and `package-lock.json` pin
  cron-parser 5.10.7, croner 11.0.1 and luxon 3.7.2 by exact version and integrity
  hash. The packages are installed with `npm ci --ignore-scripts --cache
  D:\co26\cache\npm` into `oracles/node/node_modules/`, which is git-ignored and never
  committed. The harness refuses a wrong installed version. Node 24.14.1 / ICU 78.2
  reports tzdata 2025c in `process.versions.tz`, which is recorded as
  `oracle_tzdata` and in the aggregate manifest.
- **Query sets.** Both Node oracles answer all six committed sets (accept, dst, k8s,
  quartz, rare, vixie), 13,312 answers each, in the canonical alphabetical order and
  with the same combined `queries_sha256` as the Python harnesses. This mirrors the
  Python harness coverage; the extra k8s answers are cross-check evidence only.
- **Profiles.** The comparator maps `cron-parser-5.10.7` (`cronparser`) and
  `croner-11.0.1` (`cronerjs:domAndDow=0`) to core's strict POSIX dialect/runtime,
  the `utc` policy row, and the UTC-only subset, as MOD-17 §3.3 prescribes. No core
  production code changed. Non-UTC rows and 2025c DENY-zone rows are counted as
  out-of-scope/skipped, never silently agreed.
- **Rulings earned from the committed answers.** DIV-NODE-01 (Node grammar beyond
  strict POSIX, E021), DIV-NODE-02 (NBSP accepted by both libraries, E004,
  oracle-bug), DIV-CRONPARSER-01 (cron-parser rejects duplicate expanded list values,
  84 rows), DIV-CRONPARSER-02 (cron-parser rejects impossible day-of-month at parse
  time, 5 rare rows). DIV-SIX-01, DIV-EXTRAS-01 and DIV-DOMDOW-02 gained the Node
  oracles; the croner `*,1` list rows use the DOMDOW-02 `membership_fail` outcome.
  DIV-DST-01 and DIV-DST-02 are measured in the committed gap answers but are not
  comparator rows because the Node profile is UTC-only.
- **Not in this lane.** The Rust `croner` crate via an `xtask oracles` command was
  not part of this Node-oracle task; the repository has no `oracles` xtask command on
  this base, and no Cargo dependency was added. No tag, push, merge or plan edit was
  made.

## ST-5 — playground heatmap and 30-day timeline (lane 44, 2026-12-20)

- **Base and commits.** Lane 44 starts at `main` `31c8b14`; the feature and its tests
  are `e116a46` (`feat(web): add the playground 30-day timeline and 24x7 heatmap`).
  This section and `docs/GATES.md` are the following docs commit. No push, merge,
  rebase, reset, tag or plan edit.
- **Scope.** The offline playground now renders the ST-5 30-day firing timeline and
  24x7 firing-hour heatmap under the verdict. `web/timeline.js` holds the pure binning
  functions (`timelineMarks`, `localClock`, `heatmapCells`, `weekdayName`);
  `web/app.js` imports them, calls the existing `occurrences` wasm export once per
  populated schedule, and draws the two canvases. There is no new wasm export, core
  code, dependency, network request, framework or CSP directive.
- **Data and window.** Both charts use the same `occurrences` export and the same run
  clock as the answer: `from_ms` = the run clock, `to_ms` = the clock plus 30 days,
  `max` = 2,000. A pair question or `explain` queries both boxes; `translate` queries
  only the source and single-schedule questions query only the first box. A missing or
  invalid schedule leaves that side out and is named in the chart summary; a valid
  side still draws.
- **Timeline geometry.** One `<canvas id="timeline-canvas">`, 720 × 240 CSS pixels:
  30 rows of 24 hours from the run clock, 1,440 UTC minutes per row. Marks use the UTC
  instant; blue = first schedule only, orange = second schedule only, grey = both. The
  text legend names the colours and gives the three counts. If either response is
  truncated or returns 2,000 firings, the summary contains the exact text `showing the
  first 2,000 firings`. The static note says the chart is the next 30 days (UTC) and
  that a later witness is not drawn, so example 4's November witness is not shown in a
  30-day window.
- **Heatmap geometry.** One `<canvas id="heatmap-canvas">`, 720 × 216 CSS pixels:
  seven Monday-first local weekdays × 24 local hours, binned from each occurrence's
  `local` field. The category is both when both schedules fire in that local
  weekday-hour, otherwise first-only or second-only; opacity grows with the firing
  count. The text summary gives both totals, the three weekday-hour counts and the
  busiest cell.
- **Accessibility and safety.** Every DOM text write uses `textContent` (or the
  existing `addParagraph` helper); no `innerHTML`/`outerHTML`/`insertAdjacentHTML`,
  no `eval`, no `new Function`. Both canvases carry `role="img"` and an `aria-label`
  updated from the same text summary, and the visible legends/summaries are
  `aria-live="polite"`. The new asset is same-origin (`web/timeline.js` in the hashed
  `b/<asset_dir>/`), so the byte-identical CSP meta and `connect-src 'self'` are
  unchanged; the only fetch remains `build.json`.
- **Checks and tests.** T-19-014 (wasm): the 30-day occurrence window exposes example
  3's witness (cronie misses `2026-12-19T00:00:00Z`, Kubernetes fires). T-19-015
  (web-check): the committed HTML, `app.js`, `timeline.js` and required-asset list
  carry the two canvases, ids, role/label, legend, truncation text, pure functions and
  constants. T-19-016 (web-check): removing the canvas id, `role="img"`, the
  truncation text, `heatmapCells` or `MAX_FIRINGS = 2000` fails the check. T-21-013
  (README): the shipped line lists the timeline/heatmap and the Not-shipped section no
  longer does. M-19-9 (new manual id; headless Chrome 159, local `out/site`): example
  1 auto-run and all six example links draw the charts; the canvas pixels show the
  expected blue, orange and grey marks; example 5 names the first schedule's E045 and
  still draws the second; `?debug=throw` still shows the E901 guard with the charts
  hidden; a session restore leaves the verdict and charts empty. Details in
  `docs/GATES.md`.
- **Not changed.** No new claim (ST-5's claim column is empty; C-26 remains the
  playground claim and its parity test is unchanged). `docs/assets/playground.png` was
  regenerated from the new page because the visible result now includes the charts; it
  is 1440 × 1500 and was taken with the same headless Chrome flags as the previous
  image.

## ST-4 (2026-12-20): Debian and vixie4 runtimes

- `--runtime debian|vixie4` is now accepted under the vixie dialect; `VIXIE_RUNTIMES` lists cronie, debian and vixie4. E204 remains for a runtime outside the dialect (for example `--dialect vixie --runtime k8s`).
- Debian follows `entry.c`: a reversed range sets no bits and records CP014; `*x` is the star range and `5:30` is minute 5, both with CP014; alphanumeric junk attached to a number is still E006. vixie4 follows `entry.c`: `$` is the whole DOM field (DOM_LAST, not DOM_STAR), a step above the stop index fills the range, and macro star flags come from the per-runtime table.
- Policy rows `debian.sys` (fold threshold 181) and `vixie4.sys` (fold threshold 182) are in core and the oracle table, the policy-cell fixture and `docs/DST_POLICY.md`.
- CP014 reports parser notes; CP015 reports a `CRON_TZ=` line in a Debian/vixie4 crontab. The scanner now carries the selected crontab runtime into extracted schedules and findings; Debian/vixie4 treat `CRON_TZ=` as a plain variable and use the system zone. `docs/EDGE_CASES.md`, `tests/tiers.toml` (ST-4 shipped), claims C-11/C-19 and the README/SELFTEST/SOUNDNESS/ERROR_CODES/support-matrix wording are updated.
- Fixture flips: EC-VIX-042 (E204 -> accepted) and EC-LINT-128 (CP014 companion) carry a `revised` reason.

## ST-8 LSP (2026-12-20)

- **Dependencies.** `crates/chronotary-lsp` depends on `chronotary-core`,
  `chronotary-scan`, `lsp-server 0.10`, `lsp-types 0.97`, `serde_json`, `anyhow` and
  `jiff`. The manifest sketch in `specs/CARGO-MANIFESTS.md` §9 omitted `chronotary-scan`
  and `jiff`; MOD-00 §4 requires scan and core, and `jiff::Timestamp` is the type of
  core's `explain`/`decide_eq` API (the same reason the CLI and wasm depend on jiff).
  `lsp-server` and `lsp-types` are declared once in `[workspace.dependencies]` and
  used with `workspace = true`. There is no tokio; `check-deps` now bans it for the LSP
  crate as well.
- **Scan surface.** A-36's `extract_in_memory(path_hint, text) -> Vec<Extracted>` is
  public, with `Extracted` and its fields public. `scan_document(uri, path_hint, text,
  opts, recheck)` runs the same classification, extraction, parse and lint pipeline as a
  file scan without touching the filesystem, so CP and SC findings keep the exact SARIF
  UTF-16 positions and SC004/SC005/SC008/SC010/SC012 findings are available to the
  editor. `rule_help_uri` exposes the existing SARIF help URL for `codeDescription`.
- **Diagnostics and limits.** The server keeps at most 200 open buffers of at most
  1 MiB each in a `BTreeMap`. A larger buffer is not stored and publishes one SC002
  diagnostic at 0:0 with the message `file too large: ...`; the 201st document is not
  stored and receives one Information diagnostic `document limit reached`. Diagnostics
  map Finding severity error/warning/note to LSP 1/2/3 (Information) and source
  `chronotary`. `failOn` is read and used to filter hover lint notes; it does not hide
  scanner diagnostics such as the SC002 note.
- **Hover.** The system clock is read only in the LSP I/O boundary. Hover renders the
  core `explain` sentence, next five runs (local date/time with the zone abbreviation
  and UTC HH:MM), `Evidence: exact (period proof; tzdata 2026f; from ...)` and lint
  notes at or above `failOn`. Positions outside an extracted cron value return `null`.
- **Proof-gated actions.** CP004 offers `Make the OR portable: 1-31/2` only for a DOM
  star-step, only in a Kubernetes/robfig buffer, and only when `decide_eq` returns equal
  with exact evidence both for original vs edited under the document runtime and for
  edited under k8s vs edited under cronie. A crontab gets the CP004 diagnostic only.
  CP003 removes a redundant day-of-month only after the same exact equality proof; SC004
  wraps the unquoted cron scalar in single quotes.
- **Protocol.** Unknown requests get `MethodNotFound`; malformed params are logged to
  stderr and the loop continues (notifications are ignored, requests get
  `InvalidParams`). `didClose` publishes `[]`; `didSave` republishes the stored text.
  `tests/tiers.toml` flips ST-8, `tests/claims.toml` flips C-28 and
  `docs/EDGE_CASES.md` moves EC-LSP-001..010 to the main table after T-22-001..010 pass.

## P2-6 certificates (lane 47)

- **Crate boundary.** `crates/chronotary-verify` is binary-only with normal dependencies
  `chronotary-oracle`, `serde` and `serde_json`. `xtask check-deps` permits only the
  oracle workspace edge, scans the crate for the banned crates and requires
  `#![forbid(unsafe_code)]`; a unit test pins the manifest to those three dependencies.
- **Certificate document.** The writer emits the fixed key order of MOD-00 §8.2 /
  MOD-11 §18.9, no timestamps, no newline, compact JSON and the package version under
  `chronotary`. The side `row` is the runtime's system policy row (`cronie.sys`,
  `debian.sys`, `vixie4.sys`, `utc`, `k8s`, `quartz`, ...), matching the worked example
  where a UTC cronie certificate carries `cronie.sys`; `offset_s` is 0 for UTC and the
  fixed offset otherwise. For `never`, `right` is null and `right_days`/`right_times`
  are 0, while `left_times` remains the size of the time set (1 for `0 0 30 2 *`), and
  the claim test uses the product `left_days * left_times == 0`.
- **Counting and claims.** Counts come from the clean-room text parse through
  `cycle_days`/`time_set`, so the CLI and `chronotary-verify` recompute the same values;
  the claim is the engine verdict (`equal`/`not_equal`, `subset`/`not_subset`,
  `never`/`fires`) and negative claims carry the witness from the decision (the
  `fires` witness uses the first firing and a null `right_fires`).
- **Refusals and streams.** A zoned side, two different fixed offsets, or a side whose
  dialect/runtime the oracle does not model or whose text the oracle rejects is E207
  (exit 8) with no file written. `--emit-cert` does not change stdout; the certificate
  is written atomically after stdout and the `certificate written: FILE` line goes to
  stderr. A certificate refusal is also reported on stderr and only adds its exit class,
  so stdout stays byte-identical even on refusal. The flag is defined only on `eq`,
  `subset` and `never`; other commands get clap's unknown-argument error, exit 64.
- **Verifier order.** Schema/unknown-key/size failures exit 64; a missing file or bad
  usage exits 66/64; tzdata, text parsing, shared offsets, all four counts, negative
  witness presence, the claim (with the first differing cycle day from `relate(..., 0)`)
  and the witness fire flags are checked in that order. The negative witness presence
  check runs before the claim truth comparison so EC-ORA-036 (a `not_equal` claim with
  no witness on an equal pair) reports `missing witness` rather than a claim mismatch.
  Successful and rejected lines go to stdout; structural errors and usage go to stderr.
- **Claims and tiers.** `tests/tiers.toml` flips INN-03 to shipped and
  `tests/claims.toml` flips C-29 with its five tests remapped to the existing audit
  tests (`t_11_040_cycle_days...`, `t_11_041_relate...`, `t_16_100_...`, `t_16_125_...`);
  the original C-29 names in the ledger did not exist in this tree. No new claim id is
  added because P-055's claim column is empty. The README carries a `[C-29]` marker,
  documents `--emit-cert`/`chronotary-verify` and removes certificates from the Not
  shipped sentence. No fixture `expect`, plan file, tag, push, merge, rebase or reset is
  touched.

## P2-7 (2026-12-21): Quartz specials in the clean-room text parser

- `crates/chronotary-oracle/src/text.rs` now reads the Quartz day-of-month specials
  `L`, `L-n` (n 0..30), `LW`, `L-nW` and `nW` as `ODom`, and the day-of-week specials
  `L` alone (Saturday), `dL` and `d#k` as `ODow`; names such as `FRIL` and `MON#1` and
  lower-case forms follow R-03 2.1/2.3. Lists of day-of-month items keep the plain-day
  group where core's IR places it; `#` and `dL` remain sole day-of-week items. Misplaced
  or out-of-range forms (`L-31`, `L-W`, `0W`, `#6`, specials after ranges) stay
  `ParseRejected`.
- The oracle model already had the needed `ODom`/`ODow` variants, so no model field was
  added. The small-scope test drops its `known_text_oracle_gap` skip and its
  `oracle_schedule_from_core` fallback; accepted field strings now compare their exact
  value multisets against the text oracle, and `T-18-137` asserts zero skipped or
  disagreeing sets. The 572 previously skipped accepted Quartz strings now compare and
  agree (release `small_scope`: 1,579,682 strings, 0 disagreements, 0 skipped).
- `T-11-058`..`T-11-060` (EC-ORA-043..045) cover the DOM, DOW and rejection tables.
  `T-16-100`, `T-16-125` and `T-16-126` now assert the Quartz `L`/`W`/`MON#1` inputs
  certify from text with no W010; W010 remains for genuinely unmodelled inputs such as
  `@reboot` and zone prefixes. C-30/C-31 wording is unchanged and now matches the
  implemented coverage; the README markers are refreshed by docs-check.

## P2-0 — 2D tape in the playground (INN-6; lane 51, 2026-12-21)

- **Base and commits.** Lane 51 starts at `main` `24f5907`; the feature, tests,
  README/docs wording and screenshot are `e757976` (`feat(web): add the playground
  2D tape (INN-6)`). This section, `docs/GATES.md` and `docs/PLAN-STATUS.md` are the
  following docs commit. No push, merge, rebase, reset, tag or plan edit.
- **Scope.** The offline playground now renders the 2D 24-hour tape under the verdict.
  `web/tape.js` holds the pure wall-clock geometry (`tapeWindow`, `tapeTransitions`,
  `tapeAnchor`, `tapePieces`, `tapeSide`, `tapeTracks`, `tapeSummary`,
  `tapeOffsetAt`); `web/app.js` imports it, calls the existing `occurrences` export
  and draws `#tape-canvas`. There is no new wasm export, core code, dependency,
  network request, framework or CSP directive. `web/package.json` only marks the
  folder as ESM for the Node test and is not copied to the site.
- **Data and window.** The window is 24 wall-clock hours centered on the witness (the
  `decide` witness, including overlap/subset/never/rare, or a translate refusal
  witness), or the next 24 hours from the run clock when there is no witness. Each
  populated side sends one `occurrences` request over `[anchor - 1 h, anchor + 26 h)`
  with `max = 2,000`; for a non-fixed zone one extra `* * * * *` probe over the
  neighborhood (28-30 h, still under 2,000 at one firing per minute) supplies the
  offset changes. The same `chronotary/occurrences/v1` bytes feed the tape and the
  timeline/heatmap.
- **Geometry.** 1 hour = 1/24 of the width, x = each strip's wall clock. A fold
  (clock back) draws a film back to its new wall time and raises the following strip
  by 10 px (`TAPE_LAYER_PX`); a hole belongs to the instant, so the two 1:00 holes sit
  at the same x on layers 0 and 1. A gap (clock forward) is an empty lamp-edged
  interval with no film. 30-minute, 2-hour and whole-day changes need no special
  case. Holes come from the occurrence list; `tapeTracks` colours both/first/second
  by UTC instant and counts them.
- **Accessibility and safety.** `#tape-canvas` has `role="img"` and an `aria-label`
  equal to the visible `#tape-summary` line, which is `aria-live="polite"`; the text
  names the window, each strip's wall-clock window and zone, counts, repeated/missing
  hours, colour legend and truncation. All DOM writes use `textContent` or
  `setAttribute`; no `innerHTML`/`outerHTML`/`insertAdjacentHTML`, `eval` or
  `new Function`. The new asset is same-origin in the hashed asset directory; the
  byte-identical CSP and `connect-src 'self'` are unchanged.
- **Checks and tests.** T-19-017 (web-check) pins the committed HTML, app, tape
  module, ids, role/label, pure-function markers and required asset; T-19-018 mutates
  the canvas id, `role="img"`, `tapeSummary`, `TAPE_LAYER_PX = 10` and the truncation
  text and requires each to fail. T-21-014 checks the README shipped/Not shipped
  wording. `web/tape.test.mjs` (Node, no browser) covers the window, probe
  transitions, anchor, New York fold and gap, Lord Howe 30 min, Troll 2 h, Apia 24 h,
  hole layers and the summary; `node --test web/tape.test.mjs` passes 8/8. Local
  headless Chrome on `out/site` at `e757976` ran all six examples, drew the tape, and
  showed the New York fold as 25 vs 24 firings with `both 24, first only 1`; details
  in `docs/GATES.md`.
- **Not changed.** No new claim (the P2-0 row's claim column is empty; C-26 remains
  the playground claim and its parity test is unchanged), no fixture `expect`, no EC
  id, no `tests/claims.toml` entry, no plan file. `docs/assets/playground.png` was
  regenerated from the new page (1440 × 1600, 38,605 bytes) so the README image now
  includes the tape; the earlier image was 1440 × 1500 without it.

## P2-8 (2026-12-21): deploy-smoke Node parity and the three-OS Action matrix

- **Deploy-smoke Node parity.** `.github/scripts/deploy-smoke-parity.mjs` runs under
  Node 24 (it refuses any other major). It fetches the served `build.json`, the
  content-addressed `chronotary_wasm.js` glue and `chronotary_wasm_bg.wasm`, checks the
  served wasm SHA-256 against `build.json`, initialises the module with `initSync`, and
  runs the six binding playground examples (seven wasm calls, because example 5
  explains both boxes). Each response is compared byte for byte with the CLI JSON from
  the same commit; the CLI is built from the same checkout with the site's
  `CHRONOTARY_VERSION` so the `chronotary` field agrees on tag builds as well as on
  `main`. The script passes `--no-config` and the demo clock
  `--now 2026-12-18T18:00:00Z`; it also checks the wasm `version()` against
  `build.json`. The existing `.github/scripts/deploy-smoke.sh` checks are unchanged.
  `ci.yml` sets up Node 24 with `actions/setup-node` pinned to
  `8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce` (v7.2.0), builds `chronotary-cli`, and
  runs the parity script after the smoke script.
- **Lint JSON parity fix exposed by the new check.** The wasm `lint` document lacked
  the CLI's `span.col_utf16` and `span.col_char` fields. `chronotary-core`'s
  `LintFindingOut` now emits `LintSpanOut` with all four span fields and
  `LintOut::from_findings` takes the source expression; the CLI writer was already
  emitting those fields, so the two documents now agree byte for byte. Six new tests
  in `crates/chronotary-cli/tests/it/wasm_parity.rs` pin the six playground examples.
- **Action end-to-end matrix.** `ci.yml` gains `action-e2e`, a matrix job on
  `ubuntu-latest`, `windows-latest` and `macos-latest` that runs the repository's own
  composite Action with `uses: ./` against the published `v1.0.1` release, scans
  `examples/clean-repo` with `upload-sarif: false`, and then checks that
  `chronotary.sarif` is a non-empty SARIF 2.1.0 report and that the job summary carries
  the text report. `action.yml` resolves
  `github.action_repository || github.repository` in the download step so the same
  manifest works as a published action and as a local checkout; the shell test suite
  checks that fallback. No secret or write permission is added.
- **Workflow guard tests.** `xtask/src/check_workflows.rs` now requires the Node 24
  setup, the same-commit CLI build, the site's `CHRONOTARY_VERSION`, the parity step
  and the three-OS `action-e2e` matrix (local `uses: ./`, explicit `version:`,
  `upload-sarif: false`, and checks for the SARIF report and job summary). Two new
  tests pin those rules.
- **No claims flipped.** P2-8 assigns no claim id; `tests/claims.toml` and
  `tests/tiers.toml` are untouched, no fixture `expect` changed, and no plan file,
  tag, push, merge, rebase or reset is touched.


### OD-07 — GitHub annotations and multi-path scan (lane 59)

- `Format::Github` is a CLI format only for `lint` and `scan`; other commands reject
  it with exit 64. Scan findings use the SARIF URI as the annotation file; lint
  findings omit file and position.
- Multi-path mode is triggered by two or more distinct paths, or by one root with a
  non-empty display (after a missing path is removed). Roots must stay inside the
  current folder (E305, exit 64); a missing path is E300 (exit 66) while the other
  roots still produce their report. Single-path output remains byte-identical; JSON
  gains an optional `roots` key only in multi mode.
- Pre-commit manifest is `language: system`, `entry: chronotary scan --fail-on
  warning --`; the CI job runs `pre-commit try-repo` on the trap and clean examples.

## OD-11 distribution (lane 58, 2026-12-21)

- **Base and scope.** Lane 58 starts at `main` `b506a06` on branch `lane58`; no
  push, merge, rebase, reset, tag or plan edit. The item adds `completions` and
  `man`, `xtask dist`, the committed `dist/` tree, the three release/CI workflow
  changes, offline tests, EC ids and the README/docs updates.
- **Single parser definition.** `args::command()` returns
  `<Cli as CommandFactory>::command()`. Clap 4.6 has only a global
  `subcommand_help_heading`, so `chronotary --help` moves the `completions` and
  `man` lines from `Commands:` into a `Setup:` block after the command list in
  the rendered text; the parser itself stays the source. The man generator gets
  `version(env!("CARGO_PKG_VERSION"))` with `long_version(None)`, so no build
  commit or date other than the fixed `MAN_DATE` (`2026-12-21`) reaches a page.
  Subcommand pages are renamed to `chronotary-<sub>`; clap 4.6's `Command::name`
  takes `&'static str`, so the one process-scoped label is leaked deliberately.
- **Output rule.** Both commands render into memory before writing (clap_complete
  panics on write errors), treat `BrokenPipe` as success, return E303/74 for any
  other write failure, and skip config, stdin and clock reads. Non-text
  `--format` is refused with the fixed messages and status 64.
- **xtask dist.** It builds the debug CLI, runs the four completion generators,
  `man` and one page per subcommand parsed from the `Commands:` and `Setup:`
  help sections, and renders the Scoop and Homebrew manifests from
  `dist/release.toml`, the committed sums copy and the package fields.
  `--check` writes into a scratch directory and prints unified diffs of changed
  or missing generated files. `--release TAG --sums FILE --out DIR` writes only
  `chronotary.json` and `chronotary.rb`. A release tag equal to `release.toml`'s
  tag uses its `archive_layout`; any other tag uses layout 2 (archives with
  `completions/` and `man/`). The committed manifests describe `v0.9.0`
  (`archive_layout = 1`) and its sums copy is the byte copy of the live v0.9.0
  `SHA256SUMS` asset (SHA-256
  `37c78f9276ddb0aea4fa6d90160f0c945104ba6b6b44303ba91e233901c06e2a`).
- **Release wiring.** `release.yml` archives copy `dist/completions` and
  `dist/man` next to the root binary; Linux uses GNU tar with deterministic
  flags and macOS uses `gtar` (bsdtar has no `--sort`); the Windows zip keeps
  `Compress-Archive` and is not claimed reproducible. The publish job runs
  `cargo xtask dist --release "$TAG" --sums dist/SHA256SUMS --out dist-out` after
  writing `SHA256SUMS`, attests `dist-out/*` separately and uploads both
  manifests; they stay outside `SHA256SUMS` because they contain its hashes.
- **Install workflow.** `dist-install.yml` triggers on `release: published`
  (including prereleases) and `workflow_dispatch` with `tag`. The Ubuntu leg
  compares `dist/sums/<tag>.SHA256SUMS` with the live asset before checking out
  the tag for `cargo binstall`; macOS uses `brew tap-new --no-git` with the
  release-asset formula, `brew style`, install and test; Windows verifies the zip
  with `sha256sum -c` and installs Scoop from the pinned `ScoopInstaller/Install`
  commit `e983215f03f87e63e341337fe106fb5fc9c35bd1` after checking the
  installer's committed SHA-256, then runs `chronotary --version`. macOS has no
  `sha256sum` by default, so its leg uses `shasum -a 256 -c` on the one selected
  asset line. The binstall leg passes `--pkg-url` because an rc tag is not the
  package version.
- **EC ids and claim.** OD-11.E1..E15 map to EC-REL-024..EC-REL-038 in
  `docs/EDGE_CASES.md`; the catalogue meta-test is green at 498 shipped ids and
  203 doc-linked ids. Claim C-48 is added to `tests/claims.toml` with the
  offline tests T1-T3, T7 and T8 (the `T11` BrokenPipe unit tests and the
  workflow guards are additional). The live `dist-install` run, `brew install`,
  Scoop install and binstall install are CI-only and were not executed from this
  lane (no push/tag); `check-workflows` guards their shape, and the rc dry run
  remains the merge-manager step.
- **Workflow guards.** `check_workflows` now requires the `dist-shells` and
  `dist-pwsh` jobs, `cargo xtask dist --check` in the `xtask` job, the archive
  contents and tag-time manifest steps in `release.yml`, and the sums/asset
  verification and install commands in `dist-install.yml`. Three new tests pin
  those rules; the existing synthetic workflow fixtures were extended so the
  older guard tests keep testing their own rules.
- **Not touched.** No fixture `expect`, `tests/tiers.toml`, plan file, tag, push,
  merge, rebase or reset.

## Lane 56 (2026-12-21): P0 fixture wiring and enforced classification

- **What moved.** The deferred table had 485 rows, six of which were duplicate ids
  already shipped (EC-LINT-014/015/019/114/115/119 and the EC-QZ-004..011 group were
  already fixture rows). Lane 56 newly wires 186 ids: 156 become fixture rows (150 new
  rows plus the six already-present LINT rows) and 30 become integration doc links.
  The shipped catalogue is now 669 ids with 561 fixture rows and 224 doc-linked ids;
  293 ids remain deferred.
- **New fixture files and runner support.** `fixtures/edge/lex.toml`,
  `p0_parse.toml`, `p0_tz.toml`, `p0_occ.toml`, `p0_decide.toml`,
  `p0_translate.toml`, `p0_why.toml` and `p0_dst.toml` carry explicit `expect`
  values. The core driver gains the `tz` op (zone lookup with W004 warning
  expectations), an optional `anchor` field for anchored triggers, and the
  `warnings` expectation key. Existing `expect` values were not weakened.
- **Enforced classification.** Every remaining deferred id has exactly one entry in
  `tests/deferred_classification.toml` with an area, category, reason and
  `covered_by`. `crates/chronotary-core/tests/it/deferred_classification.rs`
  (`t_18_149`) fails if a deferred id has no entry, an entry names a non-deferred or
  shipped id, the reason is too short, the category is unknown, or `covered_by`
  does not resolve to an existing `t_mm_nnn*` test function or repository path.
  `t_18_150` is the negative regression for a missing entry and a bad reference.
- **Counts.** The 293 remaining ids are classified across CAL 32, CLI 17, DEC 13,
  DOC 7, DST 11, EXP 13, INC 21, IR 27, LEX 1, LINT 2, OCC 9, ORA 19, ORX 23,
  REL 23, SCAN 48, TR 3, TST 1, TZ 3, VIX 1, WASM 18 and WHY 1. None of them is
  claimed as a fixture row or doc link.
- **One canonical-rendering note.** EC-TR-008's spec table shows the proved gha text
  `0 0-2,22-23 * * 1-5`, while the existing T-12-008 unit test and the renderer emit
  the equivalent `0 0-2,22,23 * * 1-5`. The fixture pins the renderer/T-12-008 text;
  the semantic proof is unchanged.

## OD-01 (lane 57, 2026-12-21): certified autofix `lint --fix`

- **The proof gate is the one place that accepts a rewrite.** `prove_fix` proves
  each candidate under every required runtime: both sides are cross-parsed, the
  equality decision must carry `ExactPeriodProof`, the oracle's 146,097-day audit
  must agree for UTC and fixed offsets, and re-linting must add no rule and hide
  no warning/error other than the rule being fixed. E902/E903 abort with exit 7
  before the write phase; the write phase is a separate guarded function so no
  writer is called when a proof failed (T11).
- **Suggestion candidates are reported, never applied.** CP003/CP012/CP026/CP028
  are proved once against the original for their witness; a proved-equal
  suggestion becomes `suggestion-equal`, not a fix. Only portable candidates
  (CP004/CP016) enter the three-round accept loop, and the final text is proved
  once more directly against the original.
- **`to_dialect_text` and the CP016 candidate.** The design's expected CP016
  text writes a full field as `*`; the shipped MOD-02 renderer kept `0-59` when
  the star flag was false. Rather than weaken a MOD-02 test or edit an OD-01
  expectation, the candidate normalizes the five k8s time/day fields whose bits
  are full to `*` (the full-range and star readings are the same in k8s/robfig).
  This is the only place OD-01 adapts the renderer and is limited to CP016.
- **Raw spans are additive and fail closed.** `Extracted.raw` records the file
  bytes of the value (quotes excluded) and, for crontab, one range per field;
  block scalars and aliases are `None`. Splice decodes and compares the raw
  bytes with the extracted value, checks encodability in the original style,
  and re-extracts the whole file after splicing; any mismatch refuses the file
  as `not-addressable`/`quoting` and writes nothing.
- **The atomic writer is shared.** `render::write_atomic` now takes
  `expect_old: Option<&[u8]>`, returns `WriteError::{Symlink, ReadOnly,
  FileChanged, Io}`, keeps the target's permissions, flushes and syncs the temp
  file, and removes it on every error. `scan --output` and `--emit-cert` pass
  `None`. The re-read is detection, not a lock; the re-read-to-rename window,
  hard-link breakage and Unix owner/ACL loss are documented limits (README,
  LINT_RULES §Fixes).
- **E304 and outcomes.** E304 `FIX_SOURCE_CHANGED` (exit 74) reports a changed
  source; read-only targets reuse E303. The JSON schema is
  `chronotary/lint-fix/v1`; expression mode adds `fix` to `chronotary/lint/v1`.
  The summary grammar is pinned in `lint_fix.rs`; write failures are reported
  as errors and excluded from the line.
- **Evidence lane.** Acceptance dry run on `examples/fix-demo` prints five
  would-fix results (`tick.yaml`, `odd-days.yaml`, two in `two-jobs.yaml`,
  `crlf.yaml`), the `plain-empty.yaml` quoting refusal, three not-equal
  refusals (`etc/crontab` CP003 and CP026, `nightly.yml` CP004 under gha) and
  the pinned summary `fixes: 0 applied, 5 would apply, 3 refused (not equal),
  1 skipped; 0 files changed; tzdata 2026f`, exit 1. The T12 property test runs
  256 quirky k8s cases; the T13 fixture guard covers every lint row; the SARIF
  half validates against the committed 2.1.0 schema.
- **No plan edits and no claim flip.** The C-48 row is `shipped = false`
  until the lane merges; no plan file, tag, push, merge, rebase or reset is
  touched. `examples/fix-demo/crlf.yaml` is kept binary by the existing
  `examples/** -text` attribute.

## 2026-12-21 — OD-09 supply chain

- **`deny.toml` licence list.** The allow list is the seven identifiers in the
  metadata graph for the five `[graph] targets`: Apache-2.0, BSD-3-Clause, MIT,
  MIT-0, Unicode-3.0, Unlicense and Zlib. Zlib belongs to `foldhash`, which is
  reachable through the optional `toml` dependencies and appears in the SBOM
  graph; cargo-deny's feature graph does not encounter it, so its
  `license-not-encountered` warning remains while `cargo deny --locked check`
  still exits 0. Removing Zlib would make the metadata-recomputed licence set
  differ from the policy, so it stays.
- **SBOM edge kinds.** cargo-cyclonedx 0.5.10 with `--spec-version 1.5
  --target x86_64-unknown-linux-musl` emits the normal plus build edge walk from
  `chronotary-cli` (the four workspace dependencies included, the root package
  excluded, dev-dependencies excluded). `sbom_check.rs` compares against that
  one set, not "either" normal or normal+build.
- **Marker choice.** `dep_count` is `deps.with_build` (normal plus build edges,
  excluding workspace crates), matching the SBOM's build-graph wording;
  `deps.normal` and `deps.workspace` remain in the JSON for transparency.
  `repro_sha256` renders `not recorded` while `repro.sha256` is empty.
- **Repro fields are not fabricated.** The lane could not push or trigger CI, so
  `docs/supply-chain.json` records `repro.builds = 0` and an empty `sha256` /
  `run_url`. A human updates those from a future `repro-compare` run; the
  offline `--verify` does not compare them.
- **Local supply-chain evidence.** cargo-deny 0.22.3 (`--locked check`), cargo
  audit 0.23.0 (`--deny warnings`) and cargo-cyclonedx 0.5.10 were downloaded as
  release binaries and run in this lane. Both readers reported zero unignored
  advisories at advisory DB `6fe4086e32f60eab01f048dee05c271c9b681994`; the SBOM
  check passed against the generated SBOM. cargo-geiger was unavailable locally,
  so the committed document records `"tool": "lexical-census"` and
  `ours = 0`; the CI `supply-chain` job tries cargo-geiger 0.14.0 on main only
  and falls back to the same census when it fails.
- **CI-only jobs.** The new `ci.yml` `supply-chain`, `repro-a`, `repro-b` and
  `repro-compare` jobs and `release.yml` `repro-check` were not executed here
  (no push/tag). Their shape, pins, permissions, env equality and SBOM-before-
  checksums order are guarded by `check-workflows`; the live runs remain the
  merge-manager step.
- **EC ids and claim.** OD-09.E1..E15 map to EC-REL-039..EC-REL-053 in
  `docs/EDGE_CASES.md`; the offline unit tests in `xtask/src/supply_chain.rs`
  are the doc-linked tests, and the catalogue meta-test now also scans that one
  file for `/// EC-...` links. Claim C-49 is added to `tests/claims.toml` with
  the five offline tests T1, T2, T3, T4 and T8.
- **Workflow guards.** `check_workflows` now requires the supply-chain job, the
  three repro jobs, the release `repro-check` job and the SBOM publish order;
  `pages` must not depend on any of the new non-deploy jobs. Two new tests pin
  those rules, and the existing synthetic workflow fixtures include the new
  jobs so the older guard tests keep testing their own rules.
- **Not touched.** No fixture `expect`, `tests/tiers.toml`, plan file, tag, push,
  merge, rebase or reset. No `rust-toolchain.toml` is added; the recipe passes
  `1.98.0` explicitly.

## OD-04 (lane 67, 2026-12-21): Kani bounded proofs

- **Harnesses.** `crates/chronotary-core/src/proofs.rs` is a `#[cfg(kani)]` module
  with the 18 OD-04.3 harnesses: `kani_civil_anchors`, the three civil round-trip and
  successor proofs, `kani_period_400_years`, `kani_year_length`, `kani_leap_rule`,
  `kani_weekday_successor`, `kani_cycle_round_trip`, `kani_floor_div_mod`, the five
  `kani_bits*_ops` proofs generated by one macro, `kani_tod_next`,
  `kani_instant_no_overflow` and `kani_count_no_overflow`. `lib.rs` adds
  `#[cfg(kani)] mod proofs;`; the root `[workspace.lints.rust]` table declares
  `cfg(kani)` and `cfg(kani_selfcheck)` so `-D warnings` accepts the gates.
- **Bound.** The proved year domain is `Y_MIN = -9999` to `Y_MAX = 9999`, the day
  domain is `Z_MIN = -4,371,587` to `Z_MAX = 2,932,896`. `docs-check` reads those
  two constants from `proofs.rs` and fills the `kani_year_min` and `kani_year_max`
  markers, so the claim cannot drift from the harness domain.
- **Plan arithmetic defect, reported not followed.** OD-04.3 and OD-04.E1 give
  `Z_MIN = -4,371,588`; Hinnant's formula and jiff give `-4,371,587`
  (`era = -25`, `yoe = 0`, `doe = 306`: `-25 * 146,097 + 306 - 719,468`). The
  existing `t_07_032` jiff differential is the independent check. E1 and the harness
  use the correct value; E2 (`2,932,896`) is correct. A plan amendment is requested
  for the off-by-one in OD-04.3 and OD-04.E1.
- **Kani pin.** `kani-version: "0.68.0"` in `.github/workflows/kani.yml`, on
  `ubuntu-latest`, one matrix group per harness family so a slow group cannot starve
  the others. The action is pinned to the full commit SHA
  `f838096619a707b0f6b2118cf435eaccfa33e51f` (`v1.1`) because the repository rule
  forbids tag references in workflows; `v1.1` is the release that carries the
  `kani-version` input the design's `@v1` sketch assumes. `T2` checks the version,
  the core working directory, the full SHA and the tag comment.
- **No local Kani run.** Kani and CBMC are not installed on the build machine and
  `cargo kani setup` takes hours, so no harness was executed here. `docs/TESTING.md`
  section "Kani" therefore records every harness as `not run locally`; no measured
  time and no `VERIFICATION:- SUCCESSFUL` result is claimed. The T5 deliberately
  wrong harness (`kani_selfcheck_weekday_is_wrong`, asserting Thursday is 3) exists
  under `#[cfg(kani_selfcheck)]` but was not run either; it is excluded from the CI
  registry by `xtask/tests/kani_registry.rs`.
- **Registry guard.** `xtask/tests/kani_registry.rs` T1 scans the proof names
  (including the macro-generated bits harnesses), compares them with the
  `docs/TESTING.md` table both ways, and requires every harness to match exactly one
  `kani.yml` matrix group. T2 pins the version, the working directory, the full SHA
  and the tag comment. Because `readme_claims` scans `crates/` and `xtask/src` only,
  claim C-51 names the five E1-E12 unit tests (T3) instead of the integration test.
- **Claim stays false.** C-51 is added to `tests/claims.toml` with
  `shipped = false`; the `[C-51]` README marker is deliberately absent until the
  `kani` job is green. Flipping it is the merge-manager step, not this lane's.
  `readme_claims`' ledger-size assertion moves from C-01..C-50 to C-01..C-51, the
  same extension the two previous OVERDRIVE lanes made for C-49 and C-50.
- **`from_word`.** The bitset macro gains a `#[cfg(kani)] pub(crate) const fn
  from_word(raw)` so a harness can quantify over every masked word without joining up
  to 60 `insert` calls. It is absent from ordinary builds; no production behaviour
  changed.
- **Unwind.** The design estimated 26 for `kani_tod_next`; the harness uses 70
  because a symbolic set with empty seconds walks every minute of one hour before
  advancing, which 26 cannot cover. The bits harnesses use 65. Both are recorded in
  the TESTING table and must be confirmed by the first CI run.
- **Not touched.** No fixture `expect`, `tests/tiers.toml`, plan file, tag, push,
  merge, rebase or reset. No `verify/kani-shim/` is added; the fallback is only for a
  Kani build failure, which has not been observed because Kani did not run here.
