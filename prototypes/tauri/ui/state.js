// What the program knows: the specimens with the user's changes, which one is chosen, and
// how to ask Rust for what follows from them. And the small parts that pages are made of.

export const { invoke } = window.__TAURI__.core;
export const $ = (selector, root = document) => root.querySelector(selector);
export const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];

/** Filled by `load`. */
export const data = {};
/** Lists of specimens. Each remembers which of its specimens is chosen. */
export const sets = {};
export const state = { set: "photos" };

export const current = () => sets[state.set].specimens[sets[state.set].chosen];

const listeners = [];
/** Calls back with what has changed: "chosen"; "specimen"; or "repaint" when only the
 *  pictures have, because of the theme or a mesh that has arrived. */
export const listen = (callback) => listeners.push(callback);
export const tell = (what, specimen) => listeners.forEach((callback) => callback(what, specimen));

export function choose(specimen) {
  state.set = specimen.set;
  sets[specimen.set].chosen = specimen.index;
  tell("chosen", specimen);
}

export function report(error) {
  console.error(error);
  $("#notice span").textContent = String(error).replace(/^Error: /, "");
  $("#notice").hidden = false;
}

export async function load() {
  Object.assign(data, await invoke("overview"));
  data.photos.forEach((p, i) => (p.photo = i));
  data.scans.forEach((s, i) => (s.scan = i));
  const file = data.file ? data.scans.splice(-1) : [];
  sets.photos = { name: "등쪽 사진", specimens: data.photos };
  sets.scans = { name: "3D 스캔", specimens: data.scans };
  if (data.file) sets.file = { name: "연 파일", specimens: file };
  data.counts = data.curves.map((c) => c[1]);
  for (const [set, { specimens }] of Object.entries(sets)) {
    sets[set].chosen = 0;
    specimens.forEach((s, index) => {
      // The scans are of the first specimens of the photographs.
      const { group, locality } = set === "scans" ? data.photos[index] : s;
      Object.assign(s, { set, index, group, locality, note: "", harmonics: 8, version: 0 });
      s.traces ??= [];
      s.absent = s.landmarks.map(() => false);
      s.analysedAs = places(s);
    });
  }
}

export const taxon = (s) => (s.group === undefined ? "" : data.groups[s.group]);
export const placed = (s) => s.landmarks.filter(Boolean).length;
export const short = (s) => placed(s) < s.landmarks.length;
/** A file from outside has numbered landmarks without names. */
export const code = (s, i) => (s.set === "file" ? "" : data.landmark_names[i][0]);
export const meaning = (s, i) => (s.set === "file" ? `랜드마크 ${i + 1}` : data.landmark_names[i][1]);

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

/** What the analysis takes from a specimen. The outline of the body is not in it. */
const places = (s) => JSON.stringify([s.landmarks, s.traces.slice(0, data.curves.length)]);

/** Call after a change of the landmarks or curves of a specimen. */
export function touch(s) {
  s.version++;
  s.changed = places(s) !== s.analysedAs;
  if (short(s)) s.size = null;
  derive(s);
  tell("specimen", s);
}

/** The numbers of semi-landmarks belong to the whole set: shapes are compared point by point. */
export function setCounts(counts) {
  if (String(counts) === String(data.counts)) return;
  data.counts = counts;
  for (const p of data.photos) p.version++;
}

/** Whether the shape space shows something else than the specimens as they are now. */
export const edited = () =>
  data.photos.some((p) => p.changed) || data.curves.some((c, i) => c[1] !== data.counts[i]);

/** Asks for the semi-landmarks, size and so on of a specimen as it is now, if that is not
 *  known; see Derived in src/lib.rs. */
export async function derive(s) {
  if (s.asking) return;
  s.asking = true;
  while (s.asked !== s.version) {
    s.asked = s.version;
    const draft = {
      landmarks: s.landmarks,
      traces: s.traces,
      counts: s.traces.length ? data.counts : [],
      harmonics: s.harmonics,
      grid: s.photograph === false,
    };
    try {
      s.derived = await invoke("derive", { draft });
      s.size = s.derived.size;
      tell("specimen", s);
    } catch (e) {
      report(e);
    }
  }
  s.asking = false;
}

// Words ----------------------------------------------------------------------------------

/** How many digits a coordinate or a size needs: a tenth of a pixel, or about a thousandth
 *  of a scan, whose unit is not known. */
export const digits = (s) => (s.radius ? Math.max(0, 3 - Math.floor(Math.log10(s.radius))) : 1);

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
  const buttons = options.map(([key, text]) => {
    const button = make("button", { type: "button" }, text);
    // Keeps the width that the text has when it is bold; see style.css.
    button.dataset.text = text;
    button.addEventListener("click", () => {
      set(key);
      change(key);
    });
    return [key, button];
  });
  const set = (now) => buttons.forEach(([key, button]) => button.setAttribute("aria-pressed", key === now));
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

/** Moves a list only if one of its items is out of sight, and then so that a whole item
 *  stands at its top. */
export function reveal(list, items, index) {
  if (!items[index]) return;
  const start = list.getBoundingClientRect().top - list.scrollTop;
  const box = (item) => {
    const { top, bottom } = item.getBoundingClientRect();
    return [top - start, bottom - start];
  };
  const above = box(items[0])[0];
  const [top, bottom] = box(items[index]);
  const height = list.clientHeight;
  if (top >= list.scrollTop && bottom <= list.scrollTop + height) return;
  let first = index;
  if (top > list.scrollTop) while (first > 0 && bottom - box(items[first - 1])[0] + above <= height) first--;
  const to = box(items[first])[0] - above;
  // The end of the list must not stop it half way.
  const end = box(items[items.length - 1])[1];
  list.style.paddingBottom = `${Math.max(8, to + height - end)}px`;
  list.scrollTop = to;
}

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
