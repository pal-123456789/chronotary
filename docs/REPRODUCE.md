# Reproducing the Linux binary

This page records the exact environment and commands behind the two-runner
reproducibility check, and what that check does not claim. It is the human
reference for the `repro-a`, `repro-b`, `repro-compare` and release
`repro-check` jobs.

## Environment

Every job of the recipe uses the same values:

| Setting | Value |
|---|---|
| runner | `ubuntu-24.04` |
| toolchain | `1.98.0`, installed explicitly with the `x86_64-unknown-linux-musl` target |
| system package | `musl-tools` |
| command | `cargo build --release --locked --target x86_64-unknown-linux-musl -p chronotary-cli` |
| commit env | `CHRONOTARY_COMMIT` set to the GitHub commit SHA |
| incremental | `CARGO_INCREMENTAL=0` |
| time env | `SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)`, written to `$GITHUB_ENV` |
| cache | `repro-a` uses `Swatinem/rust-cache`; `repro-b` and the release checks are cold builds |

`repro-a` builds in the default checkout path. `repro-b` checks out into
`elsewhere/x` and sets `CARGO_TARGET_DIR=$RUNNER_TEMP/t2`, so an absolute path
leak shows up as a hash difference. Each job records `rustc -Vv` in
`rustc.txt`, `$ImageVersion` in `image.txt`, and the binary hash in
`chronotary.sha256` as `<sha256>  chronotary`.

## Commands

After both CI artifacts are downloaded into `repro-a` and `repro-b`:

```text
cargo xtask repro-compare repro-a repro-b
```

The command compares the two hashes, the two `rustc -Vv` outputs and, when
present, the two runner image versions. It prints `repro-compare: 2/2 equal`
only when all of them match. A differing hash prints both hashes and
`hint: check the commit env and rustc -Vv`; a differing toolchain prints
`toolchains differ`; differing runner images are named when the hashes differ.

On a tag, `release.yml` runs `repro-check` in the same workflow run as `build`:
it downloads the `bin-x86_64-unknown-linux-musl` artifact, verifies the archive
against its `.sha256` file, extracts `chronotary`, hashes it as `repro-tag`,
rebuilds cold in `elsewhere/x` with `CARGO_TARGET_DIR=$RUNNER_TEMP/t3`, and runs:

```text
cargo xtask repro-compare repro-tag repro-cold
```

`repro-check` is not in `publish`'s `needs`, so a reproducibility mismatch never
blocks the release. Both the Linux build leg and `repro-check` use the runner,
toolchain, package and command in the table above.

## What is claimed

The Linux `x86_64-unknown-linux-musl` binary built by `repro-a` and `repro-b`
on the pinned `ubuntu-24.04` image has the same SHA-256, and `rustc -Vv` is
equal. The same comparison is repeated at tag time against the release leg.

The claim is limited to two fresh CI runners of the pinned image. A build on
another distribution is not claimed to have the same hash: the system linker
(`cc`) differs between distributions. If hashes differ, the human procedure is
`sudo apt-get install -y diffoscope`, download both binaries, and run
`diffoscope a b | head -200`; the usual causes are a path leak (a fix is
`--remap-path-prefix` in every build of the recipe via `RUSTFLAGS`, recorded in
`docs/DECISIONS.md`) or a different commit env.

The SBOM is not part of the hash claim. `cargo cyclonedx` writes a CycloneDX
`serialNumber` and `metadata.timestamp` that differ between two generations of
the same tag; `sbom-check` compares the component set, not the bytes. The SBOM
is attached to the release, listed in `SHA256SUMS` and covered by the build
provenance attestation.

## What is not claimed

- No cross-distribution hash equality.
- No byte-reproducible SBOM.
- No reproducibility claim for the Windows or macOS binaries; only the Linux
  binary is in the recipe.
- The lexical unsafe census reads every `.rs` file under a package directory,
  including code behind `#[cfg]` for other targets. It is a keyword count, not a
  use count; when the primary `cargo-geiger` report is unavailable the
  supply-chain document says `"tool":"lexical-census"`.
- The SBOM component set is the normal plus build edge walk from
  `chronotary-cli` for `x86_64-unknown-linux-musl`; dev-dependencies are not in
  the graph of the shipped binary.

## Current recording

`docs/supply-chain.json` records the last admitted CI comparison. The two-runner
hash is `<!--V:repro_sha256-->not recorded<!--/V-->` until a CI `repro-compare`
run is committed by a human; the artifact from the `supply-chain` job is never
auto-committed. The offline check recomputes only the dependency, licence,
`unsafe.ours` and ignore-list fields:

```text
cargo xtask supply-chain --verify
```

The advisory counts and the geiger census come from CI runs. `docs-check` reads
the same document for the `dep_count`, `dep_unsafe`, `advisories`,
`advisories_ignored`, `supply_chain_as_of` and `repro_sha256` markers.
