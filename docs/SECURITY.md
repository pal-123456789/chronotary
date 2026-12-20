# Security

## Supported versions

The latest `1.x` release only.

## Reporting

Use GitHub private vulnerability reporting on the repository (Settings → Code
security → Private vulnerability reporting). The repository contains no private
email address; reports stay in GitHub's private advisory flow.

## Threat model

| Asset / input | Trust | Control | Test |
|---|---|---|---|
| CLI expression argument | untrusted | 4,096-byte cap (E002), ≤ 256 list items (E009), ≤ 10 digits (E008), no panics | hostile suite T-18-020..099 (`hostile.rs`), proptest `arb_bytes` |
| scanned repository tree | untrusted | no symlink following, 1 MiB/file (SC002), 10,000 files (SC003), YAML budget 64/64/100,000 (SC005), at most 4,096 YAML documents per file, duplicate keys are an error; an unparsable Kubernetes file containing `{{` is SC012 (note), not an error | MOD-15 EC-SCAN rows |
| editor LSP buffers | untrusted | 1 MiB per document (SC002), 200 open documents, only buffers the editor sends, no filesystem walk; malformed messages are logged and the loop continues; unknown requests get `MethodNotFound` | EC-LSP-003/005/007/010, T-22-003/005/007/010 |
| echoed user bytes | untrusted | `escape_for_display`: output is ASCII | T-16-016 |
| browser playground input | untrusted | 16 KiB request cap (E302), `textContent` only, binding CSP, no storage, state only in `#s=` | T-19, `web-check` |
| release binaries | must be authentic | SHA256SUMS + build-provenance attestation; `action.yml` verifies the checksum before extracting | MOD-20 EC-REL |
| CI | privileged | workflow `permissions: contents: read`, widened per job; every `uses:` pinned to a SHA; `inputs.*` passed through `env:` | `xtask check-workflows` |

## Out of scope

`frame-ancestors` cannot be set on GitHub Pages (a meta CSP ignores it). The impact
is low: the page holds no credentials and has no state-changing action.

## Network and telemetry

The CLI opens no socket. The LSP server reads and writes only the stdio pipes of its
client; it opens no socket and walks no filesystem. The playground uses
`connect-src 'self'` and loads only its own files. There is no telemetry. The LSP
server reads the system clock at its I/O boundary for hover and diagnostics; core never
reads it.

## Secret hygiene

`cargo xtask check-secrets` scans tracked files with `git grep` for token-shaped
strings and fails naming the file and line. It runs in the CI xtask job. The
patterns are assembled in code so the check does not match its own source. No
credentials, tokens or private keys belong in the repository.
