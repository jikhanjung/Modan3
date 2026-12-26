// Names that users gave can be long, and often differ only at their ends. They get two lines
// where there is room, and what still does not fit is taken out of the middle.

import { make } from "./state.js";

export const FONT = { text: "400 13px Plex", bold: "600 13px Plex", taxon: "italic 400 13px Plex", title: "600 24px Plex", group: "600 16px Plex", taxonGroup: "italic 600 16px Plex", small: "400 12px Plex" };

const g = document.createElement("canvas").getContext("2d");
const widths = new Map();
export function widthOf(text, font) {
  const key = `${font}|${text}`;
  let width = widths.get(key);
  if (width === undefined) {
    if (widths.size > 20000) widths.clear();
    g.font = font;
    width = g.measureText(text).width;
    widths.set(key, width);
  }
  return width;
}

/** Korean as its letters in the order of typing: 탭 is the beginning of 태백. The first
 *  range is that of the final consonants, the second that of the vowels. */
const FINALS = "ᄀ,ᄁ,ᄀᄉ,ᄂ,ᄂᄌ,ᄂᄒ,ᄃ,ᄅ,ᄅᄀ,ᄅᄆ,ᄅᄇ,ᄅᄉ,ᄅᄐ,ᄅᄑ,ᄅᄒ,ᄆ,ᄇ,ᄇᄉ,ᄉ,ᄊ,ᄋ,ᄌ,ᄎ,ᄏ,ᄐ,ᄑ,ᄒ".split(",");
const VOWELS = { ᅪ: "ᅩᅡ", ᅫ: "ᅩᅢ", ᅬ: "ᅩᅵ", ᅯ: "ᅮᅥ", ᅰ: "ᅮᅦ", ᅱ: "ᅮᅵ", ᅴ: "ᅳᅵ" };
const typed = (text) =>
  text
    .normalize("NFKD")
    .replace(/[\u{11a8}-\u{11c2}]/gu, (c) => FINALS[c.charCodeAt(0) - 0x11a8])
    .replace(/[\u{1161}-\u{1175}]/gu, (c) => VOWELS[c] ?? c);
/** Where a text holds another one, or -1. While that is `composing` its last syllable is not
 *  finished yet. */
export function holds(text, part, composing) {
  const [all, some] = [text, part].map((t) => t.toLowerCase());
  const at = all.indexOf(some);
  return at < 0 && composing ? typed(all).indexOf(typed(some)) : at;
}

const parts = window.Intl?.Segmenter && new Intl.Segmenter("ko");
/** What a reader takes for one letter must not be cut in two. */
const letters = (text) => (parts ? Array.from(parts.segment(text), (s) => s.segment) : [...text]);

/** The largest number up to `most` that passes, if every smaller one does too. */
function largest(most, passes) {
  let least = 0;
  while (least < most) {
    const middle = Math.ceil((least + most) / 2);
    if (passes(middle)) least = middle;
    else most = middle - 1;
  }
  return least;
}

/** A name in one line. */
export function clipped(text, font, room) {
  if (!text || widthOf(text, font) <= room) return text;
  const all = letters(text);
  // Slightly more of the end.
  const cut = (n) => `${all.slice(0, Math.floor(n / 2)).join("").trimEnd()}…${all.slice(all.length - Math.ceil(n / 2)).join("").trimStart()}`;
  return cut(largest(all.length - 1, (n) => widthOf(cut(n), font) <= room));
}

/** The beginning of a name, where its end says nothing that the beginning does not. */
export function begun(text, font, room) {
  if (widthOf(text, font) <= room) return text;
  const all = letters(text);
  const cut = (n) => `${all.slice(0, n).join("").trimEnd()}…`;
  return cut(largest(all.length - 1, (n) => widthOf(cut(n), font) <= room));
}

/** A name in one or two lines. */
function wrapped(text, font, room) {
  if (!text || widthOf(text, font) <= room) return [text];
  const all = letters(text);
  const start = (n) => all.slice(0, n).join("").trimEnd();
  const end = (from) => all.slice(from).join("").trim();
  const most = Math.max(1, largest(all.length, (n) => widthOf(start(n), font) <= room));
  // Between two words, or else after a mark within one, where both lines are most alike: a
  // single word on the last line looks lost.
  for (const gap of [/\s/, /[\-_/,.]/]) {
    let [best, least] = [0, room];
    for (let n = 1; n <= most; n++) {
      if (!gap.test(all[n - 1])) continue;
      const longer = Math.max(widthOf(start(n), font), widthOf(end(n), font));
      if (longer <= least) [best, least] = [n, longer];
    }
    if (best) return [start(best), end(best)];
  }
  if (widthOf(end(most), font) <= room) return [start(most), end(most)];
  const last = (n) => `…${end(all.length - n)}`;
  return [start(most), last(largest(all.length - most - 1, (n) => widthOf(last(n), font) <= room))];
}
/** Whether nothing of a name has to be left out. */
export function fits(text, font, room, lines) {
  const solid = (text) => text.replace(/\s/g, "");
  return lines === 1 ? widthOf(text, font) <= room : solid(wrapped(text, font, room).join("")) === solid(text);
}

/** Writes a name into an element, in as many lines as it may have. Whole on a pointer above it. */
export function putName(element, text, font, room, lines = 1) {
  const all = lines === 1 ? [clipped(text, font, room)] : wrapped(text, font, room);
  if (all.length === 1) element.textContent = all[0];
  else element.replaceChildren(...all.map((line) => make("span", { className: "name-line" }, line)));
  element.title = all.some((line) => line.includes("…")) && !text.includes("…") ? text : "";
}
/** The same as a new element. */
export function nameIn(tag, text, font, room, lines) {
  const element = make(tag, { className: "name" });
  putName(element, text, font, room, lines);
  return element;
}
