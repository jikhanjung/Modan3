// Placing landmarks and curves on a photograph or a scan: the tools, the pointer, the keys
// and the page around the canvas. What is on the canvas is in plate.js.

import { $, $$, choice, choose, code, current, data, digits, invoke, latest, make, meaning, placed, report, reveal, ring, sets, setCounts, short, state, stepper, touch, written } from "./state.js";
import { CANVAS, OUTLINE, PAGE, draw, flat, forget, frameAt, frames, hand, inFrame, is3d, isHidden, onPaint, onPicture, onScreen, scaleBar, show, solid, target, under } from "./plate.js";
import { back, remember } from "./history.js";
import { paintTile, shortage } from "./library.js";
import { multiply, transpose, turn } from "./surface.js";

const LIST = $("#points");

// Changes ------------------------------------------------------------------------------

/** Where a point is kept: a landmark or a point of a curve of a specimen. */
const spotInHand = () =>
  hand.tool === "curve"
    ? { s: current(), curve: hand.curve, point: hand.point }
    : { s: current(), landmark: hand.landmark };
const at = ({ s, landmark, curve, point }) => (landmark === undefined ? s.traces[curve][point] : s.landmarks[landmark]);

/** Every way to move a point ends here. A photograph has no points beside it. */
function put(spot, p, kind, within) {
  const { s, landmark, curve, point } = spot;
  if (s.photo !== undefined) p = p.map((v, k) => Math.min(data.picture[k], Math.max(0, v)));
  if (String(p) === String(at(spot))) return;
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
/** Moves a landmark of a scan to the surface below a place of a view. Only the newest place
 *  is looked up. */
const slide = latest(async (aim) => {
  try {
    const p = aim.turn === turnOf && (await pick(aim.spot.s, aim.frame, aim.at));
    if (p && aim.turn === turnOf) put(aim.spot, p, aim.kind, aim.within);
  } finally {
    if (aimed === aim) aimed = null;
  }
});
function aimAt(aim) {
  aimed = { turn: turnOf, ...aim };
  slide(aimed);
}
const pick = (s, frame, [x, y]) => invoke("pick", { scan: s.scan, ...frame.camera.ray(x - frame.x, y - frame.y) });

function takeBack(again) {
  // What the pointer holds would be put where it was not.
  if (hand.held) return;
  turnOf++;
  const s = back(again);
  if (!s) return;
  if (s !== current()) choose(s);
  // A file from outside has as many landmarks as were placed.
  hand.landmark = Math.max(0, Math.min(hand.landmark, s.landmarks.length - 1));
  touch(s);
}
export const undo = () => takeBack(false);
export const redo = () => takeBack(true);

function remove() {
  const s = current();
  if (hand.tool === "curve" || !s.landmarks[hand.landmark]) return;
  turnOf++;
  remember(s);
  if (s.set === "file") {
    s.landmarks.splice(hand.landmark, 1);
    s.absent.splice(hand.landmark, 1);
    hand.landmark = Math.max(0, hand.landmark - 1);
  } else {
    s.landmarks[hand.landmark] = null;
  }
  touch(s);
}

function setAbsent(s, i, absent) {
  turnOf++;
  remember(s);
  s.absent[i] = absent;
  hand.landmark = i;
  hand.tool = "landmark";
  const next = s.landmarks.findIndex((p, k) => !p && !s.absent[k]);
  if (absent && next >= 0) hand.landmark = next;
  touch(s);
  reveal(LIST, LIST.children, hand.landmark);
}

// The bar below the canvas --------------------------------------------------------------

let hintFor = "";
/** What a click will do, zoom and scale. */
function foot(wait) {
  const s = current();
  const next = target();
  // The button must not be replaced between pressing and releasing the mouse.
  const key = [wait, s.set, s.index, hand.tool, hand.curve, next, hand.landmark, s.absent.join()].join();
  if (key !== hintFor) {
    hintFor = key;
    $("#hint").replaceChildren(...(wait ? [wait] : hint(s, next)));
  }
  $("#scale").hidden = Boolean(wait);
  zoomText(`${Math.round(100 * (is3d() ? solid : flat).zoom)}%`);
  if (wait) return;
  const { width, text } = scaleBar();
  $("#scale span").style.width = `${width}px`;
  $("#scale small").replaceChildren(text, is3d() ? " (단위 없음)" : "");
}
let zoomText = () => {};

function hint(s, next) {
  const button = (text, i, absent) => {
    const button = make("button", { className: "button" }, text);
    button.addEventListener("click", () => setAbsent(s, i, absent));
    return button;
  };
  const quiet = (text) => make("span", { className: "quiet more" }, text);
  const name = (i) => [
    make("b", {}, `${i + 1} ${code(s, i)}`),
    s.set === "file" ? "" : make("span", { className: "what" }, meaning(s, i)),
  ];
  if (hand.tool === "curve") return [hand.curve === OUTLINE ? "윤곽에 포인터를 대고 점을 끌어 고치세요" : "흰 점을 끌어 곡선을 고치세요"];
  const absent = s.absent.filter(Boolean).length;
  if (s.absent[hand.landmark]) return [...name(hand.landmark), quiet("이 표본에 없는 점"), button("다시 찍기", hand.landmark, false)];
  if (hand.tool === "select") return ["랜드마크를 끌어 옮기세요"];
  if (next === null) return [absent ? `${placed(s)}개를 찍었고 ${absent}개는 없는 점입니다` : "랜드마크를 모두 찍었습니다"];
  const what = is3d() ? "모델을" : s.photograph ? "사진을" : "그림을";
  const words = [ring(), ...name(next), quiet(`${what} 눌러 찍으세요`)];
  return s.set === "file" ? words : [...words, button("없는 점으로 두기", next, true)];
}

// The panel on the right ------------------------------------------------------------------

/** The rows stay as long as they fit, so that one can press them while something changes. */
let rowsFor = "";
function rows(s, axes) {
  const key = [s.set, axes, s.landmarks.length].join();
  if (key === rowsFor) return [...LIST.children];
  rowsFor = key;
  const rows = s.landmarks.map((_, i) => {
    const span = (className) => make("span", { className });
    const row = make("button", { className: "row" }, make("span", { className: "no quiet" }, String(i + 1)), span("code"), span("what quiet"));
    row.append(...axes.map(() => span("at")), span("state"));
    row.setAttribute("role", "option");
    row.addEventListener("click", () => select(i));
    return row;
  });
  LIST.style.paddingBottom = "";
  LIST.scrollTop = 0;
  LIST.replaceChildren(...rows);
  if (!rows.length) LIST.append(make("p", { className: "empty" }, "아직 없습니다. 모델을 눌러 찍으세요."));
  return rows;
}

/** As many digits as there is room for. */
function columns(s, axes) {
  const all = s.landmarks.flatMap((p) => p ?? []);
  let n = digits(s);
  const longest = () => Math.max(6, ...all.map((v) => written(v, n).length));
  while (n > 0 && n <= 8 && longest() > 10) n--;
  // All digits have one width.
  const width = Math.ceil(7.8 * longest()) + 6;
  const panel = LIST.parentElement;
  panel.style.setProperty("--at", `${width}px`);
  // A name that is cut off says less than none.
  const g = document.createElement("canvas").getContext("2d");
  g.font = "13px Plex";
  const names = s.landmarks.map((_, i) => g.measureText(meaning(s, i)).width);
  LIST.classList.toggle("bare", LIST.clientWidth - (s.set === "file" ? 52 : 84) - axes.length * width < Math.max(0, ...names));
  return n;
}

function list() {
  const s = current();
  const axes = is3d() ? ["x", "y", "z"] : ["x", "y"];
  const n = columns(s, axes);
  const next = target();
  const count = s.set === "file" ? String(placed(s)) : `${placed(s)}/${s.landmarks.length}`;
  $("#points-head").replaceChildren(
    make("h2", {}, "랜드마크"),
    make("span", { className: short(s) ? "alert" : "quiet" }, count),
    ...axes.map((a) => make("span", { className: "at" }, a)),
  );
  rows(s, axes).forEach((row, i) => {
    const p = s.landmarks[i];
    if (!p && !s.landmarks.length) return;
    const parts = [...row.children];
    parts[1].textContent = code(s, i);
    parts[2].textContent = meaning(s, i);
    axes.forEach((_, k) => (parts[3 + k].textContent = p ? written(p[k], n) : ""));
    const missing = parts[3 + axes.length];
    missing.textContent = p ? "" : s.absent[i] ? "없음" : i === next ? "찍을 차례" : "안 찍음";
    missing.className = i === next ? "state alert" : "state quiet";
    row.classList.toggle("missing", !p);
    row.setAttribute("aria-selected", String(i === hand.landmark && hand.tool !== "curve"));
  });
}

/** The fields, each with the point that it was filled for: another one may be in hand by the
 *  time that the user leaves it. */
let fields = [];
let why = "";
function chosen() {
  const s = current();
  const axes = is3d() ? ["x", "y", "z"] : ["x", "y"];
  if (fields.length !== axes.length) {
    fields = axes.map((axis, k) => {
      const input = make("input", { autocomplete: "off", spellcheck: false });
      const field = { input, spot: null, box: make("label", { className: "field number" }, make("span", { className: "quiet" }, axis), input) };
      input.addEventListener("change", () => typed(field, k));
      input.addEventListener("blur", chosen);
      input.addEventListener("keydown", (e) => e.key === "Enter" && input.blur());
      return field;
    });
    $("#chosen .fields").replaceChildren(...fields.map((f) => f.box));
  }
  const spot = spotInHand();
  const p = at(spot);
  const texts = axes.map((_, k) => (p ? written(p[k], digits(s)) : ""));
  fields.forEach((f, k) => {
    if (f.input === document.activeElement) return;
    f.spot = spot;
    f.input.disabled = !p;
    f.input.value = texts[k];
  });
  $("#chosen .fields").classList.toggle("stacked", texts.some((t) => t.length > 8));
  $("#chosen .alert").textContent = why;

  const [title, words] =
    hand.tool === "curve"
      ? [curveNames()[hand.curve], `점 ${hand.point + 1}/${s.traces[hand.curve].length}`]
      : s.landmarks.length
        ? [`${hand.landmark + 1} ${code(s, hand.landmark)}`, s.set === "file" ? "" : meaning(s, hand.landmark)]
        : ["랜드마크", ""];
  $("#chosen h2").textContent = title;
  $("#chosen .head span").textContent = words;
  $("#erase").hidden = hand.tool === "curve";
  $("#erase").disabled = !p;
}

function typed({ input, spot }, k) {
  const text = input.value.trim().replace(/−/g, "-");
  const [value, end] = [Number(text), data.picture[k]];
  const p = at(spot);
  why = "";
  if (!p || !text) return chosen();
  if (!Number.isFinite(value)) why = "숫자로 적어야 합니다.";
  else if (spot.s.photo !== undefined && (value < 0 || value > end)) why = `사진 안의 ${"xy"[k]}는 0부터 ${end}까지입니다.`;
  if (why) return chosen();
  turnOf++;
  put(spot, p.map((v, i) => (i === k ? value : v)));
}

/** The rows of the curves stay too, so that their buttons can be pressed again and again. */
let curveRows = [];
const curveNames = () => [...data.curves.map((c) => c[0]), "몸 윤곽"];
function makeCurves() {
  curveRows = curveNames().map((name, c) => {
    const pick = make("button", {}, name);
    const take = () => {
      if (hand.curve !== c) Object.assign(hand, { curve: c, point: 0 });
      setTool("curve");
    };
    pick.addEventListener("click", take);
    const step = make("span", { className: "stepper" });
    const [what, low, high] = c === OUTLINE ? ["하모닉", 1, 40] : ["준랜드마크", 2, 200];
    const text = stepper(step, what, (by) => {
      const s = current();
      const now = c === OUTLINE ? s.harmonics : data.counts[c];
      const value = Math.max(low, Math.min(high, now + by));
      take();
      if (value === now) return;
      remember(s, `count ${c}`);
      if (c === OUTLINE) s.harmonics = value;
      else setCounts(data.counts.map((n, i) => (i === c ? value : n)));
      touch(s);
    });
    const row = make("div", { className: "row" }, pick, c === OUTLINE ? make("span", { className: "quiet" }, what) : null, step);
    return { row, text };
  });
  $("#curves > :last-child").replaceChildren(...curveRows.map((r) => r.row));
}

/** Everything around the canvas, and the canvas. */
function page() {
  const solidNow = is3d();
  if (solidNow && hand.tool === "curve") hand.tool = "landmark";
  for (const button of $$("#tools [data-tool]")) {
    button.setAttribute("aria-pressed", String(button.dataset.tool === hand.tool));
    button.hidden = solidNow && button.dataset.tool === "curve";
  }
  $("#curves").hidden = $("#show-curves").hidden = solidNow;
  $("#show-wire").hidden = state.set === "file";
  // Four small views have the number of what is in hand anyway, and room for no others.
  $("#show-numbers").hidden = solidNow && solid.four;
  $("#views").hidden = !solidNow;
  $("#fit").title = solidNow ? "처음 방향으로" : "창에 맞춤";
  $("#fit").setAttribute("aria-label", $("#fit").title);
  curveRows.forEach(({ row, text }, c) => {
    text(String(c === OUTLINE ? current().harmonics : data.counts[c]));
    row.setAttribute("aria-selected", String(hand.tool === "curve" && c === hand.curve));
  });
  CANVAS.style.cursor = hand.tool === "landmark" && target() !== null ? "crosshair" : "default";
  chosen();
  list();
  draw();
}

function setTool(name) {
  hand.tool = name;
  page();
}
function select(i) {
  hand.landmark = i;
  why = "";
  if (hand.tool === "curve") hand.tool = "select";
  page();
  reveal(LIST, LIST.children, i);
}

// The strip on the left --------------------------------------------------------------------

function caption(s, tile) {
  const [name, count] = tile.lastChild.children;
  name.textContent = s.name;
  count.replaceChildren(shortage(s) ?? "");
}

let stripOf = null;
function strip() {
  const { specimens } = sets[state.set];
  const box = $("#strip .tiles");
  if (stripOf !== state.set) {
    stripOf = state.set;
    $("#strip").scrollTop = 0;
    box.replaceChildren(
      ...specimens.map((s) => {
        const tile = make("button", { className: "tile" }, make("canvas"), make("span", { className: "line" }, make("span"), make("span")));
        tile.addEventListener("click", () => choose(s));
        return tile;
      }),
    );
  }
  specimens.forEach((s, i) => {
    const tile = box.children[i];
    tile.setAttribute("aria-selected", String(s === current()));
    caption(s, tile);
    paintTile(s, tile.firstChild);
  });
  reveal($("#strip"), box.children, current().index);
}

// Pointer and keys -----------------------------------------------------------------------

let holds = 0;
function press(e) {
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
  const [x, y] = [e.offsetX, e.offsetY];
  const { held } = hand;
  hand.pointer = [x, y];
  if (!held) {
    const found = under(x, y);
    hand.over = found?.landmark ?? null;
    CANVAS.style.cursor = found ? "move" : hand.tool === "landmark" && target() !== null ? "crosshair" : "default";
    return draw();
  }
  if (!held.moved && Math.hypot(x - held.from[0], y - held.from[1]) < 4) return;
  held.moved = true;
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

async function release(e) {
  const was = hand.held;
  letGo();
  if (!was || was.moved || was.button !== 0 || was.spot || hand.tool !== "landmark") return;
  const i = target();
  if (i === null) return;
  const s = current();
  const now = turnOf;
  let p = null;
  if (was.frame) {
    p = await pick(s, was.frame, [e.offsetX, e.offsetY]).catch(report);
  } else {
    const place = onPicture(e.offsetX, e.offsetY);
    if (place.every((v, k) => v >= 0 && v <= data.picture[k])) p = place;
  }
  if (!p || s !== current() || now !== turnOf) return;
  // An earlier click may have been answered meanwhile.
  hand.landmark = s.landmarks[i] ? target() ?? i : i;
  put({ s, landmark: hand.landmark }, p);
  reveal(LIST, LIST.children, hand.landmark);
}
function letGo() {
  hand.held = null;
  draw();
}

function zoomAt(x, y, factor) {
  if (is3d()) {
    const before = solid.zoom;
    solid.zoom = Math.min(40, Math.max(0.2, before * factor));
    const f = frameAt(x, y);
    const from = [x - f.x - f.camera.width / 2, y - f.y - f.camera.height / 2];
    solid.pan = solid.pan.map((v, k) => from[k] - ((from[k] - v) * solid.zoom) / before);
  } else {
    const p = onPicture(x, y);
    flat.zoom = Math.min(32, Math.max(0.1, flat.zoom * factor));
    flat.at = [x - p[0] * flat.zoom, y - p[1] * flat.zoom];
    flat.fitted = false;
  }
  draw();
}

const STEPS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
export function key(e) {
  // The pointer has something else in hand by now.
  if (hand.held) return;
  const step = STEPS[e.key];
  const spot = spotInHand();
  const p = at(spot);
  if (step && p) {
    e.preventDefault();
    const by = step.map((v) => v * (e.shiftKey ? 10 : 1));
    const kind = `arrows ${[spot.landmark, spot.curve, spot.point]}`;
    if (is3d()) {
      // Several steps may be taken before the first is answered.
      const going = aimed?.kind === kind && aimed.spot.s === spot.s && aimed.turn === turnOf ? aimed : null;
      const frame = going?.frame ?? frames()[0];
      const from = going?.at ?? inFrame(frame, spot.s, p);
      aimAt({ spot, frame, at: from.map((v, k) => v + by[k]), kind });
    } else {
      put(spot, p.map((v, k) => v + by[k]), kind);
    }
  } else if (e.key === "Delete" || e.key === "Backspace") {
    remove();
  } else if (e.key === "PageUp" || e.key === "PageDown") {
    e.preventDefault();
    leaf(e.key === "PageUp" ? -1 : 1);
  }
}

/** To the next or previous specimen. */
export function leaf(by) {
  const { specimens } = sets[state.set];
  choose(specimens[(current().index + by + specimens.length) % specimens.length]);
}

// -----------------------------------------------------------------------------------------

export function start() {
  makeCurves();
  onPaint(foot);
  for (const button of $$("#tools [data-tool]")) button.addEventListener("click", () => setTool(button.dataset.tool));
  $("#erase").addEventListener("click", remove);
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
  choice($("#views"), [[false, "한 뷰"], [true, "네 뷰"]], false, (four) => {
    solid.four = four;
    forget();
    page();
  });
  const middle = () => [CANVAS.clientWidth / 2, CANVAS.clientHeight / 2];
  zoomText = stepper($("#zoom"), "배율", (by) => zoomAt(...middle(), 1.25 ** by));
  $("#fit").addEventListener("click", () => {
    if (is3d()) Object.assign(solid, { rotation: turn(0, 0), zoom: 1, pan: [0, 0] });
    else flat.fitted = true;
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
  CANVAS.addEventListener("contextmenu", (e) => e.preventDefault());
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

/** For another specimen: with the first landmark that is missing in hand, if one is. */
export function refresh() {
  const s = current();
  forget();
  Object.assign(hand, { held: null, over: null, point: 0 });
  why = "";
  if (hand.landmark >= s.landmarks.length) hand.landmark = 0;
  const missing = s.landmarks.findIndex((p, i) => !p && !s.absent[i]);
  if (missing >= 0) hand.landmark = missing;
  strip();
  page();
  reveal(LIST, LIST.children, hand.landmark);
}

export function changed(what, s) {
  if (PAGE.hidden) return;
  if (what === "chosen") return refresh();
  if (what === "repaint") {
    for (const s of sets[state.set].specimens) paintTile(s, $("#strip .tiles").children[s.index].firstChild);
    return draw();
  }
  if (s === current()) page();
  if (s.set !== state.set) return;
  const tile = $("#strip .tiles").children[s.index];
  caption(s, tile);
  if (s.photograph === false) paintTile(s, tile.firstChild);
}
export function pictureArrived(photo) {
  if (PAGE.hidden) return;
  if (current().photo === photo) draw();
  const tile = state.set === "photos" ? $("#strip .tiles").children[photo] : null;
  if (tile) paintTile(data.photos[photo], tile.firstChild);
}
export function resized() {
  // The old places in the lists would cut an item in two.
  LIST.scrollTop = $("#strip").scrollTop = 0;
  strip();
  list();
  reveal(LIST, LIST.children, hand.landmark);
  draw();
}
/** For the self-test. */
export const inside = { frames, solid, flat, onScreen, inFrame, isHidden };
