// Placing landmarks and curves on a photograph or a model: the tools, the pointer, the keys
// and the page around the canvas. What is on the canvas is in plate.js.

import { $, $$, ask, boxes, choice, choose, code, current, digits, known, label, latest, make, meaning, more, placed, report, reveal, ring, setCounts, short, state, stepper, touch, untraced, written } from "./state.js";
import { CANVAS, PAGE, canPlace, draw, fitAgain, flat, forget, frameAt, frames, hand, inFrame, inPlane, is3d, isClosed, isHidden, onPaint, onPicture, onScreen, percent, scaleBar, show, solid, target, under } from "./plate.js";
import { back, next as nextSet, remember } from "./history.js";
import { during, guard, refused } from "./saving.js";
import { FONT, nameIn, putName, widthOf } from "./names.js";
import { shortage } from "./library.js";
import { multiply, transpose, turn } from "./surface.js";
import { repaint, unwatch, watch } from "./tiles.js";

const LIST = $("#points");
const STRIP = $("#strip");

// Changes ------------------------------------------------------------------------------

/** Where a point is kept: a landmark or a point of a curve of a specimen. */
const spotInHand = () =>
  hand.tool === "curve"
    ? { s: current(), curve: hand.curve, point: hand.point }
    : { s: current(), landmark: hand.landmark };
const at = ({ s, landmark, curve, point }) => (landmark === undefined ? s.traces[curve][point] : s.landmarks[landmark]);

/** Why something cannot be changed, at length and in short. The bar below the canvas says so. */
let refusal = null;
function tellWhy(...why) {
  refusal = why.length ? why : null;
  hintFor = footFor = "";
  draw();
}
/** Whether nothing can be changed here. */
const fixed = (set = state.set) => refused(set, tellWhy);

/** Every way to move a point ends here. None is put beside a picture, but one that lies there
 *  already does not jump. */
function put(spot, p, kind, within) {
  const { s, landmark, curve, point } = spot;
  const old = at(spot);
  if (s.picture) p = p.map((v, k) => Math.min(Math.max(s.picture[k], old?.[k] ?? 0), Math.max(Math.min(0, old?.[k] ?? 0), v)));
  if (String(p) === String(old)) return;
  remember(s, kind, within);
  if (landmark === undefined) {
    s.traces[curve][point] = p;
  } else {
    s.landmarks[landmark] = p;
    s.absent[landmark] = false;
  }
  touch(s);
}

/** Raised by every change that an older answer about the surface must not overwrite. */
let turnOf = 0;
/** The place on the surface that is asked for, until the answer is there. */
let aimed = null;
/** Moves a landmark to the surface below a place of a view. Only the newest place is looked
 *  up. */
const slide = latest(async (aim) => {
  try {
    const p = aim.turn === turnOf && (await pick(aim.spot.s, aim.frame, aim.at));
    if (p && aim.turn === turnOf) put(aim.spot, p, aim.kind, aim.within);
  } finally {
    if (aimed === aim) aimed = null;
  }
});
function aimAt(aim) {
  const { spot, frame, kind, within } = aim;
  if (!spot.s.model) return put(spot, inPlane(frame, spot.s, at(spot), aim.at), kind, within);
  aimed = { turn: turnOf, ...aim };
  during(slide(aimed));
}
const pick = (s, frame, [x, y]) => ask("pick", s.set, { specimen: s.index, ...frame.camera.ray(x - frame.x, y - frame.y) });

function takeBack(again) {
  // What the pointer holds would be put where it was not.
  if (hand.held) return;
  const set = nextSet(again);
  if (!set || fixed(set)) return;
  turnOf++;
  const s = back(again);
  if (!s) return;
  if (s !== current()) choose(s);
  // A set without a list of landmarks has as many as were placed.
  hand.landmark = Math.max(0, Math.min(hand.landmark, s.landmarks.length - 1));
  touch(s);
}
export const undo = () => takeBack(false);
export const redo = () => takeBack(true);

function remove() {
  const s = current();
  if (hand.tool === "curve" || !s.landmarks[hand.landmark] || fixed()) return;
  turnOf++;
  remember(s);
  if (s.set.free) {
    s.landmarks.splice(hand.landmark, 1);
    s.absent.splice(hand.landmark, 1);
    hand.landmark = Math.max(0, hand.landmark - 1);
  } else {
    s.landmarks[hand.landmark] = null;
  }
  touch(s);
}

function setAbsent(s, i, absent) {
  if (fixed()) return;
  turnOf++;
  remember(s);
  s.absent[i] = absent;
  hand.landmark = i;
  hand.tool = "landmark";
  const next = s.landmarks.findIndex((p, k) => !p && !s.absent[k]);
  if (absent && next >= 0) hand.landmark = next;
  touch(s);
  showRow(hand.landmark);
}

// The bar below the canvas --------------------------------------------------------------

let hintFor = "";
let footFor = "";
/** What a click will do, zoom and scale. */
function foot(wait) {
  const s = current();
  const next = target();
  // The button must not be replaced between pressing and releasing the mouse.
  const key = [s.set.id, s.index, s.problem, hand.tool, hand.curve, next, hand.landmark, s.landmarks.length, s.absent.join(), CANVAS.clientWidth].join();
  const longest = CANVAS.clientWidth < 620 ? 70 : 120;
  const { width, text } = wait ? { width: 0, text: "" } : scaleBar(longest);
  zoomText(`${Math.round(percent())}%`);
  const scaleless = is3d() && solid.perspective;
  const now = [key, wait, width, text, scaleless].join();
  if (now === footFor) return;
  footFor = now;
  if (key !== hintFor || wait) {
    hintFor = wait ? "" : key;
    const why = refusal?.map((text) => make("span", { className: "alert" }, text));
    $("#hint").replaceChildren(...(why ? [why[0]] : wait ? [wait] : hint(s, next)));
  }
  $("#scale span").style.width = `${width}px`;
  $("#scale small").textContent = text;
  // In perspective it would be right for one depth only. Its room stays, so that nothing moves.
  $("#scale").style.visibility = scaleless ? "hidden" : "";
  // As wide as its longest bar, so that nothing moves while one zooms.
  $("#scale").style.width = `${longest + 10 + widthOf(text, FONT.small)}px`;
  makeRoom(Boolean(wait) && !refusal);
  if (refusal && tight()) {
    $("#hint").firstChild.textContent = refusal[1];
    makeRoom(false);
  }
}
/** Whether there is more to say in the bar than there is room for. */
const tight = () => $("#hint").scrollWidth > $("#hint").clientWidth;
let zoomText = () => {};

/** What matters less than the landmark and its button goes until the rest has room, and all
 *  of it: first the long name, then the scale, then what to do. */
function makeRoom(alone) {
  const [words, scale] = [$("#hint"), $("#scale")];
  const parts = [...$$(".what", words), scale, ...$$(".more", words)];
  for (const part of parts) part.hidden = alone;
  for (const part of parts) if (tight()) part.hidden = true;
  // What is wrong is cut off rather than left out; the library has all of it.
  words.classList.remove("tight");
  words.classList.toggle("tight", tight());
}

function hint(s, next) {
  const button = (text, i, absent) => {
    const button = make("button", { className: "button" }, text);
    button.addEventListener("click", () => setAbsent(s, i, absent));
    return button;
  };
  const quiet = (text) => make("span", { className: "quiet more" }, text);
  const name = (i) => [
    nameIn("b", label(s, i), FONT.bold, 120),
    more(s, i) ? make("span", { className: "what" }, nameIn("span", more(s, i), FONT.text, 170)) : "",
  ];
  if (hand.tool === "curve") return [isClosed(s, hand.curve) ? "흰 선은 찍은 윤곽, 파란 선은 복원한 윤곽" : "흰 점을 끌어 곡선을 고치세요"];
  const absent = s.absent.filter(Boolean).length;
  if (s.absent[hand.landmark]) return [...name(hand.landmark), quiet("없는 점"), button("다시 찍기", hand.landmark, false)];
  // Why there is nothing to see below the landmarks.
  const problem = s.problem ? make("span", { className: "alert problem", title: s.problem }, s.problem) : null;
  if (problem && (next === null || hand.tool === "select")) return [problem];
  if (hand.tool === "select") return [placed(s) ? "랜드마크를 끌어 옮기세요" : "찍은 랜드마크가 없습니다"];
  if (!canPlace(s)) return ["모델이 없어 새로 찍을 수 없습니다"];
  if (next === null) {
    if (absent) return [`${placed(s)}개를 찍었고 ${absent}개는 없는 점입니다`];
    return ["랜드마크를 모두 찍었습니다", untraced(s) ? quiet("찍지 않은 곡선이 있습니다") : ""];
  }
  const what = is3d() ? "모델을" : s.picture ? "사진을" : "그림을";
  const words = [ring(), ...name(next), problem ?? quiet(`${what} 눌러 찍으세요`)];
  return s.set.free ? words : [...words, button("없는 점으로 두기", next, true)];
}

// The panel on the right ------------------------------------------------------------------

const axesOf = () => (is3d() ? ["x", "y", "z"] : ["x", "y"]);
const ROW = 28;
/** Above the first row. */
const ABOVE = 4;
/** Only the rows in sight are there. They stay as long as they are, so that one can press
 *  them while something changes. */
let rows = new Map();
let rowsFor = "";

function makeRow(i, axes) {
  const span = (className) => make("span", { className });
  const row = make("button", { className: "row" }, make("span", { className: "no quiet" }, String(i + 1)), span("code"), span("what quiet"));
  row.append(...axes.map(() => span("at")), span("state"));
  row.style.top = `${ROW * i}px`;
  row.setAttribute("role", "option");
  row.addEventListener("click", () => select(i));
  return row;
}

/** As many digits as there is room for, and the width of the names. */
let columns = { digits: 0, code: 0, what: 0 };
function measure(s, axes) {
  const all = s.landmarks.flatMap((p) => p ?? []);
  let n = digits(s);
  const longest = () => all.reduce((most, v) => Math.max(most, written(v, n).length), 6);
  let most = longest();
  while (n > 0 && n <= 8 && most > 10) {
    n--;
    most = longest();
  }
  // All digits have one width.
  const width = Math.ceil(7.8 * most) + 6;
  LIST.parentElement.style.setProperty("--at", `${width}px`);
  const names = s.landmarks.map((_, i) => i);
  const widest = (text, font) => names.reduce((most, i) => Math.max(most, widthOf(text(i), font)), 0);
  const codes = widest((i) => code(s, i), FONT.bold);
  const code_ = codes ? Math.max(32, Math.min(72, Math.ceil(codes) + 8)) : 0;
  const room = LIST.clientWidth - 52 - code_ - axes.length * width;
  // A name that is cut off says less than none.
  const said = widest((i) => more(s, i), FONT.text) <= room;
  // Then the short ones may take what the others leave.
  columns = { digits: n, code: said || !codes ? code_ : code_ + Math.max(0, room), what: said ? room : codes ? 0 : room };
  LIST.style.setProperty("--code", `${columns.code}px`);
}

function list() {
  const s = current();
  const axes = axesOf();
  measure(s, axes);
  const none = !s.landmarks.length;
  const count = s.set.free ? String(placed(s)) : `${placed(s)}/${s.landmarks.length}`;
  $("#points-head").replaceChildren(
    make("h2", {}, "랜드마크"),
    make("span", { className: short(s) ? "alert" : "quiet" }, none ? "" : count),
    ...(none ? [] : axes).map((a) => make("span", { className: "at" }, a)),
  );
  $("#points .empty").hidden = !none;
  const key = [s.set.id, axes, s.landmarks.length].join();
  if (key !== rowsFor) {
    rowsFor = key;
    rows.clear();
    $("#points .all").replaceChildren();
    $("#points .all").style.height = `${ROW * s.landmarks.length}px`;
    LIST.style.paddingBottom = "";
    LIST.scrollTop = 0;
  }
  fill();
}

/** Makes the rows in sight, and writes into them. */
function fill() {
  const s = current();
  const axes = axesOf();
  const next = target();
  const first = Math.max(0, Math.floor((LIST.scrollTop - ABOVE) / ROW) - 2);
  const last = Math.min(s.landmarks.length, Math.ceil((LIST.scrollTop + LIST.clientHeight) / ROW) + 2);
  for (const [i, row] of rows) {
    // One with the focus must not lose it.
    if ((i >= first && i < last) || row === document.activeElement) continue;
    row.remove();
    rows.delete(i);
  }
  for (let i = first; i < last; i++) {
    const p = s.landmarks[i];
    if (!rows.has(i)) {
      const row = makeRow(i, axes);
      const after = [...rows].filter(([k]) => k > i).sort(([a], [b]) => a - b)[0]?.[1] ?? null;
      $("#points .all").insertBefore(row, after);
      rows.set(i, row);
    }
    const row = rows.get(i);
    const parts = [...row.children];
    putName(parts[1], code(s, i), FONT.bold, columns.code - 4);
    putName(parts[2], columns.what ? more(s, i) : "", FONT.text, columns.what);
    if (!columns.what) row.title = meaning(s, i);
    axes.forEach((_, k) => (parts[3 + k].textContent = p ? written(p[k], columns.digits) : ""));
    const missing = parts[3 + axes.length];
    missing.className = s.absent[i] ? "state quiet" : "state short";
    if (s.absent[i]) missing.textContent = "없는 점";
    else if (!p) missing.replaceChildren(ring(), i === next ? "찍을 차례" : "안 찍음");
    row.classList.toggle("missing", !p);
    row.setAttribute("aria-selected", String(i === hand.landmark && hand.tool !== "curve"));
  }
}
function showRow(i) {
  reveal(LIST, current().landmarks.length, (i) => [ABOVE + ROW * i, ABOVE + ROW * (i + 1)], i);
  fill();
}

/** The fields, each with the point that it was filled for: another one may be in hand by the
 *  time that the user leaves it. */
let fields = [];
let why = "";
function chosen() {
  const s = current();
  const axes = axesOf();
  if (fields.length !== axes.length) {
    fields = axes.map((axis, k) => {
      const input = make("input", { autocomplete: "off", spellcheck: false });
      const field = { input, spot: null, box: make("label", { className: "field number" }, make("span", { className: "quiet" }, axis), input) };
      guard(input, () => state.set, tellWhy);
      input.addEventListener("change", () => typed(field, k));
      input.addEventListener("blur", () => current() && chosen());
      input.addEventListener("keydown", (e) => e.key === "Enter" && input.blur());
      return field;
    });
    $("#chosen .fields").replaceChildren(...fields.map((f) => f.box));
  }
  // Until the first one is placed there is nothing to say.
  $("#chosen").hidden = hand.tool !== "curve" && !s.landmarks.length;
  const spot = spotInHand();
  const p = at(spot);
  const texts = axes.map((_, k) => (p ? written(p[k], digits(s)) : ""));
  fields.forEach((f, k) => {
    if (f.input === document.activeElement) return;
    f.spot = spot;
    f.input.disabled = !p;
    f.input.readOnly = Boolean(s.set.refused);
    f.input.value = texts[k];
  });
  $("#chosen .fields").classList.toggle("three", axes.length === 3);
  $("#chosen .fields").classList.toggle("stacked", texts.some((t) => t.length > 8));
  $("#chosen .alert").textContent = why;

  const [title, words] =
    hand.tool === "curve"
      ? [s.set.curves[hand.curve].name, `점 ${hand.point + 1}/${s.traces[hand.curve].length}`]
      : [label(s, hand.landmark), more(s, hand.landmark)];
  const room = $("#chosen").clientWidth - 32 - 70;
  putName($("#chosen h2"), title, FONT.group, words ? Math.min(widthOf(title, FONT.group), 0.6 * room) : room);
  putName($("#chosen .head span"), words, FONT.text, room - widthOf($("#chosen h2").textContent, FONT.group) - 8);
  $("#erase").hidden = hand.tool === "curve";
  $("#erase").disabled = !p;
}

function typed({ input, spot }, k) {
  const text = input.value.trim().replace(/−/g, "-");
  const [value, end] = [Number(text), spot.s.picture?.[k]];
  const p = at(spot);
  why = "";
  if (!p || !text || !known(spot.s.set) || fixed(spot.s.set)) return chosen();
  if (!Number.isFinite(value)) why = "숫자로 적어야 합니다.";
  else if (spot.s.picture && (value < 0 || value > end)) why = `사진 안의 ${"xy"[k]}는 0부터 ${end}까지입니다.`;
  if (why) return chosen();
  turnOf++;
  put(spot, p.map((v, i) => (i === k ? value : v)));
}

/** The rows of the curves stay too, so that their buttons can be pressed again and again. */
let curveRows = [];
function makeCurves(set) {
  curveRows = set.curves.map(({ name, closed }, c) => {
    const [what, low, high] = closed ? ["하모닉", 1, 40] : ["준랜드마크", 2, 200];
    // Beside its name there is room for the buttons and for what is said of it.
    const pick = make("button", {}, nameIn("span", name, FONT.text, closed ? 110 : 120));
    const take = () => {
      if (!current().traces[c].length) return;
      if (hand.curve !== c) Object.assign(hand, { curve: c, point: 0 });
      setTool("curve");
    };
    pick.addEventListener("click", take);
    const step = make("span", { className: "stepper" });
    const count = () => (closed ? current().harmonics : set.counts)[c];
    const text = stepper(step, what, (by) => {
      const s = current();
      const value = Math.max(low, Math.min(high, count() + by));
      take();
      if (value === count() || (!closed && fixed(set))) return;
      remember(s, `count ${c}`);
      const changed = (counts) => counts.map((n, i) => (i === c ? value : n));
      if (closed) s.harmonics = changed(s.harmonics);
      else setCounts(set, changed(set.counts));
      touch(s);
    });
    // The harmonics are those of its outline, but semi-landmarks have one number for all specimens.
    const beside = make("span");
    const row = make("div", { className: "row" }, pick, beside, step);
    const update = () => {
      const there = current().traces[c].length > 0;
      pick.disabled = !there;
      step.hidden = closed && !there;
      beside.className = there ? "quiet" : "alert";
      beside.textContent = !there ? "안 찍음" : closed ? what : "";
      text(String(count()));
      row.setAttribute("aria-selected", String(hand.tool === "curve" && c === hand.curve));
    };
    return { row, update };
  });
  $("#curves > :last-child").replaceChildren(...curveRows.map((r) => r.row));
  $("#curves small").hidden = !set.curves.some((c) => !c.closed);
}

/** Everything around the canvas, and the canvas. */
function page() {
  const s = current();
  const solidNow = is3d();
  const curves = !solidNow && s.set.curves.length > 0;
  const traced = s.traces.findIndex((t) => t.length);
  if (hand.tool === "curve" && !s.traces[hand.curve]?.length) {
    Object.assign(hand, traced < 0 || !curves ? { tool: "landmark" } : { curve: traced, point: 0 });
  }
  for (const button of $$("#tools [data-tool]")) {
    button.setAttribute("aria-pressed", String(button.dataset.tool === hand.tool));
    if (button.dataset.tool !== "curve") continue;
    button.hidden = !curves;
    button.disabled = traced < 0;
  }
  $("#curves").hidden = !curves;
  $("#show-curves").hidden = !s.set.curves.some((c) => !c.closed);
  $("#show-wire").hidden = !s.set.edges;
  // Four small views have the number of what is in hand anyway, and room for no others.
  $("#show-numbers").hidden = solidNow && solid.four;
  $("#projection").hidden = $("#views").hidden = !solidNow;
  $("#fit").title = solidNow ? "처음 방향으로" : "창에 맞춤";
  $("#fit").setAttribute("aria-label", $("#fit").title);
  curveRows.forEach((r) => r.update());
  cursor(false);
  chosen();
  list();
  draw();
}
const cursor = (over) => (CANVAS.style.cursor = over ? "move" : hand.tool === "landmark" && target() !== null ? "crosshair" : "default");

function setTool(name) {
  hand.tool = name;
  page();
}
function select(i) {
  hand.landmark = i;
  why = "";
  if (hand.tool === "curve") hand.tool = "select";
  page();
  showRow(i);
}

// The strip on the left --------------------------------------------------------------------

function caption(s, tile, room) {
  const [name, count] = tile.lastChild.children;
  const missing = shortage(s);
  count.replaceChildren(missing ?? "");
  const width = missing ? widthOf(missing.textContent, FONT.text) + 18 : 0;
  putName(name, s.name, s === current() ? FONT.bold : FONT.text, room - width);
}

const captionRoom = () => STRIP.clientWidth - 13;

let stripOf = null;
function strip() {
  const { specimens } = state.set;
  const box = $("#strip .tiles");
  if (stripOf !== state.set) {
    stripOf = state.set;
    STRIP.scrollTop = 0;
    for (const tile of box.children) unwatch(STRIP, tile.firstChild);
    box.replaceChildren(
      ...specimens.map((s) => {
        const tile = make("button", { className: "tile" }, make("canvas"), make("span", { className: "line" }, make("span"), make("span")));
        tile.addEventListener("click", () => choose(s));
        watch(STRIP, tile.firstChild, s);
        return tile;
      }),
    );
  }
  // Read once: after each caption it would have to be laid out anew.
  const room = captionRoom();
  specimens.forEach((s, i) => {
    const tile = box.children[i];
    tile.setAttribute("aria-selected", String(s === current()));
    caption(s, tile, room);
  });
  reveal(STRIP, specimens.length, boxes(STRIP, box.children), current().index);
}

// Pointer and keys -----------------------------------------------------------------------

let holds = 0;
function press(e) {
  if (!current()) return;
  const [x, y] = [e.offsetX, e.offsetY];
  // What is typed belongs to the point that was in hand until now.
  if (document.activeElement !== CANVAS) document.activeElement?.blur();
  const s = current();
  const found = e.button === 0 ? under(x, y) : null;
  const held = { ...found, id: ++holds, button: e.button, x, y, from: [x, y], moved: false, frame: is3d() ? frameAt(x, y) : null };
  if (found) {
    if (found.landmark === undefined) {
      Object.assign(hand, found);
      page();
    } else {
      select(found.landmark);
    }
    held.spot = spotInHand();
    const p = at(held.spot);
    const [u, v] = held.frame ? inFrame(held.frame, s, p) : onScreen(p);
    held.offset = [u - x, v - y];
  }
  hand.held = held;
  hand.pointer = [x, y];
  CANVAS.setPointerCapture(e.pointerId);
  if (e.button === 1) e.preventDefault();
  draw();
}

function move(e) {
  if (!current()) return;
  const [x, y] = [e.offsetX, e.offsetY];
  const { held } = hand;
  hand.pointer = [x, y];
  if (!held) {
    const found = under(x, y);
    hand.over = found?.landmark ?? null;
    cursor(found);
    return draw();
  }
  if (!held.moved && Math.hypot(x - held.from[0], y - held.from[1]) < 4) return;
  held.moved = true;
  if (held.spot && fixed()) return;
  if (held.spot) {
    const to = [x + held.offset[0], y + held.offset[1]];
    const step = { spot: held.spot, kind: `drag ${held.id}`, within: Infinity };
    if (held.frame) aimAt({ ...step, frame: held.frame, at: to });
    else put(held.spot, onPicture(...to), step.kind, step.within);
  } else {
    const [dx, dy] = [x - held.x, y - held.y];
    if (!held.frame) {
      flat.at = [flat.at[0] + dx, flat.at[1] + dy];
      flat.fitted = false;
    } else if (held.button === 0) {
      const { side, camera } = held.frame;
      const k = 3 / Math.min(camera.width, camera.height);
      // As it looks in this view; the other views follow.
      const by = multiply(transpose(side), multiply(turn(dx * k, dy * k), side));
      solid.rotation = multiply(by, solid.rotation);
    } else {
      solid.pan = [solid.pan[0] + dx, solid.pan[1] + dy];
    }
  }
  Object.assign(held, { x, y });
  draw();
}

function release(e) {
  const was = hand.held;
  letGo();
  if (!was || was.moved || was.button !== 0 || was.spot || hand.tool !== "landmark") return;
  const i = target();
  if (i === null) return;
  if (!fixed()) during(place(current(), i, was.frame, [e.offsetX, e.offsetY]));
}
/** Places a landmark where the canvas was pressed. */
async function place(s, i, frame, at) {
  const now = turnOf;
  let p = null;
  if (frame) {
    p = await pick(s, frame, at).catch(report);
  } else {
    const on = onPicture(...at);
    if (!s.picture || on.every((v, k) => v >= 0 && v <= s.picture[k])) p = on;
  }
  if (!p || s !== current() || now !== turnOf) return;
  // An earlier click may have been answered meanwhile.
  hand.landmark = s.landmarks[i] ? target() ?? i : i;
  put({ s, landmark: hand.landmark }, p);
  showRow(hand.landmark);
}
function letGo() {
  hand.held = null;
  draw();
}

function zoomAt(x, y, factor) {
  if (!current()) return;
  if (is3d()) {
    const before = solid.zoom;
    solid.zoom = Math.min(40, Math.max(0.2, before * factor));
    const f = frameAt(x, y);
    const from = [x - f.x - f.camera.width / 2, y - f.y - f.camera.height / 2];
    solid.pan = solid.pan.map((v, k) => from[k] - ((from[k] - v) * solid.zoom) / before);
  } else {
    const p = onPicture(x, y);
    const { whole } = flat;
    const [least, most] = current().picture ? [Math.min(0.1, whole / 4), Math.max(32, 8 * whole)] : [whole / 10, whole * 40];
    flat.zoom = Math.min(most, Math.max(least, flat.zoom * factor));
    flat.at = [x - p[0] * flat.zoom, y - p[1] * flat.zoom];
    flat.fitted = false;
  }
  draw();
}

const STEPS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
export function key(e) {
  // The pointer has something else in hand by now.
  if (hand.held || !current()) return;
  const step = STEPS[e.key];
  const spot = spotInHand();
  const p = at(spot);
  if (step && p) {
    e.preventDefault();
    if (fixed()) return;
    const by = step.map((v) => v * (e.shiftKey ? 10 : 1));
    const kind = `arrows ${[spot.landmark, spot.curve, spot.point]}`;
    if (is3d()) {
      // Several steps may be taken before the first is answered.
      const going = aimed?.kind === kind && aimed.spot.s === spot.s && aimed.turn === turnOf ? aimed : null;
      const frame = going?.frame ?? frames()[0];
      const from = going?.at ?? inFrame(frame, spot.s, p);
      aimAt({ spot, frame, at: from.map((v, k) => v + by[k]), kind });
    } else {
      put(spot, p.map((v, k) => v + by[k] * spot.s.step), kind);
    }
  } else if (e.key === "Delete" || e.key === "Backspace") {
    remove();
  } else if (e.key === "PageUp" || e.key === "PageDown") {
    e.preventDefault();
    leaf(e.key === "PageUp" ? -1 : 1);
  }
}

/** To the next or previous specimen, if there is one. */
export function leaf(by) {
  const next = state.set.specimens[current().index + by];
  if (next) choose(next);
}

// -----------------------------------------------------------------------------------------

export function start() {
  onPaint(foot);
  for (const button of $$("#tools [data-tool]")) button.addEventListener("click", () => setTool(button.dataset.tool));
  $("#erase").addEventListener("click", remove);
  LIST.addEventListener("scroll", () => current() && fill());
  for (const box of $$("#shown input")) {
    box.addEventListener("change", () => {
      show[box.dataset.show] = box.checked;
      draw();
    });
  }
  const fold = (narrow) => {
    PAGE.classList.toggle("narrow", narrow);
    $("#fold span").textContent = narrow ? "띠 펴기" : "띠 접기";
  };
  fold(false);
  $("#fold").addEventListener("click", () => {
    fold(!PAGE.classList.contains("narrow"));
    resized();
  });
  choice($("#projection"), [[false, "직교"], [true, "원근"]], false, (perspective) => {
    solid.perspective = perspective;
    draw();
  });
  choice($("#views"), [[false, "한 뷰"], [true, "네 뷰"]], false, (four) => {
    solid.four = four;
    forget();
    page();
  });
  const middle = () => [CANVAS.clientWidth / 2, CANVAS.clientHeight / 2];
  zoomText = stepper($("#zoom"), "배율", (by) => zoomAt(...middle(), 1.25 ** by));
  $("#fit").addEventListener("click", () => {
    if (is3d()) Object.assign(solid, { rotation: turn(0, 0), zoom: 1, pan: [0, 0] });
    else fitAgain();
    draw();
  });
  CANVAS.addEventListener("pointerdown", press);
  CANVAS.addEventListener("pointermove", move);
  CANVAS.addEventListener("pointerup", release);
  CANVAS.addEventListener("pointercancel", letGo);
  CANVAS.addEventListener("lostpointercapture", letGo);
  CANVAS.addEventListener("pointerleave", () => {
    hand.pointer = hand.over = null;
    draw();
  });
  CANVAS.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      // Lines and pages instead of pixels, depending on the mouse and the system.
      const pixels = e.deltaY * [1, 16, 400][e.deltaMode];
      zoomAt(e.offsetX, e.offsetY, Math.exp(-pixels * (e.ctrlKey ? 0.01 : 0.0015)));
    },
    { passive: false },
  );
}

let curvesFor = null;
/** For another specimen: with the first landmark that is missing in hand, if one is. */
export function refresh() {
  const s = current();
  forget();
  Object.assign(hand, { held: null, over: null, point: 0 });
  why = "";
  PAGE.classList.toggle("without", !s);
  if (!s) return;
  if (curvesFor !== s.set) {
    curvesFor = s.set;
    makeCurves(s.set);
  }
  // Another one lies elsewhere on its picture.
  fitAgain();
  if (hand.landmark >= s.landmarks.length) hand.landmark = 0;
  const missing = s.landmarks.findIndex((p, i) => !p && !s.absent[i]);
  if (missing >= 0) hand.landmark = missing;
  strip();
  page();
  // An import can end while somebody types: that was meant for the point before.
  if (fields.some((f) => f.input === document.activeElement)) document.activeElement.blur();
  showRow(hand.landmark);
}

/** Puts in the coordinate that is being written, and its field stays in hand. */
export function putIn() {
  const field = fields.find((f) => f.input === document.activeElement);
  field?.input.blur();
  field?.input.focus();
}

export function changed(what, s) {
  if (PAGE.hidden || what === "library" || what === "status") return;
  if (what === "chosen") return refresh();
  // A name that was still being written when this screen was opened.
  if (what === "table") return s === stripOf && strip();
  repaint(s);
  if (!current()) return;
  if (what !== "specimen") {
    if (!s || s === current()) draw();
    return;
  }
  if (s === current()) page();
  if (s.set === stripOf) caption(s, $("#strip .tiles").children[s.index], captionRoom());
}
export function resized() {
  if (!current()) return;
  // The old places in the lists would cut an item in two.
  LIST.scrollTop = STRIP.scrollTop = 0;
  strip();
  page();
  showRow(hand.landmark);
}
/** For the self-test. */
export const inside = { frames, solid, flat, onScreen, inFrame, inPlane, isHidden };
