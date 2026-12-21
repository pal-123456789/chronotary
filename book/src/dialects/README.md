# Dialects

One chapter per shipped dialect. "Shipped" means `tests/tiers.toml` marks the
dialect's tier `shipped = true` and `chronotary parse --dialect <d>` does not
return `E034` (`DIALECT_NOT_ENABLED`).

| Dialect | Chapter | Support tier |
|---|---|---|
| Vixie / cronie | [Vixie / cronie](vixie.md) | P0 |
| POSIX | [POSIX](posix.md) | P0 |
| GitHub Actions | [GitHub Actions](gha.md) | P0 |
| Kubernetes / robfig | [Kubernetes / robfig](k8s.md) | P0 |
| Quartz | [Quartz](quartz.md) | P0 |
| AWS EventBridge | [AWS EventBridge](aws.md) | ST-3 (shipped) |
| Spring | [Spring](spring.md) | ST-6 (shipped) |
| systemd | [systemd](systemd.md) | ST-7 (shipped) |
| Not shipped | [Not shipped](not-shipped.md) | — |

Each chapter uses the same seven headings so the comparison is direct. The
catalogue of edge cases is [EDGE_CASES.md](../EDGE_CASES.md), the codes are
[ERROR_CODES.md](../ERROR_CODES.md), and the lint ids are
[LINT_RULES.md](../LINT_RULES.md).
