# Agreement matrix and release notes

`cargo xtask agreement` recomputes the foreign-oracle agreement matrix from
`fixtures/oracle/manifest.json`, the committed answer files under
`fixtures/oracle/answers/`, and the rulings in `fixtures/oracle/divergences.toml`.
It runs the existing P-015 comparator and writes
`target/chronotary/agreement.json` (or `$CARGO_TARGET_DIR/chronotary/agreement.json`
when that variable is set). The ST-2 Node oracles (`cron-parser-5.10.7` and
`croner-11.0.1`) join the columns from their committed answers; their profiles
are compared in the UTC subset by the comparator, so non-UTC rows appear as
`skipped`.

The file uses schema `chronotary/agreement/v1`. Its keys, in order, are `schema`,
`tzdata`, `rows`, `columns`, `cells` and `unruled_total`. `rows` is the fixed list
`vixie`, `k8s`, `quartz`, `dst`, `accept`, `rare`. `columns` is the oracles that
have a committed answer file, in manifest order; an oracle without one is not a
column. Every row and column is present even when that oracle did not answer that
set, in which case its cell is all zeroes.

Each cell holds `agree`, `excused`, `unruled` and `skipped`. `excused` maps each
`DIV-` id to the number of mismatches it excuses; a mismatch covered by more than
one ruling is a double excuse and fails the comparator. `skipped` counts the
comparator's not-computable rows: DENY-zone tzdata skips, UTC-only profile rows
outside UTC, non-calendar triggers and other rows that cannot be compared. The
four counts add up to the rows the comparator read for that oracle and set.
`unruled_total` is the sum of every cell's `unruled`; when it is non-zero the
command writes the file and exits 1.

`--verify` compares the existing file with the freshly computed JSON without
writing it and fails when the file is missing or stale. `--format json` prints
the same JSON to stdout instead of the summary line.

`cargo xtask release-notes <tag>` renders deterministic Markdown for a GitHub
release: a `## Chronotary <tag>` heading, the tzdata release and build commit,
the conventional commits since the previous tag grouped by type, release assets
and checksums when a `SHA256SUMS` file is available, and a verify section. The
commit range ends at `<tag>` when that tag exists; before tagging it ends at
`HEAD`, so the command works before the tag is created. `--require-tag` makes a
missing target tag an error instead. `SHA256SUMS` is discovered in `dist/`, the
repository root or `out/`, or can be passed with `--sums FILE`. `--output FILE`
writes the Markdown to a file instead of stdout. The attestation verify line is
included only when claim C-35 is marked shipped.
