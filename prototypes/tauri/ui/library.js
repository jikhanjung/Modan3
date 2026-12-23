// The library: the tree of data sets, the contact sheet, the table and the chosen specimen.

import { $, choice, choose, current, data, derive, digits, icon, invoke, latest, make, meaning, placed, ring, sets, short, state, taxon, tell, written } from "./state.js";
import { casedCurve, casedWires, context, curvesOf, dot, drawing, gap, grid, markIcon } from "./draw.js";
import { centred, filling, lay, portrait as portraitOf, thumbnail } from "./pictures.js";
import { normal } from "./plate.js";
import { Camera, paintMesh, ready, turn } from "./surface.js";

const PAGE = $("#library");
const view = { mode: "sheet", grouping: "group", search: "", composing: false, shown: [] };
/** Tile and row of each specimen, made once: a field that is being typed in must stay. */
const parts = new Map();
let open = () => {};

export function start(openLandmarks) {
  open = openLandmarks;
  tree();
  choice($("#mode"), [["sheet", "도판"], ["table", "표"]], "sheet", (mode) => {
    view.mode = mode;
    summary();
    arrange();
  });
  choice($("#grouping"), [["group", "속"], ["locality", "산지"], ["", "없음"]], "group", (grouping) => {
    view.grouping = grouping;
    arrange();
  });
  const search = (e) => {
    view.search = $("#search").value.trim().toLowerCase();
    view.composing = e.type === "input" && e.isComposing;
    arrange();
  };
  $("#search").addEventListener("input", search);
  $("#search").addEventListener("compositionend", search);
  $("#sheet").addEventListener("keydown", walk);
  // The words above it may take one line more or less.
  new ResizeObserver(() => PAGE.hidden || bent()).observe($("#bent .fill"));
}

function tree() {
  const root = make("button", { className: "row" }, icon("M5.5 8 10 12.5 14.5 8"), "캄브리아기 삼엽충");
  const leaf = (set) => {
    const { name, specimens } = sets[set];
    const row = make("button", { className: "row leaf" }, name, make("span", { className: "end quiet" }, String(specimens.length)));
    row.dataset.set = set;
    row.setAttribute("role", "treeitem");
    row.addEventListener("click", () => choose(sets[set].specimens[sets[set].chosen]));
    return row;
  };
  const children = make("div", {}, leaf("photos"), leaf("scans"));
  children.setAttribute("role", "group");
  root.setAttribute("role", "treeitem");
  root.setAttribute("aria-expanded", "true");
  root.addEventListener("click", () => {
    children.hidden = !children.hidden;
    root.setAttribute("aria-expanded", String(!children.hidden));
  });
  $("#tree").replaceChildren(root, children);
  if (sets.file) $("#tree").append(leaf("file"));
}

/** 17/18 beside an empty place. */
export const shortage = (s) =>
  short(s) ? make("span", { className: "short" }, ring(), `${placed(s)}/${s.landmarks.length}`) : null;

/** Centroid size, in pixels for a photograph. */
function sizeText(s, n = digits(s)) {
  if (s.size === null) return "";
  if (n > 8) return written(s.size, n);
  return s.size.toLocaleString("ko", { minimumFractionDigits: n, maximumFractionDigits: n });
}
/** The genus with the mark that it has in the shape space. */
export const genus = (s) => (s.group === undefined ? [] : [markIcon(s.group), make("i", {}, taxon(s))]);

// Sheet and table ---------------------------------------------------------------

function partsOf(s) {
  if (parts.has(s)) return parts.get(s);
  const tile = make("button", { className: "tile" }, make("canvas"));
  const lines = [0, 1].map(() => make("span", { className: "line" }, make("span"), make("span")));
  tile.append(...lines);
  tile.addEventListener("click", () => choose(s));
  tile.addEventListener("dblclick", open);

  const row = make("tr", { className: "item" });
  const name = field(s, "name", "이름");
  const note = field(s, "note", "메모");
  note.placeholder = "메모 쓰기";
  row.append(
    make("td", { className: "picture" }, make("canvas")),
    make("td", { className: "edit name" }, name),
    make("td", {}, make("span", { className: "genus" }, ...genus(s))),
    make("td", {}, s.locality ?? ""),
    make("td", { className: "number" }),
    make("td", { className: "edit" }, note),
  );
  row.addEventListener("click", () => current() === s || choose(s));
  row.addEventListener("focusin", () => current() === s || choose(s));
  const made = { tile, row };
  parts.set(s, made);
  update(s);
  return made;
}

function field(s, key, text) {
  const input = make("input", { value: s[key], spellcheck: false, autocomplete: "off" });
  input.setAttribute("aria-label", text);
  input.addEventListener("input", () => {
    s[key] = input.value;
    tell("specimen", s);
  });
  input.addEventListener("keydown", (e) => {
    // Enter also ends a Korean syllable; only the next one leaves the field.
    if (e.key === "Enter" && !e.isComposing) input.blur();
  });
  return input;
}

/** Brings the captions and cells of a specimen up to date, but not its fields. */
function update(s) {
  const { tile, row } = parts.get(s);
  const [first, second] = tile.querySelectorAll(".line");
  first.firstChild.replaceChildren(make("b", {}, s.name));
  first.lastChild.replaceChildren(shortage(s) ?? "");
  second.firstChild.replaceChildren(make("span", { className: "quiet" }, s.locality ?? ""));
  second.lastChild.className = "quiet";
  second.lastChild.replaceChildren(s.photo === undefined ? sizeText(s) : sizeText(s, 0));
  row.cells[4].replaceChildren(shortage(s) ?? sizeText(s));
}

/** Korean as its letters in the order of typing: 탭 is the beginning of 태백. The first
 *  range is that of the final consonants, the second that of the vowels. */
const FINALS = "ᄀ,ᄁ,ᄀᄉ,ᄂ,ᄂᄌ,ᄂᄒ,ᄃ,ᄅ,ᄅᄀ,ᄅᄆ,ᄅᄇ,ᄅᄉ,ᄅᄐ,ᄅᄑ,ᄅᄒ,ᄆ,ᄇ,ᄇᄉ,ᄉ,ᄊ,ᄋ,ᄌ,ᄎ,ᄏ,ᄐ,ᄑ,ᄒ".split(",");
const VOWELS = { ᅪ: "ᅩᅡ", ᅫ: "ᅩᅢ", ᅬ: "ᅩᅵ", ᅯ: "ᅮᅥ", ᅰ: "ᅮᅦ", ᅱ: "ᅮᅵ", ᅴ: "ᅳᅵ" };
const letters = (text) =>
  text
    .normalize("NFKD")
    .replace(/[\u{11a8}-\u{11c2}]/gu, (c) => FINALS[c.charCodeAt(0) - 0x11a8])
    .replace(/[\u{1161}-\u{1175}]/gu, (c) => VOWELS[c] ?? c);

function found(s) {
  const texts = [s.name, taxon(s), s.locality ?? "", s.note].map((text) => text.toLowerCase());
  if (texts.some((text) => text.includes(view.search))) return true;
  // The last syllable is not finished yet.
  return view.composing && texts.some((text) => letters(text).includes(letters(view.search)));
}

/** Puts tiles or rows under their headings. */
function arrange() {
  const { specimens } = sets[state.set];
  const shown = specimens.filter(found);
  const key = specimens.some((s) => s.group !== undefined) ? view.grouping : "";
  $("#grouping").parentElement.classList.toggle("alone", specimens.every((s) => s.group === undefined));
  const names = key === "group" ? data.groups : [...new Set(data.photos.map((s) => s.locality))];
  const groups = key
    ? names.map((name, i) => [name, i, shown.filter((s) => s[key] === (key === "group" ? i : name))])
    : [["", 0, shown]];
  const heading = (name, i, members) => [
    markIcon(i),
    key === "group" ? make("i", {}, name) : make("b", {}, name),
    make("span", { className: "group-count" }, String(members.length)),
  ];
  // Pictures come in this order.
  view.shown = groups.flatMap((g) => g[2]);
  const sheet = view.mode === "sheet";
  const blocks = groups
    .filter((g) => g[2].length)
    .map(([name, i, members]) => {
      const items = members.map((s) => partsOf(s)[sheet ? "tile" : "row"]);
      if (sheet) {
        return make("section", {}, name ? make("h2", {}, ...heading(name, i, members)) : null, make("div", { className: "tiles" }, ...items));
      }
      const head = make("tr", {}, make("th", { colSpan: key === "group" ? 5 : 6 }, make("h2", {}, ...heading(name, i, members))));
      return make("tbody", {}, name ? head : null, ...items);
    });
  $("#sheet").hidden = !sheet || !shown.length;
  $("#table").hidden = sheet || !shown.length;
  $("#none").hidden = shown.length > 0;
  if (sheet) {
    $("#sheet").replaceChildren(...blocks);
  } else {
    // The heading already says the genus.
    $("#table").classList.toggle("by-genus", key === "group");
    for (const body of [...$("#table table").tBodies]) body.remove();
    $("#table table").append(...blocks);
  }
  paintTiles();
}

/** Arrow keys go through the sheet. */
function walk(e) {
  const tile = e.target.closest(".tile");
  const all = [...$("#sheet").querySelectorAll(".tile")];
  const at = all.indexOf(tile);
  if (at < 0) return;
  const box = tile.getBoundingClientRect();
  const beside = (sign) => {
    // The nearest tile of the next line, also in the next group.
    const line = all.map((t) => [t, t.getBoundingClientRect()]).filter(([, b]) => sign * (b.top - box.top) > 1);
    const top = sign > 0 ? Math.min(...line.map(([, b]) => b.top)) : Math.max(...line.map(([, b]) => b.top));
    const away = ([, b]) => Math.abs(b.left - box.left);
    return line.filter(([, b]) => b.top === top).sort((a, b) => away(a) - away(b))[0]?.[0];
  };
  const step = { ArrowLeft: () => all[at - 1], ArrowRight: () => all[at + 1], ArrowUp: () => beside(-1), ArrowDown: () => beside(1) }[e.key];
  const to = step?.();
  if (!to) return;
  e.preventDefault();
  to.focus();
  to.click();
}

/** The picture of a specimen in the sheet or the table, if it is on the page. */
function pictureOf(s) {
  const { tile, row } = parts.get(s) ?? {};
  const canvas = view.mode === "sheet" ? tile?.firstChild : row?.cells[0].firstChild;
  return canvas?.isConnected ? canvas : null;
}

function paintTiles() {
  const width = $("#sheet").clientWidth - 36;
  if (width > 0) {
    // Whole pixels, so that the captions of a line stand at one height.
    const across = Math.floor((width + 12) / (Math.min(176, Math.max(118, width / 12)) + 12));
    $("#sheet").style.setProperty("--tile", `${Math.floor((width + 12) / across) - 12}px`);
  }
  for (const s of view.shown) paintTile(s, pictureOf(s));
}

/** A specimen that fills its place in the sheet, the strip or the table. */
export function paintTile(s, canvas) {
  if (!canvas.clientWidth) return;
  const g = context(canvas);
  if (s.scan !== undefined) {
    if (ready(s.scan)) paintMesh(g, 0, 0, s.scan, new Camera(turn(0, 0), 0.47 * g.h, g.w, g.h));
    return;
  }
  const zoom = filling(s.photo, g.w, g.h);
  const to = centred(g, zoom);
  if (s.photograph) {
    const picture = thumbnail(s.photo);
    if (picture) lay(g, picture, to, zoom);
  } else {
    derive(s);
    drawing(g, s, to);
  }
}

// The chosen specimen -------------------------------------------------------------

function facts() {
  const s = current();
  const name = make("h1", {}, make("span", {}, s.name), ...genus(s));
  const list = make("dl");
  const fact = (term, ...text) => list.append(make("dt", {}, term), make("dd", {}, ...text));
  if (s.locality) fact("산지", s.locality);
  if (s.size !== null) fact("중심 크기", sizeText(s) + (s.photo === undefined ? "" : " px"));
  if (short(s)) {
    const missing = s.landmarks.flatMap((p, i) => (p ? [] : [meaning(s, i)]));
    fact("랜드마크", shortage(s), missing.length < 3 ? ` ${missing.join(", ")}` : "");
  }
  if (s.scan !== undefined) fact("삼각형", s.triangles.toLocaleString("ko"));
  if (s.note) fact("메모", s.note);
  const edit = make("button", { className: "button primary" }, "랜드마크 편집");
  edit.addEventListener("click", open);
  $("#facts").replaceChildren(name, list, edit);
}

function portrait() {
  const s = current();
  const g = context($("#portrait"));
  if (s.scan !== undefined) {
    const camera = new Camera(turn(0, 0), 0.47 * Math.min(g.w, g.h), g.w, g.h);
    if (ready(s.scan)) paintMesh(g, 0, 0, s.scan, camera);
    const at = s.landmarks.map((p) => p && camera.project(normal(s, p)).slice(0, 2));
    if (s.set !== "file") casedWires(g, at, 1);
    for (const p of at) if (p) dot(g, p, 3);
    return;
  }
  const zoom = filling(s.photo, g.w, g.h);
  const to = centred(g, zoom);
  derive(s);
  const picture = s.photograph && (portraitOf(s.photo) ?? thumbnail(s.photo));
  if (picture) lay(g, picture, to, zoom);
  if (s.derived?.grid) grid(g, s.derived.grid, to);
  const at = s.landmarks.map((p) => p && to(p));
  casedWires(g, at, 1);
  if (s.derived) {
    s.derived.semi.forEach((c) => casedCurve(g, c.map(to), 1.5));
    s.derived.expected.forEach((p, i) => p && !s.absent[i] && gap(g, to(p), 7));
  }
  for (const p of at) if (p) dot(g, p, 3);
}

const bend = latest(async (s) => {
  const canvas = $("#bent canvas");
  const box = $("#bent .fill");
  if (box.hidden) return;
  const bent = await invoke("shape", {
    request: { axes: [0, 1], position: [0, 0], specimen: s.photo, factor: 1, aspect: 1, photograph: null },
  });
  if (s !== current()) return;
  $("#bent small").textContent = `평균과의 거리 ${written(bent.distance, 3)}`;
  const g = context(canvas);
  const [low, high] = [Math.min, Math.max].map((end) => [0, 1].map((k) => end(...bent.grid.nodes.map((p) => p[k]))));
  const k = Math.min((g.w - 16) / (high[0] - low[0]), (g.h - 16) / (high[1] - low[1]));
  const to = (p) => [g.w, g.h].map((size, i) => size / 2 + (p[i] - (low[i] + high[i]) / 2) * k);
  grid(g, bent.grid, to);
  const at = bent.shape.map(to);
  casedWires(g, at, 1);
  for (const c of curvesOf(at)) casedCurve(g, c, 1.5);
  for (const p of at.slice(0, s.landmarks.length)) dot(g, p, 2.5);
});

function bent() {
  const s = current();
  $("#bent").hidden = s.scan !== undefined;
  $("#bent .fill").hidden = $("#bent small").hidden = !s.analysed;
  const text = s.analysed ? "" : "랜드마크를 모두 찍은 표본만 평균과 비교합니다.";
  $("#bent p").textContent = s.changed ? "바뀐 랜드마크는 다음 분석에 들어갑니다." : text;
  $("#bent p").style.paddingBottom = $("#bent p").textContent ? "12px" : "";
  if (s.analysed) bend(s);
}

// ---------------------------------------------------------------------------------

/** What there is in the set, and once for all of the sheet what the numbers mean. */
function summary() {
  const { specimens } = sets[state.set];
  const unfinished = specimens.filter(short).length;
  const photos = state.set === "photos";
  const parts = [`표본 ${specimens.length}개${unfinished ? `, 덜 찍은 표본 ${unfinished}개` : ""}`];
  if (view.mode === "sheet") parts.push(photos ? "사진 아래 숫자는 중심 크기(px)" : "모델 아래 숫자는 중심 크기(단위 없음)");
  $("#set-count").textContent = parts.join(". ");
  $("#size-head").textContent = photos ? "중심 크기 (px)" : "중심 크기";
}

/** Everything of the screen that depends on the chosen specimen or set. */
export function refresh() {
  $("#set-name").textContent = sets[state.set].name;
  summary();
  for (const row of $("#tree").querySelectorAll("[data-set]")) row.setAttribute("aria-selected", String(row.dataset.set === state.set));
  arrange();
  chosen();
}

function chosen() {
  for (const [s, { tile, row }] of parts) {
    tile.setAttribute("aria-selected", String(s === current()));
    row.setAttribute("aria-selected", String(s === current()));
  }
  facts();
  portrait();
  bent();
}

let shownSet = null;
export function changed(what, s) {
  if (s && parts.has(s)) update(s);
  if (PAGE.hidden) return;
  if (what === "chosen") {
    if (shownSet === state.set) chosen();
    else refresh();
  } else if (what === "specimen") {
    if (s === current()) {
      facts();
      portrait();
    }
    if (s.photograph === false && pictureOf(s)) paintTile(s, pictureOf(s));
  } else {
    // Not the rows: in one of them somebody may be typing.
    resized();
  }
  shownSet = state.set;
}
export function pictureArrived(photo) {
  if (PAGE.hidden) return;
  const s = data.photos[photo];
  if (pictureOf(s)) paintTile(s, pictureOf(s));
  if (s === current()) portrait();
}
export function resized() {
  paintTiles();
  portrait();
  bent();
}
/** For the self-test. */
export const setMode = (mode) => $("#mode").children[mode === "sheet" ? 0 : 1].click();
