// WHY: JSON strings in and out, so the browser and the CLI share one serde layer and one set of schemas.
import init, { decide, explain, lint, occurrences, translate, version } from "./chronotary_wasm.js";
import {
  CATEGORY_BOTH,
  CATEGORY_LEFT,
  DAY_MS,
  MAX_FIRINGS,
  MINUTES_PER_DAY,
  TIMELINE_DAYS,
  heatmapCells,
  timelineMarks,
  weekdayName,
} from "./timeline.js";
import {
  TAPE_BOTH,
  TAPE_HOURS,
  TAPE_LAYER_PX,
  TAPE_LEFT,
  TAPE_MINUTES,
  TAPE_RIGHT,
  tapeAnchor,
  tapeSide,
  tapeSummary,
  tapeTracks,
  tapeTransitions,
  tapeWindow,
} from "./tape.js";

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
const CHART_COLORS = {
  left: "#3f6f9e",
  right: "#c46a1a",
  both: "#6f7680",
};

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

function clearCharts() {
  setText("timeline-legend", "");
  setText("timeline-summary", "");
  setText("heatmap-legend", "");
  setText("heatmap-summary", "");
  clearTape();
  const visuals = el("visuals");
  if (visuals) visuals.hidden = true;
  for (const id of ["timeline-canvas", "heatmap-canvas"]) {
    const canvas = el(id);
    if (!canvas) continue;
    let context = null;
    try {
      context = canvas.getContext("2d");
    } catch (_error) {
      context = null;
    }
    if (context) context.clearRect(0, 0, canvas.width, canvas.height);
    canvas.setAttribute(
      "aria-label",
      id === "timeline-canvas" ? "30-day firing timeline" : "24 by 7 firing heatmap",
    );
  }
}

function clearPanels() {
  setText("evidence", "");
  setText("witness", "");
  setText("explain", "");
  setText("lint", "");
  clearNode(el("next"));
  setText("cli-line", "");
  clearCharts();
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

function recordInternalError() {
  broken = true;
  try {
    sessionStorage.setItem("state", JSON.stringify(readForm()));
  } catch (_ignored) {
    // The form still stays in memory when storage is unavailable.
  }
  showInternalError();
}

// WHY: after one internal error the wasm instance may be broken, so the page stops calling it and offers a reload.
function invoke(exportFn, request) {
  if (broken) return null;
  try {
    if (DEBUG_THROW) throw new Error("test trap");
    return JSON.parse(exportFn(JSON.stringify(request)));
  } catch (_error) {
    recordInternalError();
    return null;
  }
}

async function call(exportFn, request) {
  if (broken) return null;
  const verdict = el("verdict");
  verdict.className = "verdict";
  verdict.textContent = "computing...";
  try {
    await new Promise((resolve) => {
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => requestAnimationFrame(resolve));
      } else {
        resolve();
      }
    });
  } catch (_error) {
    // A missing frame hook must not hide the result.
  }
  return invoke(exportFn, request);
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
  if (!response) return null;
  if (response.error) {
    showErrorOverall(response.error);
    return response;
  }
  renderDecision(state, response);
  return response;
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
  if (!response) return null;
  if (response.error) {
    showErrorOverall(response.error);
    return response;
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
  return response;
}

function usesRight(op) {
  return PAIR_OPS.includes(op) || op === "explain";
}

function shortError(error) {
  const head = [error.code, error.name].filter(Boolean).join(" ");
  return error.message ? head + ": " + error.message : head;
}

function cssColor(name, fallback) {
  try {
    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return value || fallback;
  } catch (_error) {
    return fallback;
  }
}

function utcLabel(ms) {
  return new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");
}

function firingCount(count) {
  return count + (count === 1 ? " firing" : " firings");
}

function setCanvasLabel(id, text) {
  const canvas = el(id);
  if (canvas) canvas.setAttribute("aria-label", text);
}

function categoryColor(category) {
  if (category === CATEGORY_BOTH) return CHART_COLORS.both;
  if (category === CATEGORY_LEFT) return CHART_COLORS.left;
  return CHART_COLORS.right;
}

function chartContext(id) {
  const canvas = el(id);
  if (!canvas) return null;
  try {
    const context = canvas.getContext("2d");
    return context ? { canvas, context } : null;
  } catch (_error) {
    return null;
  }
}

function drawTimeline(data) {
  const drawn = chartContext("timeline-canvas");
  if (!drawn) return;
  const { canvas, context } = drawn;
  const width = canvas.width;
  const height = canvas.height;
  const rowHeight = height / TIMELINE_DAYS;
  context.clearRect(0, 0, width, height);
  context.fillStyle = cssColor("--line", "#d6cbb8");
  context.globalAlpha = 0.16;
  for (let row = 0; row < TIMELINE_DAYS; row += 1) {
    if (row % 2 === 0) {
      context.fillRect(0, Math.floor(row * rowHeight), width, Math.ceil(rowHeight));
    }
  }
  context.globalAlpha = 1;
  for (const mark of data.marks) {
    const x = Math.min(width - 1, Math.floor((mark.minute / MINUTES_PER_DAY) * width));
    const y = Math.floor(mark.row * rowHeight);
    context.fillStyle = categoryColor(mark.category);
    context.fillRect(x, y, 1, Math.max(1, Math.floor(rowHeight)));
  }
}

function drawHeatmap(data) {
  const drawn = chartContext("heatmap-canvas");
  if (!drawn) return;
  const { canvas, context } = drawn;
  const width = canvas.width;
  const height = canvas.height;
  const left = 44;
  const top = 18;
  const right = 4;
  const bottom = 6;
  const cellWidth = (width - left - right) / 24;
  const cellHeight = (height - top - bottom) / 7;
  context.clearRect(0, 0, width, height);
  context.strokeStyle = cssColor("--line", "#d6cbb8");
  context.lineWidth = 1;
  context.globalAlpha = 0.45;
  context.beginPath();
  for (let hour = 0; hour <= 24; hour += 1) {
    const x = left + hour * cellWidth;
    context.moveTo(x + 0.5, top);
    context.lineTo(x + 0.5, height - bottom);
  }
  for (let weekday = 0; weekday <= 7; weekday += 1) {
    const y = top + weekday * cellHeight;
    context.moveTo(left, y + 0.5);
    context.lineTo(width - right, y + 0.5);
  }
  context.stroke();
  context.globalAlpha = 1;
  context.font = "11px system-ui, sans-serif";
  context.fillStyle = cssColor("--ink", "#1f2328");
  context.textAlign = "right";
  context.textBaseline = "middle";
  for (let weekday = 0; weekday < 7; weekday += 1) {
    context.fillText(weekdayName(weekday), left - 6, top + (weekday + 0.5) * cellHeight);
  }
  context.textAlign = "left";
  context.textBaseline = "alphabetic";
  for (const hour of [0, 6, 12, 18]) {
    context.fillText(String(hour).padStart(2, "0"), left + hour * cellWidth + 2, 12);
  }
  for (const cell of data.cells) {
    const x = left + cell.hour * cellWidth;
    const y = top + cell.weekday * cellHeight;
    const intensity = data.max > 0 ? cell.total / data.max : 0;
    context.globalAlpha = 0.25 + 0.75 * intensity;
    context.fillStyle = categoryColor(cell.category);
    context.fillRect(
      Math.floor(x) + 1,
      Math.floor(y) + 1,
      Math.max(1, Math.ceil(cellWidth) - 2),
      Math.max(1, Math.ceil(cellHeight) - 2),
    );
  }
  context.globalAlpha = 1;
}

function renderTimelineText(data, nowMs, leftError, rightError, wantLeft, wantRight) {
  const legend = [
    "blue = first schedule only, orange = second schedule only, grey = both",
    "both: " + data.counts.both,
    "first only: " + data.counts.leftOnly,
    "second only: " + data.counts.rightOnly,
  ].join("; ");
  const summary = ["Next 30 days from " + utcLabel(nowMs) + " (UTC)"];
  if (wantLeft) {
    summary.push(
      leftError
        ? "first schedule unavailable: " + shortError(leftError)
        : "first schedule " + firingCount(data.leftTotal),
    );
  } else {
    summary.push("first schedule not set");
  }
  if (wantRight) {
    summary.push(
      rightError
        ? "second schedule unavailable: " + shortError(rightError)
        : "second schedule " + firingCount(data.rightTotal),
    );
  } else {
    summary.push("second schedule not set");
  }
  const truncated =
    data.leftTruncated ||
    data.rightTruncated ||
    data.leftTotal >= MAX_FIRINGS ||
    data.rightTotal >= MAX_FIRINGS;
  if (truncated) summary.push("showing the first 2,000 firings");
  const text = summary.join("; ") + ".";
  setText("timeline-legend", legend);
  setText("timeline-summary", text);
  setCanvasLabel("timeline-canvas", text);
}

function renderHeatmapText(data, leftError, rightError, wantLeft, wantRight) {
  const legend = [
    "blue = first schedule only, orange = second schedule only, grey = both schedules fire in that local weekday-hour",
    "darker = more firings",
    "weekday-hours: first only " +
      data.counts.leftCells +
      ", second only " +
      data.counts.rightCells +
      ", both " +
      data.counts.bothCells,
  ].join("; ");
  const summary = ["Local firing hours (weekday x hour in each schedule's zone)"];
  if (wantLeft) {
    summary.push(
      leftError
        ? "first schedule unavailable: " + shortError(leftError)
        : "first schedule " + firingCount(data.leftTotal),
    );
  } else {
    summary.push("first schedule not set");
  }
  if (wantRight) {
    summary.push(
      rightError
        ? "second schedule unavailable: " + shortError(rightError)
        : "second schedule " + firingCount(data.rightTotal),
    );
  } else {
    summary.push("second schedule not set");
  }
  const truncated =
    data.leftTruncated ||
    data.rightTruncated ||
    data.leftTotal >= MAX_FIRINGS ||
    data.rightTotal >= MAX_FIRINGS;
  if (truncated) summary.push("showing the first 2,000 firings");
  if (data.cells.length > 0) {
    const busiest = data.cells.find((cell) => cell.total === data.max) || data.cells[0];
    summary.push(
      "busiest: " +
        weekdayName(busiest.weekday) +
        " " +
        String(busiest.hour).padStart(2, "0") +
        ":00 (" +
        firingCount(busiest.total) +
        ")",
    );
  } else {
    summary.push("no firings");
  }
  const text = summary.join("; ") + ".";
  setText("heatmap-legend", legend);
  setText("heatmap-summary", text);
  setCanvasLabel("heatmap-canvas", text);
}

function renderVisuals(results, nowMs, wantLeft, wantRight) {
  const left = results.left;
  const right = results.right;
  const leftError = left && left.error ? left.error : null;
  const rightError = right && right.error ? right.error : null;
  const leftOk = left && !left.error ? left : null;
  const rightOk = right && !right.error ? right : null;
  const timeline = timelineMarks(leftOk, rightOk, nowMs);
  const heatmap = heatmapCells(leftOk, rightOk);
  const visuals = el("visuals");
  if (visuals) visuals.hidden = false;
  drawTimeline(timeline);
  drawHeatmap(heatmap);
  renderTimelineText(timeline, nowMs, leftError, rightError, wantLeft, wantRight);
  renderHeatmapText(heatmap, leftError, rightError, wantLeft, wantRight);
}

function updateVisuals(state, nowMs) {
  if (broken) return;
  const wantLeft = state.l.e.length > 0;
  const wantRight = usesRight(state.op) && state.r.e.length > 0;
  if (!wantLeft && !wantRight) {
    clearCharts();
    return;
  }
  setText("timeline-legend", "computing...");
  setText("heatmap-legend", "computing...");
  const results = {};
  const requestFor = (box) => ({
    left: scheduleFrom(box),
    from_ms: nowMs,
    to_ms: nowMs + TIMELINE_DAYS * DAY_MS,
    max: MAX_FIRINGS,
  });
  if (wantLeft) {
    const response = invoke(occurrences, requestFor(state.l));
    if (!response || broken) return;
    results.left = response;
  }
  if (wantRight) {
    const response = invoke(occurrences, requestFor(state.r));
    if (!response || broken) return;
    results.right = response;
  }
  renderVisuals(results, nowMs, wantLeft, wantRight);
}

function wallClockLabel(minutes) {
  const date = new Date(minutes * 60000);
  return (
    String(date.getUTCHours()).padStart(2, "0") +
    ":" +
    String(date.getUTCMinutes()).padStart(2, "0")
  );
}

function tapeBoxZone(box) {
  return box && box.z ? box.z : "UTC";
}

function hasZoneTransitions(zone) {
  const name = String(zone || "").toUpperCase();
  if (
    name === "" ||
    name === "UTC" ||
    name === "GMT" ||
    name === "ETC/UTC" ||
    name === "ETC/GMT"
  ) {
    return false;
  }
  return !/^ETC\/GMT[+-]\d+$/.test(name);
}

function zoneOffsetSeconds(zone, ms) {
  if (!zone || String(zone).toUpperCase() === "UTC") return 0;
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: zone,
      year: "numeric",
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      second: "2-digit",
      hourCycle: "h23",
    }).formatToParts(new Date(ms));
    const values = {};
    for (const part of parts) {
      if (part.type !== "literal") values[part.type] = part.value;
    }
    const wall = Date.UTC(
      Number(values.year),
      Number(values.month) - 1,
      Number(values.day),
      Number(values.hour),
      Number(values.minute),
      Number(values.second),
    );
    if (!Number.isFinite(wall)) return 0;
    return Math.round((wall - ms) / 1000);
  } catch (_error) {
    return 0;
  }
}

function clearTape() {
  const section = el("tape");
  if (section) section.hidden = true;
  setText("tape-summary", "");
  const canvas = el("tape-canvas");
  if (!canvas) return;
  canvas.setAttribute("aria-label", "24-hour 2D tape of both schedules");
  canvas.height = 180;
  let context = null;
  try {
    context = canvas.getContext("2d");
  } catch (_error) {
    context = null;
  }
  if (context) context.clearRect(0, 0, canvas.width, canvas.height);
}

function tapeColor(category) {
  if (category === TAPE_BOTH) return CHART_COLORS.both;
  if (category === TAPE_LEFT) return CHART_COLORS.left;
  if (category === TAPE_RIGHT) return CHART_COLORS.right;
  return CHART_COLORS.both;
}

function drawTape(data) {
  const drawn = chartContext("tape-canvas");
  if (!drawn) return;
  const { canvas, context } = drawn;
  const rows = [];
  if (data.left) rows.push(data.left);
  if (data.right) rows.push(data.right);
  const maxLayers = Math.max(1, ...rows.map((side) => side.layers || 1));
  const stripHeight = 14;
  const rowGap = 16;
  const top = 26;
  const bottom = 8;
  const rowHeight = (maxLayers - 1) * TAPE_LAYER_PX + stripHeight;
  const totalHeight =
    top + rows.length * rowHeight + Math.max(0, rows.length - 1) * rowGap + bottom;
  if (canvas.height !== totalHeight) canvas.height = totalHeight;
  const width = canvas.width;
  context.clearRect(0, 0, width, canvas.height);
  const left = 44;
  const right = 8;
  const plotWidth = width - left - right;
  const xOf = (minutes) => left + (minutes / TAPE_MINUTES) * plotWidth;
  const ink = cssColor("--ink", "#1f2328");
  const line = cssColor("--line", "#d6cbb8");
  const lamp = cssColor("--lamp", "#e0a100");
  const film = cssColor("--seal", "#7a2e2e");
  context.font = "11px system-ui, sans-serif";
  context.textBaseline = "alphabetic";
  rows.forEach((side, index) => {
    const y0 = top + index * (rowHeight + rowGap);
    const bandHeight = (Math.max(1, side.layers || 1) - 1) * TAPE_LAYER_PX + stripHeight;
    context.strokeStyle = line;
    context.lineWidth = 1;
    context.globalAlpha = 0.45;
    context.beginPath();
    for (let hour = 0; hour <= TAPE_HOURS; hour += 1) {
      const x = xOf(hour * 60);
      context.moveTo(x + 0.5, y0);
      context.lineTo(x + 0.5, y0 + bandHeight);
    }
    context.stroke();
    context.globalAlpha = 1;
    context.fillStyle = ink;
    context.textAlign = "left";
    for (let hour = 0; hour <= TAPE_HOURS; hour += 6) {
      const x = Math.min(xOf(hour * 60), width - 34);
      context.fillText(wallClockLabel(side.wallStartMinutes + hour * 60), x, y0 - 6);
    }
    context.fillText(side.side === "left" ? "first" : "second", 2, y0 + stripHeight / 2 + 4);
    for (const strip of side.strips) {
      const x0 = xOf(strip.x0);
      const x1 = xOf(strip.x1);
      const y = y0 + strip.layer * TAPE_LAYER_PX;
      context.fillStyle =
        side.side === "left"
          ? cssColor("--rose", "#f9e4e1")
          : cssColor("--sky", "#e4eef9");
      context.fillRect(x0, y, Math.max(1, x1 - x0), stripHeight);
      context.strokeStyle =
        side.side === "left"
          ? cssColor("--rose-edge", "#b4564d")
          : cssColor("--sky-edge", "#3f6f9e");
      context.lineWidth = 1;
      context.strokeRect(x0 + 0.5, y + 0.5, Math.max(1, x1 - x0 - 1), stripHeight - 1);
    }
    context.fillStyle = film;
    context.globalAlpha = 0.3;
    for (const fold of side.films) {
      const x0 = xOf(fold.x0);
      const x1 = xOf(fold.x1);
      const yFrom = y0 + fold.fromLayer * TAPE_LAYER_PX;
      const yTo = y0 + fold.toLayer * TAPE_LAYER_PX;
      context.beginPath();
      context.moveTo(x0, yFrom);
      context.lineTo(x1, yFrom);
      context.lineTo(x1, yTo);
      context.lineTo(x0, yTo);
      context.closePath();
      context.fill();
    }
    context.globalAlpha = 1;
    for (const gap of side.gaps) {
      const x0 = xOf(gap.x0);
      const x1 = xOf(gap.x1);
      context.fillStyle = lamp;
      context.globalAlpha = 0.12;
      context.fillRect(x0, y0, Math.max(1, x1 - x0), bandHeight);
      context.globalAlpha = 1;
      context.strokeStyle = lamp;
      context.lineWidth = 2;
      context.beginPath();
      context.moveTo(x0, y0);
      context.lineTo(x0, y0 + bandHeight);
      context.moveTo(x1, y0);
      context.lineTo(x1, y0 + bandHeight);
      context.stroke();
    }
    if (side.witnessX !== null && side.witnessX !== undefined) {
      const x = xOf(side.witnessX);
      context.strokeStyle = ink;
      context.globalAlpha = 0.65;
      context.lineWidth = 1;
      context.setLineDash([4, 3]);
      context.beginPath();
      context.moveTo(x + 0.5, y0 - 2);
      context.lineTo(x + 0.5, y0 + bandHeight + 2);
      context.stroke();
      context.setLineDash([]);
      context.globalAlpha = 1;
    }
    for (const hole of side.holes) {
      const x = xOf(hole.x);
      const y = y0 + hole.layer * TAPE_LAYER_PX + stripHeight / 2;
      context.fillStyle = tapeColor(hole.category);
      context.beginPath();
      context.arc(x, y, 3, 0, Math.PI * 2);
      context.fill();
      context.strokeStyle = ink;
      context.globalAlpha = 0.55;
      context.lineWidth = 1;
      context.stroke();
      context.globalAlpha = 1;
    }
  });
}

function responseWitness(response) {
  if (!response || response.error) return null;
  if (response.witness && response.witness.utc) return response.witness;
  if (response.refusal && response.refusal.witness && response.refusal.witness.utc) {
    return response.refusal.witness;
  }
  return null;
}

function updateTape(state, response, nowMs) {
  if (broken) return;
  const wantLeft = state.l.e.length > 0;
  const wantRight = usesRight(state.op) && state.r.e.length > 0;
  if (!wantLeft && !wantRight) {
    clearTape();
    return;
  }
  const window = tapeWindow(responseWitness(response), nowMs);
  if (!window) {
    clearTape();
    return;
  }
  const boxes = { left: wantLeft ? state.l : null, right: wantRight ? state.r : null };
  const zones = new Set();
  for (const name of ["left", "right"]) {
    if (boxes[name]) zones.add(tapeBoxZone(boxes[name]));
  }
  const probes = new Map();
  for (const zone of zones) {
    if (!hasZoneTransitions(zone)) continue;
    const probeRequest = {
      left: { expr: "* * * * *", dialect: "vixie", runtime: "cronie", tz: zone },
      from_ms: window.probeFromMs,
      to_ms: window.probeToMs,
      max: MAX_FIRINGS,
    };
    const probe = invoke(occurrences, probeRequest);
    if (!probe || broken) return;
    probes.set(zone, probe);
  }
  const anchors = new Map();
  for (const zone of zones) {
    const probe = probes.get(zone) || null;
    anchors.set(zone, {
      anchor: tapeAnchor(
        probe,
        window.centerMs,
        window.centered,
        zoneOffsetSeconds(zone, window.centerMs),
      ),
      transitions: probe ? tapeTransitions(probe) : [],
    });
  }
  const results = { left: null, right: null };
  const errors = { left: null, right: null };
  for (const name of ["left", "right"]) {
    const box = boxes[name];
    if (!box) continue;
    const zone = tapeBoxZone(box);
    const anchored = anchors.get(zone);
    const request = {
      left: scheduleFrom(box),
      from_ms: anchored.anchor.startMs - 3600000,
      to_ms: anchored.anchor.startMs + 26 * 3600000,
      max: MAX_FIRINGS,
    };
    const sideResponse = invoke(occurrences, request);
    if (!sideResponse || broken) return;
    results[name] = tapeSide(
      sideResponse,
      anchored.anchor,
      anchored.transitions,
      name,
      window.witnessMs,
    );
    if (sideResponse.error) errors[name] = sideResponse.error;
  }
  const data = tapeTracks(results.left, results.right);
  const summary = tapeSummary(data, {
    window,
    witnessMs: window.witnessMs,
    leftError: errors.left,
    rightError: errors.right,
  });
  const section = el("tape");
  if (section) section.hidden = false;
  setText("tape-summary", summary);
  setCanvasLabel("tape-canvas", summary);
  drawTape(data);
}

async function runCurrent(nowMs) {
  const state = readForm();
  let response = null;
  if (state.op === "explain") await runExplain(nowMs);
  else if (state.op === "lint") await runLint(nowMs);
  else if (state.op === "translate") response = await runTranslate(nowMs);
  else response = await runDecision(nowMs);
  updateVisuals(state, nowMs);
  updateTape(state, response, nowMs);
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
