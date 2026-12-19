# Recorded fixture `expect` changes

This file lists every change to an existing fixture `expect` value. Each change is
mirrored by `revised = "<reason>"` on the row and by the `cargo xtask
check-fixture-flips` check.

## P-041b: CP027 is now registered

`CP027 uneven-step` is a P1 rule in MOD-14, and section 18.4 lists CP027 as an
allowed companion of the two P0 `CP004` fixtures. Those rows were written for
P-030, when CP027 was not in `RULES`, so their exact rule sets were incomplete.
Registering CP027 (as P-041b requires) makes the derived finding sets below.
The change was authorized by the merge manager before it was made; no production
trigger or fixture input changed.

| Row | Old `expect.rules` | New `expect.rules` | Reason |
|---|---|---|---|
| `EC-LINT-004` | `["CP004"]` | `["CP004", "CP027"]` | DOM `*/2`: 31 mod 2 != 0, so CP027 fires alongside CP004. |
| `EC-LINT-042` | `[]` | `["CP027"]` | DOM `*/2` with the other day field open: CP004 is silent, CP027 fires. |

Both rows also gained `companions = ["CP027"]` and `revised = "P-041b: CP027 is
now registered; MOD-14 §18.4 lists it as the allowed companion"`.

The two corresponding P0 unit-test assertions in
`crates/chronotary-core/src/lint/rules/cp004_star_step_quirk.rs` were updated to
the same derived sets. No other fixture `expect` value was changed.
