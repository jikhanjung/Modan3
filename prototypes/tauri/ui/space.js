// The shape space: axes and groups, the plot, and the shape at a position in it.

import { $, asObject, choice, choose, code, current, data, edited, invoke, latest, make, meaning, sets, state, taxon, written } from "./state.js";
import { DARK, LIGHT, apart, beside, casedCurve, casedWires, context, curvesOf, disc, dot, grid, gridLines, line, mark, markIcon, paint, shape, tag } from "./draw.js";
import { genus } from "./library.js";
import { cutout } from "./pictures.js";
import { paintSheet, trouble } from "./surface.js";

const PAGE = $("#space");
const PLOT = $("#plot");
/** Around the plot: the name of an axis above it, and nothing beside it. */
const ABOVE = 44;
const BESIDE = 24;
/** How near to the frame a position can be. */
const INSIDE = 14;
const LISTED = 6;

const view = {
  axes: [0, 1],
  by: "group",
  hidden: new Set(),
  edge: "hull",
  /** A place in the plot, or a specimen whose own shape is shown. */
  at: [0, 0],
  specimen: null,
  factor: 1,
  show: { photograph: true, grid: true, mean: true, moved: true },
};
let plot = null;
let bent = null;
let near = null;
let hold = null;

export function start() {
  axesPanel();
  choice($("#by"), [["group", "속"], ["locality", "산지"]], view.by, (by) => {
    view.by = by;
    view.hidden.clear();
    askPlot();
  });
  choice($("#edges"), [["hull", "볼록 껍질"], ["ellipse", "90% 타원"], ["", "없음"]], view.edge, (edge) => {
    view.edge = edge;
    drawPlot();
  });
  const layers = [["photograph", "사진"], ["grid", "격자"], ["mean", "평균"], ["moved", "이동"]];
  $("#layers").replaceChildren(
    ...layers.map(([key, text]) => check(text, true, (on) => {
      view.show[key] = on;
      drawShape();
      words();
    })),
  );
  choice($("#factor .choice"), [1, 2, 3].map((n) => [n, `${n}배`]), 1, (factor) => {
    view.factor = factor;
    askShape();
  });
  $("#elsewhere button").addEventListener("click", () => choose(sets.photos.specimens[sets.photos.chosen]));
  // The lists below it and the window change its height.
  new ResizeObserver(() => PAGE.hidden || askShape()).observe($("#shape-box"));
  PLOT.addEventListener("pointerdown", press);
  PLOT.addEventListener("pointermove", move);
  PLOT.addEventListener("pointerup", release);
  PLOT.addEventListener("pointercancel", () => (hold = null));
  PLOT.addEventListener("pointerleave", () => hover(null));
}

function check(text, checked, change, ...more) {
  const box = make("input", { type: "checkbox", checked });
  box.addEventListener("change", () => change(box.checked));
  return make("label", { className: "check" }, box, ...(typeof text === "string" ? [text] : text), ...more);
}

function axesPanel() {
  const rows = [make("span"), make("span"), make("span"), make("span", { className: "small" }, "가로"), make("span", { className: "small" }, "세로")];
  data.explained.slice(0, LISTED).forEach((share, k) => {
    const used = view.axes.includes(k) ? "used" : "";
    const bar = make("span", { className: `bar ${used}` }, make("span"));
    bar.firstChild.style.width = `${(100 * share) / data.explained[0]}%`;
    rows.push(make("span", { className: used }, `PC${k + 1}`), bar, make("span", { className: `number ${used}` }, `${written(100 * share, 1)}%`));
    for (const side of [0, 1]) {
      const dial = make("input", { type: "radio", className: "dial", name: `axis${side}`, checked: view.axes[side] === k });
      dial.setAttribute("aria-label", `${side ? "세로축" : "가로축"} PC${k + 1}`);
      dial.addEventListener("change", () => {
        // An axis taken from the other one is exchanged with it.
        if (view.axes[1 - side] === k) view.axes[1 - side] = view.axes[side];
        view.axes[side] = k;
        if (view.specimen === null) view.at = [0, 0];
        axesPanel();
        $(`#axes [name=axis${side}]:checked`).focus();
        askPlot();
      });
      rows.push(dial);
    }
  });
  $("#axes").replaceChildren(...rows);
}

function groupsPanel() {
  $("#groups").replaceChildren(
    ...plot.groups.map((group, i) => {
      const name = make(view.by === "group" ? "i" : "span", {}, group.name);
      return check([markIcon(i), name], !view.hidden.has(i), (on) => {
        if (on) view.hidden.delete(i);
        else view.hidden.add(i);
        drawPlot();
      }, make("span", { className: "end" }, String(group.members.length)));
    }),
  );
  const missing = data.photos.length - plot.members.length;
  // Divided by hand, so that no word stands alone on the last line.
  $("#left-out").replaceChildren(make("p", {}, `덜 찍은 표본 ${missing}개는\n분석에서 빠졌습니다.`));
  if (edited()) $("#left-out").append(make("p", {}, "바뀐 랜드마크는\n다음 분석에 들어갑니다."));
}

// The plot ------------------------------------------------------------------------------

/** Height and width of the shapes beside the axes. */
function figureSize() {
  const [low, high] = bounds(data.mean);
  const height = Math.round(Math.max(80, Math.min(96, PLOT.clientHeight / 9)));
  return [height, (height * (high[0] - low[0])) / (high[1] - low[1])];
}
const box = () => {
  const [w, h] = [PLOT.clientWidth, PLOT.clientHeight];
  const [height, width] = figureSize();
  // The shapes, the numbers and, below, the name of the axis.
  const [x, below] = [Math.round(16 + width + 64), 34 + height + 32];
  return { x, y: ABOVE, w: Math.max(50, w - x - BESIDE), h: Math.max(50, h - below - ABOVE) };
};
const onPlot = ([u, v]) => {
  const { x, y, w, h } = box();
  const k = w / (plot.high[0] - plot.low[0]);
  return [x + (u - plot.low[0]) * k, y + h - (v - plot.low[1]) * k];
};
const fromPlot = (px, py) => {
  const { x, y, w, h } = box();
  const k = (plot.high[0] - plot.low[0]) / w;
  const inside = (v, axis) => Math.min(plot.high[axis] - INSIDE * k, Math.max(plot.low[axis] + INSIDE * k, v));
  return [inside(plot.low[0] + (px - x) * k, 0), inside(plot.low[1] + (y + h - py) * k, 1)];
};

const askPlot = latest(async () => {
  const { w, h } = box();
  plot = await invoke("plot", { request: { axes: view.axes, by_locality: view.by === "locality", size: [w, h] } });
  if (view.specimen !== null) view.at = plot.points[plot.members.indexOf(view.specimen)];
  groupsPanel();
  drawPlot();
  askShape();
});

function drawPlot() {
  if (!plot) return;
  const g = context(PLOT);
  const area = box();
  const place = onPlot(view.at);
  drawAxes(g, area, place);

  const shown = plot.groups.map((group, i) => ({ ...group, i })).filter(({ i }) => !view.hidden.has(i));
  const borders = shown
    .filter((group) => view.edge && group[view.edge].length > 2)
    .map((group) => {
      const corners = group[view.edge].map(onPlot);
      return { ...group, corners, line: dense(corners) };
    });
  for (const { i, line } of borders) {
    g.beginPath();
    line.forEach((p) => g.lineTo(...p));
    g.closePath();
    g.globalAlpha = 0.1;
    g.fillStyle = paint.groups[i];
    g.fill();
    g.globalAlpha = 0.75;
    g.lineWidth = 1.25;
    g.strokeStyle = paint.groups[i];
    g.stroke();
    g.globalAlpha = 1;
  }
  for (const { i, members } of shown) {
    for (const m of members) {
      mark(g, i, ...onPlot(plot.points[m]), m === near ? 7 : 5);
      g.strokeStyle = paint.sheet;
      g.lineWidth = 1.25;
      g.stroke();
    }
  }

  const { x, y, h } = area;
  const [px, py] = place;
  g.setLineDash([3, 4]);
  line(g, [[x, py], [px - 13, py]], paint.text, 1);
  line(g, [[px, py + 13], [px, y + h]], paint.text, 1);
  g.setLineDash([]);
  disc(g, place, 11, null, paint.sheet, 5);
  disc(g, place, 11, null, paint.hand, 2);
  tag(g, written(view.at[0], 3), px, y + h + 17);
  tag(g, written(view.at[1], 3), x - 6, py, true);

  // Names stand where they cover nothing.
  const points = shown.flatMap(({ members }) => members.map((m) => onPlot(plot.points[m])));
  const taken = [[px - 14, py - 14, px + 14, py + 14]];
  if (view.specimen === null) disc(g, place, 2.5, paint.hand);
  else taken.push(nameSpecimen(g, area, place, points));
  nameBorders(g, area, borders, points, taken);
}

/** Zero lines, the axes with their numbers and names, and the shapes at their ends. */
function drawAxes(g, { x, y, w, h }, place) {
  const [right, below] = [x + w, y + h];
  const zero = onPlot([0, 0]);
  line(g, [[x, zero[1]], [right, zero[1]]], paint.line, 1);
  line(g, [[zero[0], y], [zero[0], below]], paint.line, 1);
  line(g, [[x, y], [x, below], [right, below]], paint.edge, 1);
  g.font = "12px Plex";
  g.fillStyle = paint.quiet;
  g.textBaseline = "middle";
  for (const value of plot.ticks[0]) {
    const [at] = onPlot([value, 0]);
    line(g, [[at, below], [at, below + 5]], paint.edge, 1);
    g.textAlign = "center";
    // The number of the position covers its neighbours.
    if (Math.abs(at - place[0]) > 48) g.fillText(written(value, 2), at, below + 17);
  }
  for (const value of plot.ticks[1]) {
    const at = onPlot([0, value])[1];
    line(g, [[x - 5, at], [x, at]], paint.edge, 1);
    g.textAlign = "right";
    if (Math.abs(at - place[1]) > 18) g.fillText(written(value, 2), x - 10, at);
  }

  const [height, width] = figureSize();
  for (const axis of [0, 1]) {
    // From left to right and from top to bottom, with the mean between the ends.
    const ends = axis ? [...plot.ends[1]].reverse() : plot.ends[0];
    const at = ends.map(({ value }) => (axis ? onPlot([0, value])[1] : onPlot([value, 0])[0]));
    const room = axis ? height + 12 : width + 16;
    const [first, last] = axis ? [y + height / 2 - 8, PLOT.clientHeight - height / 2 - 8] : [x + width / 2 - 8, right + BESIDE - width / 2 - 8];
    const middle = zero[axis];
    // An axis on which the specimens differ little is short: then they stand beyond its ends.
    const places = [Math.max(first, Math.min(at[0], middle - room)), middle, Math.min(last, Math.max(at[1], middle + room))];
    [ends[0].shape, data.mean, ends[1].shape].forEach((shape, i) => {
      figure(g, shape, axis ? [16 + width / 2, places[i]] : [places[i], below + 34 + height / 2], height, i !== 1);
    });
  }

  axisName(g, 0, right, PLOT.clientHeight - 16);
  axisName(g, 1, x, y - 20);
}

/** The name of an axis and its share, to the left of a place. */
function axisName(g, axis, x, y) {
  const parts = [["600", paint.text, `PC${view.axes[axis] + 1}`], ["400", paint.quiet, `${written(100 * data.explained[view.axes[axis]], 1)}%`]];
  g.textAlign = "left";
  const widths = parts.map(([weight, , text]) => {
    g.font = `${weight} 13px Plex`;
    return g.measureText(text).width;
  });
  let at = x - widths[0] - 6 - widths[1];
  parts.forEach(([weight, colour, text], i) => {
    g.font = `${weight} 13px Plex`;
    g.fillStyle = colour;
    g.fillText(text, at, y);
    at += widths[i] + 6;
  });
}

/** A shape as a small drawing, over the mean if it is another one. */
function figure(g, at, [x, y], size, compared) {
  const [low, high] = bounds(data.mean);
  const k = size / (high[1] - low[1]);
  const to = (p) => [x + (p[0] - (low[0] + high[0]) / 2) * k, y + (p[1] - (low[1] + high[1]) / 2) * k];
  if (compared) shape(g, data.mean.map(to), paint.edge, 0.75);
  shape(g, at.map(to), paint.text, 1.25, paint.curve, 1.5);
}

/** A closed line with a point every few pixels. */
function dense(corners) {
  return corners.flatMap((a, i) => {
    const b = corners[(i + 1) % corners.length];
    const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 6);
    return Array.from({ length: n }, (_, k) => [a[0] + ((b[0] - a[0]) * k) / n, a[1] + ((b[1] - a[1]) * k) / n]);
  });
}

const boxAround = ([x, y], w, h) => [x - w / 2, y - h / 2, x + w / 2, y + h / 2];
const overlap = (a, b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
const within = (a, { x, y, w, h }) => a[0] > x + 4 && a[1] > y - 16 && a[2] < x + w + 16 && a[3] < y + h - 4;

/** Beside, above or below the ring, where the name covers the fewest others. */
function nameSpecimen(g, area, [px, py], points) {
  const { name } = data.photos[view.specimen];
  g.font = "600 13px Plex";
  const w = g.measureText(name).width + 6;
  const places = [[1, 0], [0, -1], [-1, 0], [0, 1]].map(([u, v]) => boxAround([px + u * (16 + w / 2), py + v * 24], w, 18));
  const covered = (box) => points.filter((p) => apart(box, p) < 5).length + (within(box, area) ? 0 : 100);
  const best = places.reduce((a, b) => (covered(b) < covered(a) ? b : a));
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.strokeStyle = paint.sheet;
  g.lineWidth = 4;
  const at = [name, (best[0] + best[2]) / 2, (best[1] + best[3]) / 2 + 0.5];
  g.strokeText(...at);
  g.fillStyle = paint.text;
  g.fillText(...at);
  return best;
}

/** The names of the groups with their marks, just outside their borders, far from the other
 *  borders and names. Without a free place there is none: the list on the left has it. */
function nameBorders(g, area, borders, points, taken) {
  const holds = (line, [x, y]) => {
    let odd = false;
    line.forEach((a, i) => {
      const b = line[(i + 1) % line.length];
      if (a[1] > y !== b[1] > y && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0]) odd = !odd;
    });
    return odd;
  };
  g.font = `${view.by === "group" ? "italic " : ""}13px Plex`;
  g.textAlign = "left";
  g.textBaseline = "middle";
  for (const border of borders) {
    const w = g.measureText(border.name).width + 18;
    const others = borders.filter((b) => b !== border);
    const middle = [0, 1].map((k) => border.line.reduce((sum, p) => sum + p[k], 0) / border.line.length);
    let [best, least] = [null, Infinity];
    for (const p of [...border.corners, ...border.line.filter((_, i) => i % 4 === 0)]) {
      const box = beside(p, Math.atan2(p[1] - middle[1], p[0] - middle[0]), 9, w, 18);
      const at = [(box[0] + box[2]) / 2, (box[1] + box[3]) / 2];
      if (!within(box, area) || taken.some((t) => overlap(t, box)) || points.some((q) => apart(box, q) < 7)) continue;
      if (border.line.some((q) => apart(box, q) < 4)) continue;
      const free = Math.min(40, ...others.flatMap((b) => b.line.map((q) => apart(box, q))));
      if (free < 6) continue;
      // In another group it would seem to be the name of that; above it is looked for first.
      const cost = 40 - free + (others.some((b) => holds(b.line, at)) ? 60 : 0) + (30 * (at[1] - area.y)) / area.h;
      if (cost < least) [best, least] = [box, cost];
    }
    if (!best) continue;
    taken.push([best[0] - 6, best[1] - 4, best[2] + 6, best[3] + 4]);
    const y = (best[1] + best[3]) / 2;
    mark(g, border.i, best[0] + 5, y, 4.5);
    g.fillStyle = paint.text;
    g.fillText(border.name, best[0] + 16, y + 0.5);
  }
}
const bounds = (points) => [Math.min, Math.max].map((f) => [0, 1].map((k) => f(...points.map((p) => p[k]))));

/** The specimen under the pointer, as an index into the points of the plot. */
function under(x, y) {
  let [best, least] = [null, 10];
  plot?.groups.forEach((group, i) => {
    if (view.hidden.has(i)) return;
    for (const m of group.members) {
      const [px, py] = onPlot(plot.points[m]);
      const d = Math.hypot(px - x, py - y);
      if (d < least) [best, least] = [m, d];
    }
  });
  return best;
}
function hover(m) {
  if (near === m) return;
  near = m;
  drawPlot();
  const tip = $("#tip");
  tip.hidden = m === null;
  if (m === null) return;
  const s = data.photos[plot.members[m]];
  tip.replaceChildren(make("b", {}, s.name), view.by === "group" ? make("i", {}, taxon(s)) : make("span", {}, s.locality));
  const [x, y] = onPlot(plot.points[m]);
  const left = x + 14 + tip.offsetWidth > PLOT.clientWidth ? x - 14 - tip.offsetWidth : x + 14;
  Object.assign(tip.style, { left: `${left}px`, top: `${Math.max(4, y - 40)}px` });
}

function press(e) {
  if (e.button !== 0 || !plot) return;
  const m = under(e.offsetX, e.offsetY);
  hold = { m, from: [e.offsetX, e.offsetY], moved: false };
  PLOT.setPointerCapture(e.pointerId);
  if (m === null) moveTo(e);
}
function move(e) {
  if (!hold) return hover(under(e.offsetX, e.offsetY));
  if (!hold.moved && Math.hypot(e.offsetX - hold.from[0], e.offsetY - hold.from[1]) < 4) return;
  hold.moved = true;
  hover(null);
  moveTo(e);
}
function release() {
  const was = hold;
  hold = null;
  if (was && !was.moved && was.m !== null) choose(data.photos[plot.members[was.m]]);
}
function moveTo(e) {
  view.specimen = null;
  view.at = fromPlot(e.offsetX, e.offsetY);
  drawPlot();
  askShape();
}

// The shape there --------------------------------------------------------------------------

/** The photograph stays with the chosen specimen, so that one sees it change. */
function source() {
  const s = current();
  if (s.photograph && s.analysed) return s.photo;
  const close = bent?.nearest.find(([i]) => data.photos[i].photograph);
  return close ? close[0] : null;
}

const askShape = latest(async () => {
  const canvas = $("#shape-box canvas");
  const request = {
    axes: view.axes,
    position: view.at,
    specimen: view.specimen,
    factor: view.factor,
    aspect: canvas.clientWidth / Math.max(1, canvas.clientHeight),
  };
  let photograph = source();
  bent = await invoke("shape", { request: { ...request, photograph } });
  if (photograph === null && source() !== null) {
    photograph = source();
    bent = await invoke("shape", { request: { ...request, photograph } });
  }
  bent.source = photograph;
  drawShape();
  words();
});

function drawShape() {
  if (!bent) return;
  const g = context($("#shape-box canvas"));
  const k = g.w / (bent.high[0] - bent.low[0]);
  const to = ([x, y]) => [(x - bent.low[0]) * k, (y - bent.low[1]) * k];
  const picture = view.show.photograph && bent.photograph ? cutout(bent.source) : null;
  if (view.show.grid) grid(g, bent.grid, to);
  if (picture) {
    // Without WebGL the lines still tell the shape.
    try {
      paintSheet(g, picture, bent.photograph, to);
    } catch (e) {
      trouble(e);
    }
    if (view.show.grid) gridLines(g, bent.grid, to, "rgba(31, 31, 31, 0.2)", 0.75);
  }
  const [at, mean] = [bent.shape.map(to), data.mean.map(to)];
  const landmarks = data.landmark_names.length;
  if (view.show.mean) shape(g, mean, DARK, 0.75);
  casedWires(g, at, 1.75);
  for (const c of curvesOf(at)) casedCurve(g, c, 2);
  for (let i = 0; i < landmarks; i++) {
    if (view.show.moved) {
      line(g, [mean[i], at[i]], LIGHT, 5);
      line(g, [mean[i], at[i]], paint["landmark-on-mount"], 2.5);
    }
    dot(g, at[i], 3.5);
  }
}

function words() {
  if (!bent) return;
  const s = view.specimen === null ? null : data.photos[view.specimen];
  $("#shape-head h1").replaceChildren(
    ...(s ? [make("span", {}, s.name), ...genus(s)] : [make("span", {}, "이 자리의 형상")]),
    view.factor > 1 ? make("small", {}, `${view.factor}배로 과장`) : "",
  );
  const [x, y] = view.axes.map((axis, i) => `PC${axis + 1} ${written(view.at[i], 3)}`);
  $("#shape-head p").textContent = `${x}, ${y}, 평균과의 거리 ${written(bent.distance, 3)}`;
  // The photograph of another specimen must not be taken for this one.
  const whose = view.show.photograph && bent.photograph && bent.source !== view.specimen;
  $("#whose").hidden = !whose;
  if (whose) $("#whose").textContent = `사진은 ${asObject(data.photos[bent.source].name)} 이 형상으로 휜 것`;

  $("#nearest").replaceChildren(
    ...bent.nearest
      .filter(([i]) => i !== view.specimen)
      .slice(0, 3)
      .map(([i, distance]) => {
        const other = data.photos[i];
        const row = make("button", { className: "row" }, markIcon(other.group), make("b", {}, other.name), make("span", { className: "end" }, written(distance, 3)));
        row.addEventListener("click", () => choose(other));
        return row;
      }),
  );
  const moved = bent.moved.slice(0, 3).filter(([, distance]) => distance >= 0.0005);
  $("#moved").replaceChildren(
    ...moved.map(([i, distance]) =>
      make("div", { className: "row" }, make("b", {}, code(data.photos[0], i)), make("span", { className: "quiet" }, meaning(data.photos[0], i)), make("span", { className: "end" }, written(distance, 3))),
    ),
  );
  if (!moved.length) $("#moved").append(make("p", { className: "row quiet" }, "평균 형상 그대로입니다."));
}

// --------------------------------------------------------------------------------------------

export function refresh() {
  const here = state.set === "photos";
  for (const part of PAGE.children) part.hidden = (part.id === "elsewhere") === here;
  if (!here) return;
  const s = current();
  if (s.analysed) view.specimen = s.photo;
  askPlot();
}
export function changed(what) {
  if (PAGE.hidden) return;
  if (what === "chosen") refresh();
  if (what === "repaint" && state.set === "photos") {
    drawPlot();
    drawShape();
  }
}
export function pictureArrived(photo) {
  if (!PAGE.hidden && bent?.source === photo) drawShape();
}
export function resized() {
  if (state.set === "photos") askPlot();
}
/** For the self-test. */
export const inside = {
  box,
  /** Where the numbers of the axes are, or the number of the position instead of them. */
  numbers: () => {
    const { x, y, h } = box();
    return [...plot.ticks[0].map((v) => [onPlot([v, 0])[0], y + h + 17]), ...plot.ticks[1].map((v) => [x - 24, onPlot([0, v])[1]])];
  },
  borders: () => plot.groups.map((group) => group[view.edge].map(onPlot)),
  onPlot: (m) => onPlot(plot.points[m]),
  points: () => plot?.points.length ?? 0,
  ready: () => Boolean(bent && cutout(bent.source)),
};
