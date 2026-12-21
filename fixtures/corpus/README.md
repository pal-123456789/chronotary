# Corpus provenance and licence policy

These files are a short, factual extract of public cron schedules, collected
with `cargo xtask corpus collect` and the collector's own GitHub login. Each
row stores a schedule string, its zone and the public source URL at a pinned
commit. No file body, command, comment, author, committer or address is stored.

## Licence policy

A file is kept only when GitHub reports one of the licences in
`xtask/src/corpus/privacy.rs` (`MIT`, `Apache-2.0`, the BSD and GNU family,
`MPL-2.0`, `ISC`, `Unlicense`, `CC0-1.0`, `0BSD` and the like). Anything else,
including a repository with no detected licence, is counted in
`manifest.json` under `counters.dropped_unlicensed` and stores nothing.

The repository's own licence does **not** cover these rows. Each row carries
the source repository's SPDX id in its `license` key so the provenance and the
terms travel with the extract.

## Opt-out

If a repository owner wants a row removed, open an issue with the source URL;
the row is removed in the next commit and the manifest counters are refreshed.
No name, owner or repository appears in `docs/CORPUS.md` or in
`target/chronotary/corpus.json`.

## Files

| File | Content |
|---|---|
| `gha.jsonl` | one row per distinct GitHub Actions workflow blob and schedule |
| `k8s.jsonl` | one row per distinct Kubernetes `CronJob` blob and schedule |
| `crontab.jsonl` | one row per distinct crontab blob and schedule |
| `crond.jsonl` | the `cron-d` kind, when a collection finds one |
| `manifest.json` | collection date, `gh --version`, query shards and counters |

The row shape is validated by `cargo xtask corpus verify` and by the tests in
`xtask/tests/corpus.rs`.