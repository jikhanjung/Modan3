// The library: the tree of data sets, the contact sheet, the table and the chosen specimen.

import { $, ask, choice, choose, code, current, derive, enter, groupOf, invoke, latest, library, look, make, meaning, placed, ring, short, state, tell, untraced, written } from "./state.js";
import { context, curvesOf, casedCurve, casedWires, dots, fitted, gap, grid, markIcon, onto } from "./draw.js";
import { FONT, clipped, fits, nameIn, putName, widthOf } from "./names.js";
import { lay, portrait as portraitOf } from "./pictures.js";
import { Camera, normal, paintMesh, ready, turn, usable } from "./surface.js";
import { repaint, sketch, unwatch, watch } from "./tiles.js";

const PAGE = $("#library");
const SHEET = $("#sheet");
const TABLE = $("#table");
/** `by` is the variable that sorts the specimens, or null. */
const view = { mode: "sheet", by: null, search: "", composing: false, shown: [], tile: 0, columns: null };
/** Tile and row of each specimen, made once: a field that is being typed in must stay. */
const parts = new WeakMap();
let open = () => {};

export function start(openLandmarks) {
  open = openLandmarks;
  choice($("#mode"), [["sheet", "도판"], ["table", "표"]], "sheet", (mode) => {
    view.mode = mode;
    summary();
    arrange();
  });
  const search = (e) => {
    view.search = $("#search").value.trim().toLowerCase();
    view.composing = e.type === "input" && e.isComposing;
    arrange();
  };
  $("#search").addEventListener("input", search);
  $("#search").addEventListener("compositionend", search);
  SHEET.addEventListener("keydown", walk);
  startImport();
  // The words above it may take one line more or less.
  new ResizeObserver(() => PAGE.hidden || bent()).observe($("#bent .fill"));
}

// The tree and the import -------------------------------------------------------------

let treeFor = "";
function tree() {
  // While it is pressed a row must stay.
  const key = JSON.stringify([library.sets, state.set?.id]);
  if (key === treeFor) return;
  treeFor = key;
  const rows = library.sets.map((set, i) => {
    const room = 208 - 16 * set.depth;
    const inside = (library.sets[i + 1]?.depth ?? 0) > set.depth;
    // The example is something else than what the user brought.
    const apart = !set.imported && library.sets[i - 1]?.imported;
    const indent = (row) => {
      row.style.paddingLeft = `${8 + 16 * set.depth}px`;
      row.classList.toggle("apart", Boolean(apart));
      row.setAttribute("role", "treeitem");
      row.setAttribute("aria-level", String(set.depth + 1));
      return row;
    };
    // One that only holds others.
    if (!set.specimens && inside) return indent(make("div", { className: "row quiet" }, nameIn("span", set.name, FONT.text, room)));
    const count = set.specimens.toLocaleString("ko");
    const chosen = set.id === state.set?.id;
    const font = chosen ? FONT.bold : FONT.text;
    const row = make("button", { className: "row" }, nameIn("span", set.name, font, room - 8 - widthOf(count, FONT.text)), make("span", { className: "end quiet" }, count));
    row.setAttribute("aria-selected", String(chosen));
    row.dataset.set = set.id;
    row.addEventListener("click", () => enter(set.id));
    return indent(row);
  });
  const focused = document.activeElement?.closest("#tree [data-set]")?.dataset.set;
  $("#tree").replaceChildren(...rows);
  if (focused) $(`#tree [data-set="${focused}"]`)?.focus();
}

let choosing = false;
let stopping = false;
/** How much of the bar is filled. */
let filled = 0;
function startImport() {
  $("#open-library").addEventListener("click", async () => {
    choosing = true;
    importing();
    try {
      await invoke("open_library");
    } finally {
      choosing = false;
      await look();
    }
  });
  $("#busy button").addEventListener("click", () => {
    stopping = true;
    importing();
    invoke("stop_import");
  });
  const list = $("#warnings");
  const show = (on) => {
    list.hidden = !on;
    if (on) $("button", list).focus();
    else $("#not-moved").focus();
  };
  $("#not-moved").addEventListener("click", () => show(list.hidden));
  $("button", list).addEventListener("click", () => show(false));
  list.addEventListener("keydown", (e) => e.key === "Escape" && show(false));
  addEventListener("pointerdown", (e) => {
    if (!list.hidden && !e.target.closest("#warnings, #not-moved")) list.hidden = true;
  });
}

/** The words below the tree. */
function importing() {
  const { opening, report, failure } = library;
  $("#open-library").hidden = Boolean(opening);
  $("#open-library").disabled = choosing;
  $("#open-library").textContent = choosing ? "파일 창이 열려 있습니다" : "Modan2 자료 열기…";
  $("#busy").hidden = !opening;
  stopping &&= Boolean(opening?.importing);
  $("#busy button").disabled = stopping;
  $("#busy button").textContent = stopping ? "그만두는 중" : "그만두기";
  if (opening) {
    const { copied } = opening;
    // At the end it reads the copy: the bar stays full.
    filled = copied ? copied[0] / copied[1] : filled && 1;
    $("#busy p").textContent = copied ? `그림과 모델 복사 중 ${copied[0]} / ${copied[1]}` : "자료를 읽는 중";
    $("#busy .progress").hidden = $("#busy button").hidden = !opening.importing;
    $("#busy .progress span").style.width = `${100 * filled}%`;
  } else {
    filled = 0;
  }
  $("#brought").hidden = !report || Boolean(opening);
  if (report) {
    const n = (v) => v.toLocaleString("ko");
    const [brought, lost = ""] = report.sentences;
    $("#brought p").textContent = brought;
    $("#lost").textContent = lost;
    $("#not-moved").hidden = !report.warnings.length;
    $("#not-moved").textContent = `그대로 옮기지 못한 것 ${n(report.warnings.length)}건`;
    $("#warnings ul").replaceChildren(...report.warnings.map((text) => make("li", {}, text)));
  } else {
    $("#warnings").hidden = true;
  }
  $("#failure").hidden = !failure || Boolean(opening);
  $("#failure").textContent = failure ?? "";
}

// Words about a specimen -------------------------------------------------------------

/** 17/18 beside an empty place. */
export const shortage = (s) =>
  short(s) ? make("span", { className: "short" }, ring(), `${placed(s)}/${s.landmarks.length}`) : null;

/** For numbers with thousands, by their digits. To make one takes long. */
const formats = [];
/** Centroid size in the unit of the set. */
function sizeText({ size, set }) {
  const n = set.decimals;
  if (size === null) return "";
  if (n > 8) return written(size, n);
  formats[n] ??= new Intl.NumberFormat("ko", { minimumFractionDigits: n, maximumFractionDigits: n });
  return formats[n].format(size);
}
const value = (s, v) => (s.values[v] === null ? "" : s.set.variables[v].values[s.values[v]]);
const isTaxon = (s, v) => s.set.variables[v].taxon;

/** The mark and the name of the group that a specimen has by a variable. */
export function groupMark(s, by, room, title = false) {
  const group = groupOf(s, by);
  if (!group) return [];
  const taxon = isTaxon(s, by);
  const font = title ? [FONT.group, FONT.taxonGroup] : [FONT.text, FONT.taxon];
  return [markIcon(group.sign), nameIn(taxon ? "i" : "span", group.name, font[Number(taxon)], room)];
}

/** The name of a specimen as a title, with its group beside it or, if the name is long, below. */
export function titleOf(s, by, room) {
  const name = nameIn("span", s.name, FONT.title, room, 2);
  return [name, make("span", { className: name.children.length ? "group under" : "group" }, ...groupMark(s, by, room - 24, true))];
}

// Sheet and table ---------------------------------------------------------------

/** The tile or the row of a specimen, made when it is shown for the first time. */
function partOf(s, kind) {
  if (!parts.has(s)) parts.set(s, { wrote: {} });
  return (parts.get(s)[kind] ??= kind === "tile" ? tileOf(s) : rowOf(s));
}

function tileOf(s) {
  const tile = make("button", { className: "tile" }, make("canvas"), make("span", { className: "caption" }));
  tile.addEventListener("click", () => {
    // The arrow keys start from it, and WebKit gives no focus to a button that is clicked.
    tile.focus({ preventScroll: true });
    choose(s);
  });
  tile.addEventListener("dblclick", open);
  watch(SHEET, tile.firstChild, s);
  return tile;
}
function rowOf(s) {
  const row = make("tr", { className: "item" });
  row.append(
    make("td", { className: "picture" }, make("canvas")),
    make("td", { className: "edit name" }, field(s, "name", "이름")),
    ...s.set.variables.map((v) => make("td", { className: v.numeric ? "value number" : "value" })),
    make("td", { className: "number" }),
    make("td", { className: "edit" }, field(s, "note", "메모")),
  );
  $("[aria-label=메모]", row).placeholder = "메모 쓰기";
  row.addEventListener("click", () => current() === s || choose(s));
  row.addEventListener("focusin", () => current() === s || choose(s));
  watch(TABLE, row.cells[0].firstChild, s);
  return row;
}

/** Gives up the tiles and rows of a set. Of those in a hidden list nobody would hear that they
 *  are out of sight. */
function giveUp(set) {
  for (const s of set.specimens) {
    const { tile, row } = parts.get(s) ?? {};
    if (tile) unwatch(SHEET, tile.firstChild);
    if (row) unwatch(TABLE, row.cells[0].firstChild);
    tile?.remove();
    row?.remove();
    parts.delete(s);
  }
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
  // Shown instead of a text that is too long, unless it is being changed.
  return make("div", { className: "field-in-table" }, input, make("span"));
}

/** Brings the caption or the cells of a specimen up to date, but not its fields. */
function update(s) {
  const made = parts.get(s);
  const sheet = view.mode === "sheet";
  const part = made?.[sheet ? "tile" : "row"];
  if (!part) return;
  const key = [s.name, s.note, s.size, placed(s), sheet ? [view.tile, view.by] : view.columns?.key].join("|");
  if (made.wrote[view.mode] === key) return;
  made.wrote[view.mode] = key;
  if (sheet) caption(s, part);
  else cells(s, part);
}

/** Name, the first variable that the headings do not say, and centroid size. */
function caption(s, tile) {
  const missing = shortage(s);
  const width = missing ? widthOf(missing.textContent, FONT.text) + 18 : 0;
  // Beside a long name there is no room for it.
  const beside = missing && widthOf(s.name, FONT.bold) + width <= view.tile;
  const size = missing && !beside ? missing : make("span", { className: "quiet" }, sizeText(s));
  const other = s.set.variables.findIndex((_, v) => v !== view.by);
  const room = view.tile - 8 - (missing && !beside ? width : widthOf(size.textContent, FONT.text));
  const taxon = other >= 0 && isTaxon(s, other);
  const text = other < 0 ? "" : value(s, other);
  tile.lastChild.replaceChildren(
    make("span", { className: "line" }, nameIn("b", s.name, FONT.bold, view.tile - (beside ? width : 0), 2), beside ? missing : null),
    make("span", { className: "line quiet" }, text ? nameIn(taxon ? "i" : "span", text, taxon ? FONT.taxon : FONT.text, Math.max(0, room)) : null, size),
  );
}

function cells(s, row) {
  const { shown, widths } = view.columns;
  const all = [...row.cells];
  for (const [cell, text] of [[all[1], s.name], [all[all.length - 1], s.note]]) {
    const [input, instead] = cell.firstChild.children;
    const font = cell === all[1] ? FONT.bold : FONT.text;
    const room = widths[cell === all[1] ? 1 : widths.length - 1] - 16 - (cell === all[1] ? 0 : 8);
    putName(instead, text, font, room);
    cell.firstChild.classList.toggle("long", Boolean(instead.title));
    input.title = instead.title;
  }
  s.set.variables.forEach((variable, v) => {
    const cell = all[2 + v];
    const at = shown.indexOf(v);
    cell.hidden = at < 0;
    if (at < 0) return;
    const group = v === s.set.grouping ? groupOf(s, v) : null;
    const [tag, font] = variable.taxon ? ["i", FONT.taxon] : ["span", FONT.text];
    cell.replaceChildren(group ? markIcon(group.sign) : "", nameIn(tag, value(s, v), font, widths[2 + at] - 16 - (group ? 18 : 0)));
  });
  const size = all[all.length - 2];
  size.hidden = s.set.free;
  size.replaceChildren(shortage(s) ?? sizeText(s));
}

/** The variables that there is room for, and the width of every column. */
function columns() {
  const { set } = state;
  const room = TABLE.clientWidth - 28;
  if (room <= 0) return;
  const pad = 16;
  const longest = (texts, font) => Math.max(0, ...texts.map((t) => widthOf(t, font)));
  const needed = (v) => {
    const { name, values, taxon } = set.variables[v];
    const mark = v === set.grouping ? 18 : 0;
    return Math.min(220, Math.max(widthOf(name, FONT.small), longest(values, taxon ? FONT.taxon : FONT.text) + mark) + pad);
  };
  const sizes = `중심 크기${set.unit === "단위 없음" ? "" : ` (${set.unit})`}`;
  const size = set.free ? 0 : Math.max(widthOf(sizes, FONT.small), longest(set.specimens.map((s) => shortage(s)?.textContent ?? sizeText(s)), FONT.text)) + pad;
  // Enough to say that one can write there.
  let note = 82;
  // The names come first: without them the other columns say nothing.
  const name = Math.min(room - 37 - size - note, 400, Math.max(0.18 * room, longest(set.specimens.map((s) => s.name), FONT.bold) + pad + 8));
  let left = room - 37 - name - size - note;
  if (set.specimens.some((s) => s.note)) {
    const more = Math.min(left, 70);
    note += more;
    left -= more;
  }
  const shown = [];
  for (let v = 0; v < set.variables.length; v++) {
    if (v === view.by) continue;
    if (needed(v) > left) break;
    left -= needed(v);
    shown.push(v);
  }
  // Narrow columns are easier to tell apart with some room between them.
  const columns = shown.map((v) => {
    const more = Math.min(left, Math.max(0, 0.14 * room - needed(v)));
    left -= more;
    return needed(v) + more;
  });
  const widths = [37, name, ...columns, ...(size ? [size] : []), note + left].map(Math.floor);
  view.columns = { shown, widths, key: [shown, widths].join("|") };
  const heads = ["", "이름", ...shown.map((v) => set.variables[v].name), ...(size ? [sizes] : []), "메모"];
  $("colgroup", TABLE).replaceChildren(...widths.map((w) => Object.assign(make("col"), { width: w })));
  $("thead tr", TABLE).replaceChildren(
    ...heads.map((text, i) => {
      const numeric = set.variables[shown[i - 2]]?.numeric || (size && i === heads.length - 2);
      const head = make("th", { className: numeric ? "number" : "" });
      putName(head, text, FONT.small, widths[i] - pad);
      return head;
    }),
  );
  for (const head of TABLE.querySelectorAll("tbody th")) head.colSpan = widths.length;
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
  if (!view.search) return true;
  const texts = [s.name, s.note, ...s.values.map((_, v) => value(s, v))].map((text) => text.toLowerCase());
  if (texts.some((text) => text.includes(view.search))) return true;
  // The last syllable is not finished yet.
  return view.composing && texts.some((text) => letters(text).includes(letters(view.search)));
}

/** The groups under their headings. */
function groups() {
  const { set } = state;
  const grouping = set.groupings.find((g) => g.variable === view.by);
  const all = grouping?.groups ?? [{ name: "", sign: null, members: set.specimens.map((_, i) => i) }];
  return all
    .map(({ name, sign, members }) => ({ name, sign, members: members.map((i) => set.specimens[i]).filter(found) }))
    .filter((g) => g.members.length);
}

/** Puts tiles or rows under their headings. */
function arrange() {
  const { set } = state;
  const sheet = view.mode === "sheet";
  const shown = groups();
  // Pictures come in this order.
  view.shown = shown.flatMap((g) => g.members);
  const none = !view.shown.length;
  SHEET.hidden = !sheet || none;
  TABLE.hidden = sheet || none;
  $("#none").hidden = !none;
  $("#none").textContent = set.specimens.length ? "찾는 말에 맞는 표본이 없습니다." : "표본이 없습니다.";
  const taxon = view.by !== null && set.variables[view.by].taxon;
  const heading = ({ name, sign, members }) =>
    make("h2", {},
      markIcon(sign),
      nameIn(taxon && members[0].values[view.by] !== null ? "i" : "span", name, taxon ? FONT.taxonGroup : FONT.group, (sheet ? SHEET : TABLE).clientWidth - 120),
      make("span", { className: "group-count" }, members.length.toLocaleString("ko")),
    );
  if (sheet) {
    tileWidth();
    SHEET.replaceChildren(
      ...shown.map((g) => make("section", {}, g.name ? heading(g) : null, make("div", { className: "tiles" }, ...g.members.map((s) => partOf(s, "tile"))))),
    );
  } else {
    for (const body of [...$("table", TABLE).tBodies]) body.remove();
    $("table", TABLE).append(
      ...shown.map((g) => make("tbody", {}, g.name ? make("tr", {}, make("th", {}, heading(g))) : null, ...g.members.map((s) => partOf(s, "row")))),
    );
    columns();
  }
  view.shown.forEach(update);
  select();
}

/** Whole pixels, so that the captions of a line stand at one height. */
function tileWidth() {
  const width = SHEET.clientWidth - 36;
  if (width <= 0) return;
  const across = Math.floor((width + 12) / (Math.min(176, Math.max(118, width / 12)) + 12));
  view.tile = Math.floor((width + 12) / across) - 12;
  SHEET.style.setProperty("--tile", `${view.tile}px`);
}

/** Arrow keys go through the sheet. */
function walk(e) {
  const tile = e.target.closest(".tile");
  const all = [...SHEET.querySelectorAll(".tile")];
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

// The chosen specimen -------------------------------------------------------------

function facts() {
  const s = current();
  const room = $("#facts").clientWidth - 32;
  // As wide as the names of the facts, but most of it is for what they are.
  const names = [...s.set.variables.map((v) => v.name), "중심 크기"];
  const terms = Math.ceil(Math.min(0.42 * room, Math.max(72, ...names.map((name) => widthOf(name, FONT.text)))));
  const all = [];
  /** `must` keeps one that others make room for. */
  const fact = (term, content, must = false) => all.push({ term, content, must, lines: content.querySelectorAll?.(".name-line").length || 1 });
  const text = (t, taxon) => nameIn(taxon ? "i" : "span", t, taxon ? FONT.taxon : FONT.text, room - terms - 8, 2);
  s.set.variables.forEach((variable, v) => {
    if (v !== s.set.grouping && s.values[v] !== null) fact(variable.name, text(value(s, v), variable.taxon));
  });
  if (s.size !== null) fact("중심 크기", [sizeText(s), s.set.unit].filter((t) => t !== "단위 없음").join(" "), true);
  if (short(s)) fact("랜드마크", shortage(s), true);
  if (untraced(s)) {
    const open = s.traces.filter((_, c) => !s.set.curves[c].closed);
    fact("곡선", make("span", { className: "short" }, ring(), `${open.filter((trace) => trace.length).length}/${open.length}`), true);
  }
  for (const [term, absent] of [["남은 것", false], ["없는 점", true]]) {
    const missing = s.landmarks.flatMap((p, i) => (p || s.absent[i] !== absent ? [] : [i]));
    if (!missing.length) continue;
    const words = [meaning, code].map((name) => missing.map((i) => name(s, i)));
    const whole = words.find((names) => names.every(Boolean) && fits(names.join(", "), FONT.text, room - terms - 8, 1));
    fact(term, whole?.join(", ") ?? `${missing.length.toLocaleString("ko")}개`);
  }
  if (s.problem) fact("파일", make("span", { className: "alert" }, s.problem), true);
  if (s.note) fact("메모", text(s.note));

  // The last ones make room for the button, and for the grid if there is one.
  const height = PAGE.clientHeight - $("#portrait").clientHeight - (bendable(s) ? 285 : 130);
  let lines = all.reduce((sum, f) => sum + f.lines, 0) + (s.problem ? 1 : 0);
  for (let i = all.length - 1; i >= 0 && 24 * lines > height; i--) {
    if (!all[i].must) lines -= all.splice(i, 1)[0].lines;
  }
  const list = make("dl", {}, ...all.flatMap(({ term, content }) => [nameIn("dt", term, FONT.text, terms), make("dd", {}, content)]));
  list.style.gridTemplateColumns = `${terms}px 1fr`;
  const edit = make("button", { className: "button primary" }, "랜드마크 편집");
  edit.addEventListener("click", open);
  $("#facts").replaceChildren(make("h1", {}, ...titleOf(s, s.set.grouping, room)), list, edit);
}

function portrait() {
  const s = current();
  const g = context($("#portrait"));
  if (s.set.solid) {
    if (!s.model || !usable()) return sketch(g, s, 3);
    const camera = new Camera(turn(0, 0), 0.47 * Math.min(g.w, g.h), g.w, g.h);
    if (!ready(s)) return;
    paintMesh(g, 0, 0, s, camera);
    const at = s.landmarks.map((p) => p && camera.project(normal(s, p)).slice(0, 2));
    casedWires(g, s.set, at, 1);
    dots(g, at, 3);
    return;
  }
  if (!s.picture) return sketch(g, s, 3);
  derive(s);
  const part = fitted(g, s.frame, s.extent);
  const to = onto(g, part);
  const picture = portraitOf(s, g, part);
  if (!picture) return;
  lay(g, picture, to);
  const at = s.landmarks.map((p) => p && to(p));
  casedWires(g, s.set, at, 1);
  s.set.curves.forEach((c, i) => c.closed || casedCurve(g, (s.derived?.curves[i] ?? []).map(to), 1.5));
  s.derived?.expected.forEach((p, i) => p && !s.absent[i] && gap(g, to(p), 7));
  dots(g, at, 3);
}

/** Whether there is a grid to compare a specimen with the mean. */
const bendable = (s) => Boolean(s.set.analysis && !s.set.solid);

const bend = latest(async (s) => {
  const box = $("#bent .fill");
  if (box.hidden) return;
  const request = { axes: [0, 1], position: [0, 0], specimen: s.index, factor: 1, aspect: 1, photograph: null };
  const bent = await ask("shape", s.set, { request });
  if (s !== current()) return;
  $("#bent small").textContent = `평균과의 거리 ${written(bent.distance, 3)}`;
  const g = context($("#bent canvas"));
  if (!bent.grid || g.h < 40) return;
  const [low, high] = [Math.min, Math.max].map((end) => [0, 1].map((k) => end(...bent.grid.nodes.map((p) => p[k]))));
  const k = Math.min((g.w - 16) / (high[0] - low[0]), (g.h - 16) / (high[1] - low[1]));
  const to = (p) => [g.w, g.h].map((size, i) => size / 2 + (p[i] - (low[i] + high[i]) / 2) * k);
  grid(g, bent.grid, to);
  const at = bent.shape.map(to);
  casedWires(g, s.set, at, 1);
  for (const c of curvesOf(s.set, at)) casedCurve(g, c, 1.5);
  dots(g, at.slice(0, s.landmarks.length), 2.5);
});

function bent() {
  const s = current();
  $("#bent").hidden = !s || !bendable(s);
  if ($("#bent").hidden) return;
  $("#bent .fill").hidden = $("#bent small").hidden = !s.analysed;
  let text = "";
  if (short(s)) text = "랜드마크를 모두 찍은 표본만 평균과 비교합니다.";
  else if (untraced(s)) text = "곡선을 찍지 않은 표본은 평균과 비교하지 않습니다.";
  else if (s.changed) text = "바뀐 랜드마크는 다음 분석에 들어갑니다.";
  else if (!s.analysed) text = "점이 한 자리에 모여 있어 평균과 비교할 수 없습니다.";
  $("#bent p").textContent = text;
  $("#bent p").style.paddingBottom = $("#bent p").textContent ? "12px" : "";
  if (!s.analysed) return;
  if (bentSet !== s.set) {
    bentSet = s.set;
    // That of another set would be taken for this one.
    context($("#bent canvas"));
    $("#bent small").textContent = "";
  }
  bend(s);
}
let bentSet = null;

// ---------------------------------------------------------------------------------

/** What there is in the set, and once for all of the sheet what the numbers mean. */
function summary() {
  const { set } = state;
  const { specimens } = set;
  const n = (v) => v.toLocaleString("ko");
  const lacks = [["덜 찍은", specimens.filter(short)], ["곡선을 찍지 않은", specimens.filter((s) => !short(s) && untraced(s))]];
  const parts = [[`표본 ${n(specimens.length)}개`, ...lacks.flatMap(([what, those]) => (those.length ? [`${what} 표본 ${n(those.length)}개`] : []))].join(", ")];
  if (view.mode === "sheet" && specimens.some((s) => s.size !== null)) {
    const what = specimens.some((s) => s.picture) ? "사진" : specimens.some((s) => s.model) ? "모델" : "그림";
    parts.push(`${what} 아래 숫자는 중심 크기(${set.unit})`);
  }
  $("#set-count").textContent = parts.join(". ");
}

/** The controls above the sheet, for the variables of the set. */
function controls() {
  const { set } = state;
  const taken = $("#grouping");
  const change = (by) => {
    view.by = by;
    arrange();
  };
  chooser(taken, [...set.groupings.map((g) => [g.variable, set.variables[g.variable].name]), [null, "없음"]], view.by, change);
  $("#library .controls").classList.toggle("alone", !set.groupings.length);
  // One specimen needs not be found.
  $("#library .controls").hidden = set.specimens.length < 2;
  hint();
}
/** What is searched, as far as there is room for it. */
function hint() {
  const all = ["이름", ...state.set.variables.map((v) => v.name), "메모"].join(", ");
  const room = $("#search").clientWidth;
  $("#search").placeholder = [all, "이름, 변수, 메모"].find((text) => widthOf(text, FONT.text) <= room) ?? "찾기";
}

/** One of up to three side by side, of more in a menu. */
export function chooser(element, options, value, change) {
  if (options.length <= 3) {
    choice(element, options.map(([key, name]) => [key, clipped(name, FONT.bold, 120), name]), value, change);
    return;
  }
  const menu = make("select", { title: options.find(([key]) => key === value)[1] }, ...options.map(([, name]) => make("option", { title: name }, clipped(name, FONT.text, 200))));
  menu.selectedIndex = options.findIndex(([key]) => key === value);
  menu.addEventListener("change", () => {
    menu.title = options[menu.selectedIndex][1];
    change(options[menu.selectedIndex][0]);
  });
  element.className = "menu";
  element.replaceChildren(menu);
}

let shownSet = null;
/** Everything of the screen that depends on the chosen specimen or set. */
export function refresh() {
  const { set } = state;
  if (shownSet !== set) {
    if (shownSet) giveUp(shownSet);
    shownSet = set;
    view.by = set.grouping;
    $("#search").value = view.search = "";
    SHEET.scrollTop = TABLE.scrollTop = 0;
    tree();
    controls();
  }
  title();
  summary();
  arrange();
  chosen();
}
function title() {
  putName($("#set-name"), state.set.name, FONT.title, $("#library .title").clientWidth - 48 - $("#mode").offsetWidth - 16, 2);
}

let selected = null;
function select() {
  const s = current();
  for (const [part, on] of [[selected, false], [s, true]]) {
    const { tile, row } = (part && parts.get(part)) ?? {};
    tile?.setAttribute("aria-selected", String(on));
    row?.setAttribute("aria-selected", String(on));
  }
  selected = s;
}
function chosen() {
  select();
  const s = current();
  $("#portrait").hidden = $("#facts").hidden = !s;
  if (s) {
    facts();
    portrait();
  }
  bent();
}

export function changed(what, s) {
  if (what === "library") {
    tree();
    importing();
  }
  if (PAGE.hidden) return;
  if (what === "chosen") {
    if (shownSet === state.set) chosen();
    else refresh();
  } else if (what === "specimen") {
    update(s);
    repaint(s);
    if (s === current()) {
      facts();
      portrait();
    }
  } else if (what === "picture") {
    repaint(s);
    if (s === current()) {
      facts();
      portrait();
    }
  } else if (what === "repaint") {
    repaint();
    if (current()) portrait();
    bent();
  }
}
export function resized() {
  title();
  hint();
  // Not the rows: in one of them somebody may be typing.
  if (view.mode === "sheet") tileWidth();
  else columns();
  view.shown.forEach(update);
  repaint();
  if (current()) {
    facts();
    portrait();
  }
  bent();
}
/** For the self-test. */
export const setMode = (mode) => $("#mode").children[mode === "sheet" ? 0 : 1].click();
