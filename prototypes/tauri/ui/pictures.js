// Photographs: made by Rust when they are needed, two at a time, and kept.

import { data, invoke, report } from "./state.js";

/** Of those that take megabytes only the last ones used are kept. */
const LARGE = 4e5;
const KEEP = 8;

/** Canvases, or null for a picture that could not be made. */
const kept = new Map();
const queue = [];
const running = new Set();
let arrived = () => {};
/** Calls back with the number of a photograph that has arrived. */
export const onPicture = (callback) => (arrived = callback);

/** The middle of a photograph with the specimen, sharp on this screen up to a size in CSS
 *  pixels. The small one has the form of the tiles in style.css. */
export const thumbnail = (photo) => picture("small", photo, [176, 198]);
export const portrait = (photo) => picture("portrait", photo, [520, 440]);
/** All of it. */
export const photograph = (photo) => picture("whole", photo);
/** Without the rock, to be bent to a shape. */
export const cutout = (photo) => picture("cut", photo);

/** How much a photograph is enlarged when its specimen fills a place. */
export const filling = (photo, width, height) => {
  const [w, h] = data.photos[photo].frame;
  return Math.min(width / w, height / h);
};
/** From places on a photograph to a canvas that shows it from the middle outwards. */
export const centred = (g, zoom) => (p) =>
  [g.w, g.h].map((size, k) => size / 2 + (p[k] - data.picture[k] / 2) * zoom);
/** Draws a picture of this module; `to` and `zoom` are for places on the whole photograph. */
export function lay(g, picture, to, zoom) {
  const [x, y] = to(data.picture.map((v) => v / 2));
  const [w, h] = [picture.width, picture.height].map((v) => (v * zoom) / picture.factor);
  g.drawImage(picture, x - w / 2, y - h / 2, w, h);
}

/** The picture as a canvas, or nothing until it is there. */
function picture(kind, photo, middle) {
  const scale = Math.min(3, Math.ceil(devicePixelRatio));
  let factor = kind === "cut" ? Math.min(1, 0.6 * scale) : 1;
  let size = data.picture.map((v) => Math.round(v * factor));
  if (middle) {
    size = middle.map((v, k) => Math.min(v * scale, data.picture[k]));
    factor = Math.min(1, filling(photo, ...size));
  }
  const key = `${kind} ${photo} ${size}`;
  if (kept.has(key)) {
    const canvas = kept.get(key);
    // The last ones used stay longest.
    kept.delete(key);
    kept.set(key, canvas);
    return canvas;
  }
  if (running.has(key) || queue.some((q) => q.key === key)) return null;
  const wanted = { key, kind, request: { photo, factor, size, cut: kind === "cut" } };
  if (kind === "small") {
    queue.push(wanted);
  } else {
    // Someone who leafs through the specimens needs only the last of these.
    const old = queue.findIndex((q) => q.kind === kind);
    if (old >= 0) queue.splice(old, 1);
    queue.unshift(wanted);
  }
  next();
  return null;
}

async function next() {
  if (running.size >= 2 || !queue.length) return;
  const { key, request } = queue.shift();
  running.add(key);
  kept.set(key, await fetchPicture(request));
  running.delete(key);
  const large = [...kept].filter(([, canvas]) => canvas && canvas.width * canvas.height > LARGE);
  for (const [old] of large.slice(0, -KEEP)) kept.delete(old);
  arrived(request.photo);
  next();
}

async function fetchPicture(request) {
  const [width, height] = request.size;
  try {
    const pixels = new ImageData(new Uint8ClampedArray(await invoke("picture", request)), width, height);
    const canvas = Object.assign(document.createElement("canvas"), { width, height, factor: request.factor });
    canvas.getContext("2d").putImageData(pixels, 0, 0);
    return canvas;
  } catch (e) {
    report(e);
    return null;
  }
}
