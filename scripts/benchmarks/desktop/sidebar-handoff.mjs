import { readFileSync } from "node:fs";
import { sidebarCadence } from "./sidebar-cadence.mjs";
import { medianOrNull } from "./median.mjs";

export function sidebarHandoff({ time, edge, marker }) {
  if (![time, edge, marker].every(Array.isArray) || !time.length ||
      time.length !== edge.length || time.length !== marker.length) {
    throw new Error("Expected time, edge and marker arrays for one complete toggle");
  }
  const t = [], x = [], page = [];
  for (let i = 0; i < time.length; i++) {
    if (![time[i], edge[i], marker[i]].every(Number.isFinite) || time[i] < t.at(-1)) {
      throw new Error("Expected ordered timestamps and finite positions");
    }
    if (time[i] === t.at(-1)) {
      if (edge[i] !== x.at(-1) || marker[i] !== page.at(-1)) {
        throw new Error("Conflicting positions for one source frame");
      }
      continue;
    }
    t.push(time[i]);
    x.push(edge[i]);
    page.push(marker[i]);
  }
  const travel = x.at(-1) - x[0];
  if (!travel) throw new Error("Expected a moving sidebar edge");
  const shift = page.at(-1) - page[0];
  const drift = page.map((v, i) => Math.abs(v - page[0] - (x[i] - x[0]) * shift / travel));
  const steps = page.slice(1).map((v, i) => Math.abs(v - page[i]));
  const first = page.findIndex((v) => Math.abs(v - page[0]) > 1) - 1;
  const last = page.findLastIndex((v) => Math.abs(v - page.at(-1)) > 1) + 1;
  const intervals = first < 0 ? 0 : last - first;
  const fit = intervals >= 6 && page[first] !== page[last]
    ? sidebarCadence({ time: t.slice(first, last + 1), px: page.slice(first, last + 1) })
    : null;
  return {
    intervals,
    stepErrorPx: fit?.stepErrorPx ?? null,
    peakStepPx: Math.max(...steps),
    reversedPx: (steps.reduce((sum, v) => sum + v, 0) - Math.abs(shift)) / 2,
    maxDriftPx: Math.max(...drift),
  };
}

if (import.meta.main) {
  const traces = JSON.parse(readFileSync(process.argv[2] ?? 0, "utf8"));
  if (!traces.length) throw new Error("No toggles to measure");
  const groups = Object.groupBy(traces, (trace) => trace.group ?? "all");
  console.table(Object.entries(groups).map(([group, traces]) => {
    const rows = traces.map(sidebarHandoff);
    const replay = traces.map(({ edge, marker }) =>
      sidebarHandoff({ time: edge.map((_, i) => i), edge, marker }));
    const median = (key) => medianOrNull(rows.map((r) => r[key]));
    return {
      group,
      toggles: rows.length,
      fitted: rows.filter((r) => r.stepErrorPx !== null).length,
      medianStepErrorPx: median("stepErrorPx"),
      medianPlaybackStepErrorPx: medianOrNull(replay.map((r) => r.stepErrorPx)),
      medianPeakStepPx: median("peakStepPx"),
      medianReversedPx: median("reversedPx"),
      medianMaxDriftPx: median("maxDriftPx"),
    };
  }));
}
