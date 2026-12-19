// WHY: JSON strings in and out, so the browser and the CLI share one serde layer and one set of schemas.
import init, { decide, explain, lint, translate, version } from "./chronotary_wasm.js";

const DEMO_NOW_MS = 1797616800000;
const STATE_VERSION = 1;
const MAX_HASH = 2048;
const DEFAULT_COUNT = 5;
const DEBUG_THROW = new URLSearchParams(location.search).get("debug") === "throw";

const DIALECTS = {
  vixie: ["cronie"],
  posix: ["posix"],
  gha: ["gha"],
  k8s: ["k8s", "robfig"],
  robfig: ["robfig"],
  quartz: ["quartz"],
};

const OPS = ["eq", "overlap", "subset", "never", "rare", "explain", "lint", "translate"];
const PAIR_OPS = ["eq", "overlap", "subset"];

const BUTTONS = {
  eq: "Compare",
  overlap: "Do they ever overlap?",
  subset: "Is the first a subset of the second?",
  never: "Does it ever run?",
  rare: "How rare is it?",
  explain: "Explain it",
  lint: "Lint it",
  translate: "Translate it",
};

const TARGET_LABELS = {
  vixie: "vixie",
  posix: "POSIX",
  gha: "GitHub Actions",
  k8s: "Kubernetes",
  robfig: "Kubernetes",
  quartz: "Quartz",
};

const EXAMPLES = [
  {
    label: "First Monday in cron",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "translate",
      l: { e: "0 0 9 ? * MON#1", d: "quartz", r: "quartz", z: "" },
      r: { e: "", d: "vixie", r: "cronie", z: "" },
    },
  },
  {
    label: "First Monday in Kubernetes",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "translate",
      l: { e: "0 0 9 ? * MON#1", d: "quartz", r: "quartz", z: "" },
      r: { e: "", d: "k8s", r: "k8s", z: "" },
    },
  },
  {
    label: "Same text, two runtimes",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "eq",
      l: { e: "0 0 */2 * 1", d: "vixie", r: "cronie", z: "" },
      r: { e: "0 0 */2 * 1", d: "k8s", r: "k8s", z: "" },
    },
  },
  {
    label: "New York, November",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "eq",
      l: { e: "0 * * * *", d: "vixie", r: "cronie", z: "America/New_York" },
      r: { e: "0 0-23 * * *", d: "vixie", r: "cronie", z: "America/New_York" },
    },
  },
  {
    label: "MON-FRI/2",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "explain",
      l: { e: "0 0 9 ? * MON-FRI/2", d: "quartz", r: "quartz", z: "" },
      r: { e: "0 9 * * MON-FRI/2", d: "k8s", r: "k8s", z: "" },
    },
  },
  {
    label: "The either-day trap",
    nowMs: 1797616800000,
    state: {
      v: 1,
      op: "lint",
      l: { e: "0 9 1-7 * 1", d: "vixie", r: "cronie", z: "" },
      r: { e: "", d: "vixie", r: "cronie", z: "" },
    },
  },
];

let broken = false;
let booted = false;

function el(id) {
  return document.getElementById(id);
}

function setText(id, text) {
  const node = el(id);
  if (node) node.textContent = text;
}

function clearNode(node) {
  if (node) node.replaceChildren();
}

function addParagraph(parent, text, className) {
  const node = document.createElement("p");
  if (className) node.className = className;
  node.textContent = text;
  parent.appendChild(node);
}

function isObject(value) {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function hasExactKeys(value, keys) {
  const actual = Object.keys(value);
  if (actual.length !== keys.length) return false;
  for (const key of actual) {
    if (!keys.includes(key)) return false;
  }
  return true;
}

function validateBox(box) {
  const keys = ["e", "d", "r", "z"];
  if (!isObject(box) || !hasExactKeys(box, keys)) return false;
  for (const key of keys) {
    if (typeof box[key] !== "string") return false;
  }
  if (!Object.prototype.hasOwnProperty.call(DIALECTS, box.d)) return false;
  if (box.r.length === 0) return false;
  return true;
}

function validateState(value) {
  if (!isObject(value) || !hasExactKeys(value, ["v", "op", "l", "r"])) return null;
  if (value.v !== STATE_VERSION) return null;
  if (!OPS.includes(value.op)) return null;
  if (!validateBox(value.l) || !validateBox(value.r)) return null;
  return value;
}

function readHash() {
  const raw = location.hash;
  if (raw === "" || raw === "#") return { present: false, state: null };
  if (raw.length > MAX_HASH) return { present: true, state: null };
  if (!raw.startsWith("#s=")) return { present: true, state: null };
  try {
    const json = decodeURIComponent(raw.slice(3));
    if (json.length > MAX_HASH) return { present: true, state: null };
    return { present: true, state: validateState(JSON.parse(json)) };
  } catch (_error) {
    return { present: true, state: null };
  }
}

function readSessionState() {
  try {
    const text = sessionStorage.getItem("state");
    if (!text) return null;
    sessionStorage.removeItem("state");
    return validateState(JSON.parse(text));
  } catch (_error) {
    return null;
  }
}

function encodeState(state) {
  return "#s=" + encodeURIComponent(JSON.stringify(state));
}

function writeHash(state) {
  const hash = encodeState(state);
  try {
    if (hash.length > MAX_HASH) {
      history.replaceState(null, "", location.pathname + location.search);
    } else {
      history.replaceState(null, "", hash);
    }
  } catch (_error) {
    try {
      location.hash = hash.length > MAX_HASH ? "" : hash;
    } catch (_ignored) {
      // A file:// page or an old browser may refuse hash changes.
    }
  }
}

function requestDialect(dialect) {
  return dialect === "robfig" ? "k8s" : dialect;
}

function boxFromPrefix(prefix) {
  return {
    e: el(prefix + "-expr").value,
    d: el(prefix + "-dialect").value,
    r: el(prefix + "-runtime").value,
    z: el(prefix + "-tz").value,
  };
}

function readForm() {
  return {
    v: STATE_VERSION,
    op: el("op").value,
    l: boxFromPrefix("l"),
    r: boxFromPrefix("r"),
  };
}

function fillRuntime(prefix, wanted) {
  const dialect = el(prefix + "-dialect").value;
  const select = el(prefix + "-runtime");
  const names = DIALECTS[dialect] || [];
  select.replaceChildren();
  for (const name of names) {
    const option = document.createElement("option");
    option.value = name;
    option.textContent = name;
    select.appendChild(option);
  }
  if (wanted && !names.includes(wanted)) {
    const option = document.createElement("option");
    option.value = wanted;
    option.textContent = wanted;
    select.appendChild(option);
  }
  if (wanted) {
    select.value = wanted;
  } else if (names.length > 0) {
    select.value = names[0];
  }
}

function fillBox(prefix, box) {
  el(prefix + "-expr").value = box.e;
  const dialect = el(prefix + "-dialect");
  dialect.value = box.d;
  fillRuntime(prefix, box.r);
  el(prefix + "-tz").value = box.z;
}

function updateButton() {
  const op = el("op").value;
  el("go").textContent = BUTTONS[op] || "Run";
}

function fillForm(state) {
  el("op").value = state.op;
  fillBox("l", state.l);
  fillBox("r", state.r);
  updateButton();
}

function resetForm() {
  fillForm({
    v: STATE_VERSION,
    op: "eq",
    l: { e: "", d: "vixie", r: "cronie", z: "" },
    r: { e: "", d: "vixie", r: "cronie", z: "" },
  });
}

function clearPanels() {
  setText("evidence", "");
  setText("witness", "");
  setText("explain", "");
  setText("lint", "");
  clearNode(el("next"));
  setText("cli-line", "");
}

function clearResult() {
  clearPanels();
  const verdict = el("verdict");
  verdict.className = "verdict";
  verdict.textContent = "";
}

function scheduleFrom(box) {
  const schedule = { expr: box.e, dialect: requestDialect(box.d) };
  if (box.r) schedule.runtime = box.r;
  if (box.z) schedule.tz = box.z;
  return schedule;
}

function firesPhrase(left, right) {
  if (left && right) return "both run";
  if (left) return "only the first runs";
  if (right) return "only the second runs";
  return "neither runs";
}

function localTime(utc, zone) {
  if (!zone || zone.toUpperCase() === "UTC") {
    return utc.slice(11, 16) + " UTC";
  }
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: zone,
      hour: "2-digit",
      minute: "2-digit",
      hourCycle: "h23",
      timeZoneName: "short",
    }).formatToParts(new Date(utc));
    let hour = "";
    let minute = "";
    let name = "";
    for (const part of parts) {
      if (part.type === "hour") hour = part.value;
      else if (part.type === "minute") minute = part.value;
      else if (part.type === "timeZoneName") name = part.value;
    }
    return (hour + ":" + minute + " " + name).trim();
  } catch (_error) {
    return utc.slice(11, 16) + " " + zone;
  }
}

function errorText(error) {
  const lines = [error.code + " " + error.name + ": " + error.message];
  if (error.hint) lines.push("hint: " + error.hint);
  if (error.echo) lines.push("echo: " + error.echo);
  return lines.join("\n");
}

function showVerdict(label, tone, icon) {
  const verdict = el("verdict");
  verdict.className = "verdict tone-" + tone;
  verdict.textContent = icon + " " + label;
}

function showErrorOverall(error) {
  showVerdict("ERROR", "warn", "\u26a0");
  setText("evidence", errorText(error));
}

function showInternalError() {
  broken = true;
  const verdict = el("verdict");
  verdict.className = "verdict tone-bad";
  verdict.textContent = "internal error (E901); reload the page";
  const reload = el("reload");
  if (reload) {
    reload.hidden = false;
    reload.onclick = () => location.reload();
  }
  const go = el("go");
  if (go) go.disabled = true;
  clearPanels();
}

function renderWitness(witness, zone) {
  const node = el("witness");
  clearNode(node);
  if (!witness) return;
  const local = localTime(witness.utc, zone);
  const fires = firesPhrase(witness.left_fires, witness.right_fires);
  const certified = witness.certified_by
    ? "certified by " + witness.certified_by
    : "not certified";
  const from = witness.certified_from ? " (" + witness.certified_from + ")" : "";
  addParagraph(
    node,
    "witness: " + witness.utc + " (" + local + "); " + fires + "; " + certified + from,
  );
}

function occurrenceLine(occurrence) {
  let line = occurrence.utc;
  if (occurrence.local) line += "  " + occurrence.local;
  if (occurrence.dst_note && occurrence.dst_note.kind) {
    line += "  [" + occurrence.dst_note.kind + "]";
  }
  return line;
}

// WHY: after one internal error the wasm instance may be broken, so the page stops calling it and offers a reload.
async function call(exportFn, request) {
  if (broken) return null;
  try {
    const verdict = el("verdict");
    verdict.className = "verdict";
    verdict.textContent = "computing...";
    await new Promise((resolve) => {
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => requestAnimationFrame(resolve));
      } else {
        resolve();
      }
    });
    if (DEBUG_THROW) throw new Error("test trap");
    return JSON.parse(exportFn(JSON.stringify(request)));
  } catch (_error) {
    broken = true;
    try {
      sessionStorage.setItem("state", JSON.stringify(readForm()));
    } catch (_ignored) {
      // The form still stays in memory when storage is unavailable.
    }
    showInternalError();
    return null;
  }
}

function isoFromMs(ms) {
  return new Date(ms).toISOString().replace(/\.000Z$/, "Z");
}

function cliExpr(expr) {
  return '"' + expr.replaceAll('"', '\\"') + '"';
}

function commonFlags(box) {
  const parts = ["--dialect " + box.d];
  if (box.r) parts.push("--runtime " + box.r);
  if (box.z) parts.push("--tz " + box.z);
  return parts.join(" ");
}

function sideFlags(prefix, box) {
  const parts = ["--" + prefix + "-dialect " + box.d];
  if (box.r) parts.push("--" + prefix + "-runtime " + box.r);
  if (box.z) parts.push("--" + prefix + "-tz " + box.z);
  return parts.join(" ");
}

function cliLines(state, nowMs) {
  const op = state.op;
  const iso = isoFromMs(nowMs);
  if (PAIR_OPS.includes(op)) {
    return [
      "chronotary " +
        op +
        " " +
        cliExpr(state.l.e) +
        " " +
        cliExpr(state.r.e) +
        " " +
        sideFlags("left", state.l) +
        " " +
        sideFlags("right", state.r) +
        " --now " +
        iso,
    ];
  }
  if (op === "never" || op === "rare") {
    return [
      "chronotary " + op + " " + cliExpr(state.l.e) + " " + commonFlags(state.l) + " --now " + iso,
    ];
  }
  if (op === "lint") {
    return [
      "chronotary lint " +
        cliExpr(state.l.e) +
        " " +
        commonFlags(state.l) +
        " --now " +
        iso,
    ];
  }
  if (op === "translate") {
    const parts = [
      "chronotary translate",
      cliExpr(state.l.e),
      "--from " + state.l.d,
      "--to " + state.r.d,
    ];
    if (state.l.r) parts.push("--from-runtime " + state.l.r);
    if (state.r.r) parts.push("--to-runtime " + state.r.r);
    if (state.l.z) parts.push("--tz " + state.l.z);
    if (state.r.z) parts.push("--to-tz " + state.r.z);
    parts.push("--now " + iso);
    return [parts.join(" ")];
  }
  const lines = [];
  if (state.l.e) {
    lines.push(
      "chronotary explain " +
        cliExpr(state.l.e) +
        " " +
        commonFlags(state.l) +
        " --next " +
        DEFAULT_COUNT +
        " --now " +
        iso,
    );
  }
  if (state.r.e) {
    lines.push(
      "chronotary explain " +
        cliExpr(state.r.e) +
        " " +
        commonFlags(state.r) +
        " --next " +
        DEFAULT_COUNT +
        " --now " +
        iso,
    );
  }
  return lines;
}

function updateCli(state, nowMs) {
  setText("cli-line", cliLines(state, nowMs).join("\n"));
}

function renderDecision(state, response) {
  const op = state.op;
  const evidence = response.evidence;
  const runtimeDependent = evidence && evidence.kind === "runtime-dependent";
  let label = "RESULT";
  let tone = "good";
  let icon = "\u2714";
  if (runtimeDependent) {
    label = "RUNTIME-DEPENDENT";
    tone = "warn";
    icon = "\u26a0";
  } else if (op === "eq") {
    label = response.result ? "EQUAL" : "NOT EQUAL";
    tone = response.result ? "good" : "bad";
    icon = response.result ? "\u2714" : "\u2716";
  } else if (op === "overlap") {
    label = response.result ? "OVERLAP" : "NO OVERLAP";
    tone = response.result ? "good" : "bad";
    icon = response.result ? "\u2714" : "\u2716";
  } else if (op === "subset") {
    label = response.result ? "SUBSET" : "NOT SUBSET";
    tone = response.result ? "good" : "bad";
    icon = response.result ? "\u2714" : "\u2716";
  } else if (op === "never") {
    label = response.result ? "NEVER FIRES" : "FIRES";
    tone = response.result ? "warn" : "good";
    icon = response.result ? "\u26a0" : "\u2714";
  } else if (op === "rare") {
    label = response.result ? "RARE" : "NOT RARE";
    tone = response.result ? "warn" : "good";
    icon = response.result ? "\u26a0" : "\u2714";
  }
  showVerdict(label, tone, icon);
  setText("evidence", evidence ? evidence.text : "");
  renderWitness(response.witness, state.l.z || state.r.z || "UTC");
  const explainNode = el("explain");
  if (op === "never") {
    addParagraph(
      explainNode,
      response.first ? "first: " + response.first : "never fires",
    );
  } else if (op === "rare") {
    const parts = [];
    if (response.next) parts.push("next: " + response.next);
    if (response.firings_per_400y !== null && response.firings_per_400y !== undefined) {
      parts.push("firings: " + response.firings_per_400y + " per 400 years");
    }
    if (response.longest_gap_days !== null && response.longest_gap_days !== undefined) {
      parts.push("longest gap: " + response.longest_gap_days + " days");
    }
    if (parts.length > 0) addParagraph(explainNode, parts.join("; "));
  }
}

function renderNoLine(node, refusal, targetLabel) {
  if (!refusal) return;
  if (refusal.reason === "no_line") {
    addParagraph(
      node,
      "cannot translate: no single " + targetLabel + " cron line can say this",
    );
  } else {
    addParagraph(node, "cannot translate: " + refusal.reason);
  }
  const noLine = refusal.no_line;
  if (!noLine) return;
  if (noLine.kind === "times") {
    addParagraph(node, "no single " + targetLabel + " cron line has this set of times");
    return;
  }
  for (const part of noLine.parts || []) {
    addParagraph(node, "it runs on " + part.runs_on);
    for (const blocked of part.blocked || []) {
      const verb = blocked.effect === "adds" ? "would also run on" : "would miss";
      addParagraph(node, "  " + blocked.atom + " " + verb + " " + blocked.date);
    }
  }
}

async function runDecision(nowMs) {
  const state = readForm();
  const request = { op: state.op, left: scheduleFrom(state.l), now_ms: nowMs };
  if (PAIR_OPS.includes(state.op)) request.right = scheduleFrom(state.r);
  clearPanels();
  updateCli(state, nowMs);
  const response = await call(decide, request);
  if (!response) return;
  if (response.error) {
    showErrorOverall(response.error);
    return;
  }
  renderDecision(state, response);
}

async function runExplain(nowMs) {
  const state = readForm();
  const sides = [];
  if (state.l.e) sides.push({ label: "First schedule", box: state.l });
  if (state.r.e) sides.push({ label: "Second schedule", box: state.r });
  clearPanels();
  updateCli(state, nowMs);
  if (sides.length === 0) {
    showVerdict("ERROR", "warn", "\u26a0");
    setText("evidence", "Enter an expression to explain.");
    return;
  }
  const results = [];
  for (const side of sides) {
    const request = scheduleFrom(side.box);
    request.now_ms = nowMs;
    request.count = DEFAULT_COUNT;
    const response = await call(explain, request);
    if (!response) return;
    results.push({ label: side.label, box: side.box, response });
  }
  showVerdict("EXPLANATION", "good", "\u2714");
  const explainNode = el("explain");
  const nextNode = el("next");
  for (const item of results) {
    const section = document.createElement("section");
    section.className = "explain-side";
    const heading = document.createElement("h3");
    heading.textContent =
      item.label +
      " (" +
      item.box.e +
      ", " +
      item.box.d +
      (item.box.r ? ", " + item.box.r : "") +
      (item.box.z ? ", " + item.box.z : "") +
      ")";
    section.appendChild(heading);
    if (item.response.error) {
      addParagraph(section, errorText(item.response.error), "error");
    } else {
      addParagraph(section, item.response.text);
      for (const note of item.response.notes || []) {
        addParagraph(section, "note: " + note, "note");
      }
      for (const trap of item.response.traps || []) {
        addParagraph(
          section,
          trap.rule + " (" + trap.severity + "): " + trap.message + (trap.help ? " " + trap.help : ""),
          "trap",
        );
      }
    }
    explainNode.appendChild(section);
    const listItem = document.createElement("li");
    const listHeading = document.createElement("strong");
    listHeading.textContent = item.label;
    listItem.appendChild(listHeading);
    if (item.response.error) {
      addParagraph(listItem, "no next runs", "note");
    } else {
      const list = document.createElement("ol");
      for (const occurrence of item.response.next || []) {
        const occurrenceItem = document.createElement("li");
        occurrenceItem.textContent = occurrenceLine(occurrence);
        list.appendChild(occurrenceItem);
      }
      listItem.appendChild(list);
    }
    nextNode.appendChild(listItem);
  }
}

async function runLint(nowMs) {
  const state = readForm();
  const request = scheduleFrom(state.l);
  request.now_ms = nowMs;
  clearPanels();
  updateCli(state, nowMs);
  const response = await call(lint, request);
  if (!response) return;
  if (response.error) {
    showErrorOverall(response.error);
    return;
  }
  const findings = response.findings || [];
  if (findings.length === 0) {
    showVerdict("NO FINDINGS", "good", "\u2714");
    addParagraph(el("lint"), "no findings");
    return;
  }
  showVerdict("FINDINGS", "warn", "\u26a0");
  const node = el("lint");
  const list = document.createElement("ul");
  for (const finding of findings) {
    const item = document.createElement("li");
    const heading = document.createElement("strong");
    heading.textContent =
      finding.rule + " " + finding.slug + " (" + finding.severity + ")";
    item.appendChild(heading);
    const help =
      finding.help && !finding.message.endsWith(finding.help)
        ? " " + finding.help
        : "";
    addParagraph(item, finding.message + help);
    list.appendChild(item);
  }
  node.appendChild(list);
}

async function runTranslate(nowMs) {
  const state = readForm();
  const request = {
    expr: state.l.e,
    from: requestDialect(state.l.d),
    to: requestDialect(state.r.d),
    now_ms: nowMs,
  };
  if (state.l.r) request.from_runtime = state.l.r;
  if (state.r.r) request.to_runtime = state.r.r;
  if (state.l.z) request.tz = state.l.z;
  if (state.r.z) request.to_tz = state.r.z;
  clearPanels();
  updateCli(state, nowMs);
  const response = await call(translate, request);
  if (!response) return;
  if (response.error) {
    showErrorOverall(response.error);
    return;
  }
  const explainNode = el("explain");
  if (response.outcome === "translated") {
    showVerdict("TRANSLATED", "good", "\u2714");
    setText(
      "evidence",
      response.evidence ? "proof: " + response.evidence.text : "proof: equal",
    );
    addParagraph(explainNode, response.to + ": " + response.output);
    for (const note of response.notes || []) {
      addParagraph(explainNode, "note: " + note, "note");
    }
  } else {
    showVerdict("REFUSED", "bad", "\u2716");
    const targetLabel = TARGET_LABELS[state.r.d] || state.r.d;
    renderNoLine(explainNode, response.refusal, targetLabel);
    if (response.refusal && response.refusal.witness) {
      renderWitness(response.refusal.witness, state.l.z || state.r.z || "UTC");
    }
  }
}

async function runCurrent(nowMs) {
  const state = readForm();
  if (state.op === "explain") return runExplain(nowMs);
  if (state.op === "lint") return runLint(nowMs);
  if (state.op === "translate") return runTranslate(nowMs);
  return runDecision(nowMs);
}

async function onGo(event) {
  if (event) event.preventDefault();
  if (broken) return;
  const state = readForm();
  writeHash(state);
  await runCurrent(Date.now());
}

function onFormChange() {
  if (!booted || broken) return;
  const state = readForm();
  writeHash(state);
  updateCli(state, Date.now());
  updateButton();
}

async function copyText(text) {
  try {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch (_error) {
    // Fall through to the selection method.
  }
  try {
    const area = document.createElement("textarea");
    area.value = text;
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    return ok;
  } catch (_error) {
    return false;
  }
}

function flashButton(button, text) {
  const original = button.textContent;
  button.textContent = text;
  setTimeout(() => {
    button.textContent = original;
  }, 1500);
}

async function onShare() {
  writeHash(readForm());
  const ok = await copyText(location.href);
  flashButton(el("share"), ok ? "Copied" : "Copy the address bar");
}

async function onCliCopy() {
  const line = el("cli-line").textContent || "";
  if (!line) return;
  const ok = await copyText(line);
  flashButton(el("cli-copy"), ok ? "Copied" : "Copy failed");
}

function wireEvents() {
  el("form").addEventListener("submit", onGo);
  el("op").addEventListener("change", onFormChange);
  for (const prefix of ["l", "r"]) {
    el(prefix + "-dialect").addEventListener("change", () => {
      fillRuntime(prefix, "");
      onFormChange();
    });
    for (const suffix of ["-expr", "-runtime", "-tz"]) {
      el(prefix + suffix).addEventListener("input", onFormChange);
      el(prefix + suffix).addEventListener("change", onFormChange);
    }
  }
  el("share").addEventListener("click", onShare);
  el("cli-copy").addEventListener("click", onCliCopy);
  for (const link of document.querySelectorAll("#examples a[data-example]")) {
    link.addEventListener("click", (event) => {
      event.preventDefault();
      if (broken) return;
      const index = Number(link.dataset.example);
      const example = EXAMPLES[index];
      if (!example) return;
      fillForm(example.state);
      writeHash(example.state);
      runCurrent(example.nowMs);
    });
  }
}

function repoBase(runUrl) {
  if (typeof runUrl !== "string") return "";
  const match = /^https:\/\/github\.com\/([^/]+)\/([^/]+)\/actions\/runs\//.exec(runUrl);
  if (!match) return "";
  return "https://github.com/" + match[1] + "/" + match[2];
}

function fillFooter(build, wasm) {
  const meta = build || {};
  const versionText = meta.chronotary || wasm.chronotary || "";
  const tzdata = meta.tzdata || wasm.tzdata || "";
  const commit = meta.commit || wasm.commit || "";
  let line = "Chronotary " + versionText + "; tzdata " + tzdata + "; commit " + commit;
  if (meta.wasm_sha256) line += "; wasm " + meta.wasm_sha256;
  setText("footer-meta", line);
  setText("head-version", versionText);
  const base = repoBase(meta.run_url);
  if (base) {
    el("link-repo").href = base + "/";
    el("link-docs").href = base + "/tree/main/docs";
    el("link-cli").href = base + "/releases";
  }
}

async function loadBuild() {
  try {
    const response = await fetch("build.json?t=" + Date.now(), { cache: "no-store" });
    if (!response.ok) return null;
    return await response.json();
  } catch (_error) {
    return null;
  }
}

async function start() {
  try {
    await init();
    const wasm = JSON.parse(version());
    const build = await loadBuild();
    fillFooter(build, wasm);
    wireEvents();
    booted = true;
    const sessionState = readSessionState();
    if (sessionState) {
      fillForm(sessionState);
      clearResult();
    } else {
      const hash = readHash();
      if (!hash.present) {
        const example = EXAMPLES[0];
        fillForm(example.state);
        clearResult();
        await runCurrent(example.nowMs);
      } else if (hash.state) {
        fillForm(hash.state);
        clearResult();
      } else {
        resetForm();
        clearResult();
      }
    }
    setText("status", "Ready");
    document.body.dataset.ready = "1";
  } catch (_error) {
    setText("status", "This browser cannot run the playground; use the release binaries");
  }
}

start();
