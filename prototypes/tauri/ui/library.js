// The library: the tree of data sets, the contact sheet and the chosen specimen. The table is in
// table.js.

import { $, $$, ask, choice, choose, code, current, derive, ended, enter, finish, groupOf, invoke, latest, library, look, make, meaning, onPress, placed, report, ring, settle, short, sortBy, state, takeBack, textOf, untraced, write, written } from "./state.js";
import { context, curvesOf, casedCurve, casedWires, dots, fitted, gap, grid, markIcon, onto } from "./draw.js";
import * as hands from "./hands.js";
import { FONT, begun, clipped, fits, holds, nameIn, putName, widthOf } from "./names.js";
import { lay, portrait as portraitOf } from "./pictures.js";
import { Camera, normal, paintMesh, ready, turn, usable } from "./surface.js";
import { attend, refused, status, writes } from "./saving.js";
import * as table from "./table.js";
import { repaint, sketch, unwatch, watch } from "./tiles.js";
import * as variables from "./variables.js";
import { Writer } from "./writer.js";

const PAGE = $("#library");
const SHEET = $("#sheet");
const TABLE = $("#table");
const view = { mode: "sheet", search: "", composing: false, tile: 0 };
/** Each made once, since a picture is drawn in it. */
const tiles = new WeakMap();
/** The variable that sorts the specimens, or null. */
const by = () => state.set.by.library;
let open = () => {};

export function start(openLandmarks) {
  open = openLandmarks;
  choice($("#mode"), [["sheet", "도판"], ["table", "표"]], "sheet", (mode) => {
    leave();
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
  table.start({
    rearrange: (must) => (must || view.search) && arrange(),
    openVariables: variables.open,
    openLandmarks,
  });
  // What is in hand stays in sight.
  variables.start((v) => table.holding() || table.showColumn(v));
  startFacts();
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
    hands.begin();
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
  const close = floating($("#not-moved"), $("#warnings"));
  $("#warnings button").addEventListener("click", close);
  floating($("#aside"), $("#copies"), () => {
    // It says how long ago each was changed.
    copies();
    attend();
  });
  const list = $("#copies ul");
  list.addEventListener("click", async (e) => {
    const button = e.target.closest("button");
    if (!button) return;
    $("#copies").hidden = true;
    hands.begin();
    await invoke("open_again", { number: button.number });
    await look();
  });
  // From one to the next, as in a menu.
  list.addEventListener("keydown", (e) => {
    const all = $$("button", list);
    const by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    const to = by && all[all.indexOf(document.activeElement) + by];
    if (by) e.preventDefault();
    to?.focus();
  });
}
/** Makes `words` open a list beside them, and Escape or a press elsewhere close it. Returns what
 *  closes it for somebody who goes on where it was opened. */
function floating(words, list, opens = () => {}) {
  const close = () => {
    list.hidden = true;
    words.focus();
  };
  words.addEventListener("click", () => {
    if (!list.hidden) return close();
    list.hidden = false;
    opens();
    $("button", list)?.focus();
  });
  list.addEventListener("keydown", (e) => e.key === "Escape" && close());
  addEventListener("pointerdown", (e) => {
    if (!list.contains(e.target) && !words.contains(e.target)) list.hidden = true;
  });
  return close;
}

let copiesFor = "";
/** The copies that were put aside: what is in each, when it was changed, and what opens it. */
function copies() {
  const all = status.aside.copies;
  const key = JSON.stringify(all);
  // While it is pressed a button must stay.
  if (key === copiesFor) return;
  copiesFor = key;
  const row = ({ number, title, size, age }) => {
    const button = make("button", { className: "button", number }, "열기");
    const room = 288 - widthOf(size, FONT.text) - 8;
    const name = make("b", { title: widthOf(title, FONT.bold) > room ? title : "" }, begun(title, FONT.bold, room));
    button.setAttribute("aria-label", `${title} ${size} 열기`);
    return make("li", {}, make("div", {}, make("p", {}, name, " ", size), make("p", { className: "quiet" }, age)), button);
  };
  const focused = document.activeElement?.closest("#copies button")?.number;
  $("#copies ul").replaceChildren(...all.map(row));
  if (focused !== undefined) $$("#copies button").find((button) => button.number === focused)?.focus();
}

/** The words below the tree. */
function importing() {
  const { opening, report, failure, newer, explanation } = library;
  $("#explanation").textContent = explanation;
  $("#aside").hidden = Boolean(opening) || !status.aside.words;
  $("#aside").textContent = status.aside.words ?? "";
  if ($("#aside").hidden) $("#copies").hidden = true;
  if (!$("#copies").hidden) copies();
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
  // At the start there is no report, but maybe a copy with later changes.
  const sentences = [...(report?.sentences ?? []), ...(newer ? [newer] : [])];
  $("#brought").hidden = !sentences.length || Boolean(opening);
  $("#brought div").replaceChildren(...sentences.map((text) => make("p", {}, text)));
  $("#not-moved").hidden = true;
  if (report) {
    const n = (v) => v.toLocaleString("ko");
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
export function sizeText({ size, set }) {
  const n = set.decimals;
  if (size === null) return "";
  if (n > 8) return written(size, n);
  formats[n] ??= new Intl.NumberFormat("ko", { minimumFractionDigits: n, maximumFractionDigits: n });
  return formats[n].format(size);
}
/** The mark and the name of the group that a specimen has by a variable. */
export function groupMark(s, by, room, title = false) {
  const group = groupOf(s, by);
  if (!group) return [];
  const { taxon } = by;
  const font = title ? [FONT.group, FONT.taxonGroup] : [FONT.text, FONT.taxon];
  return [markIcon(group.sign), nameIn(taxon ? "i" : "span", group.name, font[Number(taxon)], room)];
}

/** The name of a specimen as a title, with its group beside it or, if the name is long, below. */
export function titleOf(s, by, room) {
  const name = nameIn("span", s.name, FONT.title, room, 2);
  return [name, make("span", { className: name.children.length ? "group under" : "group" }, ...groupMark(s, by, room - 24, true))];
}

// Sheet and table ---------------------------------------------------------------

function made(s) {
  if (!tiles.has(s)) tiles.set(s, { tile: tileOf(s), wrote: "" });
  return tiles.get(s);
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
/** Gives up the tiles of a set. Of those in a hidden list nobody would hear that they are out of
 *  sight. */
function giveUp(set) {
  for (const s of set.specimens) {
    const { tile } = tiles.get(s) ?? {};
    if (!tile) continue;
    unwatch(SHEET, tile.firstChild);
    tile.remove();
    tiles.delete(s);
  }
  table.giveUp(set);
}

/** Brings the caption or the cells of a specimen up to date. */
function update(s) {
  if (view.mode === "table") return table.update(s);
  const part = tiles.get(s);
  if (!part) return;
  const key = [s.size, placed(s), view.tile, other(s.set)?.taxon, textOf(s, "name"), textOf(s, other(s.set))].join("\n");
  if (part.wrote === key) return;
  part.wrote = key;
  caption(s, part.tile);
}

/** The first variable that the headings do not say. */
const other = (set) => set.variables.find((v) => v !== set.by.library) ?? null;
/** Name, a variable and centroid size. */
function caption(s, tile) {
  const missing = shortage(s);
  const width = missing ? widthOf(missing.textContent, FONT.text) + 18 : 0;
  // Beside a long name there is no room for it.
  const name = textOf(s, "name");
  const beside = missing && widthOf(name, FONT.bold) + width <= view.tile;
  const size = missing && !beside ? missing : make("span", { className: "quiet" }, sizeText(s));
  const room = view.tile - 8 - (missing && !beside ? width : widthOf(size.textContent, FONT.text));
  const taxon = other(s.set)?.taxon;
  const text = textOf(s, other(s.set));
  tile.lastChild.replaceChildren(
    make("span", { className: "line" }, nameIn("b", name, FONT.bold, view.tile - (beside ? width : 0), 2), beside ? missing : null),
    make("span", { className: "line quiet" }, text ? nameIn(taxon ? "i" : "span", text, taxon ? FONT.taxon : FONT.text, Math.max(0, room)) : null, size),
  );
}

function found(s) {
  if (!view.search || table.inHand(s)) return true;
  const texts = ["name", "note", ...s.set.variables].map((field) => textOf(s, field));
  return texts.some((text) => holds(text, view.search, view.composing) >= 0);
}

/** The groups that there is something to show of. */
function groups() {
  const { set } = state;
  const all = by()?.groups ?? [{ name: "", sign: null, members: set.specimens.map((_, i) => i) }];
  return all
    .map(({ name, sign, members }) => ({ name, sign, members: members.map((i) => set.specimens[i]).filter(found) }))
    .filter((g) => g.members.length);
}

/** Puts tiles or rows under their headings. See `put` in table.js for `stay`. */
function arrange(stay = false) {
  const { set } = state;
  const sheet = view.mode === "sheet";
  const shown = groups();
  const none = !shown.length;
  SHEET.hidden = !sheet || none;
  TABLE.hidden = $("#table-foot").hidden = sheet || none;
  $("#none").hidden = !none;
  $("#none").textContent = set.specimens.length ? "찾는 말에 맞는 표본이 없습니다." : "표본이 없습니다.";
  const room = (sheet ? SHEET : TABLE).clientWidth - 120;
  for (const group of shown) group.heading = group.name ? heading(group, room) : null;
  if (!sheet) {
    table.put(shown, stay);
    return;
  }
  tileWidth();
  const sections = shown.map((g, i) => {
    // Most tiles stay where they are.
    const section = SHEET.children[i] ?? make("section", {}, make("div", { className: "tiles" }));
    settle(section, [g.heading, section.lastChild].filter(Boolean));
    settle(section.lastChild, g.members.map((s) => made(s).tile));
    return section;
  });
  settle(SHEET, sections);
  for (const { members } of shown) members.forEach(update);
  select();
}
function heading({ name, sign, members }, room) {
  const taxon = by().taxon && textOf(members[0], by());
  return make("h2", {},
    markIcon(sign),
    nameIn(taxon ? "i" : "span", name, by().taxon ? FONT.taxonGroup : FONT.group, room),
    make("span", { className: "group-count" }, members.length.toLocaleString("ko")),
  );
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

/** The field over one of the facts. */
let writer = null;
/** One whose change was taken back, with its specimen: there is always room for it. */
let kept = null;
/** The first variable that there is no room for. */
let left = null;
/** Why a fact cannot be changed, and which. */
let refusal = null;
function startFacts() {
  writer = new Writer($("#facts"), { key: factKey, began: () => {}, wrote: () => {}, left: () => putFact(), offer: (text) => putFact(text) });
  // The first press of a double click has opened a fact, and what lies below it may have moved.
  const again = (e) => e.detail > 1 && writer.s;
  onPress($("#facts dl"), (e) => {
    if (again(e)) return;
    if (e.target.closest(".rest button")) return showInTable(left);
    const fact = e.target.closest(".value");
    if (!fact) return false;
    openFact(fact.field);
  });
  const button = $("#facts .primary");
  // The press would take the focus from the fact, and the click would not know of it any more.
  button.addEventListener("mousedown", (e) => again(e) && e.preventDefault());
  button.addEventListener("click", (e) => again(e) || open());
}

function facts() {
  const s = current();
  const { set } = s;
  const room = $("#facts").clientWidth - 32;
  // As wide as the names of the facts, but most of it is for what they are.
  const names = [...set.variables.map((v) => v.name), "중심 크기"];
  const terms = Math.ceil(Math.min(0.42 * room, Math.max(72, ...names.map((name) => widthOf(name, FONT.text)))));
  const fact = (term, content, must = true) => ({ term, content, must, lines: content.querySelectorAll?.(".name-line").length || 1 });
  /** One that can be changed where it stands. */
  const cell = (term, field) => {
    const text = textOf(s, field);
    const sign = text && field === table.marked(set) ? markIcon(groupOf(s, field)?.sign ?? null) : null;
    const [tag, font] = field.taxon ? ["i", FONT.taxon] : ["span", FONT.text];
    const words = field === "note" && !text ? make("span", { className: "quiet" }, "메모 쓰기") : nameIn(tag, text, font, room - terms - 16 - (sign ? 18 : 0), 2);
    const value = make("button", { className: "value", field }, sign, words);
    value.setAttribute("aria-label", `${term} ${text}`);
    return fact(term, value);
  };
  const own = set.variables.map((v) => cell(v.name, v));
  const others = [];
  if (s.size !== null) others.push(fact("중심 크기", [sizeText(s), set.unit].filter((t) => t !== "단위 없음").join(" ")));
  if (short(s)) others.push(fact("랜드마크", shortage(s)));
  if (untraced(s)) {
    const open = s.traces.filter((_, c) => !set.curves[c].closed);
    others.push(fact("곡선", make("span", { className: "short" }, ring(), `${open.filter((trace) => trace.length).length}/${open.length}`)));
  }
  for (const [term, absent] of [["남은 것", false], ["없는 점", true]]) {
    const missing = s.landmarks.flatMap((p, i) => (p || s.absent[i] !== absent ? [] : [i]));
    if (!missing.length) continue;
    const words = [meaning, code].map((name) => missing.map((i) => name(s, i)));
    const whole = words.find((names) => names.every(Boolean) && fits(names.join(", "), FONT.text, room - terms - 8, 1));
    others.push(fact(term, whole?.join(", ") ?? `${missing.length.toLocaleString("ko")}개`, false));
  }
  if (s.problem) others.push(Object.assign(fact("파일", make("span", { className: "alert" }, s.problem)), { lines: 2 }));
  others.push(cell("메모", "note"));

  const title = nameIn("span", textOf(s, "name"), FONT.title, room, 2);
  // Beside the button and the title of the grid. The grid itself gets what is left.
  const height = PAGE.clientHeight - $("#portrait").clientHeight - 98 - 32 * (title.children.length || 1) - (bendable(s) ? (s.analysed ? 45 : 97) : 0);
  const tall = () => [...own, ...others].reduce((sum, f) => sum + 8 + 20 * f.lines, own.length < set.variables.length ? 28 : 0);
  // The last variables matter least, but not the one that says to which group the specimen
  // belongs, nor one that somebody writes in.
  const stay = [table.marked(set), kept?.s === s && kept.field, writer.s === s && writer.field];
  for (let i = own.length - 1; i >= 0 && tall() > height; i--) {
    const { field } = own[i].content;
    if (stay.includes(field)) continue;
    own.splice(i, 1);
    left = field;
  }
  for (let i = others.length - 1; i >= 0 && tall() > height; i--) if (!others[i].must) others.splice(i, 1);
  const rest = set.variables.length - own.length;
  const row = ({ term, content }) => [nameIn("dt", term, FONT.text, terms), make("dd", {}, content)];
  const list = $("#facts dl");
  // The one with the focus is made anew.
  const focused = list.contains(document.activeElement) ? document.activeElement.field : null;
  list.style.gridTemplateColumns = `${terms}px minmax(0, 1fr)`;
  $("#facts h1").replaceChildren(title);
  list.replaceChildren(...own.flatMap(row), ...(rest ? [make("dd", { className: "rest" }, make("button", { className: "link" }, `변수 ${rest.toLocaleString("ko")}개는 표에 있습니다`))] : []), ...others.flatMap(row));
  if (focused) factOf(focused)?.focus();
  // It was removed.
  if (writer.s && !factOf(writer.field)) putFact();
  lie();
  refuse();
}
/** Says right below a fact why it cannot be changed. */
function refuse() {
  const words = $("#refusal");
  const fact = refusal && factOf(refusal.field);
  words.hidden = !fact;
  if (!fact) return;
  const panel = $("#facts").getBoundingClientRect();
  const room = panel.width - 32;
  const { why, short, field } = refusal;
  words.textContent = widthOf(why, FONT.text) + 20 > room ? short : why;
  const { left, bottom } = factOf(field).getBoundingClientRect();
  // As far to the left as it must be to stay in the panel.
  const most = panel.width - 16 - Math.ceil(widthOf(words.textContent, FONT.text) + 20);
  Object.assign(words.style, { left: `${Math.max(8, Math.min(left - panel.left, most))}px`, top: `${bottom - panel.top + 4}px` });
}
/** Goes to the table and takes the value of the chosen specimen in hand there. */
function showInTable(field) {
  if (view.mode !== "table") setMode("table");
  table.hold({ s: current(), field });
}
const factOf = (field) => $$("#facts .value").find((value) => value.field === field);

/** Puts the field over the fact that is being changed. */
function lie(field = writer.field) {
  const fact = field && factOf(field);
  if (!fact) return;
  const [panel, box] = [$("#facts"), fact].map((element) => element.getBoundingClientRect());
  writer.lie(box.left - panel.left, box.top - panel.top, box.width);
}
/** Whether a fact cannot be changed. Then it says why right below it. */
const fixed = (s, field) =>
  refused(s.set, (why, short) => {
    refusal = why ? { why, short, field } : null;
    if (s === current()) refuse();
  });
function openFact(field) {
  putFact();
  const s = current();
  const only = fixed(s, field);
  // The set is just being replaced.
  if (only && !s.set.refused) return;
  lie(field);
  writer.open(s, field, { note: "메모" }[field] ?? field.name);
  // It can be copied all the same.
  if (!only) writer.edit();
}
/** Ends the change of a fact. What has been written goes in, or another `text`. */
async function putFact(text = writer.text) {
  const { s, field } = writer;
  if (!s) return;
  // Before the field closes: the button for undo must not cease to work while it is pressed.
  const change = writer.differs(text) && finish(write(s.set, [s], [field], text));
  writer.close();
  if (!change) return void (writer.touched && finish());
  if (s === current() && !PAGE.hidden) facts();
  const { why } = await change;
  if (why) report(why);
}
function factKey(e) {
  const { s, field } = writer;
  if (writes(e) && fixed(s, field)) return e.preventDefault();
  const mod = e.ctrlKey || e.metaKey || e.altKey;
  const by = { ArrowUp: -1, ArrowDown: 1 }[e.key];
  /** To the fact before or after it, or to none. */
  const go = (by) => {
    const all = $$("#facts .value").map((value) => value.field);
    const next = all[all.indexOf(field) + by];
    putFact();
    if (next) openFact(next);
    else factOf(field)?.focus();
  };
  if (by && !mod && !e.shiftKey) {
    if (!writer.step(by)) go(by);
  } else if (e.key === "Tab") {
    go(e.shiftKey ? -1 : 1);
  } else if (e.key === "Enter" && !e.isComposing) {
    // Enter also ends a Korean syllable.
    if (mod) {
      putFact();
      factOf(field)?.focus();
    } else {
      go(e.shiftKey ? -1 : 1);
    }
  } else if (e.key === "Escape") {
    writer.close();
    factOf(field)?.focus();
  } else {
    return;
  }
  e.preventDefault();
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

/** A grid that is lower than this says nothing. */
const LOWEST = 80;

const bend = latest(async (s) => {
  const box = $("#bent .fill");
  if (box.hidden) return;
  const request = { axes: [0, 1], position: [0, 0], specimen: s.index, factor: 1, aspect: 1, photograph: null };
  const bent = await ask("shape", s.set, { request });
  if (s !== current()) return;
  $("#bent small").textContent = `평균과의 거리 ${written(bent.distance, 3)}`;
  const g = context($("#bent canvas"));
  if (!bent.grid || g.h < LOWEST) return;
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
  const fill = $("#bent .fill");
  fill.style.visibility = fill.clientHeight < LOWEST ? "hidden" : "";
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
  $("#edit-variables").hidden = view.mode === "sheet" || !specimens.length;
}

let controlsFor = "";
/** The controls above the sheet, for the variables of the set. */
function controls() {
  const { set } = state;
  // One that has been chosen stays, even if it does not sort any more.
  const sorting = set.variables.filter((v) => v.sorts || v === by());
  const key = [set.id, sorting.indexOf(by()), ...sorting.map((v) => v.name)].join("\n");
  // While it is pressed a button must stay.
  if (key !== controlsFor) {
    controlsFor = key;
    const change = (v) => {
      sortBy(set, "library", v);
      controls();
      arrange();
      if (current()) facts();
    };
    chooser($("#grouping"), [...sorting.map((v) => [v, v.name]), [null, "없음"]], by(), change);
    $("#library .controls").classList.toggle("alone", !sorting.length);
    // One specimen needs not be found.
    $("#library .controls").hidden = set.specimens.length < 2;
  }
  // Its room is what the others leave, and there is none while all are hidden.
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
    sortBy(set, "library", set.grouping);
    variables.hide();
    $("#search").value = view.search = "";
    SHEET.scrollTop = TABLE.scrollTop = 0;
    tree();
  }
  controls();
  variables.refresh();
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
    if (!part) continue;
    tiles.get(part)?.tile.setAttribute("aria-selected", String(on));
    table.select(part, on);
  }
  selected = s;
}
let waiting = 0;
/** All about the chosen specimen, once for each frame: with an arrow key one goes past many. */
function chosen() {
  if (writer.s && writer.s !== current()) putFact();
  select();
  waiting ||= requestAnimationFrame(() => {
    waiting = 0;
    // Another screen may have been opened meanwhile. What is hidden has no size.
    if (PAGE.hidden) return;
    const s = current();
    $("#portrait").hidden = $("#facts").hidden = !s;
    if (s) {
      facts();
      portrait();
    }
    bent();
  });
}

/** Ends what is being written, before something else is shown. */
export function leave() {
  table.leave();
  putFact();
  variables.hide();
}

/** Puts in what is being written. What is in hand stays there. */
export function putIn() {
  table.save();
  const { field } = writer;
  if (writer.s) {
    putFact();
    factOf(field)?.focus();
  }
  variables.save().catch(report);
}

/** Whether something is being written that is no change yet. */
export const unfinished = () => table.unfinished() || writer.unfinished || variables.unfinished();

/** After a change of the table, which was made as `told` says. */
function follow(told) {
  controls();
  variables.refresh();
  if (view.mode === "table" && table.stays(told)) table.wait();
  else arrange(told.stay);
  if (current()) facts();
}

/** Takes the last change of the tables back, or does one again, and shows where that was. */
export async function back(again) {
  // With a key the name of a new variable has not gone in yet, as it has with the button.
  if (!again && variables.giveUp()) return;
  // What was being written was the last thing done. If that was no change it has been given up,
  // and there is nothing else to take back.
  const last = ended;
  finish(null);
  if (!again && last && !(await last).table) return;
  let told;
  try {
    told = await takeBack(again);
  } catch (e) {
    report(e);
  }
  // Somebody may be writing by now, or be somewhere else.
  const elsewhere = () => PAGE.hidden || writer.s || table.writing();
  if (!told || elsewhere()) return;
  const { set, s, field } = told;
  if (set !== state.set) await enter(set.id);
  if (set !== state.set || elsewhere()) return;
  if (!s) {
    if (field && view.mode === "table") table.showColumn(field);
    return;
  }
  if (view.mode === "sheet") {
    // It is among the facts, and the name above them.
    kept = { s, field };
    choose(s);
    facts();
    tiles.get(s)?.tile.scrollIntoView({ block: "nearest" });
    return;
  }
  // The keys are for the cell now, and it may lie behind the list.
  variables.hide();
  table.hold({ s, field });
}

export function changed(what, s, more) {
  if (what === "library") tree();
  if (what === "library" || what === "status") importing();
  if (PAGE.hidden) return;
  if (what === "chosen") {
    if (shownSet === state.set) chosen();
    else refresh();
  } else if (what === "table") {
    if (s === state.set) follow(more);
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
  variables.place();
  if (view.mode === "sheet") {
    tileWidth();
    for (const s of state.set.specimens) update(s);
  } else {
    table.resized();
  }
  repaint();
  if (current()) {
    facts();
    portrait();
  }
  bent();
}
/** For the self-test. */
export const setMode = (mode) => $("#mode").children[mode === "sheet" ? 0 : 1].click();
