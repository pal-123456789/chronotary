// WHY: the 2D tape's strips, folds, gaps and holes are pure wall-clock geometry, so
// the playground only draws their output and Node tests drive the same functions.
// The firing instants and offsets still come from the one `occurrences` export; no
// second time-zone engine and no network call live here.

export const TAPE_HOURS = 24;
export const TAPE_MINUTES = 1440;
export const TAPE_MS = 86400000;
export const TAPE_LAYER_PX = 10;
export const TAPE_MAX_FIRINGS = 2000;

export const TAPE_LEFT = 1;
export const TAPE_RIGHT = 2;
export const TAPE_BOTH = 3;

const MINUTE_MS = 60 * 1000;
const HOUR_MS = 60 * MINUTE_MS;
const PROBE_BEFORE_MS = 2 * HOUR_MS;
const PROBE_AFTER_MS = 28 * HOUR_MS;

function parseUtcMs(text) {
  if (typeof text !== "string") return null;
  const ms = Date.parse(text);
  return Number.isFinite(ms) ? ms : null;
}

function occurrenceList(response) {
  if (!response || response.error || !Array.isArray(response.occurrences)) return [];
  return response.occurrences;
}

function wallMinutesOfLocal(local) {
  if (typeof local !== "string") return null;
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(local);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59) return null;
  const date = new Date(Date.UTC(year, month - 1, day));
  if (date.getUTCMonth() !== month - 1 || date.getUTCDate() !== day) return null;
  return Math.floor(date.getTime() / MINUTE_MS) + hour * 60 + minute;
}

function normalizedOccurrences(response) {
  const list = [];
  for (const occurrence of occurrenceList(response)) {
    if (!occurrence || typeof occurrence !== "object") continue;
    const utcMs = parseUtcMs(occurrence.utc);
    const offsetSeconds = occurrence.offset;
    if (utcMs === null || typeof offsetSeconds !== "number" || !Number.isFinite(offsetSeconds)) {
      continue;
    }
    const wall = wallMinutesOfLocal(occurrence.local);
    list.push({
      utcMs,
      utc: occurrence.utc,
      local: typeof occurrence.local === "string" ? occurrence.local : "",
      offsetSeconds,
      wallMinutes:
        wall === null ? Math.floor(utcMs / MINUTE_MS) + offsetSeconds / 60 : wall,
    });
  }
  list.sort((a, b) => a.utcMs - b.utcMs);
  return list;
}

/**
 * The nominal 24-hour anchor: around the witness when there is one, otherwise the
 * next 24 hours from the run clock. The probe range covers every wall-clock shift.
 */
export function tapeWindow(witness, nowMs) {
  const witnessMs =
    typeof witness === "number" && Number.isFinite(witness)
      ? witness
      : typeof witness === "string"
        ? parseUtcMs(witness)
        : witness && typeof witness === "object"
          ? parseUtcMs(witness.utc)
          : null;
  const centered = witnessMs !== null;
  const rawCenter = centered ? witnessMs : nowMs;
  if (typeof rawCenter !== "number" || !Number.isFinite(rawCenter)) return null;
  const centerMs = centered ? rawCenter : Math.floor(rawCenter / MINUTE_MS) * MINUTE_MS;
  return {
    centered,
    centerMs,
    witnessMs,
    probeFromMs: centered ? centerMs - 14 * HOUR_MS : centerMs - PROBE_BEFORE_MS,
    probeToMs: centered ? centerMs + 14 * HOUR_MS : centerMs + PROBE_AFTER_MS,
  };
}

/**
 * Read the offset changes out of a per-minute `occurrences` probe. The probe fires
 * every minute, so the first minute with the new offset is the transition instant.
 */
export function tapeTransitions(probeResponse) {
  const list = normalizedOccurrences(probeResponse);
  const transitions = [];
  for (let index = 1; index < list.length; index += 1) {
    const before = list[index - 1];
    const after = list[index];
    if (before.offsetSeconds === after.offsetSeconds) continue;
    transitions.push({
      atMs: after.utcMs,
      beforeSeconds: before.offsetSeconds,
      afterSeconds: after.offsetSeconds,
    });
  }
  return transitions;
}

function offsetAtProbe(list, ms) {
  let best = null;
  for (const occurrence of list) {
    if (occurrence.utcMs === ms) return occurrence.offsetSeconds;
    if (!best || Math.abs(occurrence.utcMs - ms) < Math.abs(best.utcMs - ms)) best = occurrence;
  }
  return best ? best.offsetSeconds : null;
}

function occurrenceAtWall(list, wallMinutes) {
  let exact = null;
  let nearest = null;
  for (const occurrence of list) {
    if (occurrence.wallMinutes === wallMinutes) {
      if (!exact || occurrence.utcMs < exact.utcMs) exact = occurrence;
    }
    if (
      !nearest ||
      Math.abs(occurrence.wallMinutes - wallMinutes) <
        Math.abs(nearest.wallMinutes - wallMinutes)
    ) {
      nearest = occurrence;
    }
  }
  return exact || nearest;
}

/**
 * The wall-clock window start and the UTC instant that belongs to it. A centered
 * window is 12 hours either side of the witness in its zone's wall clock; a
 * non-centered window starts at the run clock.
 */
export function tapeAnchor(probeResponse, centerMs, centered, fallbackOffsetSeconds) {
  const probe = normalizedOccurrences(probeResponse);
  const center = Math.floor(centerMs / MINUTE_MS) * MINUTE_MS;
  const fallback =
    typeof fallbackOffsetSeconds === "number" && Number.isFinite(fallbackOffsetSeconds)
      ? fallbackOffsetSeconds
      : 0;
  const probeOffset = offsetAtProbe(probe, center);
  const offsetAtCenter = probeOffset === null ? fallback : probeOffset;
  const centerWall = center / MINUTE_MS + offsetAtCenter / 60;
  if (!centered) {
    return { startMs: center, offsetSeconds: offsetAtCenter, wallStartMinutes: centerWall };
  }
  const wallStart = centerWall - TAPE_MINUTES / 2;
  const match = occurrenceAtWall(probe, wallStart);
  if (match) {
    return {
      startMs: match.utcMs,
      offsetSeconds: match.offsetSeconds,
      wallStartMinutes: match.wallMinutes,
    };
  }
  const startMs = center - TAPE_MS / 2;
  return {
    startMs,
    offsetSeconds: fallback,
    wallStartMinutes: startMs / MINUTE_MS + fallback / 60,
  };
}

/**
 * The offset of one zone at an instant, from the anchor's offset and the probe
 * transitions. The returned value is in seconds east of UTC.
 */
export function tapeOffsetAt(startMs, startOffsetSeconds, transitions, ms) {
  let offset = startOffsetSeconds;
  for (const transition of transitions || []) {
    if (transition.atMs < startMs) continue;
    if (transition.atMs > ms) break;
    offset = transition.afterSeconds;
  }
  return offset;
}

/**
 * Strip, film and gap geometry over 24 wall-clock hours, in wall-clock minutes.
 * A fold adds one layer and a film from the old wall time back to the new one;
 * a gap leaves the wall interval empty with lamp-coloured edges in the page.
 */
export function tapePieces(wallStartMinutes, transitions, startMs) {
  const wallEnd = wallStartMinutes + TAPE_MINUTES;
  let layer = 0;
  let cursor = wallStartMinutes;
  const strips = [];
  const films = [];
  const gaps = [];
  const sorted = [...(transitions || [])].sort((a, b) => a.atMs - b.atMs);
  for (const transition of sorted) {
    if (transition.atMs < startMs) continue;
    const atMinutes = transition.atMs / MINUTE_MS;
    const oldWall = atMinutes + transition.beforeSeconds / 60;
    const newWall = atMinutes + transition.afterSeconds / 60;
    if (oldWall <= cursor && newWall <= cursor) continue;
    if (oldWall >= wallEnd && newWall >= wallEnd) break;
    const stripEnd = Math.min(Math.max(oldWall, wallStartMinutes), wallEnd);
    if (stripEnd > cursor) strips.push({ x0: cursor, x1: stripEnd, layer });
    if (newWall < oldWall) {
      const from = Math.min(Math.max(oldWall, wallStartMinutes), wallEnd);
      const to = Math.min(Math.max(newWall, wallStartMinutes), wallEnd);
      if (from > to) {
        films.push({ x0: to, x1: from, fromLayer: layer, toLayer: layer + 1 });
      }
      layer += 1;
      cursor = Math.max(newWall, wallStartMinutes);
    } else if (newWall > oldWall) {
      const from = Math.max(oldWall, wallStartMinutes);
      const to = Math.min(newWall, wallEnd);
      if (to > from) gaps.push({ x0: from, x1: to, layer });
      cursor = Math.max(newWall, wallStartMinutes);
    } else {
      cursor = Math.max(oldWall, wallStartMinutes);
    }
  }
  if (wallEnd > cursor) strips.push({ x0: cursor, x1: wallEnd, layer });
  return { strips, films, gaps };
}

function foldCount(transitions, startMs, ms) {
  let count = 0;
  for (const transition of transitions) {
    if (transition.atMs < startMs) continue;
    if (transition.atMs > ms) break;
    if (transition.afterSeconds < transition.beforeSeconds) count += 1;
  }
  return count;
}

/**
 * One strip: its geometry, its holes from `occurrences`, and the optional witness
 * position. Every x is in wall-clock minutes from the start of the 24-hour window.
 */
export function tapeSide(response, anchor, transitions, side, witnessMs = null) {
  const sorted = [...(transitions || [])].sort((a, b) => a.atMs - b.atMs);
  const wallStart = anchor.wallStartMinutes;
  const pieces = tapePieces(wallStart, sorted, anchor.startMs);
  const relative = (value) => value - wallStart;
  const strips = pieces.strips.map((strip) => ({
    x0: relative(strip.x0),
    x1: relative(strip.x1),
    layer: strip.layer,
  }));
  const films = pieces.films.map((film) => ({
    x0: relative(film.x0),
    x1: relative(film.x1),
    fromLayer: film.fromLayer,
    toLayer: film.toLayer,
  }));
  const gaps = pieces.gaps.map((gap) => ({
    x0: relative(gap.x0),
    x1: relative(gap.x1),
    layer: gap.layer,
  }));
  const occurrences = normalizedOccurrences(response);
  const holes = [];
  for (const occurrence of occurrences) {
    if (occurrence.wallMinutes < wallStart || occurrence.wallMinutes >= wallStart + TAPE_MINUTES) {
      continue;
    }
    holes.push({
      utcMs: occurrence.utcMs,
      utc: occurrence.utc,
      local: occurrence.local,
      offsetSeconds: occurrence.offsetSeconds,
      wallMinutes: occurrence.wallMinutes,
      x: occurrence.wallMinutes - wallStart,
      layer: foldCount(sorted, anchor.startMs, occurrence.utcMs),
      category: side === "left" ? TAPE_LEFT : TAPE_RIGHT,
    });
  }
  let witnessX = null;
  if (typeof witnessMs === "number" && Number.isFinite(witnessMs)) {
    const offset = tapeOffsetAt(anchor.startMs, anchor.offsetSeconds, sorted, witnessMs);
    const wall = Math.floor(witnessMs / MINUTE_MS) + offset / 60;
    if (wall >= wallStart && wall <= wallStart + TAPE_MINUTES) witnessX = wall - wallStart;
  }
  const layers = Math.max(
    1,
    ...strips.map((strip) => strip.layer + 1),
    ...films.map((film) => film.toLayer + 1),
    ...holes.map((hole) => hole.layer + 1),
  );
  return {
    side,
    zone: response && typeof response.zone === "string" ? response.zone : "",
    wallStartMinutes: wallStart,
    strips,
    films,
    gaps,
    holes,
    count: holes.length,
    total: occurrences.length,
    truncated: Boolean(response && response.truncated),
    error: response && response.error ? response.error : null,
    witnessX,
    layers,
  };
}

/**
 * Combine both strips and colour every hole by instant: both schedules, first only,
 * or second only. A side passed as null was not populated by the question.
 */
export function tapeTracks(left, right) {
  const leftHoles = left ? left.holes : [];
  const rightHoles = right ? right.holes : [];
  const leftSet = new Set(leftHoles.map((hole) => hole.utcMs));
  const rightSet = new Set(rightHoles.map((hole) => hole.utcMs));
  let both = 0;
  for (const ms of leftSet) {
    if (rightSet.has(ms)) both += 1;
  }
  for (const hole of leftHoles) {
    hole.category = rightSet.has(hole.utcMs) ? TAPE_BOTH : TAPE_LEFT;
  }
  for (const hole of rightHoles) {
    hole.category = leftSet.has(hole.utcMs) ? TAPE_BOTH : TAPE_RIGHT;
  }
  const truncated = Boolean(
    (left && left.truncated) ||
      (right && right.truncated) ||
      leftHoles.length >= TAPE_MAX_FIRINGS ||
      rightHoles.length >= TAPE_MAX_FIRINGS,
  );
  return {
    left: left || null,
    right: right || null,
    leftPresent: Boolean(left),
    rightPresent: Boolean(right),
    counts: { both, leftOnly: leftSet.size - both, rightOnly: rightSet.size - both },
    leftCount: leftHoles.length,
    rightCount: rightHoles.length,
    truncated,
  };
}

function pad2(value) {
  return String(value).padStart(2, "0");
}

function formatWallMinute(minutes) {
  const date = new Date(minutes * MINUTE_MS);
  return (
    date.getUTCFullYear() +
    "-" +
    pad2(date.getUTCMonth() + 1) +
    "-" +
    pad2(date.getUTCDate()) +
    " " +
    pad2(date.getUTCHours()) +
    ":" +
    pad2(date.getUTCMinutes())
  );
}

function formatClock(minutes) {
  const date = new Date(minutes * MINUTE_MS);
  return pad2(date.getUTCHours()) + ":" + pad2(date.getUTCMinutes());
}

function formatUtc(ms) {
  return new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");
}

function errorLabel(error) {
  if (!error) return "";
  const head = [error.code, error.name].filter(Boolean).join(" ");
  return error.message ? head + ": " + error.message : head;
}

function geometryNote(side) {
  const notes = [];
  for (const film of side.films) {
    notes.push(
      "repeated hour " +
        formatClock(side.wallStartMinutes + film.x0) +
        "-" +
        formatClock(side.wallStartMinutes + film.x1) +
        " drawn on a second layer " +
        (film.toLayer + 1),
    );
  }
  for (const gap of side.gaps) {
    notes.push(
      "missing hour " +
        formatClock(side.wallStartMinutes + gap.x0) +
        "-" +
        formatClock(side.wallStartMinutes + gap.x1) +
        " left empty with a lamp-coloured edge",
    );
  }
  return notes;
}

/**
 * The visible line under the canvas and the canvas aria-label. It states the same
 * facts as the drawing: window, wall-clock window of each strip, counts, folds and
 * gaps, colour legend and any truncation.
 */
export function tapeSummary(data, info) {
  const parts = [];
  const window = info && info.window ? info.window : null;
  const witnessMs = info && typeof info.witnessMs === "number" ? info.witnessMs : null;
  if (window && window.centered && witnessMs !== null) {
    parts.push("24 wall-clock hours around the witness " + formatUtc(witnessMs));
  } else if (window && Number.isFinite(window.centerMs)) {
    parts.push("next 24 wall-clock hours from " + formatUtc(window.centerMs));
  } else {
    parts.push("24 wall-clock hours");
  }
  parts.push("x is each schedule's wall clock, 1 hour = 1/24 of the width");
  const describe = (side, label, error) => {
    if (!side) return label + " not set";
    const text = [];
    if (error) {
      text.push(label + " unavailable: " + errorLabel(error));
    } else {
      const zone = side.zone ? " (" + side.zone + ")" : "";
      text.push(
        label +
          " " +
          side.count +
          (side.count === 1 ? " firing" : " firings") +
          zone +
          " in " +
          formatWallMinute(side.wallStartMinutes) +
          " to " +
          formatWallMinute(side.wallStartMinutes + TAPE_MINUTES),
      );
    }
    text.push(...geometryNote(side));
    return text.join("; ");
  };
  parts.push(
    describe(
      data.left,
      "first schedule",
      info && info.leftError ? info.leftError : data.left && data.left.error,
    ),
  );
  parts.push(
    describe(
      data.right,
      "second schedule",
      info && info.rightError ? info.rightError : data.right && data.right.error,
    ),
  );
  if (data.leftPresent || data.rightPresent) {
    parts.push(
      "both " +
        data.counts.both +
        ", first only " +
        data.counts.leftOnly +
        ", second only " +
        data.counts.rightOnly,
    );
  }
  parts.push("blue = first schedule only, orange = second schedule only, grey = both");
  if (data.truncated) parts.push("showing the first 2,000 firings");
  return parts.join("; ") + ".";
}
