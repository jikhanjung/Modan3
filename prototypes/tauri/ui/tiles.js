// The small pictures of specimens in the sheet, the table and the strip. Only those in sight
// are painted, a few in each frame, and those far away give their memory back.

import { derive } from "./state.js";
import { around, context, drawing, fitted, onto } from "./draw.js";
import { drop, lay, newWave, thumbnail, wantDrawing } from "./pictures.js";
import { usable } from "./surface.js";

const near = new Set();
const dirty = new Set();
const observers = new Map();

/** Keeps a canvas in a list painted with a specimen. */
export function watch(list, canvas, s) {
  if (!observers.has(list)) observers.set(list, new IntersectionObserver((seen) => sight(list, seen), { root: list, rootMargin: "240px 0px" }));
  canvas.specimen = s;
  observers.get(list).observe(canvas);
}
export function unwatch(list, canvas) {
  observers.get(list)?.unobserve(canvas);
  release(canvas);
}

function sight(list, seen) {
  newWave();
  // Read before anything changes, or each would be laid out anew.
  const shown = list.clientWidth > 0;
  for (const { target, isIntersecting } of seen) {
    if (isIntersecting) {
      near.add(target);
      dirty.add(target);
    } else if (near.has(target) && (shown || !target.isConnected)) {
      // Not those of a screen that is only hidden.
      release(target);
    }
  }
  soon();
}
function release(canvas) {
  near.delete(canvas);
  dirty.delete(canvas);
  canvas.width = 0;
  drop(canvas.specimen);
}

/** Paints a specimen again wherever it is, or all of them. */
export function repaint(s) {
  for (const canvas of near) if (!s || canvas.specimen === s) dirty.add(canvas);
  soon();
}

let waiting = 0;
function soon() {
  waiting ||= requestAnimationFrame(() => {
    waiting = 0;
    const end = performance.now() + 6;
    const sizes = [...dirty].map((canvas) => [canvas, canvas.clientWidth, canvas.clientHeight]);
    for (const [canvas, width, height] of sizes) {
      dirty.delete(canvas);
      if (width) paint(context(canvas, width, height), canvas.specimen);
      if (performance.now() > end) break;
    }
    if (dirty.size) soon();
  });
}

function paint(g, s) {
  if (!s.picture && !(s.model && usable())) return sketch(g, s, 2, (run) => wantDrawing(s, run));
  const kept = thumbnail(s);
  if (!kept) return;
  if (kept.part) lay(g, kept, onto(g, fitted(g, s.frame, s.extent)));
  else if (kept.canvas) g.drawImage(kept.canvas, 0, 0, g.w, g.h);
}

/** A landmark in space without a model, seen like the mean. */
const seen = (s, p) => {
  const m = s.view ?? [1, 0, 0, 0, 1, 0, 0, 0, 1];
  return [m[0] * p[0] + m[3] * p[1] + m[6] * p[2], -m[1] * p[0] - m[4] * p[1] - m[7] * p[2]];
};

/** A specimen without a picture or model, as large as fits. `soon` is given what still has
 *  to be asked for. Returns where a place on the specimen is on the canvas. */
export function sketch(g, s, r, soon = (run) => run()) {
  if (s.asked !== s.version) soon(() => derive(s));
  // It would be drawn twice, and in space from another side.
  if (!s.derived && (s.asking || s.asked < 0)) return;
  const flat = s.set.solid ? s.landmarks.map((p) => p && seen(s, p)) : s.landmarks;
  const part = around([...flat, ...s.traces.flat()], 0.06);
  if (!part) return;
  const to = onto(g, fitted(g, part));
  drawing(g, s, flat.map((p) => p && to(p)), to, r);
}
