#!/usr/bin/env bash
# Shell checks for the composite Action (T-20-004, T-20-005, T-20-008, T-20-023).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/.." && pwd)
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

BIN="$TMP/bin"
RELEASE="$TMP/release"
WORK="$TMP/work"
mkdir -p "$BIN" "$RELEASE" "$WORK"
export FAKE_RELEASE="$RELEASE"
export FAKE_EXTRACT_LOG="$TMP/extract.log"

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

cat > "$BIN/gh" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
if [ "${1:-}" = release ] && [ "${2:-}" = view ]; then
  echo v1.0.0
  exit 0
fi
dir=""
all=("$@")
for ((i = 0; i < ${#all[@]}; i++)); do
  if [ "${all[$i]}" = "-D" ]; then
    dir="${all[$((i + 1))]}"
  fi
done
[ -n "$dir" ] || { echo "fake gh: no -D directory" >&2; exit 1; }
for ((i = 0; i < ${#all[@]}; i++)); do
  if [ "${all[$i]}" = "-p" ]; then
    name="${all[$((i + 1))]}"
    cp "$FAKE_RELEASE/$name" "$dir/$name"
  fi
done
EOF

cat > "$BIN/tar" <<'EOF'
#!/usr/bin/env bash
echo "tar $*" >> "$FAKE_EXTRACT_LOG"
exit 0
EOF

cat > "$BIN/unzip" <<'EOF'
#!/usr/bin/env bash
echo "unzip $*" >> "$FAKE_EXTRACT_LOG"
exit 0
EOF

cat > "$BIN/chronotary" <<'EOF'
#!/usr/bin/env bash
printf 'fake chronotary report: %s\n' "$*"
touch chronotary.sarif
exit "${FAKE_SCAN_EXIT:-0}"
EOF

chmod +x "$BIN/gh" "$BIN/tar" "$BIN/unzip" "$BIN/chronotary"

# T-20-023: an unsupported runner fails before any download.
set +e
output=$(RUNNER_OS=Linux RUNNER_ARCH=ARM64 VER=v1.0.0 REPO=owner/chronotary \
  RUNNER_TEMP="$TMP/t-20-023" GITHUB_PATH="$TMP/github_path" \
  PATH="$BIN:$PATH" bash "$ROOT/scripts/action-download.sh" 2>&1)
status=$?
set -e
[ "$status" -eq 2 ] || fail "T-20-023 exit was $status"
case "$output" in
  *"::error::unsupported runner Linux-ARM64"*) ;;
  *) fail "T-20-023 missing unsupported-runner error: $output" ;;
esac
echo "T-20-023: ok"

# T-20-008: a SHA256SUMS mismatch fails before extraction.
asset=chronotary-x86_64-unknown-linux-musl.tar.gz
printf 'not a real archive\n' > "$RELEASE/$asset"
printf '%064d  %s\n' 0 "$asset" > "$RELEASE/SHA256SUMS"
rm -f "$FAKE_EXTRACT_LOG"
set +e
output=$(RUNNER_OS=Linux RUNNER_ARCH=X64 VER=v1.0.0 REPO=owner/chronotary \
  RUNNER_TEMP="$TMP/t-20-008" GITHUB_PATH="$TMP/github_path" \
  PATH="$BIN:$PATH" bash "$ROOT/scripts/action-download.sh" 2>&1)
status=$?
set -e
[ "$status" -ne 0 ] || fail "T-20-008 expected a checksum failure"
[ ! -e "$FAKE_EXTRACT_LOG" ] || fail "T-20-008 extracted before verification"
echo "T-20-008: ok"

# The macOS assets are listed in SHA256SUMS and selected by runner architecture.
MAC_RELEASE="$TMP/mac"
mkdir -p "$MAC_RELEASE"
printf 'mac arm\n' > "$MAC_RELEASE/chronotary-aarch64-apple-darwin.tar.gz"
printf 'mac x64\n' > "$MAC_RELEASE/chronotary-x86_64-apple-darwin.tar.gz"
: > "$MAC_RELEASE/SHA256SUMS"
for name in chronotary-aarch64-apple-darwin.tar.gz chronotary-x86_64-apple-darwin.tar.gz; do
  hash=$(sha256sum "$MAC_RELEASE/$name" | cut -d' ' -f1)
  printf '%s  %s\n' "$hash" "$name" >> "$MAC_RELEASE/SHA256SUMS"
done
for arch in ARM64 X64; do
  rm -f "$FAKE_EXTRACT_LOG"
  cp "$MAC_RELEASE/chronotary-aarch64-apple-darwin.tar.gz" "$RELEASE/"
  cp "$MAC_RELEASE/chronotary-x86_64-apple-darwin.tar.gz" "$RELEASE/"
  cp "$MAC_RELEASE/SHA256SUMS" "$RELEASE/"
  RUNNER_OS=macOS RUNNER_ARCH="$arch" VER=v1.0.0 REPO=owner/chronotary \
    RUNNER_TEMP="$TMP/mac-$arch" GITHUB_PATH="$TMP/github_path" \
    PATH="$BIN:$PATH" bash "$ROOT/scripts/action-download.sh" >/dev/null
  [ -s "$FAKE_EXTRACT_LOG" ] || fail "macOS-$arch did not extract the verified asset"
done
echo "macOS assets in SHA256SUMS: ok"

# T-20-004: scan exit 2 fails the step as a tool error and records code=2.
out_file="$TMP/github_output_004"
: > "$out_file"
set +e
output=$(cd "$WORK" && SCAN_PATH=. FAIL_ON=error EXTRA_ARGS="" GITHUB_OUTPUT="$out_file" \
  FAKE_SCAN_EXIT=2 PATH="$BIN:$PATH" bash "$ROOT/scripts/action-scan.sh" 2>&1)
status=$?
set -e
[ "$status" -eq 2 ] || fail "T-20-004 exit was $status"
case "$output" in
  *"::error::chronotary tool error (exit 2)"*) ;;
  *) fail "T-20-004 missing tool error: $output" ;;
esac
grep -qx 'code=2' "$out_file" || fail "T-20-004 GITHUB_OUTPUT lacks code=2"
echo "T-20-004: ok"

# T-20-005: scan exit 1 still uploads (step continues) and the final check is red.
out_file="$TMP/github_output_005"
: > "$out_file"
summary_file="$TMP/step_summary"
: > "$summary_file"
(cd "$WORK" && SCAN_PATH=. FAIL_ON=error EXTRA_ARGS="" GITHUB_OUTPUT="$out_file" \
  FAKE_SCAN_EXIT=1 PATH="$BIN:$PATH" bash "$ROOT/scripts/action-scan.sh" >/dev/null)
grep -qx 'code=1' "$out_file" || fail "T-20-005 GITHUB_OUTPUT lacks code=1"
(cd "$WORK" && SCAN_PATH=. EXTRA_ARGS="" GITHUB_STEP_SUMMARY="$summary_file" \
  FAKE_SCAN_EXIT=1 PATH="$BIN:$PATH" bash "$ROOT/scripts/action-summary.sh")
grep -q 'fake chronotary report' "$summary_file" || fail "T-20-005 summary lacks the text report"
code=$(sed -n 's/^code=//p' "$out_file")
if [ "$code" = 0 ]; then fail "T-20-005 final check wrongly passed"; fi
grep -q 'continue-on-error: true' "$ROOT/action.yml" || fail "T-20-005 upload can fail the job"
grep -q '::notice::SARIF upload failed' "$ROOT/action.yml" || fail "T-20-005 notice missing"
echo "T-20-005: ok"

# The local action-e2e run relies on the repository fallback when action_repository is empty.
grep -q 'github.action_repository || github.repository' "$ROOT/action.yml" || fail "action.yml lacks the repository fallback for local use"
echo "local action repository fallback: ok"

echo "action shell tests: OK"
