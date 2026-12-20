#!/usr/bin/env bash
# Run the SARIF scan; exit 0 and 1 are findings, any other exit is a tool error.
set -uo pipefail

: "${SCAN_PATH:?}"
: "${FAIL_ON:?}"
: "${GITHUB_OUTPUT:?}"

# shellcheck disable=SC2086
chronotary scan "$SCAN_PATH" --format sarif --output "${GITHUB_WORKSPACE:-.}/chronotary.sarif" --fail-on "$FAIL_ON" ${EXTRA_ARGS:-}
code=$?
echo "code=$code" >> "$GITHUB_OUTPUT"
if [ "$code" -gt 1 ]; then
  echo "::error::chronotary tool error (exit $code)"
  exit "$code"
fi
exit 0
