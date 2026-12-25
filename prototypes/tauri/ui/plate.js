// The canvas of the landmark screen and its loupe: what lies where, and how it is drawn.

import { $, code, current, derive, placed } from "./state.js";
import { DARK, LIGHT, around, casedCurve, casedWires, context, curve, disc, dot, dots, gap, halo, line, numbers, paint, wires } from "./draw.js";
import { detail, lay, photograph, thumbnail } from "./pictures.js";
import { Camera, ball, behind, multiply, normal, paintMesh, ready, turn, usable } from "./surface.js";

export const PAGE = $("#landmarks");
export const CANVAS = $("#plate");
const LOUPE = $("#loupe");

/** What the user works with: the tool, the chosen landmark, or with the curve tool a point of
 *  a curve; what the pointer holds, where it is over the canvas and over which landmark. */
export const hand = { tool: "landmark", landmark: 0, curve: 0, point: 0, held: null, pointer: null, over: null };
export const show = { numbers: true, wire: true, curves: true };
/** The picture on the canvas: pixels of the screen per unit, its corner, the zoom at which the
 *  specimen fits, and whether it is to be fitted into the canvas, of which size it was then. */
export const flat = { zoom: 1, at: [0, 0], whole: 1, fitted: true, size: "" };
export const solid = { rotation: turn(0, 0), zoom: 1, pan: [0, 0], four: false, perspective: false };
/** The front, two sides and a slanted view, turned together. */
const SIDES = [turn(0, 0), turn(-Math.PI / 2, 0), turn(0, -Math.PI / 2), turn(-0.6, -0.8)];
const BETWEEN = 2;

export const is3d = () => current().set.solid;
/** Without a model there is no surface to put a landmark on. */
export const canPlace = (s) => !s.set.solid || s.model;
export const isClosed = (s, c) => s.set.curves[c].closed;
const isOpen = (s, i) => !s.landmarks[i] && !s.absent[i];

/** The landmark that a click will place: the chosen one if it is missing, or the first
 *  missing one, or in a set without a list of them one more. None while an absent one is
 *  chosen. */
export function target() {
  const s = current();
  if (!canPlace(s)) return null;
  if (s.set.free) return s.landmarks.length;
  if (s.absent[hand.landmark]) return null;
  if (isOpen(s, hand.landmark)) return hand.landmark;
  const first = s.landmarks.findIndex((_, i) => isOpen(s, i));
  return first < 0 ? null : first;
}

// Where things are on the canvas -----------------------------------------------------

/** Shows the chosen specimen as a whole from the next painting on. */
export function fitAgain() {
  flat.fitted = true;
  flat.size = "";
}
/** Shows the specimen, or everything while many of its landmarks are still to be found. Only
 *  once for a canvas of one size: a change must not move the picture below the pointer. */
function fit() {
  const s = current();
  const [w, h] = [CANVAS.clientWidth, CANVAS.clientHeight];
  if (flat.size === `${w} ${h}`) return;
  flat.size = `${w} ${h}`;
  const found = 4 * placed(s) >= 3 * s.landmarks.length && s.frame;
  // With those that lie beside their picture.
  const [low, high] = found ? around([...s.frame, ...s.landmarks, ...s.traces.flat()], 0) : s.extent;
  // A picture is not blurred by more than twice, unless it is a very small one.
  const most = s.picture ? Math.max(2, 600 / Math.max(...s.picture)) : Infinity;
  // Leaves room for the numbers around the specimen.
  flat.zoom = flat.whole = Math.min(most, (w - 40) / (1.04 * (high[0] - low[0])), (h - 40) / (1.04 * (high[1] - low[1])));
  flat.at = [w, h].map((size, k) => size / 2 - ((low[k] + high[k]) / 2) * flat.zoom);
}
/** Of a picture in its own pixels, otherwise of how it fits. */
export const percent = () => 100 * (is3d() ? solid.zoom : current().picture ? flat.zoom : flat.zoom / flat.whole);
export const onScreen = ([x, y]) => [flat.at[0] + x * flat.zoom, flat.at[1] + y * flat.zoom];
export const onPicture = (x, y) => [(x - flat.at[0]) / flat.zoom, (y - flat.at[1]) / flat.zoom];

/** The views of a specimen in space: their places on the canvas and their cameras. */
export function frames() {
  const s = current();
  const n = solid.four ? 2 : 1;
  const w = (CANVAS.clientWidth - BETWEEN * (n - 1)) / n;
  const h = (CANVAS.clientHeight - BETWEEN * (n - 1)) / n;
  // Leaves room for the numbers here too.
  const scale = Math.max(20, Math.min(w, h) / 2 - 28) * solid.zoom;
  const rotation = s.view ? multiply(solid.rotation, s.view) : solid.rotation;
  const eye = solid.perspective ? ball(s).eye : Infinity;
  return Array.from({ length: n * n }, (_, i) => ({
    x: (i % n) * (w + BETWEEN),
    y: Math.floor(i / n) * (h + BETWEEN),
    side: SIDES[i],
    camera: new Camera(multiply(SIDES[i], rotation), scale, w, h, solid.pan, eye),
  }));
}
export const frameAt = (x, y) =>
  frames().find((f) => x < f.x + f.camera.width + BETWEEN && y < f.y + f.camera.height + BETWEEN) ?? frames()[0];
/** Where a landmark in space is on the canvas in one of the views. */
export function inFrame(f, s, p) {
  const [x, y] = f.camera.project(normal(s, p));
  return [f.x + x, f.y + y];
}
/** Moves a landmark in the plane of a view to a place on the canvas. */
export function inPlane(f, s, p, [x, y]) {
  const { centre, radius } = ball(s);
  const depth = f.camera.project(normal(s, p))[2];
  return f.camera.place(x - f.x, y - f.y, depth).map((v, k) => centre[k] + radius * v);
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
      if (!isClosed(s, c) || c === hand.curve) trace.forEach((p, i) => consider(onScreen(p), { curve: c, point: i }));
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
    if (!PAGE.hidden && current()) paintAll();
  });
}

function paintAll() {
  const s = current();
  const g = context(CANVAS);
  derive(s);
  if (is3d()) {
    // Without WebGL there are still the landmarks.
    if (s.model && usable() && !ready(s)) return painted("모델을 읽는 중입니다");
    // Which side is the front is not known yet.
    if (!s.model && !s.derived) return painted();
    paintSolid(g, s);
  } else {
    if (flat.fitted) fit();
    paintFlat(g, s);
  }
  if (!heavy(s) || hand.held.landmark !== undefined) paintLoupe();
  painted();
}

function say(g, text) {
  g.font = "400 13px Plex";
  g.textAlign = "center";
  g.fillStyle = LIGHT;
  g.fillText(text, g.w / 2, g.h / 2);
}

function paintPhotograph(g, s, to) {
  if (!s.picture) return;
  const picture = photograph(s) ?? thumbnail(s);
  if (picture) lay(g, picture, to);
  else say(g, "불러오는 중");
}

function paintFlat(g, s) {
  paintPhotograph(g, s, onScreen);
  const sharp = s.picture && detail(s, [onPicture(0, 0), onPicture(g.w, g.h)], flat.zoom);
  if (sharp) lay(g, sharp, onScreen);
  marks(g, s, s.landmarks.map((p) => p && onScreen(p)), onScreen, []);
}

/** Whether a very large model is in the hand: then only what is needed is painted. */
const heavy = (s) => Boolean(hand.held && s.model && s.triangles > 400000);

function paintSolid(g, s) {
  const all = frames();
  const surface = ready(s);
  all.forEach((f, v) => {
    const at = s.landmarks.map((p) => p && f.camera.project(normal(s, p)));
    if (surface) {
      paintMesh(g, f.x, f.y, s, f.camera);
      if (!heavy(s) || !hidden[v]) hidden[v] = behind(s, f.camera, at);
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
  // With an outline in hand only its two lines matter.
  const outline = curveTool && isClosed(s, hand.curve);
  if (outline) g.globalAlpha = 0.4;
  const missing = (to && s.derived?.expected.map((p, i) => (p && isOpen(s, i) ? to(p) : null))) || [];
  const lines = [];
  if (show.wire && s.set.edges) {
    casedWires(g, s.set, at);
    lines.push(...wires(s.set).map(([a, b]) => [at[a], at[b]]).filter(([a, b]) => a && b));
  }
  if (to && show.curves) {
    s.traces.forEach((trace, c) => {
      if (isClosed(s, c) || !trace.length) return;
      const places = trace.map(to);
      casedCurve(g, places, curveTool && c === hand.curve ? 2.5 : 2);
      for (const p of s.derived?.curves[c] ?? []) disc(g, to(p), 3, paint["curve-on-mount"], LIGHT);
      lines.push(places);
    });
  }
  for (const p of missing) if (p) gap(g, p);
  // Only what is in hand is emphasized, and with the curve tool that is a point of a curve.
  const chosen = curveTool ? -1 : hand.landmark;
  if (at[chosen]) halo(g, at[chosen], 11);
  if (behindSurface.some(Boolean)) {
    g.globalAlpha = 0.4;
    at.forEach((p, i) => p && behindSurface[i] && dot(g, p));
    g.globalAlpha = 1;
  }
  dots(g, at.map((p, i) => (behindSurface[i] ? null : p)), 4.5);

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
  if (isClosed(s, hand.curve)) {
    curve(g, trace, DARK, 3, true);
    curve(g, trace, LIGHT, 1.25, true);
    casedCurve(g, (s.derived?.curves[hand.curve] ?? []).map(to), 2, true);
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
  if (!at) return say(g, "고른 랜드마크가 여기에 크게 보입니다");
  const middle = [g.w / 2, g.h / 2];
  const colour = paint[hand.tool === "curve" ? "curve-on-mount" : "landmark-on-mount"];
  let places;
  if (is3d()) {
    const times = 4;
    const f = frameAt(...at);
    const { rotation, scale, width, height, pan, eye } = f.camera;
    const from = [at[0] - f.x - width / 2 - pan[0], at[1] - f.y - height / 2 - pan[1]];
    const near = new Camera(rotation, scale * times, g.w, g.h, from.map((v) => -v * times), eye);
    places = s.landmarks.map((p) => p && near.project(normal(s, p)));
    if (ready(s)) paintMesh(g, 0, 0, s, near);
    else casedWires(g, s.set, places);
  } else {
    const from = onPicture(...at);
    // At least four pixels of the screen for one of the picture, unless that is a very large one.
    const times = s.picture ? Math.max(Math.min(4, 8 * flat.zoom), Math.round(2.5 * flat.zoom)) : 4 * flat.zoom;
    const to = (p) => p.map((v, k) => middle[k] + (v - from[k]) * times);
    paintPhotograph(g, s, to);
    places = s.landmarks.map((p) => p && to(p));
    if (!s.picture) {
      casedWires(g, s.set, places);
      s.derived?.curves.forEach((c, i) => isClosed(s, i) || casedCurve(g, c.map(to)));
    }
    if (hand.tool === "curve") places = s.traces[hand.curve].map(to);
  }
  // Everything is open, so that the pixel below stays in sight.
  for (const p of places) {
    if (!p || Math.hypot(p[0] - middle[0], p[1] - middle[1]) < 1.5) continue;
    if (Math.abs(p[0] - middle[0]) > g.w || Math.abs(p[1] - middle[1]) > g.h) continue;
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
 *  is not longer than `most` pixels. */
export function scaleBar(most) {
  const s = current();
  const unit = (is3d() ? frames()[0].camera.scale / ball(s).radius : flat.zoom) / s.scale;
  const nameless = s.set.unit === "단위 없음";
  const power = 10 ** Math.floor(Math.log10(most / unit));
  const length = [5, 2, 1].map((m) => m * power).find((v) => v * unit <= most) ?? power;
  // As written: 0.05 and not 0.05000000000000001.
  const text = String(Number(length.toPrecision(1)));
  return { width: length * unit, text: nameless ? `${text} (단위 없음)` : `${text} ${s.set.unit}` };
}
