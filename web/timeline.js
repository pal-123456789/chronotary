// WHY: the 30-day timeline and the 24x7 heatmap are pure binning functions, so app.js
// only draws their output; no second cron engine and no DOM per firing.

export const TIMELINE_DAYS = 30;
export const MINUTES_PER_DAY = 1440;
export const MAX_FIRINGS = 2000;
export const DAY_MS = 86400000;

export const CATEGORY_LEFT = 1;
export const CATEGORY_RIGHT = 2;
export const CATEGORY_BOTH = 3;

const WEEKDAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/** Return the short Monday-first weekday name, or an empty string for an invalid index. */
export function weekdayName(index) {
  return WEEKDAYS[index] || "";
}

function occurrenceList(response) {
  if (!response || response.error || !Array.isArray(response.occurrences)) return [];
  return response.occurrences;
}

function instantMs(utc) {
  if (typeof utc !== "string") return null;
  const ms = Date.parse(utc);
  return Number.isFinite(ms) ? ms : null;
}

/**
 * Bin both occurrence lists into the 30-day x 1440-minute UTC grid.
 *
 * The window starts at `fromMs`; row `n` is the 24-hour slice `[fromMs + n days,
 * fromMs + (n + 1) days)`, and the column is the UTC minute inside that row.
 */
export function timelineMarks(leftResponse, rightResponse, fromMs) {
  const left = occurrenceList(leftResponse);
  const right = occurrenceList(rightResponse);
  const merged = new Map();
  const add = (list, bit) => {
    for (const occurrence of list) {
      const ms = instantMs(occurrence && occurrence.utc);
      if (ms === null || !Number.isFinite(fromMs)) continue;
      const offset = ms - fromMs;
      if (offset < 0 || offset >= TIMELINE_DAYS * DAY_MS) continue;
      merged.set(ms, (merged.get(ms) || 0) | bit);
    }
  };
  add(left, CATEGORY_LEFT);
  add(right, CATEGORY_RIGHT);
  const marks = [];
  const counts = { both: 0, leftOnly: 0, rightOnly: 0 };
  for (const [ms, bits] of merged) {
    const offset = ms - fromMs;
    const row = Math.floor(offset / DAY_MS);
    const minute = Math.floor((offset % DAY_MS) / 60000);
    marks.push({ ms, row, minute, category: bits });
    if (bits === CATEGORY_BOTH) counts.both += 1;
    else if (bits === CATEGORY_LEFT) counts.leftOnly += 1;
    else counts.rightOnly += 1;
  }
  marks.sort((a, b) => a.ms - b.ms);
  return {
    marks,
    counts,
    leftTotal: left.length,
    rightTotal: right.length,
    leftTruncated: Boolean(leftResponse && leftResponse.truncated),
    rightTruncated: Boolean(rightResponse && rightResponse.truncated),
  };
}

/** Read the local weekday, hour and minute from an occurrence's `local` string. */
export function localClock(occurrence) {
  const text = occurrence && typeof occurrence.local === "string" ? occurrence.local : "";
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(text);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const hour = Number(match[4]);
  const minute = Number(match[5]);
  if (month < 1 || month > 12 || day < 1 || day > 31 || hour > 23 || minute > 59) return null;
  const date = new Date(Date.UTC(year, month - 1, day));
  return { weekday: (date.getUTCDay() + 6) % 7, hour, minute };
}

/**
 * Bin both occurrence lists into a Monday-first 7 x 24 local weekday-hour grid.
 *
 * A cell's category is both when each schedule fires in that local weekday-hour,
 * left or right when only that schedule does, and `total` drives the heat opacity.
 */
export function heatmapCells(leftResponse, rightResponse) {
  const left = occurrenceList(leftResponse);
  const right = occurrenceList(rightResponse);
  const cells = new Map();
  const add = (list, side) => {
    for (const occurrence of list) {
      const clock = localClock(occurrence);
      if (!clock) continue;
      const key = clock.weekday * 24 + clock.hour;
      const cell = cells.get(key) || { left: 0, right: 0 };
      cell[side] += 1;
      cells.set(key, cell);
    }
  };
  add(left, "left");
  add(right, "right");
  let leftCells = 0;
  let rightCells = 0;
  let bothCells = 0;
  let max = 0;
  const rows = [];
  for (const [key, cell] of cells) {
    const weekday = Math.floor(key / 24);
    const hour = key % 24;
    const category =
      cell.left > 0 && cell.right > 0
        ? CATEGORY_BOTH
        : cell.left > 0
          ? CATEGORY_LEFT
          : CATEGORY_RIGHT;
    if (category === CATEGORY_BOTH) bothCells += 1;
    else if (category === CATEGORY_LEFT) leftCells += 1;
    else rightCells += 1;
    const total = cell.left + cell.right;
    if (total > max) max = total;
    rows.push({ weekday, hour, left: cell.left, right: cell.right, category, total });
  }
  rows.sort((a, b) => a.weekday - b.weekday || a.hour - b.hour);
  return {
    cells: rows,
    counts: { leftCells, rightCells, bothCells },
    max,
    leftTotal: left.length,
    rightTotal: right.length,
    leftTruncated: Boolean(leftResponse && leftResponse.truncated),
    rightTruncated: Boolean(rightResponse && rightResponse.truncated),
  };
}
