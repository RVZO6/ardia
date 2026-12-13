import { readFileSync } from "node:fs";
import { median } from "./median.mjs";

const differences = (a) => a.slice(1).map((v, i) => v - a[i]);
const dot = (a, b) => a.reduce((sum, v, i) => sum + v * b[i], 0);
const rms = (a) => Math.sqrt(dot(a, a) / a.length);

function cubicResiduals(time, px) {
  const span = time.at(-1) - time[0];
  const t = time.map((v) => 2 * (v - time[0]) / span - 1);
  const basis = [];
  let residuals = px;
  for (let power = 0; power <= 3; power++) {
    let axis = t.map((v) => v ** power);
    for (const unit of basis) {
      const projection = dot(axis, unit);
      axis = axis.map((v, i) => v - projection * unit[i]);
    }
    const length = Math.sqrt(dot(axis, axis));
    if (!(length > 1e-10)) throw new Error("Cannot fit the sample times");
    const unit = axis.map((v) => v / length);
    basis.push(unit);
    const projection = dot(residuals, unit);
    residuals = residuals.map((v, i) => v - projection * unit[i]);
  }
  return residuals;
}

export function sidebarCadence({ time, px }) {
  if (!Array.isArray(time) || !Array.isArray(px) || time.length !== px.length) {
    throw new Error("Expected paired time and px arrays for one slide");
  }
  const t = [], x = [];
  for (let i = 0; i < time.length; i++) {
    if (!Number.isFinite(time[i]) || !Number.isFinite(px[i]) || time[i] < t.at(-1)) {
      throw new Error("Expected finite positions and ordered timestamps");
    }
    if (time[i] === t.at(-1)) continue;
    t.push(time[i]);
    x.push(px[i]);
  }
  if (t.length < 7 || x[0] === x.at(-1)) throw new Error("Need a moving edge and at least seven distinct frames");
  const residuals = cubicResiduals(t, x);
  const steps = differences(x);
  return {
    intervals: steps.length,
    holds: steps.filter((dx) => dx === 0).length,
    longestGapMs: Math.max(...differences(t)),
    positionErrorPx: rms(residuals),
    stepErrorPx: rms(differences(residuals)),
  };
}

export function summarizeCadence(traces) {
  if (!traces.length) throw new Error("No toggles to measure");
  const rows = traces.map(sidebarCadence);
  const playback = traces.map(({ px }) => sidebarCadence({ time: px.map((_, i) => i), px }));
  const playbackIntervals = playback.reduce((total, row) => total + row.intervals, 0);
  const sum = (key) => rows.reduce((total, row) => total + row[key], 0);
  return {
    toggles: rows.length,
    intervals: sum("intervals"),
    playbackIntervals,
    repeatedSamples: playbackIntervals - sum("intervals"),
    playbackHolds: playback.reduce((total, row) => total + row.holds, 0),
    medianPlaybackStepErrorPx: median(playback.map((r) => r.stepErrorPx)),
    holds: sum("holds"),
    medianPositionErrorPx: median(rows.map((r) => r.positionErrorPx)),
    medianStepErrorPx: median(rows.map((r) => r.stepErrorPx)),
    longestGapMs: Math.max(...rows.map((r) => r.longestGapMs)),
  };
}

if (import.meta.main) {
  const traces = JSON.parse(readFileSync(process.argv[2] ?? 0, "utf8"));
  const groups = Object.groupBy(traces, (trace) => trace.group ?? "all");
  if (!traces.length) throw new Error("No toggles to measure");
  console.table(Object.entries(groups).map(([group, rows]) => ({ group, ...summarizeCadence(rows) })));
}
