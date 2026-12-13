import assert from "node:assert/strict";
import test from "node:test";
import { sidebarHandoff } from "./sidebar-handoff.mjs";

const time = Array.from({ length: 16 }, (_, i) => i * 8);
const edge = [0, 0, 0, 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 100, 100, 100];
const marker = edge.map((x) => 350 - x / 2);

test("smooth page motion can oppose the edge and cover less distance", () => {
  const row = sidebarHandoff({ time, edge, marker });
  assert.equal(row.intervals, 10);
  assert.equal(row.reversedPx, 0);
  assert.equal(row.peakStepPx, 5);
  assert.equal(row.maxDriftPx, 0);
  assert.ok(row.stepErrorPx < 1e-9);
});

test("the same edge hides an early page jump and a late reversal", () => {
  const px = marker.map((x, i) => i >= 7 && i < 13 ? x - 24 : x);
  const row = sidebarHandoff({ time, edge, marker: px });
  assert.equal(row.reversedPx, 24);
  assert.equal(row.peakStepPx, 29);
  assert.equal(row.maxDriftPx, 24);
  assert.ok(Math.abs(row.stepErrorPx - 7.83886609) < 1e-7);
});

test("stationary content and a failed handoff are not perfect fitted slides", () => {
  const flat = marker.map(() => 10);
  assert.equal(sidebarHandoff({ time, edge, marker: flat }).stepErrorPx, null);
  flat[6] += 40;
  const snap = sidebarHandoff({ time, edge, marker: flat });
  assert.equal(snap.stepErrorPx, null);
  assert.equal(snap.reversedPx, 40);
  assert.equal(snap.maxDriftPx, 40);
});

test("source timestamps collapse only identical samples", () => {
  const trace = { time, edge, marker };
  const repeated = Object.fromEntries(Object.entries(trace).map(([k, a]) => [k, a.flatMap((v) => [v, v])]));
  assert.deepEqual(sidebarHandoff(repeated), sidebarHandoff(trace));
  repeated.marker[7]++;
  assert.throws(() => sidebarHandoff(repeated));
  assert.throws(() => sidebarHandoff({ time: time.toReversed(), edge, marker }));
  assert.throws(() => sidebarHandoff({ time, edge, marker: [] }));
  assert.throws(() => sidebarHandoff({ time, edge: edge.map(() => 0), marker }));
});
