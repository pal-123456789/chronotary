// WHY: the verify page recomputes the served WASM hash locally and renders every value with textContent only.
const HASH_UNAVAILABLE = "hash unavailable here; use sha256sum";
const FACT_IDS = [
  "fact-tests",
  "fact-edge-cases",
  "fact-evidence-profile",
  "fact-meta-test",
  "fact-oracles",
  "fact-unruled",
  "fact-small-scope",
  "fact-audit-selftest",
  "fact-mutation",
];

function el(id) {
  return document.getElementById(id);
}

function setText(id, text) {
  const node = el(id);
  if (node) node.textContent = text;
}

function setLink(id, href, text) {
  const node = el(id);
  if (!node) return;
  node.textContent = text;
  if (href) node.setAttribute("href", href);
  else node.removeAttribute("href");
}

function textOrUnavailable(value) {
  if (value === null || value === undefined || value === "") return "unavailable";
  return String(value);
}

function repoBase(runUrl) {
  const marker = "/actions/runs/";
  if (
    typeof runUrl !== "string" ||
    !runUrl.startsWith("https://github.com/") ||
    !runUrl.includes(marker)
  ) {
    return "";
  }
  return runUrl.slice(0, runUrl.indexOf(marker));
}

function showFactsUnavailable() {
  setText("facts-status", "unavailable");
  for (const id of FACT_IDS) setText(id, "unavailable");
}

function setBuildIdentity(build) {
  const version = textOrUnavailable(build.chronotary);
  const tag = typeof build.tag === "string" && build.tag.length > 0 ? build.tag : "main (untagged)";
  const commit = textOrUnavailable(build.commit);
  setText("head-version", version);
  setText("build-version", version);
  setText("build-tag", tag);
  setText("build-tzdata", textOrUnavailable(build.tzdata));
  setText("build-wasm-sha256", textOrUnavailable(build.wasm_sha256));
  const base = repoBase(build.run_url);
  if (base && typeof build.commit === "string" && build.commit.length > 0) {
    setLink("build-commit", base + "/commit/" + encodeURIComponent(build.commit), commit);
  } else {
    setLink("build-commit", null, commit);
  }
  if (typeof build.run_url === "string" && build.run_url.length > 0) {
    setLink("build-run", build.run_url, build.run_url);
  } else {
    setLink("build-run", null, "unavailable");
  }
  let footer = "Chronotary " + version + "; tzdata " + textOrUnavailable(build.tzdata) + "; commit " + commit;
  if (build.wasm_sha256) footer += "; wasm " + build.wasm_sha256;
  setText("footer-meta", footer);
}

function oracleText(oracles) {
  if (!Array.isArray(oracles) || oracles.length === 0) return "unavailable";
  return oracles
    .map(function (oracle) {
      return (
        textOrUnavailable(oracle.name) +
        " " +
        textOrUnavailable(oracle.version) +
        ": agree " +
        textOrUnavailable(oracle.agree) +
        ", ruled " +
        textOrUnavailable(oracle.ruled) +
        " of " +
        textOrUnavailable(oracle.queries)
      );
    })
    .join("; ");
}

function mutationText(mutation) {
  if (!mutation || typeof mutation !== "object") return "unavailable";
  if (mutation.score === null || mutation.score === undefined || mutation.score === "") {
    return "unavailable";
  }
  let text = textOrUnavailable(mutation.score);
  if (mutation.as_of) text += " (as of " + textOrUnavailable(mutation.as_of) + ")";
  return text;
}

function renderFacts(facts) {
  setText("fact-tests", textOrUnavailable(facts.tests));
  setText("fact-edge-cases", textOrUnavailable(facts.edge_cases));
  setText("fact-evidence-profile", textOrUnavailable(facts.evidence_profile));
  setText("fact-meta-test", textOrUnavailable(facts.meta_test));
  setText("fact-oracles", oracleText(facts.oracles));
  setText("fact-unruled", textOrUnavailable(facts.unruled));
  setText("fact-small-scope", textOrUnavailable(facts.small_scope));
  setText("fact-audit-selftest", textOrUnavailable(facts.audit_selftest));
  setText("fact-mutation", mutationText(facts.mutation));
}

async function loadBuild() {
  try {
    const response = await fetch("build.json?t=" + Date.now(), { cache: "no-store" });
    if (!response.ok) return null;
    const build = await response.json();
    if (!build || build.schema !== "chronotary/build/v1") return null;
    return build;
  } catch (_error) {
    return null;
  }
}

async function loadFacts() {
  try {
    const response = await fetch("facts.json?t=" + Date.now(), { cache: "no-store" });
    if (!response.ok) return null;
    const facts = await response.json();
    if (!facts || facts.schema !== "chronotary/facts/v1") return null;
    return facts;
  } catch (_error) {
    return null;
  }
}

async function sha256Hex(bytes) {
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const view = new Uint8Array(digest);
  let out = "";
  for (const byte of view) out += byte.toString(16).padStart(2, "0");
  return out;
}

async function checkWasmHash(build) {
  const status = el("wasm-hash-status");
  const note = el("hash-note");
  if (typeof crypto === "undefined" || !crypto.subtle) {
    if (status) status.textContent = HASH_UNAVAILABLE;
    if (note) note.textContent = "Open this page over HTTPS, or from a local server, to compute the hash in the browser.";
    setText("wasm-hash-computed", "unavailable");
    return;
  }
  if (!build || typeof build.asset_dir !== "string" || build.asset_dir.length === 0) {
    if (status) status.textContent = "MISMATCH";
    if (note) note.textContent = "build.json has no usable asset_dir.";
    setText("wasm-hash-computed", "unavailable");
    return;
  }
  const dir = build.asset_dir.replace(/\/+$/, "");
  try {
    const response = await fetch("./" + dir + "/chronotary_wasm_bg.wasm", { cache: "no-store" });
    if (!response.ok) throw new Error("HTTP " + response.status);
    const bytes = await response.arrayBuffer();
    const actual = await sha256Hex(bytes);
    setText("wasm-hash-computed", actual);
    const expected = typeof build.wasm_sha256 === "string" ? build.wasm_sha256.toLowerCase() : "";
    if (expected && actual === expected) {
      if (status) status.textContent = "match";
      if (note) note.textContent = "The served WASM file equals the hash recorded in build.json.";
    } else {
      if (status) status.textContent = "MISMATCH";
      if (note) note.textContent = "The served WASM file does not match build.json. Do not trust this site.";
    }
  } catch (error) {
    if (status) status.textContent = "MISMATCH";
    if (note) note.textContent = "Could not fetch the WASM file: " + textOrUnavailable(error && error.message);
    setText("wasm-hash-computed", "unavailable");
  }
}

async function main() {
  const build = await loadBuild();
  if (!build) {
    setText("status", "This page was updated while open; reload");
    setText("facts-status", "unavailable");
    for (const id of FACT_IDS) setText(id, "unavailable");
    setText("wasm-hash-status", "MISMATCH");
    setText("wasm-hash-computed", "unavailable");
    document.body.setAttribute("data-ready", "1");
    return;
  }
  setBuildIdentity(build);
  const facts = await loadFacts();
  if (facts) {
    renderFacts(facts);
    setText("facts-status", "available");
  } else {
    showFactsUnavailable();
  }
  await checkWasmHash(build);
  setText("status", "");
  document.body.setAttribute("data-ready", "1");
}

main();
