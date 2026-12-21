#!/usr/bin/env bash
# WHY: deploy-smoke proves that the served bytes equal the CI site artifact and that the pages render.
set -euo pipefail

SITE_DIR="${SITE_DIR:-site}"
BASE_URL="${BASE_URL:-}"
HEADLESS_BASE_URL="${HEADLESS_BASE_URL:-}"
RUN_ID="${RUN_ID:-${GITHUB_RUN_ID:-local}}"
EXPECTED_COMMIT="${EXPECTED_COMMIT:-${GITHUB_SHA:-}}"
POLL_ATTEMPTS="${POLL_ATTEMPTS:-20}"
POLL_SECONDS="${POLL_SECONDS:-30}"
LOCAL="${DEPLOY_SMOKE_LOCAL:-0}"
CSP_META="${CSP_META:-<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'\">}"

if [ -z "$BASE_URL" ]; then
  if [ -n "${GITHUB_REPOSITORY_OWNER:-}" ]; then
    BASE_URL="https://${GITHUB_REPOSITORY_OWNER,,}.github.io/chronotary"
  else
    echo "deploy-smoke: BASE_URL is not set and GITHUB_REPOSITORY_OWNER is empty"
    exit 2
  fi
fi
if [ -z "$HEADLESS_BASE_URL" ]; then
  HEADLESS_BASE_URL="$BASE_URL"
fi

for tool in curl jq sha256sum cmp; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "deploy-smoke: required tool '$tool' is not installed"
    exit 2
  fi
done

if [ ! -d "$SITE_DIR" ]; then
  echo "deploy-smoke: site directory '$SITE_DIR' is missing"
  exit 1
fi
for name in build.json facts.json index.html verify.html; do
  if [ ! -f "$SITE_DIR/$name" ]; then
    echo "deploy-smoke: CI artifact lacks $SITE_DIR/$name"
    exit 1
  fi
done

if [ -z "$EXPECTED_COMMIT" ]; then
  EXPECTED_COMMIT="$(jq -r .commit "$SITE_DIR/build.json")"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# Poll for the deployed build.json to name this run's commit.
served_commit=""
attempt=1
while [ "$attempt" -le "$POLL_ATTEMPTS" ]; do
  served_commit="$(curl -fsS "$BASE_URL/build.json?cb=${RUN_ID}-${attempt}" | jq -r .commit 2>/dev/null)" || served_commit=""
  if [ "$served_commit" = "$EXPECTED_COMMIT" ]; then
    break
  fi
  if [ "$attempt" -lt "$POLL_ATTEMPTS" ]; then
    sleep "$POLL_SECONDS"
  fi
  attempt=$((attempt + 1))
done
if [ "$served_commit" != "$EXPECTED_COMMIT" ]; then
  if [ "$LOCAL" != "1" ] && [ -n "${GITHUB_REPOSITORY:-}" ]; then
    status="$(gh api "repos/$GITHUB_REPOSITORY/compare/$EXPECTED_COMMIT...$served_commit" --jq .status 2>/dev/null || echo none)"
    if [ "$status" = "ahead" ]; then
      echo "deploy-smoke: superseded by newer deploy $served_commit"
      exit 0
    fi
  fi
  echo "EC-REL-009: served build.json commit '$served_commit' != $EXPECTED_COMMIT"
  exit 1
fi

# A tag build has the same commit as main but a different tag/version in build.json,
# so wait until the bytes, not only the commit, match the artifact.
matched=0
attempt=1
while [ "$attempt" -le "$POLL_ATTEMPTS" ]; do
  curl -fsS "$BASE_URL/build.json?cb=${RUN_ID}-final-${attempt}" -o "$tmp/served-build.json" || true
  if cmp -s "$tmp/served-build.json" "$SITE_DIR/build.json"; then
    curl -fsS "$BASE_URL/facts.json?cb=${RUN_ID}-final-${attempt}" -o "$tmp/served-facts.json" || true
    if cmp -s "$tmp/served-facts.json" "$SITE_DIR/facts.json"; then
      matched=1
      break
    fi
  fi
  if [ "$attempt" -lt "$POLL_ATTEMPTS" ]; then
    sleep "$POLL_SECONDS"
  fi
  attempt=$((attempt + 1))
done
if [ "$matched" != "1" ]; then
  echo "deploy-smoke: served build.json/facts.json differs from the CI artifact"
  exit 1
fi

# OD-10.T8: the book manifest and three pages are served byte for byte.
if [ ! -f "$SITE_DIR/book/book.json" ]; then
  echo "deploy-smoke: CI artifact lacks $SITE_DIR/book/book.json"
  exit 1
fi
book_matched=0
attempt=1
while [ "$attempt" -le "$POLL_ATTEMPTS" ]; do
  curl -fsS "$BASE_URL/book/book.json?cb=${RUN_ID}-book-${attempt}" -o "$tmp/served-book.json" || true
  if cmp -s "$tmp/served-book.json" "$SITE_DIR/book/book.json"; then
    book_matched=1
    break
  fi
  if [ "$attempt" -lt "$POLL_ATTEMPTS" ]; then
    sleep "$POLL_SECONDS"
  fi
  attempt=$((attempt + 1))
done
if [ "$book_matched" != "1" ]; then
  echo "deploy-smoke: served book/book.json differs from the CI artifact"
  exit 1
fi
for page in index.html SOUNDNESS.html dialects/vixie.html; do
  curl -fsS "$BASE_URL/book/$page?cb=$RUN_ID" -o "$tmp/served-book-page.html"
  if ! cmp -s "$tmp/served-book-page.html" "$SITE_DIR/book/$page"; then
    echo "deploy-smoke: served book/$page differs from the CI artifact"
    exit 1
  fi
  if ! grep -qF "$CSP_META" "$tmp/served-book-page.html"; then
    echo "EC-REL-016: CSP meta missing in book/$page"
    exit 1
  fi
done

asset_dir="$(jq -r .asset_dir "$SITE_DIR/build.json")"
wasm_path="$asset_dir/chronotary_wasm_bg.wasm"
content_type="$(curl -fsSI "$BASE_URL/$wasm_path" | tr -d '\r' | awk -F': ' 'tolower($1)=="content-type"{print tolower($2)}')"
if [ "$content_type" != "application/wasm" ]; then
  echo "EC-REL-010: wasm content-type '$content_type'"
  exit 1
fi

jq -r '.assets | to_entries[] | "\(.value)  \(.key)"' "$SITE_DIR/build.json" > "$tmp/want.sha256"
if ! (cd "$SITE_DIR" && sha256sum -c --strict "$tmp/want.sha256"); then
  echo "deploy-smoke: the CI artifact does not match its own build.json"
  exit 1
fi

while read -r expected path; do
  curl -fsS "$BASE_URL/$path" -o "$tmp/served.bin"
  actual="$(sha256sum "$tmp/served.bin" | cut -d' ' -f1)"
  if [ "$actual" != "$expected" ]; then
    echo "EC-REL-011: served $path differs from the CI artifact ($actual != $expected)"
    exit 1
  fi
done < "$tmp/want.sha256"

wasm_sha="$(jq -r .wasm_sha256 "$SITE_DIR/build.json")"
listed_sha="$(jq -r --arg p "$wasm_path" '.assets[$p]' "$SITE_DIR/build.json")"
if [ "$wasm_sha" != "$listed_sha" ]; then
  echo "deploy-smoke: wasm_sha256 is not the listed asset hash for $wasm_path"
  exit 1
fi

for page in index.html verify.html; do
  curl -fsS "$BASE_URL/$page?cb=$RUN_ID" -o "$tmp/page.html"
  if ! grep -qF "$CSP_META" "$tmp/page.html"; then
    echo "EC-REL-016: CSP meta missing in $page"
    exit 1
  fi
done

# The live coverage report must be the one built from this commit and must carry the binding CSP.
curl -fsS "$BASE_URL/coverage/index.html?cb=$RUN_ID" -o "$tmp/coverage.html"
if ! grep -qF "$CSP_META" "$tmp/coverage.html"; then
  echo "EC-REL-016: CSP meta missing in coverage/index.html"
  exit 1
fi
if ! grep -q 'coverage' "$tmp/coverage.html"; then
  echo "deploy-smoke: coverage/index.html does not name the coverage report"
  exit 1
fi
served_coverage_commit="$(curl -fsS "$BASE_URL/coverage/coverage.json?cb=$RUN_ID" | jq -r .commit)"
if [ "$served_coverage_commit" != "$EXPECTED_COMMIT" ]; then
  echo "coverage/coverage.json commit '$served_coverage_commit' != $EXPECTED_COMMIT"
  exit 1
fi

if [ "$LOCAL" != "1" ]; then
  for tag in v0.9.0 v1.0.0; do
    if ! gh release view "$tag" -R "$GITHUB_REPOSITORY" >/dev/null 2>&1; then
      continue
    fi
    want="$(gh api "repos/$GITHUB_REPOSITORY/commits/$tag" --jq .sha)"
    got="$(curl -fsS "$BASE_URL/$tag/build.json?cb=$RUN_ID" | jq -r .commit)"
    if [ "$got" != "$want" ]; then
      echo "EC-REL-015: snapshot $tag serves $got, tag is $want"
      exit 1
    fi
    # OD-10.E13: a snapshot made after OD-10 carries /book/; when it does,
    # its manifest must name the snapshot's commit.
    if curl -fsS "$BASE_URL/$tag/book/book.json?cb=$RUN_ID" -o "$tmp/snapshot-book.json"; then
      snapshot_schema="$(jq -r .schema "$tmp/snapshot-book.json")"
      snapshot_commit="$(jq -r .commit "$tmp/snapshot-book.json")"
      if [ "$snapshot_schema" != "chronotary/book/v1" ] || [ "$snapshot_commit" != "$want" ]; then
        echo "EC-REL-015: snapshot $tag book schema/commit mismatch ($snapshot_schema, $snapshot_commit)"
        exit 1
      fi
    fi
  done
fi

if [ -z "${CHROME_BIN:-}" ]; then
  for candidate in google-chrome google-chrome-stable chromium chromium-browser; do
    if command -v "$candidate" >/dev/null 2>&1; then
      CHROME_BIN="$candidate"
      break
    fi
  done
fi
if [ -z "${CHROME_BIN:-}" ]; then
  echo "deploy-smoke: no headless Chrome found (set CHROME_BIN)"
  exit 1
fi
export CHROME_BIN

chrome_profile="$tmp/chrome-profile"
for attempt in 1 2 3 4; do
  "$CHROME_BIN" --headless=new --no-sandbox --disable-gpu --virtual-time-budget=60000 --disable-dev-shm-usage \
    --user-data-dir="$chrome_profile" --dump-dom "$HEADLESS_BASE_URL/?cb=$RUN_ID" > "$tmp/dom.html" 2>/dev/null || true
  if grep -q 'data-ready="1"' "$tmp/dom.html"; then
    break
  fi
  sleep 2
done
if ! grep -q 'data-ready="1"' "$tmp/dom.html"; then
  echo "deploy-smoke: playground did not initialise (data-ready=1 missing)"
  exit 1
fi

for attempt in 1 2 3 4; do
  "$CHROME_BIN" --headless=new --no-sandbox --disable-gpu --virtual-time-budget=60000 --disable-dev-shm-usage \
    --user-data-dir="$chrome_profile" --dump-dom "$HEADLESS_BASE_URL/verify.html?cb=$RUN_ID" > "$tmp/vdom.html" 2>/dev/null || true
  if grep -q 'id="wasm-hash-status">match<' "$tmp/vdom.html" && grep -q 'data-ready="1"' "$tmp/vdom.html"; then
    break
  fi
  sleep 2
done
if ! grep -q 'id="wasm-hash-status">match<' "$tmp/vdom.html"; then
  echo "EC-REL-014: verify.html hash check did not print match"
  exit 1
fi
if ! grep -q 'data-ready="1"' "$tmp/vdom.html"; then
  echo "deploy-smoke: verify.html did not initialise (data-ready=1 missing)"
  exit 1
fi

# OD-10.T8: load book/index.html and observe securitypolicyviolation events.
if ! node .github/scripts/deploy-smoke-book.mjs "$HEADLESS_BASE_URL/book/index.html?cb=$RUN_ID"; then
  echo "deploy-smoke: book render or CSP check failed"
  exit 1
fi

echo "deploy-smoke: OK (commit $EXPECTED_COMMIT, $BASE_URL)"
