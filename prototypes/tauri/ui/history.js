// Taking changes back, and doing them again.

import { data, setCounts } from "./state.js";

const past = [];
const undone = [];
const copy = (s) => ({
  landmarks: s.landmarks.map((p) => p && [...p]),
  absent: [...s.absent],
  traces: s.traces.map((t) => t.map((p) => [...p])),
  harmonics: s.harmonics,
  counts: [...data.counts],
});

/** Call before a change. Steps of one kind that follow each other within a time become one. */
export function remember(s, kind = null, within = 1000) {
  undone.length = 0;
  const last = past[past.length - 1];
  const now = performance.now();
  if (kind && last?.kind === kind && last.s === s && now - last.time < within) {
    last.time = now;
    return;
  }
  past.push({ s, kind, time: now, was: copy(s) });
  if (past.length > 200) past.shift();
}

/** Takes the last change back, or does the last one that was taken back again. Returns its
 *  specimen, or nothing if there is none. */
export function back(again) {
  const [from, to] = again ? [undone, past] : [past, undone];
  const last = from.pop();
  if (!last) return null;
  to.push({ s: last.s, was: copy(last.s) });
  const { counts, ...own } = last.was;
  Object.assign(last.s, own);
  setCounts(counts);
  return last.s;
}
export const canUndo = () => past.length > 0;
export const canRedo = () => undone.length > 0;
