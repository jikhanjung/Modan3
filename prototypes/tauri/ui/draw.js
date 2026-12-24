// Drawing on canvases: colours, group marks, shapes, landmarks and grids.

import { icon } from "./state.js";

/** The roles of the design as they are in the current theme. */
export const paint = {};
export function readColours() {
  const style = getComputedStyle(document.documentElement);
  const value = (name) => style.getPropertyValue(`--${name}`).trim();
  for (const role of ["sheet", "line", "edge", "text", "quiet", "hand", "on-hand", "curve", "landmark-on-mount", "curve-on-mount"]) {
    paint[role] = value(role);
  }
  paint.groups = [0, 1, 2, 3, 4, 5].map((k) => value(`g${k}`));
}
// On `mount` lines look the same in both themes, as the specimen does.
export const DARK = "#1f1f1f";
export const LIGHT = "#ffffff";
const CASE = "rgba(255, 255, 255, 0.8)";
/** A wireframe has many lines close together, which must not become white. */
const FAINT_CASE = "rgba(255, 255, 255, 0.6)";

/** The canvas at its size on screen, cleared, with a context in CSS pixels. */
export function context(canvas, width = canvas.clientWidth, height = canvas.clientHeight) {
  const [w, h] = [width, height].map((v) => Math.max(1, Math.round(v * devicePixelRatio)));
  if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
  const g = canvas.getContext("2d");
  g.setTransform(1, 0, 0, 1, 0, 0);
  g.clearRect(0, 0, w, h);
  g.setTransform(w / Math.max(1, width), 0, 0, h / Math.max(1, height), 0, 0);
  g.lineJoin = g.lineCap = "round";
  g.imageSmoothingQuality = "high";
  return Object.assign(g, { w: width, h: height });
}

// Group marks: always the form together with the colour.
const T = 1.22;
const MARKS = [
  null,
  [[0, -T], [1.1 * T, 0.78 * T], [-1.1 * T, 0.78 * T]],
  [[-0.92, -0.92], [0.92, -0.92], [0.92, 0.92], [-0.92, 0.92]],
  [[0, -1.3], [1.15, 0], [0, 1.3], [-1.15, 0]],
  [[0, T], [1.1 * T, -0.78 * T], [-1.1 * T, -0.78 * T]],
  [[-0.4, -1.1], [0.4, -1.1], [0.4, -0.4], [1.1, -0.4], [1.1, 0.4], [0.4, 0.4], [0.4, 1.1], [-0.4, 1.1], [-0.4, 0.4], [-1.1, 0.4], [-1.1, -0.4], [-0.4, -0.4]],
];
/** Without a number it is the sign of all groups that have none of their own. */
export function mark(g, group, x, y, r) {
  g.beginPath();
  if (MARKS[group]) {
    MARKS[group].forEach(([u, v]) => g.lineTo(x + r * u, y + r * v));
    g.closePath();
  } else {
    g.arc(x, y, group === null ? 0.8 * r : r, 0, 7);
  }
  g.fillStyle = signColour(group);
  g.fill();
}
export const signColour = (group) => paint.groups[group] ?? paint.edge;
/** The same mark for the page. */
export function markIcon(group) {
  const corners = MARKS[group]?.map(([u, v]) => `${(6 + 4.4 * u).toFixed(2)} ${(6 + 4.4 * v).toFixed(2)}`);
  const round = group === null ? "M6 2.5a3.5 3.5 0 1 1 0 7a3.5 3.5 0 1 1 0-7" : "M6 1.6a4.4 4.4 0 1 1 0 8.8a4.4 4.4 0 1 1 0-8.8";
  const svg = icon(corners ? `M${corners.join("L")}Z` : round, 12, "mark");
  svg.style.fill = `var(${group === null ? "--edge" : `--g${group}`})`;
  return svg;
}

export function line(g, points, colour, width) {
  g.beginPath();
  points.forEach(([x, y]) => g.lineTo(x, y));
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}

/** Many lines from one point to another at once. */
export function lines(g, pairs, colour, width) {
  g.beginPath();
  for (const [a, b] of pairs) {
    g.moveTo(...a);
    g.lineTo(...b);
  }
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}

export function disc(g, [x, y], r, fill, rim, width = 1.5) {
  g.beginPath();
  g.arc(x, y, r, 0, 7);
  if (fill) {
    g.fillStyle = fill;
    g.fill();
  }
  if (rim) {
    g.strokeStyle = rim;
    g.lineWidth = width;
    g.stroke();
  }
}

/** The lines between landmarks, as pairs of landmarks. */
export const wires = (set) => set.strokes.slice(0, set.edges);
/** The curves of a full configuration, as places on the canvas. */
export const curvesOf = (set, at) => set.strokes.slice(set.edges).map((stroke) => stroke.map((i) => at[i]));

/** Lines between landmarks; `at` holds a place on the canvas or null for each. */
function wireframe(g, set, at, colour, width) {
  const pairs = wires(set).map(([a, b]) => [at[a], at[b]]);
  lines(g, pairs.filter(([a, b]) => a && b), colour, width);
}

/** A smooth path through points (Catmull-Rom). */
function smooth(g, p, closed) {
  const n = p.length;
  if (!n) return;
  const at = (i) => (closed ? p[(i + n) % n] : p[Math.max(0, Math.min(n - 1, i))]);
  g.moveTo(...p[0]);
  for (let i = 1; i < (closed ? n + 1 : n); i++) {
    const [a, b, c, d] = [at(i - 2), at(i - 1), at(i), at(i + 1)];
    const [u, v] = [0, 1].map((k) => [b[k] + (c[k] - a[k]) / 6, c[k] - (d[k] - b[k]) / 6]);
    g.bezierCurveTo(u[0], v[0], u[1], v[1], c[0], c[1]);
  }
}
export function curve(g, points, colour, width, closed = false) {
  g.beginPath();
  smooth(g, points, closed);
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}

/** How much smaller dots and short lines are if there are so many that they would run together. */
export const crowded = (n) => Math.max(0.4, Math.min(1, Math.sqrt(60 / n)));

/** A whole shape: its wireframe and its curves, and dots for the landmarks that no line leads to.
 *  `r` is their radius if there are few. Beside lines they need not be as large to be seen. */
export function shape(g, set, at, colour, width, r, curveColour = colour, curveWidth = width) {
  wireframe(g, set, at, colour, width);
  discs(g, set.loose.map((i) => at[i]), r * crowded((set.edges ? 5 : 1) * set.loose.length), colour);
  curvesOf(set, at).forEach((c) => curve(g, c, curveColour, curveWidth));
}
function discs(g, at, r, colour) {
  g.beginPath();
  for (const p of at) {
    if (!p) continue;
    g.moveTo(p[0] + r, p[1]);
    g.arc(p[0], p[1], r, 0, 7);
  }
  g.fillStyle = colour;
  g.fill();
}

// On `mount` everything has a border of the other brightness, so that it shows on the
// specimen and beside it.
export function casedWires(g, set, at, width = 1.5) {
  if (!set.edges) return;
  wireframe(g, set, at, FAINT_CASE, width + Math.min(2, 1.5 * width));
  wireframe(g, set, at, DARK, width);
}
export function casedCurve(g, points, width = 2, closed = false) {
  curve(g, points, CASE, width + 2, closed);
  curve(g, points, paint["curve-on-mount"], width, closed);
}
export function dot(g, at, r = 4.5) {
  disc(g, at, r + 1.5, LIGHT);
  disc(g, at, r, paint["landmark-on-mount"]);
}
/** All dots of a specimen. The more there are, the smaller. */
export function dots(g, at, r) {
  const n = at.length;
  if (n <= 60) {
    for (const p of at) if (p) dot(g, p, r);
    return;
  }
  r *= n > 200 ? 0.5 : 0.7;
  discs(g, at, r + Math.min(1.5, r / 2), LIGHT);
  discs(g, at, r, paint["landmark-on-mount"]);
}
/** Around what is in hand. */
export function halo(g, at, r) {
  disc(g, at, r, null, DARK, 4);
  disc(g, at, r, null, LIGHT, 2);
}
/** Where a landmark is missing: a broken ring. */
export function gap(g, at, r = 9) {
  for (const [colour, width] of [[LIGHT, 4], [paint["landmark-on-mount"], 1.75]]) {
    g.beginPath();
    for (let i = 0; i < 8; i++) {
      const from = (i * Math.PI) / 4;
      g.moveTo(at[0] + r * Math.cos(from), at[1] + r * Math.sin(from));
      g.arc(...at, r, from, from + 0.42);
    }
    g.strokeStyle = colour;
    g.lineWidth = width;
    g.stroke();
  }
}

/** Whether a line crosses a box, given as left, top, right and bottom. */
function crosses([x, y], [u, v], [left, top, right, bottom]) {
  let [from, to] = [0, 1];
  for (const [start, by, low, high] of [[x, u - x, left, right], [y, v - y, top, bottom]]) {
    if (!by && (start < low || start > high)) return false;
    if (!by) continue;
    const ends = [(low - start) / by, (high - start) / by];
    from = Math.max(from, Math.min(...ends));
    to = Math.min(to, Math.max(...ends));
  }
  return from < to;
}

/** The box of a text of this size, as left, top, right and bottom, at a distance from a
 *  place in one direction. */
export function beside([x, y], angle, distance, w, h) {
  const [u, v] = [Math.cos(angle), Math.sin(angle)];
  let far = distance;
  while (Math.hypot(Math.max(0, Math.abs(u) * far - w / 2), Math.max(0, Math.abs(v) * far - h / 2)) < distance) far++;
  return [x + u * far - w / 2, y + v * far - h / 2, x + u * far + w / 2, y + v * far + h / 2];
}
/** The distance of a place from a box. */
export function apart(box, p) {
  const x = Math.max(box[0] - p[0], p[0] - box[2], 0);
  const y = Math.max(box[1] - p[1], p[1] - box[3], 0);
  // Much faster than `hypot`, and this is asked very often.
  return Math.sqrt(x * x + y * y);
}

/** Things on a canvas by where they are, so that those near a place are found at once. */
class Nearby {
  constructor() {
    this.cells = new Map();
  }
  /** Puts something in all places that its box touches. */
  add(thing, [left, top, right, bottom]) {
    this.each([left, top, right, bottom], (key) => {
      if (!this.cells.has(key)) this.cells.set(key, []);
      this.cells.get(key).push(thing);
    });
  }
  /** Whether something near a box passes. */
  some(box, passes) {
    let found = false;
    this.each(box, (key) => (found ||= this.cells.get(key)?.some(passes) ?? false));
    return found;
  }
  near(box) {
    const all = new Set();
    this.each(box, (key) => this.cells.get(key)?.forEach((thing) => all.add(thing)));
    return all;
  }
  each([left, top, right, bottom], call) {
    const cell = (v) => Math.max(-1, Math.min(400, Math.floor(v / 20)));
    for (let j = cell(top); j <= cell(bottom); j++) for (let i = cell(left); i <= cell(right); i++) call(1000 * j + i);
  }
}
const wider = (box, by) => [box[0] - by, box[1] - by, box[2] + by, box[3] + by];

const STEP = Math.PI / 8;
const kept = new Map();
/** The boxes of a number in 16 directions from the middle of its dot. */
function sides(g, text, distance) {
  const key = `${distance}|${text}`;
  if (!kept.has(key)) {
    if (kept.size > 5000) kept.clear();
    const w = g.measureText(text).width;
    kept.set(key, Array.from({ length: 16 }, (_, i) => beside([0, 0], i * STEP, distance, w, 10)));
  }
  return kept.get(key);
}

/** Writes numbers beside dots, each `{ text, at, away }` with `away` its distance from the
 *  middle of the dot. They cover no dot and no other number, and lines only if there is no
 *  other place. A number is left out if it would stand nearer to another dot than to its
 *  own: a wrong number is worse than none. */
export function numbers(g, wanted, dots, lines) {
  g.font = "600 12px Plex";
  g.textAlign = "center";
  g.textBaseline = "middle";
  const there = dots.filter(Boolean);
  const middle = [0, 1].map((k) => there.reduce((sum, p) => sum + p[k], 0) / (there.length || 1));
  const [places, pieces, taken] = [new Nearby(), new Nearby(), new Nearby()];
  for (const p of there) places.add(p, [...p, ...p]);
  for (const l of lines) {
    for (let i = 1; i < l.length; i++) {
      const [a, b] = [l[i - 1], l[i]];
      pieces.add([a, b], [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])]);
    }
  }
  for (const { text, at, away } of wanted) {
    // Beyond the canvas nobody sees it.
    if (at[0] < -40 || at[1] < -40 || at[0] > g.w + 40 || at[1] > g.h + 40) continue;
    // Away from the middle there are fewer lines. From there on to both sides.
    const out = Math.atan2(at[1] - middle[1], at[0] - middle[0]) / STEP;
    const boxes = [sides(g, text, away), sides(g, text, away + 5)];
    let [best, least] = [null, Infinity];
    for (let i = 0; i < 32; i++) {
      const turned = Math.round(out) + (i % 2 ? 1 : -1) * Math.ceil((i % 16) / 2);
      const unlikely = 1 - Math.cos((turned - out) * STEP) + (i < 16 ? 0 : 1);
      if (unlikely >= least) continue;
      const side = boxes[i < 16 ? 0 : 1][(turned + 32) % 16];
      const box = [side[0] + at[0], side[1] + at[1], side[2] + at[0], side[3] + at[1]];
      if (box[0] < 2 || box[1] < 2 || box[2] > g.w - 2 || box[3] > g.h - 2) continue;
      const own = Math.max(8, apart(box, at) + 2);
      if (places.some(wider(box, own), (p) => p !== at && apart(box, p) < own)) continue;
      if (taken.some(wider(box, 4), (t) => t[0] < box[2] + 4 && t[2] > box[0] - 4 && t[1] < box[3] + 2 && t[3] > box[1] - 2)) continue;
      const crossed = [...pieces.near(box)].filter(([a, b]) => crosses(a, b, box)).length;
      const cost = 2 * crossed + unlikely;
      if (cost < least) [best, least] = [box, cost];
    }
    if (!best) continue;
    taken.add(best, best);
    const place = [text, (best[0] + best[2]) / 2, (best[1] + best[3]) / 2 + 0.5];
    g.strokeStyle = "rgba(31, 31, 31, 0.85)";
    g.lineWidth = 3.5;
    g.strokeText(...place);
    g.fillStyle = LIGHT;
    g.fillText(...place);
  }
}

/** A number in hand on an axis; `x` is its middle, or with `left` its right end. */
export function tag(g, text, x, y, left) {
  g.font = "600 12px Plex";
  const w = Math.ceil(g.measureText(text).width) + 16;
  const [a, b] = [left ? x - w : x - w / 2, y - 10];
  g.beginPath();
  g.moveTo(a + 4, b);
  for (const [u, v, s, t] of [[w, 0, w, 20], [w, 20, 0, 20], [0, 20, 0, 0], [0, 0, w, 0]]) g.arcTo(a + u, b + v, a + s, b + t, 4);
  g.closePath();
  g.fillStyle = paint.hand;
  g.fill();
  g.fillStyle = paint["on-hand"];
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.fillText(text, a + w / 2, y + 0.5);
}

/** Draws a bent grid (Lattice in src/lib.rs); `to` places its nodes on the canvas. Cells
 *  that have become smaller are darker, and those that are folded over stay empty. */
export function grid(g, { cells: [across, down], nodes, area }, to, width = 0.75) {
  const at = nodes.map(to);
  const node = (i, j) => at[j * (across + 1) + i];
  g.fillStyle = DARK;
  area.forEach((a, k) => {
    if (a <= 0 || a > 0.985) return;
    const [i, j] = [k % across, Math.floor(k / across)];
    g.globalAlpha = Math.min(0.35, 1 - a);
    g.beginPath();
    for (const [u, v] of [[0, 0], [1, 0], [1, 1], [0, 1]]) g.lineTo(...node(i + u, j + v));
    g.fill();
  });
  g.globalAlpha = 1;
  gridLines(g, { cells: [across, down], nodes }, to, "rgba(255, 255, 255, 0.35)", width);
}
export function gridLines(g, { cells: [across, down], nodes }, to, colour, width) {
  const at = nodes.map(to);
  const node = (i, j) => at[j * (across + 1) + i];
  g.beginPath();
  for (let j = 0; j <= down; j++) smooth(g, Array.from({ length: across + 1 }, (_, i) => node(i, j)));
  for (let i = 0; i <= across; i++) smooth(g, Array.from({ length: down + 1 }, (_, j) => node(i, j)));
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}

// Where a specimen lies in its place --------------------------------------------------------

/** The smallest part with the form of a canvas that holds a region, given as its two corners.
 *  It keeps to `within` as long as it is not larger than that. */
export function fitted(g, [low, high], within = null) {
  const tall = g.h / g.w;
  const [w, h] = [high[0] - low[0], high[1] - low[1]];
  const size = h > tall * w ? [h / tall, h] : [w, tall * w];
  const start = [0, 1].map((k) => {
    const start = (low[k] + high[k] - size[k]) / 2;
    if (!within) return start;
    const [from, to] = [within[0][k], within[1][k]];
    return size[k] <= to - from ? Math.min(to - size[k], Math.max(from, start)) : (from + to - size[k]) / 2;
  });
  return [start, start.map((v, k) => v + size[k])];
}
/** Takes places on a part to a canvas that shows this part. */
export const onto = (g, [low, high]) => (p) => [((p[0] - low[0]) * g.w) / (high[0] - low[0]), ((p[1] - low[1]) * g.h) / (high[1] - low[1])];

/** The box around points, wider by a share of its larger side. */
export function around(points, margin) {
  const there = points.filter(Boolean);
  if (!there.length) return null;
  const [low, high] = [[...there[0]], [...there[0]]];
  for (const p of there) {
    for (const k of [0, 1]) {
      low[k] = Math.min(low[k], p[k]);
      high[k] = Math.max(high[k], p[k]);
    }
  }
  // One point still needs some room.
  const more = margin && (margin * Math.max(high[0] - low[0], high[1] - low[1]) || 1);
  return [low.map((v) => v - more), high.map((v) => v + more)];
}

/** A specimen without a picture: its grid, wireframe, curves and landmarks. `at` holds the
 *  places of the landmarks, and `to` takes the rest to the canvas. */
export function drawing(g, s, at, to, r = 2) {
  const small = g.w < 50;
  if (s.derived?.grid && !small) grid(g, s.derived.grid, to, 0.6);
  const curves = s.set.curves.flatMap((c, i) => (c.closed || !s.derived?.curves[i].length ? [] : [s.derived.curves[i].map(to)]));
  if (small) {
    shape(g, { ...s.set, strokes: wires(s.set) }, at, LIGHT, 0.75, 1);
    for (const c of curves) curve(g, c, paint["curve-on-mount"], 1);
    return;
  }
  casedWires(g, s.set, at, 1);
  for (const c of curves) casedCurve(g, c, 1.5);
  dots(g, at, r);
}
