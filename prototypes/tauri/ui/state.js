// What the program knows: the data sets with the user's changes, which specimen is chosen, and
// how to ask Rust for what follows from them. And the small parts that pages are made of.

export const { invoke } = window.__TAURI__.core;
export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

/** The tree of the sets and the state of an import; see Overview in src/lib.rs. */
export const library = { sets: [], opening: null, report: null, failure: null };
/** The chosen set, as `load` makes it. It remembers which of its specimens is chosen. */
export const state = { set: null };
/** Nothing if the set is empty. */
export const current = () => state.set?.specimens[state.set.chosen];

const listeners = [];
/** Calls back with what has changed: "library", the tree or an import; "chosen"; "specimen";
 *  "picture" when one has arrived; or "repaint" for everything that is painted. */
export const listen = (callback) => listeners.push(callback);
export const tell = (what, specimen) => listeners.forEach((callback) => callback(what, specimen));

export function choose(specimen) {
  state.set = specimen.set;
  specimen.set.chosen = specimen.index;
  tell("chosen", specimen);
}

const GONE = Symbol("the set is not there any more");
export function report(error) {
  if (error === GONE) return;
  console.error(error);
  $("#notice span").textContent = String(error).replace(/^Error: /, "");
  $("#notice").hidden = false;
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

/** See Details and `coordinates` in src/details.rs. */
async function load(id) {
  const [set, bytes] = await Promise.all([invoke("details", { set: id }), invoke("coordinates", { set: id })]);
  const numbers = new Float64Array(bytes);
  const n = set.landmarks.length;
  let next = n * set.dimension * set.specimens.length;
  // Of a landmark that is not there, the first coordinate says why.
  const point = (at, size) => {
    if (!Number.isFinite(numbers[at])) return null;
    return size === 2 ? [numbers[at], numbers[at + 1]] : [numbers[at], numbers[at + 1], numbers[at + 2]];
  };
  set.solid = set.dimension === 3;
  /** Then the user places as many landmarks as there are to be. */
  set.free = n === 0;
  set.counts = set.curves.map((c) => c.count);
  for (const v of set.variables) v.numeric = v.values.length > 0 && v.values.every((text) => text.trim() && Number.isFinite(Number(text)));
  const lined = new Set(set.strokes.slice(0, set.edges).flat());
  /** The landmarks that no line leads to. */
  set.loose = set.landmarks.flatMap((_, i) => (lined.has(i) ? [] : [i]));
  // The first that the library shows.
  set.chosen = set.groupings.find((g) => g.variable === set.grouping)?.groups[0].members[0] ?? 0;
  set.specimens.forEach((s, index) => {
    const own = index * n * set.dimension;
    const places = Array.from({ length: n }, (_, i) => own + i * set.dimension);
    Object.assign(s, {
      set,
      index,
      landmarks: places.map((at) => point(at, set.dimension)),
      absent: places.map((at) => numbers[at] === Infinity),
      traces: s.traces.map((length) => Array.from({ length }, () => point((next += 2) - 2, 2))),
      harmonics: set.curves.map(() => 8),
      version: 0,
      asked: -1,
      changed: false,
      derived: null,
    });
    // Enough to know a change: points are never changed in place.
    s.analysedAs = [...s.landmarks, ...open(s)];
    /** What it lacks for the analysis: landmarks, curves or, if all is there, a shape. */
    s.lacks = s.analysed ? null : short(s) ? "landmarks" : untraced(s) ? "curves" : "shape";
  });
  return set;
}

/** What the analysis takes from the curves of a specimen. */
const open = (s) => s.traces.filter((_, c) => !s.set.curves[c].closed).flat();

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

/** The group of a specimen by a variable, or nothing. */
export function groupOf(s, by) {
  const value = by === null ? null : s.values[by];
  return value === null ? null : s.set.groupings.find((g) => g.variable === by).groups[value];
}

/** The "picture" or "model" of a specimen cannot be read. Then it is shown without. */
export function trouble(s, what, why) {
  if (why === GONE) return;
  s.problem = `${what === "model" ? "모델을" : "사진을"} 열지 못했습니다. ${why}`;
  s[what] = null;
  s.version++;
  derive(s);
  tell("specimen", s);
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

// Changes --------------------------------------------------------------------------------

/** Call after a change of the landmarks or curves of a specimen. */
export function touch(s) {
  s.version++;
  const now = [...s.landmarks, ...open(s)];
  const same = (p, q) => p === q || (p && q && p.every((v, k) => v === q[k]));
  s.changed = now.length !== s.analysedAs.length || now.some((p, i) => !same(p, s.analysedAs[i]));
  if (short(s)) s.size = null;
  derive(s);
  tell("specimen", s);
}

/** The numbers of semi-landmarks belong to the whole set: shapes are compared point by point. */
export function setCounts(set, counts) {
  if (String(counts) === String(set.counts)) return;
  set.counts = counts;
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
