#!/usr/bin/env bash
# Download the release binary for this runner, verify it against SHA256SUMS, then extract it.
set -euo pipefail

: "${VER:?}"
: "${REPO:?}"
: "${RUNNER_OS:?}"
: "${RUNNER_ARCH:?}"
: "${RUNNER_TEMP:?}"
: "${GITHUB_PATH:?}"

case "${RUNNER_OS}-${RUNNER_ARCH}" in
  Linux-X64)   asset=chronotary-x86_64-unknown-linux-musl.tar.gz ;;
  Windows-X64) asset=chronotary-x86_64-pc-windows-msvc.zip ;;
  macOS-ARM64) asset=chronotary-aarch64-apple-darwin.tar.gz ;;
  macOS-X64)   asset=chronotary-x86_64-apple-darwin.tar.gz ;;
  *)
    echo "::error::unsupported runner ${RUNNER_OS}-${RUNNER_ARCH}"
    exit 2
    ;;
esac

if command -v sha256sum >/dev/null 2>&1; then
  sum="sha256sum"
else
  sum="shasum -a 256"
fi

if [ "$VER" = latest ]; then
  tag=$(gh release view -R "$REPO" --json tagName -q .tagName)
else
  tag="$VER"
fi

workdir="$RUNNER_TEMP/ct"
mkdir -p "$workdir"
gh release download "$tag" -R "$REPO" -p "$asset" -p SHA256SUMS -D "$workdir"
cd "$workdir"
grep " $asset\$" SHA256SUMS | $sum -c --strict -
case "$asset" in
  *.zip)
    if [ "${RUNNER_OS:-}" = "Windows" ]; then
      powershell.exe -NoProfile -Command "Expand-Archive -LiteralPath '$asset' -DestinationPath '.' -Force"
    else
      unzip -q "$asset"
    fi
    ;;
  *) tar -xzf "$asset" ;;
esac
echo "$workdir" >> "$GITHUB_PATH"
