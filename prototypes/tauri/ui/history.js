// Taking changes back, and doing them again.

import { known, setCounts } from "./state.js";

let past = [];
let undone = [];
/** Points are never changed in place, so the lists of them are enough. */
const copy = (s) => ({
  landmarks: [...s.landmarks],
  absent: [...s.absent],
  traces: s.traces.map((t) => [...t]),
  harmonics: [...s.harmonics],
  counts: [...s.set.counts],
});

/** Call before a change. Steps of one kind that follow each other within a time become one. */
export function remember(s, kind = null, within = 1000) {
  // A set that has been replaced is still shown until the new one is there. Nothing leads back.
  if (!known(s.set)) return;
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
  setCounts(last.s.set, counts);
  return last.s;
}
/** The set that `back` would change. */
export function next(again) {
  const steps = again ? undone : past;
  return steps[steps.length - 1]?.s.set;
}
export const canUndo = () => past.length > 0;
export const canRedo = () => undone.length > 0;

/** Forgets the specimens of sets that are not there any more. */
export function prune() {
  [past, undone] = [past, undone].map((steps) => steps.filter(({ s }) => known(s.set)));
}
