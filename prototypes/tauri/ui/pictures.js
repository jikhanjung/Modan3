// Pictures: made by Rust when they are wanted, a few at a time, and kept as long as there is
// room. The newest wish comes first, and one that nobody waits for any more is dropped.

import { ask, known, tell, trouble } from "./state.js";
import { fitted } from "./draw.js";
import { snapshot, starts } from "./surface.js";

/** The form of the tiles in style.css. */
const TILE = { w: 176, h: 198 };
const THUMBNAILS = 500;
/** What larger pictures may take together, in bytes. */
const ROOM = 3e8;
/** No side is longer than this; see LARGEST in src/lib.rs. */
const LARGEST = 4096;
/** How many are made at once. Models take a processor and much memory each, a drawing nearly
 *  nothing. */
const AT_ONCE = { picture: 4, model: 1, drawing: 24 };

// Each is a canvas with the part of the picture that it shows, given as its two corners.
const small = new Map();
const large = new Map();

const scale = () => Math.min(3, Math.ceil(devicePixelRatio));
const name = (s) => `${s.set.id}/${s.index}`;
const whole = (s) => [[0, 0], s.picture];

/** Draws one of them; `to` takes places on the picture to the canvas. */
export function lay(g, { canvas, part }, to) {
  const [[x, y], [u, v]] = part.map(to);
  g.drawImage(canvas, x, y, u - x, v - y);
}

// Wishes ---------------------------------------------------------------------------------

let queue = [];
const running = new Set();
const busy = { picture: 0, model: 0, drawing: 0 };
let wave = 0;
/** What is wanted from now on comes before what was wanted until now. */
export const newWave = () => wave++;

/** `lane` is "small" for one of many. Of the others only the last wish of a lane counts:
 *  someone who leafs through the specimens needs no other. */
function want(lane, s, key, run, kind = "picture") {
  // Of a set that is gone there are none, however often one asks.
  if (!known(s.set)) return;
  if (running.has(key) || queue.some((w) => w.key === key)) return;
  if (lane !== "small") queue = queue.filter((w) => w.lane !== lane);
  queue.push({ lane, s, key, run, kind, wave: lane === "small" ? wave : Infinity });
  next();
}
/** Drops the small wishes of a specimen that is out of sight. */
export function drop(s) {
  queue = queue.filter((w) => w.s !== s || w.lane !== "small");
}
/** What a drawing instead of a picture waits for. */
export const wantDrawing = (s, run) => want("small", s, `drawing ${name(s)}`, run, "drawing");

function next() {
  for (const kind of Object.keys(AT_ONCE)) {
    while (busy[kind] < AT_ONCE[kind]) {
      const ready = queue.filter((w) => w.kind === kind);
      if (!ready.length) break;
      start(ready.reduce((a, b) => (b.wave > a.wave ? b : a)));
    }
  }
}
async function start(wish) {
  const { key, kind, s, run } = wish;
  queue = queue.filter((w) => w !== wish);
  running.add(key);
  busy[kind]++;
  try {
    await run();
  } catch (e) {
    trouble(s, kind, e);
  }
  running.delete(key);
  busy[kind]--;
  tell("picture", s);
  next();
}

async function make(s, part, size, cut = false) {
  const [width, height] = size;
  const bytes = await ask("picture", s.set, { specimen: s.index, part, size, cut });
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes), width, height), 0, 0);
  return { s, canvas, part };
}

/** The last ones used stay longest. */
function used(map, key) {
  const kept = map.get(key);
  if (kept) {
    map.delete(key);
    map.set(key, kept);
  }
  return kept;
}
function keep(key, picture) {
  large.set(key, picture);
  const bytes = ({ canvas }) => 4 * canvas.width * canvas.height;
  let all = [...large.values()].reduce((sum, p) => sum + bytes(p), 0);
  for (const [old, p] of large) {
    if (all <= ROOM || old === key) break;
    all -= bytes(p);
    forget(large, old);
  }
}
function forget(map, key) {
  // The memory of a canvas is not always given back at once otherwise.
  map.get(key).canvas.width = 0;
  map.delete(key);
}
/** Forgets the pictures of sets that are not there any more. */
export function prune() {
  queue = queue.filter((w) => known(w.s.set));
  for (const map of [small, large]) for (const [key, { s }] of map) if (!known(s.set)) forget(map, key);
}

// Pictures of a specimen. All are nothing until they are there -----------------------------

/** For a tile: its photograph around the specimen, or its model from the front. */
export function thumbnail(s) {
  const kept = used(small, s);
  // A model that was painted while WebGL was gone is empty.
  if (kept?.scale === scale() && (s.picture || kept.starts === starts)) return kept;
  const times = scale();
  const size = [TILE.w, TILE.h].map((v) => v * times);
  const run = async () => {
    const made = s.picture ? await make(s, fitted(TILE, s.frame, whole(s)), size) : { s, canvas: await snapshot(s, ...size) };
    small.set(s, { ...made, scale: times, starts });
    if (small.size > THUMBNAILS) forget(small, small.keys().next().value);
  };
  want("small", s, `small ${name(s)}`, run, s.picture ? "picture" : "model");
  return kept ?? null;
}

function picture(lane, s, part, size, cut) {
  const key = `${lane} ${name(s)} ${part} ${size}`;
  const kept = used(large, key);
  if (kept) return kept;
  want(lane, s, key, async () => keep(key, await make(s, part, size, cut)));
  return null;
}
const most = (size) => size.map((v) => Math.max(1, Math.min(LARGEST, Math.round(v))));

/** As much of it as a canvas shows, in the pixels of the screen; until then the small one. */
export const portrait = (s, g, part) => picture("portrait", s, part, most([g.canvas.width, g.canvas.height])) ?? thumbnail(s);

const reduced = (s) => Math.min(1, LARGEST / Math.max(...s.picture));
/** All of it. */
export const photograph = (s) => picture("whole", s, whole(s), most(s.picture.map((v) => v * reduced(s))));

/** A part of a very large one in its own pixels, if the whole is too coarse at this zoom. */
export function detail(s, [low, high], zoom) {
  if (zoom * devicePixelRatio < 1.2 * reduced(s) || reduced(s) === 1) return null;
  const step = 512;
  const part = [
    low.map((v) => Math.max(0, Math.floor(v / step) * step)),
    high.map((v, k) => Math.min(s.picture[k], Math.ceil(v / step) * step)),
  ];
  const size = [0, 1].map((k) => part[1][k] - part[0][k]);
  if (size.some((v) => v <= 0 || v > LARGEST)) return null;
  return picture("detail", s, part, size);
}

/** A part to be bent to a shape, without the rock if one knows where that is. */
export function cutout(s, part) {
  const size = [0, 1].map((k) => part[1][k] - part[0][k]);
  const factor = Math.min(1, (700 * scale()) / Math.max(...size));
  return picture("cut", s, part, most(size.map((v) => v * factor)), true);
}
