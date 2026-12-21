# Not shipped

The generated "Planned, not shipped (not counted)" appendix of the
[edge-case catalogue](../EDGE_CASES.md) is empty in this build: every STRETCH
item listed in `tests/tiers.toml` ships — ST-3 (AWS EventBridge), ST-4 (Debian
and Vixie 4 runtimes), ST-6 (Spring), ST-7 (systemd) and ST-8 (LSP).

A build that lacks a dialect refuses it at parse time with `E034`
(`DIALECT_NOT_ENABLED`); see [ERROR_CODES.md](../ERROR_CODES.md). The dialect
chapters cover only shipped dialects: Vixie / cronie, POSIX, GitHub Actions,
Kubernetes / robfig, Quartz, AWS EventBridge, Spring and systemd.

The [support matrix](../SUPPORT_MATRIX.md) marks each dialect column with its
support tier (`P0`, `ST-3`, `ST-6`, `ST-7`).
