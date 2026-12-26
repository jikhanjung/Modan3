// The table: its rows, the cells in hand, the keys, the pointer and the clipboard. What a change
// does is in Rust.

import { $, $$, choose, copied, current, finish, groupOf, icon, latest, make, onPress, paste, placed, settle, short, state, textOf, write } from "./state.js";
import { markIcon } from "./draw.js";
import { back, shortage, sizeText } from "./library.js";
import { FONT, nameIn, widthOf } from "./names.js";
import { refused, writes } from "./saving.js";
import { unwatch, watch } from "./tiles.js";
import { Writer } from "./writer.js";

const TABLE = $("#table");
const BODY = $("#table tbody");
const FOOT = $("#table-foot");
const MAC = /Mac/.test(navigator.platform);
/** The heights of the headings of the columns, which stay when one scrolls, of a row, and of the
 *  heading of a group: the first one and the others. See style.css. */
const HEAD = 28;
const ROW = 36;
const GROUP = [44, 64];
/** Rows are there this far beyond those in sight. */
const NEAR = 400;
/** The width of the pictures. */
const PICTURE = 36;
const PAD = 16;

/** The cell in hand, as its specimen and column, and the other end if there are more. */
let hand = null;
let to = null;
/** The specimens in the order of their rows, and the place of each. */
let order = [];
let line = new Map();
/** All rows with the headings between them, where each begins, and which of them are there: the
 *  others are hidden, since even of a row that is out of sight every browser does much. */
let stack = [];
let tops = new Map();
let there = [0, 0];
/** The variable that sorts them, and which of its values each had when the rows were put there. */
let sorting = null;
let sorted = new Map();
/** The rows wait for the end of what is being written. */
let late = false;
/** The specimens of cells that were cut. Their rows stay where they are as long as the hand is on
 *  one of them, so that the same can be pasted there again. */
let cut = null;
/** The variables that are shown, the widths of all columns, and a key of both. */
let columns = { shown: [], widths: [], key: "" };
/** The first variable that is shown: with its place, if it should be removed. */
let first = { variable: null, at: 0 };
/** Each made once, since a picture is drawn in it. */
const rows = new WeakMap();
/** Specimens whose rows have cells. */
const filled = new Set();
let writer = null;
let rearrange = () => {};
let openVariables = () => {};
let openLandmarks = () => {};

export function start(on) {
  ({ rearrange, openVariables, openLandmarks } = on);
  writer = new Writer(TABLE, {
    key,
    began: () => say(),
    // Somebody may have scrolled away from it, also after the first letter.
    wrote: () => {
      show(hand.s, hand.field);
      say();
    },
    left: leave,
    offer: (text) => putIn(false, text, true),
  });
  TABLE.addEventListener("scroll", () => {
    fillNear();
    writer.place();
  });
  TABLE.addEventListener("keydown", (e) => e.target === TABLE && enter(e));
  TABLE.addEventListener("pointerdown", press);
  TABLE.addEventListener("pointermove", drag);
  TABLE.addEventListener("pointerup", release);
  TABLE.addEventListener("pointercancel", letGo);
  TABLE.addEventListener("dblclick", (e) => besideCells(e) && openLandmarks());
  // The field has the focus already, and all of its text must stay selected.
  TABLE.addEventListener("mousedown", (e) => (held || (writer.has(e) && !writer.typing)) && e.preventDefault());
  TABLE.addEventListener("wheel", wheel, { passive: true });
  for (const what of ["copy", "cut", "paste"]) TABLE.addEventListener(what, clipboard);
  // Otherwise nothing is copied from an empty cell, in which nothing is selected.
  for (const what of ["beforecopy", "beforecut"]) TABLE.addEventListener(what, (e) => hand && !writer.typing && e.preventDefault());
  say();
}

/** Whether somebody is writing in a cell. Until the end nothing may move. */
export const writing = () => writer.typing;
/** Whether the rows stay where they are after a change, of which `told` says how it was made. */
export const stays = (told) => writer.typing || Boolean(hand && cut?.has(hand.s) && (told.cut || !(told.stay || told.back)));
/** Whether something is written that is no change yet. */
export const unfinished = () => writer.unfinished;
/** Whether there is a cell in hand. */
export const holding = () => Boolean(hand);
/** Whether the hand is in the row of a specimen. */
export const inHand = (s) => hand?.s === s;

const fields = () => ["name", ...state.set.variables, "note"];
const nameOf = (field) => ({ name: "이름", note: "메모" })[field] ?? field.name;
/** The variable whose marks are in the table: the one that sorts it, or else the first that could. */
export const marked = (set) => set.by.library ?? set.by.marks;

// Rows ---------------------------------------------------------------------------------

function rowOf(s) {
  if (!rows.has(s)) {
    const row = make("tr", { className: "item", role: "row", specimen: s }, make("td", { className: "picture", role: "gridcell" }, make("canvas")));
    row.setAttribute("aria-selected", String(s === current()));
    watch(TABLE, row.cells[0].firstChild, s);
    rows.set(s, row);
  }
  return rows.get(s);
}
/** Gives up the rows of a set. Of those in a hidden list nobody would hear that they are out of
 *  sight. */
export function giveUp(set) {
  leave();
  for (const s of set.specimens) {
    const row = rows.get(s);
    if (!row) continue;
    unwatch(TABLE, row.cells[0].firstChild);
    row.remove();
    rows.delete(s);
  }
  filled.clear();
  [order, line, stack, first] = [[], new Map(), [], { variable: null, at: 0 }];
}
export const select = (s, on) => rows.get(s)?.setAttribute("aria-selected", String(on));

/** Where a row begins, below the upper edge of the list. */
const topOf = (s) => HEAD + tops.get(rowOf(s)) - TABLE.scrollTop;
const group = (s) => sorting && sorting.own[s.index];

/** Puts the rows under their headings. If the cells in hand were changed, `stay` leaves the hand
 *  where it is, and a specimen that goes to another group goes without it: the one that is below
 *  the hand then is the chosen one. */
export function put(groups, stay = false) {
  late = false;
  cut = null;
  const [before, was, y] = [order, sorted, hand ? topOf(hand.s) : 0];
  const together = to && chosen().specimens;
  sorting = state.set.by.library;
  order = groups.flatMap((g) => g.members);
  line = new Map(order.map((s, i) => [s, i]));
  sorted = new Map(order.map((s) => [s, group(s)]));
  pile(groups.flatMap((g) => [g.heading && make("tr", { role: "row" }, make("th", { role: "rowheader" }, g.heading)), ...g.members.map(rowOf)]).filter(Boolean));
  if (hand && (!line.has(hand.s) || !fields().includes(hand.field))) lay();
  if (hand) {
    const moved = (s) => !line.has(s) || was.get(s) !== sorted.get(s);
    if (stay && moved(hand.s)) {
      const at = before.indexOf(hand.s);
      const next = [...before.slice(at + 1), ...before.slice(0, at).reverse()].find((s) => !moved(s));
      if (next) [hand, to] = [{ s: next, field: hand.field }, null];
    }
    // Other rows may stand between the two ends now.
    if (to && !(line.has(to.s) && fields().includes(to.field) && same(together, chosen().specimens))) to = null;
    if (stay && current() !== hand.s) choose(hand.s);
    // It speaks of the cells that were chosen before.
    if (together && !to) say();
  }
  // Another column may need more room now, but not that of the hand.
  measure(hand && columns.shown.includes(hand.field) ? hand.field : null);
  if (hand) {
    TABLE.scrollTop += topOf(hand.s) - y;
    take();
  } else {
    fillNear();
  }
}
/** Puts rows below each other. Which of them are there `fillNear` decides. */
function pile(all) {
  for (const row of stack.slice(...there)) row.hidden = true;
  let height = 0;
  tops = new Map();
  for (const row of all) {
    row.hidden = true;
    tops.set(row, height);
    height += row.specimen ? ROW : GROUP[Number(height > 0)];
  }
  [stack, there] = [all, [0, 0]];
  settle(BODY, all);
  BODY.style.height = `${height}px`;
}
const same = (a, b) => a.length === b.length && a.every((s) => b.includes(s));

/** After a change while somebody is writing: only the texts of the other cells may be new. */
export function wait() {
  late = true;
  const { variables } = state.set;
  if (typeof hand.field === "object" && !variables.includes(hand.field)) {
    // Its column has been taken back.
    lay();
    return rearrange(true);
  }
  if (!columns.shown.every((v) => variables.includes(v))) measure();
  // One of them may hold only numbers now, or not any more.
  for (const cell of $$("thead th", TABLE)) if (cell.variable) cell.classList.toggle("number", cell.variable.numeric);
  fillNear();
  lie();
}

/** Shows and fills the rows in sight and near it. */
function fillNear() {
  const { clientHeight, scrollTop } = TABLE;
  if (!clientHeight || !stack.length) return;
  /** The first row that does not begin before a place. */
  const after = (y) => {
    let [least, most] = [0, stack.length];
    while (least < most) {
      const middle = (least + most) >> 1;
      if (tops.get(stack[middle]) < y) least = middle + 1;
      else most = middle;
    }
    return least;
  };
  const now = [after(scrollTop - NEAR), after(scrollTop + clientHeight + NEAR)];
  if (now.join() !== there.join()) {
    const near = new Set(stack.slice(...now));
    for (const row of stack.slice(...there)) if (!near.has(row)) row.hidden = true;
    for (const row of near) row.hidden = false;
    BODY.style.paddingTop = `${tops.get(stack[now[0]]) ?? 0}px`;
    there = now;
  }
  const range = to && chosen();
  for (const { specimen } of stack.slice(...now)) if (specimen) fill(specimen, range);
}

/** Brings a row up to date if it has cells. */
export const update = (s) => filled.has(s) && line.has(s) && fill(s, to && chosen());

function fill(s, range) {
  const row = rowOf(s);
  const { shown, widths } = columns;
  const { set } = s;
  const all = fields();
  const visible = ["name", ...shown, "note"];
  const picked = range && line.get(s) >= range.top && line.get(s) <= range.bottom ? all.slice(range.left, range.right + 1) : [];
  const sign = groupOf(s, marked(set))?.sign;
  const texts = visible.map((field) => textOf(s, field));
  const missing = shortage(s);
  // A variable can become one of numbers or of taxa, or cease to be one.
  const looks = visible.map((field) => [field.numeric, field.taxon, picked.includes(field)].map((v) => (v ? 1 : 0)).join(""));
  const key = [columns.key, sign, missing?.textContent ?? s.size, looks, ...texts].join("\n");
  if (row.wrote === key) return;
  row.wrote = key;
  filled.add(s);
  const cells = visible.map((field, i) => {
    const text = texts[i];
    const variable = typeof field === "object";
    const mark = variable && text && field === marked(set) ? markIcon(sign ?? null) : null;
    const [tag, font] = field === "name" ? ["b", FONT.bold] : field.taxon ? ["i", FONT.taxon] : ["span", FONT.text];
    const room = widths[i + (field === "note" && !set.free ? 2 : 1)] - PAD - (field === "note" ? 8 : 0) - (mark ? 18 : 0);
    const name = field === "note" && !text ? make("span", { className: "hint" }, "메모 쓰기") : nameIn(tag, text, font, room);
    const classes = ["cell", typeof field === "string" && field, field.numeric && "number", picked.includes(field) && "picked"];
    return make("td", { className: classes.filter(Boolean).join(" "), role: "gridcell", field }, mark, name);
  });
  if (!set.free) cells.splice(-1, 0, make("td", { className: "number", role: "gridcell" }, missing ?? sizeText(s)));
  clear(row);
  row.append(...cells);
}
const clear = (row) => {
  while (row.cells.length > 1) row.lastChild.remove();
};

// Columns ------------------------------------------------------------------------------

/** Room for something in steps of 4: then a column also ends between two pixels of the screen if
 *  that is scaled by 1.25 or 1.5. */
const whole = (width) => 4 * Math.ceil(width / 4);
const longest = (texts, font) => texts.reduce((most, text) => Math.max(most, widthOf(text, font)), 0);
/** With its ring if landmarks are missing. */
const sizeWidth = (s) => (short(s) ? widthOf(`${placed(s)}/${s.landmarks.length}`, FONT.text) + 14 : widthOf(sizeText(s), FONT.text));
function needed(v) {
  const mark = v === marked(state.set) ? 18 : 0;
  const values = v.counted.map(([i]) => v.values[i]);
  return Math.min(220, whole(Math.max(widthOf(v.name, FONT.small), longest(values, v.taxon ? FONT.taxon : FONT.text) + mark) + PAD));
}

/** The variables that there is room for from the first one on, and the width of every column.
 *  `wanted` is one that must be among them. */
function measure(wanted = null) {
  const { set } = state;
  const { variables, specimens } = set;
  const room = TABLE.clientWidth - 28;
  if (room <= 0) return;
  const sizes = `중심 크기${set.unit === "단위 없음" ? "" : ` (${set.unit})`}`;
  let size = set.free ? 0 : whole(Math.max(widthOf(sizes, FONT.small), ...specimens.map(sizeWidth)) + PAD);
  const need = variables.map(needed);
  const every = need.reduce((sum, w) => sum + w, 0);
  // What one variable must have beside the longest names, and what those need.
  const least = Math.min(120, Math.max(0, ...need));
  const names = whole(Math.max(0.18 * room, longest(specimens.map((s) => s.name), FONT.bold) + PAD + 8));
  // Enough to say that one can write there, or to know a note again. But rather short notes than
  // names of which one sees little.
  const notes = specimens.some((s) => textOf(s, "note"));
  const rest = room - PICTURE - size;
  let note = notes ? Math.max(84, Math.min(120, rest - least - PAGE - Math.min(names, 200))) : 84;
  // The names come first: without them the other columns say nothing.
  const beside = (others) => Math.max(Math.min(names, 96), Math.min(rest - note - others, 400, names));
  let name = beside(least);
  const all = every <= rest - name - note;
  // If not there is also room for the buttons that lead to the others.
  if (!all) name = beside(least + PAGE);
  let left = rest - name - note - (all ? 0 : PAGE);
  if (all && notes) {
    const more = Math.min(left - every, 32);
    note += more;
    left -= more;
  }
  /** How many there is room for from one on. */
  const fit = (from) => {
    let [n, rest] = [0, left];
    while (from + n < need.length && (rest -= need[from + n]) >= 0) n++;
    return Math.max(1, n);
  };
  let at = variables.includes(first.variable) ? variables.indexOf(first.variable) : first.at;
  const want = variables.indexOf(wanted);
  if (want >= 0) {
    at = Math.min(at, want);
    while (at + fit(at) <= want) at++;
  }
  // None stays empty at the end.
  while (at > 0 && at - 1 + fit(at - 1) >= need.length) at--;
  at = Math.max(0, Math.min(at, need.length - 1));
  const shown = variables.slice(at, at + fit(at));
  first = { variable: shown[0] ?? null, at };
  const own = shown.map((_, i) => Math.min(need[at + i], left));
  left -= own.reduce((sum, w) => sum + w, 0);
  // Narrow columns are easier to tell apart with some room between them. If there are more than
  // fit they take all of it, so that the others stay where they are.
  // A sum may be a little less than it should be.
  const down = (w) => 4 * Math.floor(w / 4 + 1e-6);
  let end = 0;
  const cells = own.map((w, i) => {
    const more = all ? Math.min(left, Math.max(0, 0.14 * room - w)) : left / (own.length - i);
    left -= more;
    // Not each alone: then the arrow behind them would move from page to page.
    const from = down(end);
    end += w + more;
    return down(end) - from;
  });
  const widths = [PICTURE, down(name), ...cells, ...(size ? [down(size + (all ? 0 : PAGE))] : [])];
  widths.push(room - widths.reduce((sum, w) => sum + w, 0));
  const ends = all ? [false, false] : [at > 0, at + shown.length < variables.length];
  const key = [shown.map((v) => variables.indexOf(v)), widths].join("|");
  // Others may stand in the same places now.
  if (key !== columns.key || shown.some((v, i) => v !== columns.shown[i])) {
    // Cells that nobody sees would make columns of their own.
    for (const s of filled) {
      const row = rows.get(s);
      if (row) [clear(row), (row.wrote = "")];
    }
    filled.clear();
  }
  columns = { shown, widths, key };
  headings(sizes, all, ends);
}
/** The width of a button beside the variables. */
const PAGE = 24;

function headings(sizes, all, ends) {
  const { shown, widths } = columns;
  const { set } = state;
  const text = (text, i, room = widths[i] - PAD) => nameIn("span", text, FONT.small, room);
  const turn = (by, there) => {
    if (all) return null;
    const what = by < 0 ? "앞 변수 보기" : "다음 변수 보기";
    const button = make("button", { className: `page${by < 0 ? " before" : ""}`, title: what }, icon(by < 0 ? "M12 5 7 10l5 5" : "m8 5 5 5-5 5"));
    button.setAttribute("aria-label", what);
    // Its room stays, so that nothing moves.
    button.style.visibility = there ? "" : "hidden";
    // What is in hand stays there.
    button.addEventListener("mousedown", (e) => e.preventDefault());
    button.addEventListener("click", () => page(by));
    return button;
  };
  const variable = (v, i) => {
    const button = make("button", { className: "variable" }, text(v.name, i + 2));
    onPress(button, () => openVariables(v));
    return make("th", { className: v.numeric ? "number" : "", variable: v }, button);
  };
  const size = set.free ? [] : [make("th", { className: "number" }, turn(1, ends[1]), text(sizes, 2 + shown.length))];
  const note = make("th", {}, set.free ? turn(1, ends[1]) : null, text("메모", widths.length - 1));
  $("table", TABLE).style.setProperty("--columns", widths.map((w) => `${w}px`).join(" "));
  const cells = [make("th"), make("th", {}, text("이름", 1), turn(-1, ends[0])), ...shown.map(variable), ...size, note];
  // Browsers forget what is a table if its rows are laid out in another way.
  for (const cell of cells) cell.setAttribute("role", "columnheader");
  $("thead tr", TABLE).replaceChildren(...cells);
}

/** Shows the columns from the next variable on, or from the one before. */
function page(by) {
  const { variables } = state.set;
  const at = first.at + by;
  if (!variables[at]) return;
  first = { variable: variables[at], at };
  const { key } = columns;
  measure();
  if (key === columns.key) return;
  fillNear();
  lie();
}
/** Goes to the columns with a variable if it is not among those that are shown. */
export function showColumn(field) {
  if (typeof field === "string" || columns.shown.includes(field)) return;
  measure(field);
  fillNear();
  lie();
}

/** What a wheel or a touchpad has moved to one side. */
let beside = 0;
function wheel(e) {
  // Another cell lies below the pointer then, and the next press is for that one.
  if (e.deltaY) pressed.time = -Infinity;
  if (Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
  beside += e.deltaX * [1, 30, 300][e.deltaMode];
  const steps = Math.trunc(beside / 60);
  beside -= 60 * steps;
  for (let i = 0; i < Math.abs(steps); i++) page(Math.sign(steps));
}

/** After the window has another size. Somebody may be writing. */
export function resized() {
  measure(hand && typeof hand.field === "object" ? hand.field : null);
  fillNear();
  lie();
}

// The hand -----------------------------------------------------------------------------

/** The rows and columns that are chosen. */
function chosen() {
  const all = fields();
  const ends = [hand, to ?? hand];
  const [top, bottom] = ends.map((c) => line.get(c.s)).sort((a, b) => a - b);
  const [left, right] = ends.map((c) => all.indexOf(c.field)).sort((a, b) => a - b);
  return { top, bottom, left, right, specimens: order.slice(top, bottom + 1), fields: all.slice(left, right + 1) };
}

/** Takes a cell in hand. */
export function hold({ s, field }) {
  // Its variable has been removed.
  if (!fields().includes(field)) return leave();
  const was = hand;
  [hand, to] = [{ s, field }, null];
  if (!cut?.has(s)) {
    cut = null;
    // A row that the search does not find is there only as long as the hand is in it.
    const must = late || !line.has(s);
    if (must || (was && was.s !== s)) rearrange(must);
  }
  if (!hand) return;
  if (current() !== s) choose(s);
  show(s, field);
  take();
  say();
}

/** Puts the field over the cell in hand. */
function take() {
  // Then the ground of a row under the pointer would look like that of a chosen cell.
  TABLE.classList.toggle("several", Boolean(to));
  fillNear();
  lie();
  writer.open(hand.s, hand.field, nameOf(hand.field), Boolean(to));
  ready = null;
  prepare();
}

/** Lays the field where its cell is. While its column is not shown it still has the focus. */
function lie() {
  if (!hand) return;
  const { shown, widths } = columns;
  const i = ["name", ...shown].indexOf(hand.field);
  const at = i >= 0 ? i + 1 : hand.field === "note" ? widths.length - 1 : -1;
  writer.box.classList.toggle("away", at < 0);
  const text = textOf(hand.s, hand.field);
  const mark = text && typeof hand.field === "object" && hand.field === marked(state.set);
  writer.sign.replaceChildren(...(mark ? [markIcon(groupOf(hand.s, hand.field)?.sign ?? null)] : []));
  if (at < 0) return;
  const wide = (columns) => columns.reduce((sum, w) => sum + w, 0);
  const more = hand.field === "note" ? 8 : 0;
  // Over the cells beside it, as in a spreadsheet, there is room for a long text.
  writer.lie(PAD + wide(widths.slice(0, at)) + more, HEAD + tops.get(rowOf(hand.s)), widths[at] - more, wide(widths.slice(at)) - more);
}

/** Lays down what is in hand. */
function lay() {
  hand = to = cut = null;
  TABLE.classList.remove("several");
  writer.close();
  say();
}

/** Scrolls until a cell is in sight, and with the first of a group its heading. */
function show(s, field) {
  showColumn(field);
  const heading = rowOf(s).previousElementSibling;
  const top = topOf(s);
  const above = heading && !heading.specimen ? top - tops.get(rowOf(s)) + tops.get(heading) - HEAD : top - HEAD;
  const below = top + ROW - TABLE.clientHeight;
  if (above < 0) TABLE.scrollTop += above;
  else if (below > 0) TABLE.scrollTop += below;
}

/** Ends everything here: the focus is elsewhere. What has been written goes in. */
export function leave() {
  if (!hand) return;
  const { s } = hand;
  putIn();
  lay();
  if (s.set === state.set) rearrange(late);
}

/** Puts in what has been written, or another `text`: into the cell in hand or into `all` that are
 *  chosen. With `stay` it is held again. */
function putIn(all = false, text = writer.text, stay = all) {
  if (!writer.typing) return;
  writer.typing = false;
  const { specimens, fields } = all ? chosen() : { specimens: [hand.s], fields: [hand.field] };
  if (all || writer.differs(text)) send(finish(write(hand.s.set, specimens, fields, text, { stay })));
  else if (writer.touched) finish();
  if (!stay) return;
  // The rows follow when Rust has answered.
  take();
  say();
}
/** Puts in what is being written, and the cell stays in hand. */
export const save = () => writer.typing && (nameless() || putIn(false, writer.text, true));

/** Without a name there is no specimen. What to do instead Rust says, and the writing goes on. */
function nameless() {
  if (hand.field !== "name" || writer.text.trim()) return false;
  send(write(hand.s.set, [hand.s], ["name"], writer.text));
  return true;
}
async function send(change) {
  const { why, lost } = await change;
  if (why) say(why);
  else if (lost) say(`표에 자리가 없어 칸 ${lost.toLocaleString("ko")}개는 붙이지 않았습니다.`);
}

/** The cell that is so many columns and rows away, or the last one before the edge. */
function away({ s, field }, dx, dy) {
  const all = fields();
  const within = (v, n) => Math.max(0, Math.min(n - 1, v));
  return { s: order[within(line.get(s) + dy, order.length)], field: all[within(all.indexOf(field) + dx, all.length)] };
}
/** Leaves the cell in hand for another one. What is written goes in, and then the rows may stand
 *  elsewhere. */
function go(cell) {
  putIn();
  hold(cell);
}
/** To the next cell, from the end of a row to the next row. */
function next(by) {
  const n = fields().length;
  const at = n * line.get(hand.s) + fields().indexOf(hand.field) + by;
  if (at < 0 || at >= n * order.length) return go(hand);
  go({ s: order[Math.floor(at / n)], field: fields()[at % n] });
}
/** Chooses all cells as far as another one. */
function reach(cell) {
  to = cell.s === hand.s && cell.field === hand.field ? null : cell;
  show(cell.s, cell.field);
  take();
  say();
}

/** Whether nothing here can be changed. Then the bar below says why, in the words that there is room
 *  for. */
const fixed = () => refused(state.set, (why = "", short) => say(widthOf(why, FONT.text) > FOOT.clientWidth - 48 ? short : why));

/** What one can do now, or why something could not be done. */
function say(why = "") {
  const mod = MAC ? "Cmd" : "Ctrl";
  let text = "바로 쓰면 새로 쓰고, Enter를 누르면 고쳐 씁니다.";
  if (!hand) text = "칸을 눌러 고치세요. 스프레드시트에서 복사한 것도 붙일 수 있습니다.";
  else if (writer.typing) text = "Enter로 넣고 Esc로 그만둡니다.";
  else if (to) {
    const { specimens, fields } = chosen();
    text = `칸 ${(specimens.length * fields.length).toLocaleString("ko")}개. 쓴 뒤 ${mod}+Enter는 모두 채우기, Delete는 비우기입니다.`;
  }
  FOOT.className = why ? "alert" : "";
  FOOT.textContent = why || text;
}

// Keys ---------------------------------------------------------------------------------

const ARROWS = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };

function key(e) {
  if ((writer.typing ? whileWriting : whileHeld)(e)) {
    e.preventDefault();
    e.stopPropagation();
  }
}

/** Whether a key has done something here. If not it is for the field. */
function whileWriting(e) {
  const mod = e.ctrlKey || e.metaKey;
  const step = { ArrowUp: -1, ArrowDown: 1 }[e.key];
  if (step && !mod && !e.shiftKey && !e.altKey) {
    if (!writer.step(step) && !nameless()) go(away(hand, 0, step));
  } else if (e.key === "Enter") {
    // It also ends a Korean syllable; only the next one leaves the field.
    if (e.isComposing) return false;
    if (mod) (!to && nameless()) || putIn(true);
    else if (!nameless()) go(away(hand, 0, e.shiftKey ? -1 : 1));
  } else if (e.key === "Tab") {
    if (!nameless()) next(e.shiftKey ? -1 : 1);
  } else if (e.key === "Escape") {
    writer.typing = false;
    if (late && !cut) rearrange(true);
    take();
    say();
  } else {
    return false;
  }
  return true;
}

function whileHeld(e) {
  // The field takes nothing then, and hears of it only here.
  if (writes(e) && fixed()) return true;
  const mod = e.ctrlKey || e.metaKey;
  const letter = e.key.toLowerCase();
  const page = Math.max(1, Math.floor((TABLE.clientHeight - HEAD) / ROW) - 1);
  const far = { Home: [-Infinity, 0], End: [Infinity, 0], PageUp: [0, -page], PageDown: [0, page] };
  // The caret must not move: then the next letter would not replace the text.
  const step = ARROWS[e.key]?.map((v) => (mod && v ? v * Infinity : v)) ?? far[e.key];
  if (step) {
    if (e.shiftKey) reach(away(to ?? hand, ...step));
    else hold(away(hand, ...step));
  } else if (e.key === "Enter" || e.key === "F2") {
    if (!mod && !fixed()) writer.edit(writer.text.length);
  } else if (e.key === "Tab") {
    next(e.shiftKey ? -1 : 1);
  } else if (e.key === "Delete" || e.key === "Backspace") {
    erase();
  } else if (mod && (letter === "z" || letter === "y")) {
    back(letter === "y" || e.shiftKey);
  } else if (e.key === "Escape") {
    if (to) return reach(hand), true;
    // From there a key takes a cell in hand again.
    TABLE.focus({ preventScroll: true });
    leave();
  } else {
    // Ctrl+K, H and D delete what is selected in a field of macOS, and here that is all of the text.
    // The field needs the keys of the clipboard, and the system those with Cmd.
    return e.ctrlKey && !["c", "x", "v", "insert"].includes(letter);
  }
  return true;
}

/** The first key in a table that nothing is in hand of. */
function enter(e) {
  if (!ARROWS[e.key] && e.key !== "Enter" && e.key !== "F2") return;
  e.preventDefault();
  hold({ s: line.has(current()) ? current() : order[0], field: "name" });
}

function erase(cutting = false) {
  const { specimens, fields } = chosen();
  if (cutting) cut = new Set([...(cut ?? []), ...specimens]);
  send(write(state.set, specimens, fields, "", { stay: true, cut: cutting }));
  showColumn(hand.field);
  take();
}

// The clipboard ------------------------------------------------------------------------

/** What the clipboard would get. The events cannot wait for Rust, so it is there before them. */
let ready = null;
const prepare = latest(async () => {
  if (!hand || writer.typing) return;
  const [cell, end] = [hand, to];
  const { specimens, fields } = chosen();
  const text = await copied(state.set, specimens, fields);
  if (hand === cell && to === end) ready = text;
});

function clipboard(e) {
  // While something is written it is about the letters.
  if (!hand || writer.typing || !writer.has(e)) return;
  e.preventDefault();
  if (e.type !== "copy" && fixed()) return;
  if (e.type === "paste") {
    // Nothing at all is not an empty cell.
    if (e.clipboardData.types.includes("text/plain")) pasteText(e.clipboardData.getData("text/plain"));
    return;
  }
  if (ready === null) return copyLater(e.type);
  e.clipboardData.setData("text/plain", ready);
  if (e.type === "cut") erase(true);
}
/** For fingers that are faster than Rust. */
async function copyLater(what) {
  const { specimens, fields } = chosen();
  const cell = hand;
  const text = await copied(state.set, specimens, fields);
  if (hand !== cell || writer.typing) return;
  ready = text;
  if (!document.execCommand(what)) say("복사하지 못했습니다. 다시 복사하세요.");
}
function pasteText(text) {
  if (!text) return;
  const { top, left, specimens, fields: across } = chosen();
  showColumn(hand.field);
  // Also into columns that are not shown.
  send(paste(state.set, order.slice(top), fields().slice(left), [specimens.length, across.length], text, { stay: true }));
}

// The pointer --------------------------------------------------------------------------

/** The cell on which the button was pressed and where that was, whether the pointer has moved from
 *  there, and whether it has left the cell. */
let held = null;
/** When and where the button was pressed the last time, and the cell that was taken in hand. */
let pressed = { time: -Infinity, x: 0, y: 0, hand: null };
/** Whether the pointer is still where the button was pressed. The rows may have moved below it. */
const near = (e, { x, y }) => Math.hypot(e.clientX - x, e.clientY - y) < 4;
/** The time for a double click. */
const TWICE = 500;

/** The cell at a place in the window, or the nearest one of its row. */
function cellAt(x, y) {
  const under = document.elementFromPoint(x, y);
  if (under && writer.box.contains(under)) return hand;
  const row = under?.closest("tr.item");
  if (!row || !BODY.contains(row)) return null;
  const cells = [...row.cells].filter((cell) => cell.field);
  const off = (cell) => {
    const { left, right } = cell.getBoundingClientRect();
    return Math.max(left - x, x - right, 0);
  };
  const nearest = cells.reduce((best, cell) => (off(cell) < off(best) ? cell : best), cells[0]);
  return nearest && { s: row.specimen, field: nearest.field, off: off(nearest) };
}

/** The row where something beside its cells was pressed. */
function besideCells(e) {
  const cell = cellAt(e.clientX, e.clientY);
  return !cell || cell.off ? e.target.closest("tr.item") : null;
}

function press(e) {
  if (e.button !== 0 || e.target.closest("thead")) return;
  // There it moves the caret.
  if (writer.typing && writer.has(e)) return;
  // The second press of a double click is for what the first one has taken, wherever that is now.
  const twice = !e.shiftKey && hand === pressed.hand && e.timeStamp - pressed.time < TWICE && near(e, pressed);
  const cell = twice ? hand : cellAt(e.clientX, e.clientY);
  const place = { x: e.clientX, y: e.clientY };
  pressed = { time: e.timeStamp, ...place, hand: null };
  if (!cell || cell.off) {
    const row = !twice && e.target.closest("tr.item");
    if (row) choose(row.specimen);
    return;
  }
  held = { ...cell, ...place, again: cell === hand, far: false, moved: false };
  TABLE.setPointerCapture(e.pointerId);
  if (e.shiftKey && hand) {
    held.moved = true;
    putIn();
    reach({ s: cell.s, field: cell.field });
    return;
  }
  if (!held.again) go(cell);
  pressed.hand = hand;
}

function drag(e) {
  if (!held || !hand) return;
  held.at = [e.clientX, e.clientY];
  held.far ||= !near(e, held);
  if (!held.far) return;
  extend();
  held.timer ??= setInterval(extend, 50);
}
/** Chooses the cells as far as the pointer, and goes on at the edges. */
function extend() {
  const [x, y] = held.at;
  const { left, right, top, bottom } = TABLE.getBoundingClientRect();
  const past = y < top + HEAD ? y - top - HEAD : y > bottom ? y - bottom : 0;
  if (past && held.moved) TABLE.scrollTop += Math.sign(past) * Math.min(72, 12 + Math.abs(past) / 2);
  const cell = cellAt(Math.max(left + 1, Math.min(right - 14, x)), Math.max(top + HEAD + 1, Math.min(bottom - 2, y)));
  if (!cell) return;
  const end = to ?? hand;
  if (cell.s === end.s && cell.field === end.field) return;
  held.moved = true;
  reach({ s: cell.s, field: cell.field });
}
function letGo() {
  clearInterval(held?.timer);
  held = null;
}
function release(e) {
  // Pressed again without going elsewhere.
  const again = held?.again && !held.moved;
  letGo();
  if (again && hand && !fixed()) writer.edit(writer.caret(e.clientX));
}
