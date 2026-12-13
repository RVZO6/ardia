import assert from "node:assert/strict";
import test from "node:test";
import { sidebarCadence, summarizeCadence } from "./sidebar-cadence.mjs";

const time = [0, 7, 14, 28, 35, 42, 49, 63, 70, 84, 91, 98];
const smooth = { time, px: time.map((t) => 180 * (1 - (1 - t / 100) ** 3)) };

test("uneven capture times and intentional easing are not jitter", () => {
  const row = sidebarCadence(smooth);
  assert.equal(row.longestGapMs, 14);
  assert.equal(row.holds, 0);
  assert.ok(row.positionErrorPx < 1e-9);
  assert.ok(row.stepErrorPx < 1e-9);
});

test("equal peak steps and travel can hide repeated stops and catch-ups", () => {
  const time = [0, 8, 16, 24, 32, 40, 48, 56, 64];
  const steady = sidebarCadence({ time, px: [0, 18, 34, 48, 60, 70, 78, 84, 88] });
  const rough = sidebarCadence({ time, px: [0, 18, 18, 36, 36, 54, 70, 70, 88] });
  assert.ok(steady.stepErrorPx < 1e-9);
  assert.ok(rough.stepErrorPx > 8);
  assert.equal(rough.holds, 3);
});

test("recorder duplicates do not count as stationary source frames", () => {
  const copy = { time: [0, ...time], px: [0, ...smooth.px] };
  assert.deepEqual(sidebarCadence(copy), sidebarCadence(smooth));
  const reversed = { time, px: smooth.px.map((v) => 200 - v) };
  const summary = summarizeCadence([copy, reversed]);
  assert.equal(summary.intervals, 22);
  assert.equal(summary.holds, 0);
  assert.ok(summary.medianStepErrorPx < 1e-9);
});

test("invalid or undersampled slides cannot report perfect motion", () => {
  assert.throws(() => sidebarCadence({ time, px: [] }));
  assert.throws(() => sidebarCadence({ time, px: time.map(() => 1) }));
  assert.throws(() => sidebarCadence({ time: time.toReversed(), px: smooth.px }));
  assert.throws(() => sidebarCadence({ time: time.slice(0, 5), px: smooth.px.slice(0, 5) }));
  assert.throws(() => summarizeCadence([]));
});

test("a smooth source can still look uneven in a constant-rate replay", () => {
  const sequence = [0, 1, 1, 3, 4, 4, 6, 7, 8, 9, 10, 10, 12];
  const trace = { time: sequence.map((i) => i * 8), px: sequence.map((i) => i * 10) };
  const summary = summarizeCadence([trace]);
  assert.equal(summary.holds, 0);
  assert.equal(summary.intervals, 9);
  assert.equal(summary.repeatedSamples, 3);
  assert.equal(summary.playbackIntervals, 12);
  assert.equal(summary.playbackHolds, 3);
  assert.ok(summary.medianStepErrorPx < 1e-9);
  assert.ok(summary.medianPlaybackStepErrorPx > 5);
});

test("playback holds include both source holds and repeated samples", () => {
  const trace = { time: [0, 1, 1, 2, 3, 4, 5, 6], px: [0, 1, 1, 1, 3, 4, 5, 6] };
  const summary = summarizeCadence([trace, trace]);
  assert.equal(summary.holds, 2);
  assert.equal(summary.repeatedSamples, 2);
  assert.equal(summary.playbackHolds, 4);
});
