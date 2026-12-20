import test from "node:test";
import assert from "node:assert/strict";

import {
  TAPE_BOTH,
  TAPE_LAYER_PX,
  TAPE_LEFT,
  TAPE_MAX_FIRINGS,
  TAPE_MINUTES,
  TAPE_RIGHT,
  tapeAnchor,
  tapeOffsetAt,
  tapePieces,
  tapeSide,
  tapeSummary,
  tapeTracks,
  tapeTransitions,
  tapeWindow,
} from "./tape.js";

const MINUTE_MS = 60000;
const wall = (year, month, day, hour, minute = 0) =>
  Date.UTC(year, month - 1, day, hour, minute) / MINUTE_MS;

function occurrence(utc, local, offset) {
  return { utc, local, offset, dst_note: null };
}

function response(occurrences, extra = {}) {
  return {
    schema: "chronotary/occurrences/v1",
    zone: "America/New_York",
    occurrences,
    truncated: false,
    ...extra,
  };
}

const DEMO_NOW = Date.parse("2026-12-18T18:00:00Z");
const FOLD_WITNESS = Date.parse("2027-11-07T06:00:00Z");

// A per-minute probe around the New York fold, plus the matching transition.
const FOLD_PROBE = response([
  occurrence("2027-11-06T18:00:00Z", "2027-11-06T13:00:00-04:00", -14400),
  occurrence("2027-11-07T05:00:00Z", "2027-11-07T01:00:00-04:00", -14400),
  occurrence("2027-11-07T05:59:00Z", "2027-11-07T01:59:00-04:00", -14400),
  occurrence("2027-11-07T06:00:00Z", "2027-11-07T01:00:00-05:00", -18000),
  occurrence("2027-11-07T06:01:00Z", "2027-11-07T01:01:00-05:00", -18000),
  occurrence("2027-11-07T18:00:00Z", "2027-11-07T13:00:00-05:00", -18000),
]);
const FOLD_TRANSITIONS = tapeTransitions(FOLD_PROBE);
const FOLD_ANCHOR = tapeAnchor(FOLD_PROBE, FOLD_WITNESS, true, -18000);

test("the window is 24 wall-clock hours around a witness and the next 24 hours otherwise", () => {
  const centered = tapeWindow({ utc: "2027-11-07T06:00:00Z" }, DEMO_NOW);
  assert.equal(centered.centered, true);
  assert.equal(centered.centerMs, FOLD_WITNESS);
  assert.equal(centered.probeFromMs, FOLD_WITNESS - 14 * 60 * MINUTE_MS);
  assert.equal(centered.probeToMs, FOLD_WITNESS + 14 * 60 * MINUTE_MS);

  const after = tapeWindow(null, DEMO_NOW + 45000);
  assert.equal(after.centered, false);
  assert.equal(after.centerMs, DEMO_NOW);
  assert.equal(after.probeFromMs, DEMO_NOW - 2 * 60 * MINUTE_MS);
  assert.equal(after.probeToMs, DEMO_NOW + 28 * 60 * MINUTE_MS);

  assert.equal(tapeWindow(null, Number.NaN), null);
  assert.equal(tapeWindow("not a time", DEMO_NOW).centered, false);
});

test("transitions are read from the first minute with the new offset", () => {
  assert.deepEqual(FOLD_TRANSITIONS, [
    { atMs: FOLD_WITNESS, beforeSeconds: -14400, afterSeconds: -18000 },
  ]);
  const spring = response([
    occurrence("2027-03-14T06:59:00Z", "2027-03-14T01:59:00-05:00", -18000),
    occurrence("2027-03-14T07:00:00Z", "2027-03-14T03:00:00-04:00", -14400),
  ]);
  assert.deepEqual(tapeTransitions(spring), [
    { atMs: Date.parse("2027-03-14T07:00:00Z"), beforeSeconds: -18000, afterSeconds: -14400 },
  ]);
  assert.deepEqual(tapeTransitions({ error: { code: "E302" } }), []);
});

test("the anchor maps the witness wall start back to its UTC instant", () => {
  assert.equal(FOLD_ANCHOR.startMs, Date.parse("2027-11-06T18:00:00Z"));
  assert.equal(FOLD_ANCHOR.offsetSeconds, -14400);
  assert.equal(FOLD_ANCHOR.wallStartMinutes, wall(2027, 11, 6, 13));

  const after = tapeAnchor(null, DEMO_NOW, false, 0);
  assert.equal(after.startMs, DEMO_NOW);
  assert.equal(after.offsetSeconds, 0);
  assert.equal(after.wallStartMinutes, wall(2026, 12, 18, 18));
});

test("a fall-back fold draws one strip up to 2:00 and a second layer from 1:00", () => {
  const wallStart = wall(2027, 11, 6, 13);
  const pieces = tapePieces(wallStart, FOLD_TRANSITIONS, FOLD_ANCHOR.startMs);
  assert.equal(pieces.strips.length, 2);
  assert.deepEqual(pieces.strips[0], { x0: wallStart, x1: wall(2027, 11, 7, 2), layer: 0 });
  assert.deepEqual(pieces.strips[1], { x0: wall(2027, 11, 7, 1), x1: wall(2027, 11, 7, 13), layer: 1 });
  assert.deepEqual(pieces.films, [
    { x0: wall(2027, 11, 7, 1), x1: wall(2027, 11, 7, 2), fromLayer: 0, toLayer: 1 },
  ]);
  assert.deepEqual(pieces.gaps, []);
});

test("a spring-forward gap leaves the missing hour empty and has no film", () => {
  const wallStart = wall(2027, 3, 13, 12);
  const startMs = Date.parse("2027-03-13T17:00:00Z");
  const transitions = [
    {
      atMs: Date.parse("2027-03-14T07:00:00Z"),
      beforeSeconds: -18000,
      afterSeconds: -14400,
    },
  ];
  const pieces = tapePieces(wallStart, transitions, startMs);
  assert.deepEqual(pieces.films, []);
  assert.deepEqual(pieces.gaps, [
    { x0: wall(2027, 3, 14, 2), x1: wall(2027, 3, 14, 3), layer: 0 },
  ]);
  assert.deepEqual(pieces.strips, [
    { x0: wallStart, x1: wall(2027, 3, 14, 2), layer: 0 },
    { x0: wall(2027, 3, 14, 3), x1: wall(2027, 3, 14, 12), layer: 0 },
  ]);
});

test("30-minute, 2-hour and whole-day clock changes need no special case", () => {
  const lordHoweStart = wall(2027, 4, 3, 12);
  const lordHowe = tapePieces(
    lordHoweStart,
    [
      {
        atMs: Date.parse("2027-04-03T15:00:00Z"),
        beforeSeconds: 11 * 3600,
        afterSeconds: 10 * 3600 + 1800,
      },
    ],
    Date.parse("2027-04-03T01:00:00Z"),
  );
  assert.equal(lordHowe.films.length, 1);
  assert.equal(lordHowe.films[0].x1 - lordHowe.films[0].x0, 30);

  const trollStart = wall(2027, 3, 27, 12);
  const troll = tapePieces(
    trollStart,
    [{ atMs: Date.parse("2027-03-28T01:00:00Z"), beforeSeconds: 0, afterSeconds: 7200 }],
    Date.parse("2027-03-27T12:00:00Z"),
  );
  assert.equal(troll.gaps.length, 1);
  assert.equal(troll.gaps[0].x1 - troll.gaps[0].x0, 120);

  const apiaStart = wall(2011, 12, 30, 0);
  const apia = tapePieces(
    apiaStart,
    [
      {
        atMs: Date.parse("2011-12-30T10:00:00Z"),
        beforeSeconds: -10 * 3600,
        afterSeconds: 14 * 3600,
      },
    ],
    Date.parse("2011-12-30T10:00:00Z"),
  );
  assert.equal(apia.gaps.length, 1);
  assert.equal(apia.gaps[0].x1 - apia.gaps[0].x0, TAPE_MINUTES);
  assert.equal(apia.strips.length, 0);
});

test("the two 1:00 holes sit on two layers at the same x, and the fixed job has one", () => {
  const leftResponse = response([
    occurrence("2027-11-07T05:00:00Z", "2027-11-07T01:00:00-04:00", -14400),
    occurrence("2027-11-07T06:00:00Z", "2027-11-07T01:00:00-05:00", -18000),
    occurrence("2027-11-07T07:00:00Z", "2027-11-07T02:00:00-05:00", -18000),
    occurrence("2027-11-07T08:00:00Z", "2027-11-07T03:00:00-05:00", -18000),
  ]);
  const rightResponse = response([
    occurrence("2027-11-07T05:00:00Z", "2027-11-07T01:00:00-04:00", -14400),
    occurrence("2027-11-07T07:00:00Z", "2027-11-07T02:00:00-05:00", -18000),
    occurrence("2027-11-07T08:00:00Z", "2027-11-07T03:00:00-05:00", -18000),
  ]);
  const left = tapeSide(leftResponse, FOLD_ANCHOR, FOLD_TRANSITIONS, "left", FOLD_WITNESS);
  const right = tapeSide(rightResponse, FOLD_ANCHOR, FOLD_TRANSITIONS, "right", FOLD_WITNESS);
  const atOne = left.holes.filter((hole) => hole.x === 12 * 60);
  assert.equal(atOne.length, 2);
  assert.deepEqual(atOne.map((hole) => hole.layer), [0, 1]);
  assert.equal(atOne[0].x, atOne[1].x);
  assert.equal(right.holes.filter((hole) => hole.x === 12 * 60).length, 1);
  assert.equal(left.witnessX, 12 * 60);
  assert.equal(left.layers, 2);
  assert.equal(TAPE_LAYER_PX, 10);

  const tracks = tapeTracks(left, right);
  assert.deepEqual(tracks.counts, { both: 3, leftOnly: 1, rightOnly: 0 });
  assert.equal(tracks.left.holes[0].category, TAPE_BOTH);
  assert.equal(tracks.left.holes[1].category, TAPE_LEFT);
  assert.equal(tracks.right.holes[0].category, TAPE_BOTH);
  const text = tapeSummary(tracks, {
    window: tapeWindow(FOLD_WITNESS, DEMO_NOW),
    witnessMs: FOLD_WITNESS,
    leftError: null,
    rightError: null,
  });
  assert.match(text, /around the witness 2027-11-07T06:00:00Z/);
  assert.match(text, /repeated hour 01:00-02:00 drawn on a second layer 2/);
  assert.match(text, /both 3, first only 1, second only 0/);
  assert.match(text, /blue = first schedule only, orange = second schedule only, grey = both/);
  assert.doesNotMatch(text, /showing the first/);
});

test("the summary names a missing hour, a missing side, errors and truncation", () => {
  const wallStart = wall(2027, 3, 13, 12);
  const startMs = Date.parse("2027-03-13T17:00:00Z");
  const anchor = { startMs, offsetSeconds: -18000, wallStartMinutes: wallStart };
  const transitions = [
    {
      atMs: Date.parse("2027-03-14T07:00:00Z"),
      beforeSeconds: -18000,
      afterSeconds: -14400,
    },
  ];
  const spring = response([
    occurrence("2027-03-14T06:00:00Z", "2027-03-14T01:00:00-05:00", -18000),
    occurrence("2027-03-14T07:00:00Z", "2027-03-14T03:00:00-04:00", -14400),
  ]);
  const left = tapeSide(spring, anchor, transitions, "left");
  assert.equal(tapeOffsetAt(startMs, -18000, transitions, Date.parse("2027-03-14T08:00:00Z")), -14400);
  const missingRight = tapeTracks(left, null);
  assert.equal(missingRight.rightPresent, false);
  const gapText = tapeSummary(missingRight, {
    window: { centered: false, centerMs: startMs },
    witnessMs: null,
  });
  assert.match(gapText, /missing hour 02:00-03:00 left empty with a lamp-coloured edge/);
  assert.match(gapText, /second schedule not set/);
  assert.match(gapText, /first only 2, second only 0/);

  const failed = tapeSide(
    { error: { code: "E045", name: "QUARTZ_NAME_FORM", message: "bad day field" } },
    anchor,
    transitions,
    "left",
  );
  const failedTracks = tapeTracks(failed, null);
  const errorText = tapeSummary(failedTracks, {
    window: { centered: false, centerMs: startMs },
    witnessMs: null,
    leftError: failed.error,
  });
  assert.match(errorText, /first schedule unavailable: E045 QUARTZ_NAME_FORM: bad day field/);

  const truncated = tapeSide(
    response(
      [occurrence("2027-03-14T06:00:00Z", "2027-03-14T01:00:00-05:00", -18000)],
      { truncated: true },
    ),
    anchor,
    transitions,
    "left",
  );
  const truncatedText = tapeSummary(tapeTracks(truncated, null), {
    window: { centered: false, centerMs: startMs },
    witnessMs: null,
  });
  assert.match(truncatedText, /showing the first 2,000 firings/);
  assert.equal(TAPE_MAX_FIRINGS, 2000);
  assert.equal(TAPE_RIGHT, 2);
});
