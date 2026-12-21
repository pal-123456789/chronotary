# Notes for the human

Open points at the final tag (21 December 2026). The lane-by-lane records that were here are in
the git history of this file and in `docs/DECISIONS.md` and `docs/GATES.md`.

## Plan rulings still open
- MOD-07 §18.4 W5 prints `year_off: 26` for February 2027; the table rule gives 27. The code and
  T-07-025 use 27 (`docs/DECISIONS.md`).
- MOD-11 §18.3 says no fold after 1970 is larger than two hours; `Antarctica/Vostok` has a
  seven-hour fold. The code probes one day each side and T-11-043 asserts the measured value.

## Not done (also listed in the README "Not shipped" section)
- Mutation score, a full green Kani run, OD-08 benchmarks, OD-12 systemd oracle, `cronie-sim`.
- Fuzz: the Debian runtime needs its own oracle grammar (vixie4 step-fill rule must not apply to Debian); a `diff_next` input timed out. Both are listed in the README Fuzzing section.
