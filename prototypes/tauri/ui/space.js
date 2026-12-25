// The shape space: axes and groups, the plot, and the shape at a position in it.

import { $, ask, asObject, choice, choose, code, current, edited, inTurn, lacking, latest, make, meaning, more, sortBy, state, textOf, written } from "./state.js";
import { DARK, LIGHT, apart, around, beside, casedCurve, casedWires, context, crowded, curvesOf, disc, dots, grid, gridLines, line, lines, mark, markIcon, paint, shape, signColour, tag } from "./draw.js";
import { chooser, groupMark, titleOf } from "./library.js";
import { FONT, clipped, nameIn, putName, widthOf } from "./names.js";
import { cutout } from "./pictures.js";
import { paintSheet, usable } from "./surface.js";

const PAGE = $("#space");
const PLOT = $("#plot");
/** Around the plot: the name of an axis above it, and nothing beside it. */
const ABOVE = 44;
const BESIDE = 24;
/** How near to the number of the position, along each axis, there is room for no other. */
const COVERED = [48, 18];
/** How near to the frame a position can be. */
const INSIDE = 14;

/** How it is before anything is chosen. */
const fresh = () => ({
  axes: [0, 1],
  /** Groups that are not drawn, each by its sign or, without one, by its name: others may come
   *  and go before it. */
  hidden: new Set(),
  /** The variable that they are groups of. */
  of: null,
  /** A place in the plot, or a specimen whose own shape is shown. */
  at: [0, 0],
  specimen: null,
});
const view = { ...fresh(), edge: "hull", factor: 1, show: { photograph: true, grid: true, mean: true, moved: true } };
/** The variable that gives the colours, or null. */
const by = () => set.by.space;
const whose = ({ sign, name }) => sign ?? name;
/** The set that all of this is of, if its shapes can be compared. */
let set = null;
let plot = null;
let bent = null;
let near = null;
let hold = null;

export function start() {
  choice($("#edges"), [["hull", "볼록 껍질"], ["ellipse", "90% 타원"], ["", "없음"]], view.edge, (edge) => {
    view.edge = edge;
    drawPlot();
  });
  const layers = [["photograph", "사진"], ["grid", "격자"], ["mean", "평균"], ["moved", "이동"]];
  $("#layers").replaceChildren(
    ...layers.map(([key, text]) => {
      const layer = check(text, true, (on) => {
        view.show[key] = on;
        drawShape();
        words();
      });
      layer.dataset.layer = key;
      return layer;
    }),
  );
  choice($("#factor .choice"), [1, 2, 3].map((n) => [n, `${n}배`]), 1, (factor) => {
    view.factor = factor;
    askShape();
  });
  // The lists below it and the window change its height.
  new ResizeObserver(() => PAGE.hidden || !plot || askShape()).observe($("#shape-box"));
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
  const { explained } = set.analysis;
  explained.forEach((share, k) => {
    const used = view.axes.includes(k) ? "used" : "";
    const bar = make("span", { className: `bar ${used}` }, make("span"));
    bar.firstChild.style.width = `${(100 * share) / explained[0]}%`;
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

/** The variable that gives the colours, and its groups. */
function coloursPanel() {
  // One that has been chosen stays, even if it does not sort any more.
  const sorting = set.variables.filter((v) => v.sorts || v === by());
  $("#colours").hidden = !sorting.length;
  $("#by").hidden = sorting.length < 2;
  $("#only").hidden = sorting.length !== 1;
  putName($("#only"), by()?.name ?? "", FONT.text, 170);
  chooser($("#by"), sorting.map((v) => [v, v.name]), by(), (v) => {
    sortBy(set, "space", v);
    coloursPanel();
    askPlot();
  });
}
/** The name of a group of the plot. Those of all the others are no names of taxa. */
const groupName = ({ name, sign }, font, room) => {
  const taxon = by()?.taxon && sign !== null;
  return nameIn(taxon ? "i" : "span", name, FONT[taxon ? "taxon" : font], room);
};
function groupsPanel() {
  $("#groups").replaceChildren(
    ...plot.groups.map((group) => {
      const count = group.members.length.toLocaleString("ko");
      const name = groupName(group, "text", 152 - widthOf(count, FONT.text));
      return check([markIcon(group.sign), name], !view.hidden.has(whose(group)), (on) => {
        if (on) view.hidden.delete(whose(group));
        else view.hidden.add(whose(group));
        drawPlot();
      }, make("span", { className: "end" }, count));
    }),
  );
  const missing = Object.entries(lacking).map(([what, text]) => [text, set.specimens.filter((s) => s.lacks === what).length]);
  // Divided by hand, so that no word stands alone on the last line.
  $("#left-out").replaceChildren(
    ...missing.filter(([, n]) => n).map(([text, n]) => make("p", {}, `${text} 표본 ${n.toLocaleString("ko")}개는\n분석에서 빠졌습니다.`)),
    ...(set.analysis.caution ? [make("p", {}, set.analysis.caution)] : []),
    ...(edited(set) ? [make("p", {}, "바뀐 랜드마크는\n다음 분석에 들어갑니다.")] : []),
  );
}

// The plot ------------------------------------------------------------------------------

/** The room for a shape beside the axes: that of the mean and a little more, and how many
 *  pixels a unit of the mean has there. */
function figureSize() {
  const [low, high] = around(set.analysis.mean, 0);
  const [w, h] = [0, 1].map((k) => high[k] - low[k]);
  // A very wide one must leave room for the plot, and a flat one may have no height at all.
  const k = Math.min(Math.max(80, Math.min(96, PLOT.clientHeight / 9)) / h, Math.min(150, PLOT.clientWidth / 5) / w);
  return { k, width: Math.max(24, Math.round(1.1 * w * k)), height: Math.max(24, Math.round(1.1 * h * k)) };
}
const box = () => {
  const [w, h] = [PLOT.clientWidth, PLOT.clientHeight];
  const { width, height } = figureSize();
  // The shapes, the numbers and, below, the name of the axis.
  const [x, below] = [16 + width + 64, 34 + height + 30];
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

/** Whether nobody has gone to another set, also on another screen. */
const still = (now) => now === set && now === state.set;

const askPlot = latest(async () => {
  const now = set;
  if (!now || !still(now)) return;
  if (view.of !== by()) {
    view.of = by();
    view.hidden.clear();
  }
  const { w, h } = box();
  // After the changes of the table that are on their way.
  const made = await inTurn(() => ask("plot", now, { request: { axes: view.axes, by: now.by.space && now.variables.indexOf(now.by.space), size: [w, h] } }));
  if (!still(now)) return;
  plot = made;
  // Another group may get the sign of one that is gone.
  const there = plot.groups.map(whose);
  for (const group of view.hidden) if (!there.includes(group)) view.hidden.delete(group);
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

  const shown = plot.groups.filter((group) => !view.hidden.has(whose(group)));
  const borders = shown
    .filter((group) => view.edge && group[view.edge].length > 2)
    .map((group) => {
      const corners = group[view.edge].map(onPlot);
      return { ...group, corners, line: dense(corners) };
    });
  for (const { sign, line } of borders) {
    g.beginPath();
    line.forEach((p) => g.lineTo(...p));
    g.closePath();
    g.globalAlpha = 0.1;
    g.fillStyle = signColour(sign);
    g.fill();
    g.globalAlpha = 0.75;
    g.lineWidth = 1.25;
    g.strokeStyle = signColour(sign);
    g.stroke();
    g.globalAlpha = 1;
  }
  for (const { sign, members } of shown) {
    for (const m of members) {
      mark(g, sign, ...onPlot(plot.points[m]), m === near ? 7 : 5);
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
  const taken = [[px - 14, py - 14, px + 14, py + 14], [area.x, py - 1, px, py + 1], [px - 1, py, px + 1, area.y + h]];
  if (view.specimen === null) {
    disc(g, place, 2.5, paint.hand);
  } else {
    // Others can lie on the same place.
    const m = plot.members.indexOf(view.specimen);
    mark(g, plot.groups.find((group) => group.members.includes(m))?.sign ?? null, px, py, 6.5);
    g.strokeStyle = paint.sheet;
    g.stroke();
    const name = nameSpecimen(g, area, place, points);
    if (name) taken.push(name);
  }
  nameBorders(g, area, borders, points, taken);
}

/** Zero lines, the axes with their numbers and names, and the shapes at their ends. */
function drawAxes(g, { x, y, w, h }, place) {
  const { mean } = set.analysis;
  const [right, below] = [x + w, y + h];
  const zero = onPlot([0, 0]);
  line(g, [[x, zero[1]], [right, zero[1]]], paint.line, 1);
  line(g, [[zero[0], y], [zero[0], below]], paint.line, 1);
  line(g, [[x, y], [x, below], [right, below]], paint.edge, 1);
  g.font = "12px Plex";
  g.fillStyle = paint.quiet;
  g.textBaseline = "middle";
  // As many digits as the step has, which both axes share.
  const digits = Math.max(0, -Math.floor(Math.log10(plot.ticks[0][1] - plot.ticks[0][0]) + 1e-6)) || 0;
  for (const value of plot.ticks[0]) {
    const [at] = onPlot([value, 0]);
    line(g, [[at, below], [at, below + 5]], paint.edge, 1);
    g.textAlign = "center";
    if (Math.abs(at - place[0]) > COVERED[0]) g.fillText(written(value, digits), at, below + 17);
  }
  for (const value of plot.ticks[1]) {
    const at = onPlot([0, value])[1];
    line(g, [[x - 5, at], [x, at]], paint.edge, 1);
    g.textAlign = "right";
    if (Math.abs(at - place[1]) > COVERED[1]) g.fillText(written(value, digits), x - 10, at);
  }

  const { width, height, ...figures } = figureSize();
  // Dots alone need more between two shapes to be seen as two.
  const gap = set.edges ? 12 : 28;
  /** Where the shapes of an axis can be. */
  const rooms = [[x - 8, right + BESIDE - 8], [y - 8, PLOT.clientHeight - 8]];
  // The shapes at the ends can be larger than the mean.
  const [low, high] = around(mean, 0);
  const reach = [0, 1].map((k) => 2 * Math.max(...[mean, ...plot.ends.flat().map((end) => end.shape)].flat().map((p) => Math.abs(p[k] - (low[k] + high[k]) / 2))));
  const room = [width, height].map((size, axis) => Math.min(size, (rooms[axis][1] - rooms[axis][0] - 2 * gap) / 3));
  const k = Math.min(figures.k, room[0] / reach[0], room[1] / reach[1]);
  for (const axis of [0, 1]) {
    // From left to right and from top to bottom, with the mean between the ends.
    const ends = axis ? [...plot.ends[1]].reverse() : plot.ends[0];
    const at = ends.map(({ value }) => (axis ? onPlot([0, value])[1] : onPlot([value, 0])[0]));
    const places = spread([at[0], zero[axis], at[1]], room[axis] + gap, rooms[axis].map((v, i) => v + (i ? -1 : 1) * (room[axis] / 2)));
    [ends[0].shape, mean, ends[1].shape].forEach((shape, i) => {
      figure(g, shape, axis ? [16 + width / 2, places[i]] : [places[i], below + 34 + height / 2], k, i !== 1);
    });
  }

  axisName(g, 0, right, PLOT.clientHeight - 16);
  axisName(g, 1, x, y - 20);
}

/** Three places in a row, moved until they are at least so far from each other and between the
 *  first and the last that there can be. */
function spread([a, b, c], least, [first, last]) {
  a = Math.max(first, Math.min(a, b - least));
  b = Math.max(b, a + least);
  c = Math.min(last, Math.max(c, b + least));
  b = Math.min(b, c - least);
  return [Math.min(a, b - least), b, c];
}

/** The name of an axis and its share, to the left of a place. */
function axisName(g, axis, x, y) {
  const parts = [["600", paint.text, `PC${view.axes[axis] + 1}`], ["400", paint.quiet, `${written(100 * set.analysis.explained[view.axes[axis]], 1)}%`]];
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
function figure(g, at, [x, y], k, compared) {
  const { mean } = set.analysis;
  const [low, high] = around(mean, 0);
  const to = (p) => [x + (p[0] - (low[0] + high[0]) / 2) * k, y + (p[1] - (low[1] + high[1]) / 2) * k];
  if (compared) shape(g, set, mean.map(to), paint.edge, 0.75, 1.75);
  shape(g, set, at.map(to), paint.text, 1.25, 2.25, paint.curve, 1.5);
}

/** A closed line with a point every few pixels. */
function dense(corners) {
  return corners.flatMap((a, i) => {
    const b = corners[(i + 1) % corners.length];
    const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 6);
    return Array.from({ length: n }, (_, k) => [a[0] + ((b[0] - a[0]) * k) / n, a[1] + ((b[1] - a[1]) * k) / n]);
  });
}

const overlap = (a, b) => a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
const within = (a, { x, y, w, h }) => a[0] > x + 4 && a[1] > y - 16 && a[2] < x + w + 16 && a[3] < y + h - 4;

/** The name beside the ring, where it covers no point. Without a free place there is none: it
 *  is the title on the right. */
function nameSpecimen(g, area, place, points) {
  const name = clipped(set.specimens[view.specimen].name, FONT.bold, Math.min(220, area.w / 2));
  const w = widthOf(name, FONT.bold) + 4;
  // First to the right and above, away from the lines to the axes.
  const boxes = [0, -2, -1, -3, 1, 4, 2, 3].map((eighth) => beside(place, (eighth * Math.PI) / 4, 16, w, 18));
  const free = boxes.find((box) => within(box, area) && !points.some((p) => apart(box, p) < 5));
  if (!free) return null;
  g.font = FONT.bold;
  g.textAlign = "center";
  g.textBaseline = "middle";
  g.strokeStyle = paint.sheet;
  g.lineWidth = 4;
  const at = [name, (free[0] + free[2]) / 2, (free[1] + free[3]) / 2 + 0.5];
  g.strokeText(...at);
  g.fillStyle = paint.text;
  g.fillText(...at);
  return free;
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
  g.textAlign = "left";
  g.textBaseline = "middle";
  for (const border of borders) {
    // Only of the variables: without one there is a single group without a name.
    if (!border.name) continue;
    const font = border.sign !== null && by()?.taxon ? FONT.taxon : FONT.text;
    const name = clipped(border.name, font, 160);
    const w = widthOf(name, font) + 18;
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
    mark(g, border.sign, best[0] + 5, y, 4.5);
    g.font = font;
    g.fillStyle = paint.text;
    g.fillText(name, best[0] + 16, y + 0.5);
  }
}

/** The specimen under the pointer, as an index into the points of the plot. */
function under(x, y) {
  let [best, least] = [null, 10];
  plot?.groups.forEach((group) => {
    if (view.hidden.has(whose(group))) return;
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
  const s = set.specimens[plot.members[m]];
  const value = textOf(s, by());
  tip.replaceChildren(make("b", {}, s.name), ...(value ? [make(by().taxon ? "i" : "span", {}, value)] : []));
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
  if (was && !was.moved && was.m !== null) choose(set.specimens[plot.members[was.m]]);
}
function moveTo(e) {
  view.specimen = null;
  view.at = fromPlot(e.offsetX, e.offsetY);
  drawPlot();
  askShape();
}

// The shape there --------------------------------------------------------------------------

const askShape = latest(async () => {
  const now = set;
  if (!now || !still(now)) return;
  const canvas = $("#shape-box canvas");
  const request = {
    axes: view.axes,
    position: view.at,
    specimen: view.specimen,
    factor: view.factor,
    aspect: canvas.clientWidth / Math.max(1, canvas.clientHeight),
    // It stays with the chosen specimen, so that one sees it change.
    photograph: current().index,
  };
  const made = await ask("shape", now, { request });
  if (!still(now)) return;
  bent = { ...made, source: now.specimens[made.photograph?.specimen] ?? null };
  PAGE.classList.remove("waiting");
  drawShape();
  words();
});

function drawShape() {
  if (!bent) return;
  const g = context($("#shape-box canvas"));
  const k = g.w / (bent.high[0] - bent.low[0]);
  const to = ([x, y]) => [(x - bent.low[0]) * k, (y - bent.low[1]) * k];
  const picture = view.show.photograph && bent.photograph && usable() ? cutout(bent.source, bent.photograph.part) : null;
  if (view.show.grid && bent.grid) grid(g, bent.grid, to);
  if (picture) {
    paintSheet(g, picture.canvas, bent.photograph.grid, to);
    if (view.show.grid && bent.grid) gridLines(g, bent.grid, to, "rgba(31, 31, 31, 0.2)", 0.75);
  }
  const [at, mean] = [bent.shape.map(to), set.analysis.mean.map(to)];
  const landmarks = at.slice(0, set.landmarks.length);
  if (view.show.mean) shape(g, set, mean, DARK, 0.75, 1.75);
  casedWires(g, set, at, 1.75);
  for (const c of curvesOf(set, at)) casedCurve(g, c, 2);
  if (view.show.moved) {
    const moves = landmarks.map((p, i) => [mean[i], p]);
    // The wireframe must stay visible between them.
    const thin = crowded(moves.length);
    lines(g, moves, LIGHT, 5 * thin);
    lines(g, moves, paint["landmark-on-mount"], 2.5 * thin);
  }
  dots(g, landmarks, 3.5);
}

function words() {
  if (!bent) return;
  const s = view.specimen === null ? null : set.specimens[view.specimen];
  const factor = view.factor > 1 ? make("small", {}, `${view.factor}배로 과장`) : "";
  const room = $("#shape-head").clientWidth - 32;
  $("#shape-head h1").replaceChildren(...(s ? titleOf(s, by(), room) : ["이 자리의 형상"]), factor);
  const [x, y] = view.axes.map((axis, i) => `PC${axis + 1} ${written(view.at[i], 3)}`);
  $("#shape-head p").textContent = `${x}, ${y}, 평균과의 거리 ${written(bent.distance, 3)}`;
  const { name, lacks } = current();
  $("#lacks").hidden = !lacks;
  if (lacks) $("#lacks").replaceChildren(nameIn("b", name, FONT.bold, room), `: ${lacking[lacks]} 표본이라 분석에 없습니다.`);
  // The photograph of another specimen must not be taken for this one.
  const whose = view.show.photograph && bent.photograph && bent.source.index !== view.specimen;
  $("#whose").hidden = !whose;
  if (whose) {
    const name = clipped(bent.source.name, FONT.text, $("#shape-head").clientWidth - 220);
    $("#whose").textContent = `사진은 ${asObject(name)} 이 형상으로 휜 것`;
    $("#whose").title = name === bent.source.name ? "" : bent.source.name;
  }

  const { near, moves, lines } = listRooms();
  $("#close").style.gridTemplateColumns = `${near}px ${moves}px`;
  $("#nearest").style.setProperty("--lines", lines);
  $("#nearest").replaceChildren(
    ...bent.nearest
      .filter(([i]) => i !== view.specimen)
      .slice(0, 3)
      .map(([i, distance]) => {
        const other = set.specimens[i];
        const group = groupMark(other, by(), 0).slice(0, 1);
        const name = nameIn("b", other.name, FONT.bold, near - BESIDE_NAME, 2);
        const row = make("button", { className: "row" }, ...group, name, make("span", { className: "end" }, written(distance, 3)));
        row.addEventListener("click", () => choose(other));
        return row;
      }),
  );
  const moved = bent.moved.slice(0, 3).filter(([, distance]) => distance >= 0.0005);
  $("#moved").replaceChildren(
    ...moved.map(([i, distance]) => {
      const s = current();
      const short = clipped(code(s, i), FONT.bold, 0.4 * moves);
      const name = nameIn("span", short ? more(s, i) : meaning(s, i), FONT.text, moves - BESIDE_MOVED - widthOf(short, FONT.bold));
      return make("div", { className: "row" }, short ? make("b", {}, short) : null, make("span", { className: "quiet" }, name), make("span", { className: "end" }, written(distance, 3)));
    }),
  );
  if (!moved.length) {
    const curved = bent.distance >= 0.0005 && set.curves.some((c) => !c.closed);
    $("#moved").append(make("p", { className: "row quiet" }, curved ? "곡선만 다릅니다" : SAME));
  }
}

/** What stands beside the names in the lists: mark, number and gaps. */
const BESIDE_NAME = 80;
const BESIDE_MOVED = 72;
const SAME = "평균 형상 그대로입니다";
/** The width of both lists: the names of specimens get what those of landmarks do not need. The
 *  same for all positions, so that nothing jumps while one drags. */
function listRooms() {
  const all = $("#close").clientWidth - 24;
  const s = set.specimens[0];
  const needed = s.landmarks.map((_, i) => widthOf(code(s, i), FONT.bold) + widthOf(code(s, i) ? more(s, i) : meaning(s, i), FONT.text));
  const moves = Math.floor(Math.min(all / 2, Math.max(widthOf("많이 움직인 곳", FONT.group) + 24, widthOf(SAME, FONT.text) + 24, ...needed.map((w) => w + BESIDE_MOVED))));
  const near = all - moves;
  const long = set.specimens.some((s) => widthOf(s.name, FONT.bold) > near - BESIDE_NAME);
  return { near, moves, lines: long ? 2 : 1 };
}

// --------------------------------------------------------------------------------------------

export function refresh() {
  const next = state.set.analysis ? state.set : null;
  if (set !== next) {
    [set, plot, bent, near] = [next, null, null, null];
    $("#tip").hidden = true;
    // What is there is of another set.
    PAGE.classList.add("waiting");
    Object.assign(view, fresh());
    if (set) {
      sortBy(set, "space", set.grouping);
      axesPanel();
      const layers = { photograph: set.specimens.some((s) => s.picture), grid: !set.solid };
      for (const [layer, there] of Object.entries(layers)) $(`#layers [data-layer=${layer}]`).hidden = !there;
    }
  }
  PAGE.classList.toggle("without", !set);
  $("#space .nothing").textContent = state.set.specimens.length ? state.set.why ?? "" : "표본이 없습니다.";
  if (!set) return;
  // The table may have been changed.
  coloursPanel();
  if (current().analysed) view.specimen = current().index;
  // One that is not in the analysis has no shape to show: then it is the mean.
  else if (view.specimen !== null) Object.assign(view, { specimen: null, at: [0, 0] });
  askPlot();
}
export function changed(what, s) {
  if (PAGE.hidden) return;
  if (what === "chosen" || (what === "table" && s === state.set)) refresh();
  if (!plot || !bent) return;
  if (what === "repaint") drawPlot();
  if (what === "repaint" || (what === "picture" && s === bent.source)) drawShape();
}
export function resized() {
  askPlot();
}
/** For the self-test. */
export const inside = {
  box,
  /** Where the numbers of the axes are, or the number of the position instead of them. */
  numbers: () => {
    const { x, y, h } = box();
    const place = onPlot(view.at);
    const [across, up] = plot.ticks.map((ticks, k) =>
      ticks.map((v) => onPlot([v, v])[k]).map((at) => (Math.abs(at - place[k]) > COVERED[k] ? at : place[k])),
    );
    return [...across.map((at) => [at, y + h + 17]), ...up.map((at) => [x - 24, at])];
  },
  borders: () => plot.groups.map((group) => group[view.edge].map(onPlot)),
  onPlot: (m) => onPlot(plot.points[m]),
  points: () => plot?.points.length ?? 0,
  ready: () => Boolean(bent && (!bent.photograph || cutout(bent.source, bent.photograph.part))),
};
