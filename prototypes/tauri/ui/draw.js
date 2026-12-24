// Drawing on canvases: colours, group marks, shapes, landmarks and grids.

import { data, icon } from "./state.js";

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
export function mark(g, group, x, y, r) {
  g.beginPath();
  if (MARKS[group]) {
    MARKS[group].forEach(([u, v]) => g.lineTo(x + r * u, y + r * v));
    g.closePath();
  } else {
    g.arc(x, y, r, 0, 7);
  }
  g.fillStyle = paint.groups[group];
  g.fill();
}
/** The same mark for the page. */
export function markIcon(group) {
  const corners = MARKS[group]?.map(([u, v]) => `${(6 + 4.4 * u).toFixed(2)} ${(6 + 4.4 * v).toFixed(2)}`);
  const svg = icon(corners ? `M${corners.join("L")}Z` : "M6 1.6a4.4 4.4 0 1 1 0 8.8a4.4 4.4 0 1 1 0-8.8", 12, "mark");
  svg.style.fill = `var(--g${group})`;
  return svg;
}

export function line(g, points, colour, width) {
  g.beginPath();
  points.forEach(([x, y]) => g.lineTo(x, y));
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
export const wires = () => data.strokes.slice(0, -data.curves.length);
/** The curves of a full configuration, as places on the canvas. */
export const curvesOf = (at) => data.strokes.slice(-data.curves.length).map((stroke) => stroke.map((i) => at[i]));

/** Lines between landmarks; `at` holds a place on the canvas or null for each. */
function wireframe(g, at, colour, width) {
  g.beginPath();
  for (const [a, b] of wires()) {
    if (!at[a] || !at[b]) continue;
    g.moveTo(...at[a]);
    g.lineTo(...at[b]);
  }
  g.strokeStyle = colour;
  g.lineWidth = width;
  g.stroke();
}

/** A smooth path through points (Catmull-Rom). */
function smooth(g, p, closed) {
  const n = p.length;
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

/** A whole shape: its wireframe and its curves. */
export function shape(g, at, colour, width, curveColour = colour, curveWidth = width) {
  wireframe(g, at, colour, width);
  curvesOf(at).forEach((c) => curve(g, c, curveColour, curveWidth));
}

// On `mount` everything has a border of the other brightness, so that it shows on the
// specimen and beside it.
export function casedWires(g, at, width = 1.5) {
  wireframe(g, at, CASE, width + 2);
  wireframe(g, at, DARK, width);
}
export function casedCurve(g, points, width = 2, closed = false) {
  curve(g, points, CASE, width + 2, closed);
  curve(g, points, paint["curve-on-mount"], width, closed);
}
export function dot(g, at, r = 4.5) {
  disc(g, at, r + 1.5, LIGHT);
  disc(g, at, r, paint["landmark-on-mount"]);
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
export const apart = (box, [x, y]) =>
  Math.hypot(Math.max(box[0] - x, x - box[2], 0), Math.max(box[1] - y, y - box[3], 0));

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
  const pieces = lines.flatMap((l) => l.slice(1).map((p, i) => [l[i], p]));
  const taken = [];
  for (const { text, at, away } of wanted) {
    const w = g.measureText(text).width;
    const others = there.filter((p) => p !== at);
    const out = Math.atan2(at[1] - middle[1], at[0] - middle[0]);
    let [best, least] = [null, Infinity];
    for (let i = 0; i < 32; i++) {
      const angle = ((i % 16) * Math.PI) / 8;
      const box = beside(at, angle, away + (i < 16 ? 0 : 5), w, 10);
      if (box[0] < 2 || box[1] < 2 || box[2] > g.w - 2 || box[3] > g.h - 2) continue;
      if (others.some((p) => apart(box, p) < Math.max(8, apart(box, at) + 2))) continue;
      if (taken.some((t) => t[0] < box[2] + 4 && t[2] > box[0] - 4 && t[1] < box[3] + 2 && t[3] > box[1] - 2)) continue;
      // Away from the middle there are fewer lines.
      const cost = 2 * pieces.filter(([a, b]) => crosses(a, b, box)).length + (1 - Math.cos(angle - out)) + (i < 16 ? 0 : 1);
      if (cost < least) [best, least] = [box, cost];
    }
    if (!best) continue;
    taken.push(best);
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

/** A specimen without a photograph, small: its grid, wireframe, curves and landmarks. */
export function drawing(g, s, to) {
  const small = g.w < 50;
  if (s.derived?.grid && !small) grid(g, s.derived.grid, to, 0.6);
  const at = s.landmarks.map((p) => p && to(p));
  const curves = s.derived?.semi.map((c) => c.map(to)) ?? [];
  if (small) {
    wireframe(g, at, LIGHT, 0.75);
    for (const c of curves) curve(g, c, paint["curve-on-mount"], 1);
    return;
  }
  casedWires(g, at, 1);
  for (const c of curves) casedCurve(g, c, 1.5);
  for (const p of at) if (p) dot(g, p, 2);
}
