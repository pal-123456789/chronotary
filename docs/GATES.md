# Gates

Every gate is a deadline, not a start time. Commands are run by the human or the agent
and the actual output is recorded here. A cut row removes its items from the gate list
(A-52 Q-05) and the cut is logged in `docs/DECISIONS.md`.

## G-01 — skeleton + placeholder live — GREEN

- **When:** 2026-12-18 18:11 UTC / 23:41 IST, H+0:11 (gate commit `4745107463504c2e4b01c207d5b63d6645605065`).
- **Local:** `cargo test --workspace --locked` green; `cargo run --locked -p chronotary-cli -- --version` prints `chronotary 0.1.0 (tzdata 2026f; jiff 1.1.0; tz-rs 0.7.3; commit dev)`.
- **CI:** run 50357120546 — all five test legs (Windows/Ubuntu 1.98.0 + stable, macOS stable), lint, site and pages jobs green.
- **Pages:** `build.json.commit` = `4745107463504c2e4b01c207d5b63d6645605065` = `git rev-parse HEAD`; root returns 200.
- **Probe:** `probe.wasm` returns 200, `Content-Type: application/wasm`, `Content-Length: 8`; root `Content-Type: text/html; charset=utf-8`, `Cache-Control: max-age=600`, HSTS present.
- **Live:** <https://pal-123456789.github.io/chronotary/> (placeholder; P-040 replaces the page).
