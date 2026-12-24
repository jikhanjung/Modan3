// The canvas of the landmark screen and its loupe: what lies where, and how it is drawn.

import { $, code, current, data, derive } from "./state.js";
import { DARK, LIGHT, casedCurve, casedWires, context, curve, disc, dot, gap, grid, halo, line, numbers, paint, wires } from "./draw.js";
import { filling, lay, photograph, thumbnail } from "./pictures.js";
import { Camera, behind, failed, multiply, paintMesh, ready, turn } from "./surface.js";

export const PAGE = $("#landmarks");
export const CANVAS = $("#plate");
const LOUPE = $("#loupe");
/** The closed outline comes after the open curves. */
export const OUTLINE = 2;

/** What the user works with: the tool, the chosen landmark, or with the curve tool a point of
 *  a curve; what the pointer holds, where it is over the canvas and over which landmark. */
export const hand = { tool: "landmark", landmark: 0, curve: 0, point: 0, held: null, pointer: null, over: null };
export const show = { numbers: true, wire: true, curves: true };
/** The photograph on the canvas: pixels of the screen per pixel, and its corner. */
export const flat = { zoom: 1, at: [0, 0], fitted: true };
export const solid = { rotation: turn(0, 0), zoom: 1, pan: [0, 0], four: false };
/** The front, two sides and a slanted view, turned together. */
const SIDES = [turn(0, 0), turn(-Math.PI / 2, 0), turn(0, -Math.PI / 2), turn(-0.6, -0.8)];
const BETWEEN = 2;

export const is3d = () => current().scan !== undefined;
const isOpen = (s, i) => !s.landmarks[i] && !s.absent[i];

/** The landmark that a click will place: the chosen one if it is missing, or the first
 *  missing one, or in a file from outside one more. None while an absent one is chosen. */
export function target() {
  const s = current();
  if (s.set === "file") return s.landmarks.length;
  if (s.absent[hand.landmark]) return null;
  if (isOpen(s, hand.landmark)) return hand.landmark;
  const first = s.landmarks.findIndex((_, i) => isOpen(s, i));
  return first < 0 ? null : first;
}

// Where things are on the canvas -----------------------------------------------------

function fit() {
  const [w, h] = [CANVAS.clientWidth, CANVAS.clientHeight];
  // Leaves room for the numbers around the specimen.
  flat.zoom = Math.min(2, filling(current().photo, w - 24, h - 24));
  flat.at = [w, h].map((size, k) => (size - data.picture[k] * flat.zoom) / 2);
}
export const onScreen = ([x, y]) => [flat.at[0] + x * flat.zoom, flat.at[1] + y * flat.zoom];
export const onPicture = (x, y) => [(x - flat.at[0]) / flat.zoom, (y - flat.at[1]) / flat.zoom];

/** A landmark of a scan where the mesh is drawn: centred, with the radius 1. */
export const normal = (s, p) => p.map((v, k) => (v - s.centre[k]) / s.radius);

/** The views of a scan: their places on the canvas and their cameras. */
export function frames() {
  const n = solid.four ? 2 : 1;
  const w = (CANVAS.clientWidth - BETWEEN * (n - 1)) / n;
  const h = (CANVAS.clientHeight - BETWEEN * (n - 1)) / n;
  // Leaves room for the numbers here too.
  const scale = Math.max(20, Math.min(w, h) / 2 - 28) * solid.zoom;
  return Array.from({ length: n * n }, (_, i) => ({
    x: (i % n) * (w + BETWEEN),
    y: Math.floor(i / n) * (h + BETWEEN),
    side: SIDES[i],
    camera: new Camera(multiply(SIDES[i], solid.rotation), scale, w, h, solid.pan),
  }));
}
export const frameAt = (x, y) =>
  frames().find((f) => x < f.x + f.camera.width + BETWEEN && y < f.y + f.camera.height + BETWEEN) ?? frames()[0];
/** Where a landmark of a scan is on the canvas in one of the views. */
export function inFrame(f, s, p) {
  const [x, y] = f.camera.project(normal(s, p));
  return [f.x + x, f.y + y];
}

/** Which landmarks of each view are hidden; kept while a very large mesh is turned. */
let hidden = [];
export const forget = () => (hidden = []);
/** For the self-test. */
export const isHidden = (view, i) => Boolean(hidden[view]?.[i]);

/** The landmark or curve point under the pointer. */
export function under(x, y) {
  const s = current();
  let best = null;
  let least = 11;
  const consider = (place, found) => {
    const d = place ? Math.hypot(place[0] - x, place[1] - y) : Infinity;
    if (d < least) [best, least] = [found, d];
  };
  if (is3d()) {
    frames().forEach((f, v) => {
      s.landmarks.forEach((p, i) => p && !isHidden(v, i) && consider(inFrame(f, s, p), { landmark: i }));
    });
  } else if (hand.tool === "curve") {
    s.traces.forEach((trace, c) => {
      if (c !== OUTLINE || c === hand.curve) trace.forEach((p, i) => consider(onScreen(p), { curve: c, point: i }));
    });
  } else {
    s.landmarks.forEach((p, i) => consider(p && onScreen(p), { landmark: i }));
  }
  return best;
}

// Drawing ----------------------------------------------------------------------------

let painted = () => {};
/** Calls back after each painting, with what there is to wait for. */
export const onPaint = (callback) => (painted = callback);

let waiting = 0;
export function draw() {
  waiting ||= requestAnimationFrame(() => {
    waiting = 0;
    if (!PAGE.hidden) paintAll();
  });
}

function paintAll() {
  const s = current();
  const g = context(CANVAS);
  if (is3d()) {
    // Without WebGL there are still the landmarks.
    if (!ready(s.scan) && !failed(s.scan)) return painted("모델을 읽는 중입니다");
    paintSolid(g, s);
  } else {
    if (flat.fitted) fit();
    derive(s);
    paintFlat(g, s);
  }
  if (!heavy(s) || hand.held.landmark !== undefined) paintLoupe();
  painted();
}

/** The photograph or, without one, the grid bent to the specimen. */
function paintGround(g, s, to, zoom) {
  if (s.photograph) {
    const picture = photograph(s.photo) ?? thumbnail(s.photo);
    if (picture) lay(g, picture, to, zoom);
  } else if (s.derived?.grid) {
    grid(g, s.derived.grid, to, 1);
  }
}

function paintFlat(g, s) {
  paintGround(g, s, onScreen, flat.zoom);
  marks(g, s, s.landmarks.map((p) => p && onScreen(p)), onScreen, []);
}

/** Whether a very large scan is in the hand: then only what is needed is painted. */
const heavy = (s) => Boolean(hand.held && s.triangles > 400000);

function paintSolid(g, s) {
  const all = frames();
  all.forEach((f, v) => {
    const at = s.landmarks.map((p) => p && f.camera.project(normal(s, p)));
    if (ready(s.scan)) {
      paintMesh(g, f.x, f.y, s.scan, f.camera);
      if (!heavy(s) || !hidden[v]) hidden[v] = behind(s.scan, f.camera, at);
    }
    g.save();
    g.beginPath();
    g.rect(f.x, f.y, f.camera.width, f.camera.height);
    g.clip();
    g.translate(f.x, f.y);
    marks(Object.assign(g, { w: f.camera.width, h: f.camera.height }), s, at.map((p) => p && p.slice(0, 2)), null, hidden[v] ?? []);
    g.restore();
  });
  if (solid.four) {
    g.fillStyle = paint.line;
    g.fillRect(all[1].x - BETWEEN, 0, BETWEEN, CANVAS.clientHeight);
    g.fillRect(0, all[2].y - BETWEEN, CANVAS.clientWidth, BETWEEN);
  }
}

/** Lines, curves, landmarks and numbers. `at` holds the places of the landmarks, and `to`
 *  takes the curves to the canvas. */
function marks(g, s, at, to, behindSurface) {
  const curveTool = hand.tool === "curve";
  // With the outline in hand only its two lines matter.
  const outline = curveTool && hand.curve === OUTLINE;
  if (outline) g.globalAlpha = 0.4;
  const missing = (to && s.derived?.expected.map((p, i) => (p && isOpen(s, i) ? to(p) : null))) || [];
  const lines = [];
  if (show.wire && s.set !== "file") {
    casedWires(g, at);
    lines.push(...wires().map(([a, b]) => [at[a], at[b]]).filter(([a, b]) => a && b));
  }
  if (to && show.curves) {
    s.traces.slice(0, OUTLINE).forEach((trace, c) => {
      const places = trace.map(to);
      casedCurve(g, places, curveTool && c === hand.curve ? 2.5 : 2);
      for (const p of s.derived?.semi[c] ?? []) disc(g, to(p), 3, paint["curve-on-mount"], LIGHT);
      lines.push(places);
    });
  }
  for (const p of missing) if (p) gap(g, p);
  // Only what is in hand is emphasized, and with the curve tool that is a point of a curve.
  const chosen = curveTool ? -1 : hand.landmark;
  if (at[chosen]) halo(g, at[chosen], 11);
  at.forEach((p, i) => {
    if (!p) return;
    if (!outline) g.globalAlpha = behindSurface[i] ? 0.4 : 1;
    dot(g, p);
  });
  if (!outline) g.globalAlpha = 1;

  const wanted = [];
  const number = (i, p, away) => wanted.push({ text: i === chosen && code(s, i) ? `${i + 1}  ${code(s, i)}` : String(i + 1), at: p, away });
  if (at[chosen]) number(chosen, at[chosen], 15);
  // Four small views have no room for all of them.
  const few = is3d() && solid.four;
  if (show.numbers || few) {
    missing.forEach((p, i) => p && number(i, p, 13));
    at.forEach((p, i) => p && i !== chosen && !behindSurface[i] && (!few || i === hand.over) && number(i, p, 9.5));
  }
  numbers(g, wanted, [...at, ...missing], lines);
  g.globalAlpha = 1;
  if (curveTool) paintCurveInHand(g, s, to);
}

function paintCurveInHand(g, s, to) {
  const trace = s.traces[hand.curve].map(to);
  let points = trace;
  if (hand.curve === OUTLINE) {
    curve(g, trace, DARK, 3, true);
    curve(g, trace, LIGHT, 1.25, true);
    const outline = s.derived?.outline ?? [];
    if (outline.length) casedCurve(g, outline.map(to), 2, true);
    const near = (p) => hand.pointer && Math.hypot(p[0] - hand.pointer[0], p[1] - hand.pointer[1]) < 60;
    if (flat.zoom < 2) points = trace.filter(near);
  }
  halo(g, trace[hand.point], 10);
  g.fillStyle = LIGHT;
  g.strokeStyle = DARK;
  g.lineWidth = 1;
  for (const [x, y] of [...points, trace[hand.point]]) {
    g.fillRect(x - 3, y - 3, 6, 6);
    g.strokeRect(x - 3, y - 3, 6, 6);
  }
}

/** What the loupe shows: the place that a click or the pointer is about to change, or else
 *  what is in hand. As a place on the canvas. */
function focus() {
  const s = current();
  const { tool, held, pointer } = hand;
  if (pointer && !held && (tool === "curve" || (tool === "landmark" && target() !== null))) return pointer;
  if (pointer && held?.landmark !== undefined && is3d()) return pointer.map((v, k) => v + held.offset[k]);
  const p = tool === "curve" ? s.traces[hand.curve][hand.point] : s.landmarks[hand.landmark] ?? s.derived?.expected[hand.landmark];
  if (!p) return null;
  return is3d() ? inFrame(frames()[0], s, p) : onScreen(p);
}

function paintLoupe() {
  const s = current();
  const g = context(LOUPE);
  const at = focus();
  if (!at) return;
  const middle = [g.w / 2, g.h / 2];
  const colour = paint[hand.tool === "curve" ? "curve-on-mount" : "landmark-on-mount"];
  let places;
  if (is3d()) {
    if (!ready(s.scan)) return;
    const times = 4;
    const f = frameAt(...at);
    const { rotation, scale, width, height, pan } = f.camera;
    const from = [at[0] - f.x - width / 2 - pan[0], at[1] - f.y - height / 2 - pan[1]];
    const near = new Camera(rotation, scale * times, g.w, g.h, from.map((v) => -v * times));
    paintMesh(g, 0, 0, s.scan, near);
    places = s.landmarks.map((p) => p && near.project(normal(s, p)));
  } else {
    const from = onPicture(...at);
    const times = Math.max(4, Math.round(2.5 * flat.zoom));
    const to = (p) => p.map((v, k) => middle[k] + (v - from[k]) * times);
    paintGround(g, s, to, times);
    if (!s.photograph) {
      casedWires(g, s.landmarks.map((p) => p && to(p)));
      s.derived?.semi.forEach((c) => casedCurve(g, c.map(to)));
    }
    places = hand.tool === "curve" ? s.traces[hand.curve].map(to) : s.landmarks.map((p) => p && to(p));
  }
  // Everything is open, so that the pixel below stays in sight.
  for (const p of places) {
    if (!p || Math.hypot(p[0] - middle[0], p[1] - middle[1]) < 1.5) continue;
    disc(g, p, 7, null, LIGHT, 4);
    disc(g, p, 7, null, colour, 2);
  }
  const [x, y] = middle.map((v) => Math.round(v) + 0.5);
  for (const [ink, width] of [[DARK, 4], [LIGHT, 1.5]]) {
    for (const [u, v] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) line(g, [[x + 11 * u, y + 11 * v], [x + 40 * u, y + 40 * v]], ink, width);
  }
  halo(g, [x, y], 10);
}

/** How long the scale bar is on the screen, and what it says: the longest round length that
 *  is not longer than 120 pixels, or in a small window than what the words leave. */
export function scaleBar() {
  const s = current();
  const unit = is3d() ? frames()[0].camera.scale / s.radius : flat.zoom;
  const most = is3d() && CANVAS.clientWidth < 620 ? 70 : 120;
  const power = 10 ** Math.floor(Math.log10(most / unit));
  const length = [5, 2, 1].map((m) => m * power).find((v) => v * unit <= most) ?? power;
  // As written: 0.05 and not 0.05000000000000001.
  const text = String(Number(length.toPrecision(1)));
  return { width: length * unit, text: is3d() ? text : `${text} px` };
}
