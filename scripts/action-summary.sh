#!/usr/bin/env bash
# Append the human-readable scan report to the job summary.
set -uo pipefail

: "${SCAN_PATH:?}"
: "${GITHUB_STEP_SUMMARY:?}"

{
  echo '```text'
  # shellcheck disable=SC2086
  chronotary scan "$SCAN_PATH" --format text ${EXTRA_ARGS:-} || true
  echo '```'
} | tee -a "$GITHUB_STEP_SUMMARY" > chronotary-summary.txt
