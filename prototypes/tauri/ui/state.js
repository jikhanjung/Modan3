// What the program knows: the data sets with the user's changes, which specimen is chosen, and
// how to ask Rust for what follows from them. And the small parts that pages are made of.

import { attend, begin, keepCounts, keepMarks, say } from "./saving.js";

export const { invoke } = window.__TAURI__.core;
export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

/** The tree of the sets, the state of an import, and whether a change of a table can be taken
 *  back or done again; see Overview in src/lib.rs. */
export const library = { sets: [], opening: null, report: null, failure: null, asked: false, explanation: "", newer: null, history: [false, false] };
/** The chosen set, as `load` makes it. It remembers which of its specimens is chosen. */
export const state = { set: null };
/** Nothing if the set is empty. */
export const current = () => state.set?.specimens[state.set.chosen];

const listeners = [];
/** Calls back with what has changed: "library", the tree or an import; "chosen"; "specimen";
 *  "picture" when one has arrived; "table" with the set and what `change` was told; "repaint" for
 *  everything that is painted; "draft" when something is written that is no change yet; "status"
 *  when saving is doing differently; or "room" when a notice has come or gone. */
export const listen = (callback) => listeners.push(callback);
export const tell = (what, whose, more) => listeners.forEach((callback) => callback(what, whose, more));

export function choose(specimen) {
  state.set = specimen.set;
  specimen.set.chosen = specimen.index;
  tell("chosen", specimen);
}

const GONE = Symbol("the set is not there any more");
export function report(error) {
  if (error === GONE) return;
  console.error(error);
  say(String(error).replace(/^Error: /, ""));
}

// Data sets --------------------------------------------------------------------------------

/** Sets by their numbers. They stay, since the user's changes are in them. */
const loaded = new Map();

export async function look() {
  Object.assign(library, await invoke("overview"));
  const known = new Set(library.sets.map((row) => row.id));
  for (const id of loaded.keys()) if (!known.has(id)) loaded.delete(id);
  tell("library");
}
/** Whether a set has not been replaced by a new import. */
export const known = (set) => loaded.get(set.id) === set;

/** The bytes of an answer. If the web view has once refused Tauri's own way for them, each comes as a
 *  number from then on. */
export const bytesOf = (answer) => (answer instanceof ArrayBuffer ? answer : Uint8Array.from(answer).buffer);

/** Asks Rust for something of a set. If that is gone nobody wants to hear of it. */
export async function ask(command, set, args) {
  try {
    return await invoke(command, { set: set.id, ...args });
  } catch (e) {
    await look();
    throw known(set) ? e : GONE;
  }
}

let wanted = null;
/** Chooses a set. While it is loaded the user can choose another one. */
export async function enter(id) {
  wanted = id;
  try {
    if (!loaded.has(id)) {
      const set = await load(id);
      // Clicked twice: the first one counts, somebody may be working in it.
      if (!loaded.has(id)) loaded.set(id, set);
    }
  } catch (e) {
    if (wanted === id) report(e);
    return;
  }
  if (wanted !== id) return;
  wanted = null;
  state.set = loaded.get(id);
  tell("chosen", current());
}

/** See Details in src/details.rs and `coordinates` in src/drawn.rs. */
async function load(id) {
  const [set, answer] = await Promise.all([invoke("details", { set: id }), invoke("coordinates", { set: id })]);
  const numbers = new Float64Array(bytesOf(answer));
  let next = 0;
  // Of a landmark that is not there, the first coordinate says why.
  const point = (at, size) => {
    if (!Number.isFinite(numbers[at])) return null;
    return size === 2 ? [numbers[at], numbers[at + 1]] : [numbers[at], numbers[at + 1], numbers[at + 2]];
  };
  const lengths = new Map(set.specimens.map((s) => [s, s.traces]));
  /** The shapes of specimens, each with so many landmarks. */
  const read = (specimens, many) => {
    const shapes = specimens.map((s) => {
      const places = Array.from({ length: many(s) }, () => (next += set.dimension) - set.dimension);
      return { set, landmarks: places.map((at) => point(at, set.dimension)), absent: places.map((at) => numbers[at] === Infinity) };
    });
    shapes.forEach((shape, i) => {
      shape.traces = lengths.get(specimens[i]).map((length) => Array.from({ length }, () => point((next += 2) - 2, 2)));
    });
    return new Map(shapes.map((shape, i) => [specimens[i], shape]));
  };
  const now = read(set.specimens, (s) => s.landmarks);
  const before = read(set.specimens.filter((s) => s.before !== null), (s) => s.before);
  // What was misread would be saved with the next change.
  if (next !== numbers.length) throw "자료를 제대로 읽지 못했습니다. 다시 고르세요.";
  set.solid = set.dimension === 3;
  /** Then the user places as many landmarks as there are to be. */
  set.free = !set.landmarks.length;
  const lined = new Set(set.strokes.slice(0, set.edges).flat());
  /** The landmarks that no line leads to. */
  set.loose = set.landmarks.flatMap((_, i) => (lined.has(i) ? [] : [i]));
  set.specimens.forEach((s, index) => {
    Object.assign(s, {
      ...now.get(s),
      index,
      harmonics: set.curves.map(() => 8),
      version: 0,
      asked: -1,
      derived: null,
      written: new Map(),
    });
    const then = before.get(s) ?? s;
    // Enough to know a change: points are never changed in place.
    s.analysedAs = [...then.landmarks, ...open(then)];
    s.changed = differs(s);
    /** What it lacks for the analysis: landmarks, curves or, if all is there, a shape. */
    s.lacks = s.analysed ? null : short(then) ? "landmarks" : untraced(then) ? "curves" : "shape";
  });
  begin(set);
  /** The variables that sort the specimens on each screen, or null, and the one whose marks are
   *  shown if none does. That stays the same however the values change. */
  set.by = {};
  /** What one was called that did so and is gone. */
  set.removed = {};
  take(set, set);
  Object.assign(set.by, { library: set.grouping, space: set.grouping, marks: set.grouping });
  // The first that the library shows.
  set.chosen = set.grouping?.groups[0].members[0] ?? 0;
  return set;
}

/** What the analysis takes from the curves of a specimen. */
const open = (s) => s.traces.filter((_, c) => !s.set.curves[c].closed).flat();

/** Whether its landmarks or open curves are not those that were analysed. */
function differs(s) {
  const now = [...s.landmarks, ...open(s)];
  const same = (p, q) => p === q || (p && q && p.every((v, k) => v === q[k]));
  return now.length !== s.analysedAs.length || now.some((p, i) => !same(p, s.analysedAs[i]));
}

/** What `lacks` says of a specimen, in words. */
export const lacking = { landmarks: "덜 찍은", curves: "곡선을 찍지 않은", shape: "형상을 비교할 수 없는" };

/** Whether an open curve is not there. */
export const untraced = (s) => s.traces.some((trace, c) => !s.set.curves[c].closed && trace.length < 2);

export const placed = (s) => s.landmarks.filter(Boolean).length;
export const short = (s) => placed(s) < s.landmarks.length;
/** What a landmark is called, in short and at length. One without a name has its number. */
export const code = (s, i) => s.set.landmarks[i]?.[0] ?? "";
export const meaning = (s, i) => s.set.landmarks[i]?.[1] ?? nameless(i);
const nameless = (i) => `랜드마크 ${i + 1}`;
/** What there is to say beside its code or number, if anything. */
export const more = (s, i) => (meaning(s, i) === code(s, i) || meaning(s, i) === nameless(i) ? "" : meaning(s, i));
/** Its number with its code, or in words if it has nothing else. */
export const label = (s, i) => (code(s, i) || more(s, i) ? `${i + 1} ${code(s, i)}`.trim() : nameless(i));

/** The group of a specimen by a variable, or nothing if it has no value. */
export function groupOf(s, by) {
  const text = textOf(s, by);
  return (text && by.groups?.find((g) => g.name === text)) || null;
}

/** The "picture" or "model" of a specimen cannot be read. Then it is shown without, until `lookAgain`
 *  finds it. */
export function trouble(s, what, why) {
  if (why === GONE) return;
  // It may have been asked for more than once.
  if (s[what]) s.lost = { what, was: s[what], problem: s.problem };
  s.problem = `${what === "model" ? "모델을" : "사진을"} 열지 못했습니다. ${why}`;
  s[what] = null;
  s.version++;
  derive(s);
  tell("specimen", s);
}

/** Looks whether what could not be read of a specimen, or of all, can be read now: the folder may have
 *  been away for a moment only. Until it is there nothing changes on the screen. */
export async function lookAgain(all = [...loaded.values()].flatMap((set) => set.specimens)) {
  for (const s of all) {
    const { lost } = s;
    if (!lost || lost.looking) continue;
    lost.looking = true;
    try {
      // Rust reads the whole file for each of them, and has little to send.
      const specimen = s.index;
      if (lost.what === "model") await ask("pick", s.set, { specimen, origin: [0, 0, 2], direction: [0, 0, -1] });
      else await ask("picture", s.set, { specimen, part: [[0, 0], lost.was], size: [1, 1], cut: false });
    } catch {
      lost.looking = false;
      continue;
    }
    s.lost = null;
    s.problem = lost.problem;
    s[lost.what] = lost.was;
    s.version++;
    derive(s);
    tell("specimen", s);
  }
}

/** Runs one request at a time and drops all that wait but the newest. */
export function latest(run) {
  let waiting = null;
  let busy = false;
  return async (...args) => {
    waiting = args;
    if (busy) return;
    busy = true;
    while (waiting) {
      const now = waiting;
      waiting = null;
      try {
        await run(...now);
      } catch (e) {
        report(e);
      }
    }
    busy = false;
  };
}

// Tables -----------------------------------------------------------------------------------

// Rust has the tables and changes them, and the page shows what it is told. A column is "name",
// "note" or one of the variables of the set.

/** Takes over a table; see Table in src/table.rs. A variable stays the same object wherever it
 *  stands now, so nobody who remembers one has to follow it. `back`: a change was taken back, or
 *  done again. */
function take(set, { variables, grouping, words }, places = [], back = false) {
  const before = set.variables;
  set.variables = variables;
  places.forEach((place, i) => {
    if (place !== null) variables[place] = Object.assign(before[i], variables[place]);
  });
  set.grouping = variables[grouping] ?? null;
  // A note can have several lines, and is shown and changed in one. Rust keeps them.
  words.forEach(([name, note], i) => Object.assign(set.specimens[i], { name, note: clean(note) }));
  for (const [screen, v] of Object.entries(set.by)) {
    // Somebody may take its removal back. A new one with its name is another one.
    const again = back && variables.find((v, i) => v.name === set.removed[screen] && !places.includes(i));
    if (again) sortBy(set, screen, again);
    else if (v && !variables.includes(v)) {
      sortBy(set, screen, set.grouping);
      set.removed[screen] = v.name;
    }
  }
  // There one always looks at groups if there are any.
  for (const always of ["space", "marks"]) if (always in set.by) set.by[always] ??= set.grouping;
}
/** Chooses the variable, or null, that sorts the specimens of a set on a screen. */
export function sortBy(set, screen, v) {
  set.by[screen] = v;
  set.removed[screen] = null;
}

/** A text as Rust keeps it: in one line, without room around it. */
export const clean = (text) => text.split(/[\t\n\r]/).map((line) => line.trim()).filter(Boolean).join(" ");

/** What stands in a cell, also while Rust does not know it yet. */
export function textOf(s, field) {
  if (field === null) return "";
  const written = s.written.get(field);
  if (written !== undefined) return written;
  return typeof field === "string" ? s[field] : field.values[field.own[s.index]] ?? "";
}

/** The variables that sort the specimens somewhere: Rust must always tell their groups. */
const kept = () =>
  [...loaded.values()].flatMap((set) => Object.values(set.by).flatMap((v) => (v ? [[set.id, set.variables.indexOf(v)]] : [])));

/** One that has been removed meanwhile gets a place where there is none, and Rust says so. */
const place = (set, v) => (set.variables.includes(v) ? set.variables.indexOf(v) : set.variables.length);
const places = (set, fields) => fields.map((field) => (typeof field === "string" ? field : place(set, field)));

/** The answer to what was being written until the last click or key, an empty one if that was no
 *  change. Nothing if nobody was writing. */
export let ended = null;
for (const what of ["pointerdown", "keydown"]) addEventListener(what, () => (ended = null), true);
/** Call when the writing ends, with the change that came of it. */
export const finish = (made = Promise.resolve({})) => (ended = made);

/** Changes that Rust has not answered yet. */
export let flying = 0;
let last = Promise.resolve();
/** Everything about the tables goes to Rust in the order in which it was done, and only when the
 *  answer before is there: until then nobody knows where the variables are. */
export function inTurn(run) {
  const made = last.then(run);
  last = made.catch(() => {});
  return made;
}

/** This page, for Rust. */
const PAGE = crypto.getRandomValues(new Uint32Array(1))[0];
let turn = 0;
/** Tauri sends a request again if its answer does not arrive, but Rust may have made the change. With
 *  a number it makes none twice; see Api::once in src/table.rs. */
const once = (args) => ({ ...args, kept: kept(), turn: [PAGE, ++turn] });

/** Changes a table. `edit` gives an Edit of src/table.rs when its turn has come. Resolves to what
 *  has become of it, or `why` nothing has. `told` goes along to those who listen; `done` is
 *  called before them. */
function change(set, edit, told = {}, done = () => {}) {
  flying++;
  return inTurn(async () => {
    let made;
    try {
      made = { ...told, ...(await ask("change", set, once({ edit: edit() }))) };
    } catch (error) {
      if (error === GONE) return {};
      made = { ...told, why: String(error) };
    } finally {
      flying--;
      attend();
    }
    done();
    if (made.history) library.history = made.history;
    if (made.table) take(set, made.table, made.done.places);
    tell("table", set, made);
    return made;
  });
}

/** Writes the same into cells. It is seen at once. */
export function write(set, specimens, fields, text, told) {
  const shown = text.trim();
  const cells = specimens.flatMap((s) => fields.map((field) => [s, field]));
  // Without a name there is no specimen.
  for (const [s, field] of cells) if (shown || field !== "name") s.written.set(field, shown);
  const entries = specimens.map((s) => s.index);
  return change(set, () => ({ fill: { text, entries, fields: places(set, fields) } }), told, () => {
    for (const [s, field] of cells) if (s.written.get(field) === shown) s.written.delete(field);
  });
}
/** Writes what a spreadsheet has copied into the cells from the first one that is chosen on. */
export const paste = (set, specimens, fields, chosen, text, told) =>
  change(set, () => ({ paste: { text, entries: specimens.map((s) => s.index), fields: places(set, fields), chosen } }), told);
export const addVariable = (set, name) => change(set, () => ({ add: name }));
export const rename = (set, v, name) => change(set, () => ({ rename: { variable: place(set, v), name } }));
/** To the place of the one that is `by` farther. */
export const moveVariable = (set, v, by) => change(set, () => ({ move: { variable: place(set, v), to: place(set, v) + by } }));
export const removeVariable = (set, v) => change(set, () => ({ remove: place(set, v) }));

/** What the clipboard gets of cells. */
export const copied = (set, specimens, fields) =>
  inTurn(() => ask("copied", set, { entries: specimens.map((s) => s.index), fields: places(set, fields) }));

/** Takes the last change of any table back, or does one again. Resolves to the set and the cell
 *  that it was about, or to nothing. */
export const takeBack = (again) =>
  inTurn(async () => {
    const { table, done, history } = await invoke("back", once({ again }));
    attend();
    library.history = history;
    const set = loaded.get(done?.set);
    if (!set) return null;
    take(set, table, done.places, true);
    tell("table", set, { back: true });
    const field = typeof done.field === "number" ? set.variables[done.field] : done.field;
    return { set, s: set.specimens[done.entry] ?? null, field };
  });

// Changes of landmarks -------------------------------------------------------------------

/** Call after a change of the landmarks or curves of a specimen. */
export function touch(s) {
  s.version++;
  keepMarks(s);
  s.changed = differs(s);
  if (short(s)) s.size = null;
  derive(s);
  tell("specimen", s);
}

/** The numbers of semi-landmarks belong to the whole set: shapes are compared point by point. */
export function setCounts(set, counts) {
  if (String(counts) === String(set.counts)) return;
  set.counts = counts;
  keepCounts(set);
  for (const s of set.specimens) s.version++;
}

/** Whether the shape space shows something else than the specimens as they are now. */
export const edited = (set) => set.specimens.some((s) => s.changed) || set.curves.some((c, i) => c.count !== set.counts[i]);

/** Asks for the semi-landmarks, size and so on of a specimen as it is now, if that is not
 *  known; see Derived in src/lib.rs. */
export async function derive(s) {
  if (s.asking) return;
  s.asking = true;
  while (s.asked !== s.version) {
    s.asked = s.version;
    const { set } = s;
    const draft = {
      landmarks: s.landmarks,
      traces: s.traces,
      counts: set.curves.map((c, i) => (c.closed ? s.harmonics : set.counts)[i]),
      grid: !set.solid && !s.picture,
    };
    try {
      s.derived = await ask("derive", set, { specimen: s.index, draft });
      s.size = s.derived.size;
      // A rotation as in surface.js. Kept, so that nothing turns below the pointer.
      const { view } = s.derived;
      if (view) s.view ??= [0, 1, 2].flatMap((k) => view.map((row) => row[k]));
      tell("specimen", s);
    } catch (e) {
      report(e);
    }
  }
  s.asking = false;
}

// Words ----------------------------------------------------------------------------------

/** How many digits a coordinate needs: a tenth of the smallest step. */
export const digits = (s) => Math.max(0, 1 - Math.round(Math.log10(s.step)));

/** A number as it is written: with a real minus sign, and none before a zero. */
export function written(value, digits) {
  const size = Math.abs(value);
  const text = digits > 8 && size ? size.toExponential(3) : size.toFixed(Math.min(digits, 8));
  return value < 0 && Number(text) !== 0 ? `−${text}` : text;
}

/** A name as the object of a sentence: with 을 or 를, after how its last sound is read. */
export function asObject(name) {
  const last = name.trim().slice(-1).toUpperCase();
  const syllable = last.charCodeAt(0) - 0xac00;
  const closed = syllable >= 0 && syllable < 11172 ? syllable % 28 > 0 : "013678LMNR".includes(last);
  return name + (closed ? "을" : "를");
}

// Parts of a page --------------------------------------------------------------------------

/** Builds an element: `make("p", {className: "quiet"}, "text", child)`. */
export function make(tag, properties = {}, ...children) {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...children.filter((c) => c !== null && c !== undefined));
  return element;
}

/** Runs something as soon as an element is pressed, or a key does the same. What is being written
 *  elsewhere goes in at that moment, and what follows from it may replace the element before the
 *  button of the mouse is released. `run` says `false` if there was nothing to do. */
export function onPress(element, run) {
  element.addEventListener("mousedown", (e) => {
    if (!e.button && run(e) !== false) e.preventDefault();
  });
  element.addEventListener("click", (e) => e.detail === 0 && run(e));
}

/** Puts elements into a list and moves no more of them than it must: one that is moved loses the
 *  focus, and all that are moved are laid out anew. */
export function settle(list, elements) {
  const wanted = new Set(elements);
  for (const element of [...list.children]) if (!wanted.has(element)) element.remove();
  let at = list.firstElementChild;
  for (const element of elements) {
    if (element === at) at = at.nextElementSibling;
    else list.insertBefore(element, at);
  }
}

/** Fills a row of buttons of which one is chosen. Returns a function that chooses another. */
export function choice(element, options, value, change) {
  const buttons = options.map(([key, text, title = ""]) => {
    const button = make("button", { type: "button", title }, text);
    // Keeps the width that the text has when it is bold; see style.css.
    button.dataset.text = text;
    button.addEventListener("click", () => {
      set(key);
      change(key);
    });
    return [key, button];
  });
  const set = (now) => buttons.forEach(([key, button]) => button.setAttribute("aria-pressed", key === now));
  element.className = "choice";
  element.replaceChildren(...buttons.map((b) => b[1]));
  set(value);
  return set;
}

/** Minus, number, plus. Returns a function that shows another number. */
export function stepper(element, name, step) {
  const button = (text, path, by) => {
    const b = make("button", { type: "button", title: text }, icon(path));
    b.setAttribute("aria-label", text);
    b.addEventListener("click", () => step(by));
    return b;
  };
  const output = make("output");
  element.replaceChildren(
    button(`${name} 줄이기`, "M5.5 10h9", -1),
    output,
    button(`${name} 늘리기`, "M10 5.5v9M5.5 10h9", 1),
  );
  return (text) => (output.textContent = text);
}

/** Moves a list only if an item is out of sight, and then so that a whole item stands at its
 *  top. `box` tells where one of its `count` items begins and ends. */
export function reveal(list, count, box, index) {
  if (index >= count) return;
  const above = box(0)[0];
  const [top, bottom] = box(index);
  const height = list.clientHeight;
  if (top >= list.scrollTop && bottom <= list.scrollTop + height) return;
  let first = index;
  if (top > list.scrollTop) while (first > 0 && bottom - box(first - 1)[0] + above <= height) first--;
  const to = box(first)[0] - above;
  // The end of the list must not stop it half way.
  list.style.paddingBottom = `${Math.max(8, to + height - box(count - 1)[1])}px`;
  list.scrollTop = to;
}
/** Where the elements of a list are, for `reveal`. */
export const boxes = (list, items) => (i) => {
  const start = list.getBoundingClientRect().top - list.scrollTop;
  const { top, bottom } = items[i].getBoundingClientRect();
  return [top - start, bottom - start];
};

const SVG = "http://www.w3.org/2000/svg";
export function icon(path, box = 20, className = "icon") {
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${box} ${box}`);
  svg.setAttribute("class", className);
  const p = document.createElementNS(SVG, "path");
  p.setAttribute("d", path);
  svg.append(p);
  return svg;
}
/** The empty place that stands for a missing landmark in a text. */
export const ring = () => icon("M5 0.75a4.25 4.25 0 1 1 0 8.5a4.25 4.25 0 1 1 0-8.5", 10, "ring");
