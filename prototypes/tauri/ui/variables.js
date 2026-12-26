// The list of the variables of a set, over the table: their names and their order, new ones and
// those that go.

import { $, addVariable, ended, finish, icon, make, moveVariable, removeVariable, rename, report, settle, state, tell, textOf } from "./state.js";
import { back } from "./library.js";
import { guard, refused, writes } from "./saving.js";

const PANEL = $("#variables");
const OPENER = $("#edit-variables");
/** The field for the name of a new variable. */
const NEW = $("form input", PANEL);
/** Each made once: a name that is being typed must stay. */
let rows = new Map();
/** Whether nothing here can be changed. Then it says why below the list. */
const fixed = () => refused(state.set, (why) => say(why));
/** Called with a variable that has just been added. */
let added = () => {};

export function start(on) {
  added = on;
  guard(NEW, () => state.set, (why) => say(why));
  OPENER.addEventListener("click", () => (PANEL.hidden ? open() : leave()));
  NEW.addEventListener("input", () => tell("draft"));
  PANEL.addEventListener("keydown", (e) => {
    // It has the keys itself if no field can take them.
    if (e.target === PANEL && writes(e)) fixed();
    if (e.key !== "Escape" || e.isComposing || e.keyCode === 229) return;
    // First only the names that are being written are given up.
    if (!unfinished() && !NEW.value) return leave();
    NEW.value = "";
    for (const [v, { input }] of rows) Object.assign(input, { value: v.name, typed: false });
    say();
    tell("draft");
  });
  const here = (e) => PANEL.hidden || e.target.closest("#variables, #edit-variables, #table .variable");
  addEventListener("pointerdown", (e) => here(e) || close());
  // With a key the list stays unless something else is shown, but the names go in as well.
  addEventListener("click", (e) => e.detail || here(e) || putIn(), true);
  $("form", PANEL).addEventListener("submit", async (e) => {
    e.preventDefault();
    if (fixed()) return;
    const { set } = state;
    const name = NEW.value;
    const { why } = await add(set);
    if (!why || set !== state.set || NEW.value) return;
    // It stays as it was written for somebody who is still there.
    NEW.value = name;
    tell("draft");
  });
}

/** Adds the variable whose name has been written. */
async function add(set) {
  const name = NEW.value;
  // The next click must not add it once more.
  NEW.value = "";
  const made = await addVariable(set, name);
  if (set !== state.set) return made;
  say(made.why);
  if (made.done) {
    const v = set.variables[made.done.field];
    rows.get(v)?.row.scrollIntoView({ block: "nearest" });
    added(v);
  }
  return made;
}
/** Takes in the names that are being written, since something else was pressed. Resolves to what
 *  has become of them, if there were any. */
function putIn() {
  if (PANEL.contains(document.activeElement)) document.activeElement.blur();
  if (!NEW.value.trim()) return ended ?? (NEW.value && finish());
  return finish(Promise.all([ended, add(state.set)]).then(([renamed, made]) => ({ why: renamed?.why ?? made.why, table: made.table ?? renamed?.table })));
}

/** Takes in the names that are being written, and the list stays as it is. */
export async function save() {
  if (PANEL.hidden) return;
  const focused = PANEL.contains(document.activeElement) ? document.activeElement : null;
  const ended = putIn();
  focused?.focus();
  const why = (await ended)?.why;
  if (why) say(why);
}

/** Whether a name is being written that is no change yet. */
export const unfinished = () => !PANEL.hidden && Boolean(NEW.value.trim() || [...rows].some(([v, { input }]) => input.value.trim() !== v.name));

/** Gives up the name of a new variable that is being written. Whether there was one. */
export function giveUp() {
  if (PANEL.hidden || !NEW.value) return false;
  NEW.value = "";
  tell("draft");
  return true;
}

/** Opens the list, with the name of one of them ready to be changed. */
export function open(variable = null) {
  // What was begun before may have been for another set.
  if (PANEL.hidden) NEW.value = "";
  PANEL.hidden = false;
  say();
  refresh();
  place();
  const input = rows.get(variable)?.input ?? NEW;
  if (fixed()) return PANEL.focus();
  input.focus();
  input.select();
  input.scrollIntoView({ block: "nearest" });
}
/** Closes it when the names are in. If one is refused it stays and says why, until the next
 *  time. */
async function close() {
  const why = (await putIn())?.why;
  if (why) say(why);
  else PANEL.hidden = true;
}
/** Closes it for somebody who goes on where it was opened. */
async function leave() {
  await close();
  if (PANEL.hidden) OPENER.focus();
}
/** Closes it since something else is shown than the table that it belongs to. */
export async function hide() {
  if (PANEL.hidden) return;
  PANEL.hidden = true;
  const why = (await ended)?.why;
  if (why) report(why);
}

/** Below the words that open it. */
export function place() {
  if (PANEL.hidden) return;
  const { right, bottom } = OPENER.getBoundingClientRect();
  Object.assign(PANEL.style, { right: `${innerWidth - right}px`, top: `${bottom + 4}px`, maxHeight: `${innerHeight - bottom - 20}px` });
}

/** Why something was not possible, or what was removed, which can be taken back here. */
function say(why = "", removed = false) {
  const words = $("p", PANEL);
  words.className = removed ? "quiet" : "alert";
  words.replaceChildren(why);
  if (!removed) return;
  const undo = make("button", { type: "button", className: "link" }, "되돌리기");
  undo.addEventListener("click", async () => {
    // It is about the variable, not about a name that is being written.
    NEW.value = "";
    await back(false);
    // The button is gone, but the keys still belong to the list.
    if (!PANEL.hidden) NEW.focus();
  });
  words.append(" ", undo);
}

function rowOf(v) {
  const input = make("input", { type: "text", spellcheck: false, autocomplete: "off" });
  input.setAttribute("aria-label", "변수 이름");
  guard(input, () => state.set, (why) => say(why));
  const button = (text, content, run) => {
    const button = make("button", { type: "button", className: "button bare", title: text }, content);
    button.setAttribute("aria-label", text);
    button.addEventListener("click", () => fixed() || run());
    return button;
  };
  const enter = async (stay) => {
    const { typed } = input;
    input.typed = false;
    if (input.value.trim() === v.name) return void (typed && finish());
    const { why } = await finish(rename(state.set, v, input.value));
    if (why) say(why);
    // It stays as it was written only for somebody who is still there.
    if (!why || !stay) input.value = v.name;
    tell("draft");
  };
  input.addEventListener("input", () => {
    input.typed = true;
    say();
    tell("draft");
  });
  input.addEventListener("keydown", (e) => {
    // Enter also ends a Korean syllable. 229 is a key that an input method has taken.
    if (e.key === "Enter" && !e.isComposing && e.keyCode !== 229) enter(true);
  });
  input.addEventListener("blur", () => document.activeElement === input || PANEL.hidden || enter(false));
  const move = (by) => async () => {
    await moveVariable(state.set, v, by);
    // At the end only the other button does something.
    const [button, other] = by < 0 ? [up, down] : [down, up];
    (button.disabled ? other : button).focus();
  };
  const up = button("위로", icon("M10 15V5M5.5 9.5 10 5l4.5 4.5"), move(-1));
  const down = button("아래로", icon("M10 5v10M5.5 10.5 10 15l4.5-4.5"), move(1));
  const remove = button("지우기", "지우기", async () => {
    const { set } = state;
    const n = set.specimens.filter((s) => textOf(s, v)).length;
    const { why } = await removeVariable(set, v);
    if (why) return say(why);
    say(`${v.name} ${n ? `변수와 값 ${n.toLocaleString("ko")}개를` : "변수를"} 지웠습니다.`, true);
    $("p button", PANEL).focus();
  });
  return { row: make("li", {}, make("label", { className: "field" }, input), up, down, remove), input, up, down };
}

/** Whatever is said about the last change is not true any more after the next one. */
export function refresh() {
  const { variables } = state.set;
  OPENER.textContent = variables.length ? "변수 고치기" : "변수 더하기";
  if (PANEL.hidden) return;
  say();
  const fixed = Boolean(state.set.refused);
  NEW.readOnly = fixed;
  rows = new Map(variables.map((v) => [v, rows.get(v) ?? rowOf(v)]));
  variables.forEach((v, i) => {
    const { input, up, down } = rows.get(v);
    input.readOnly = fixed;
    if (input !== document.activeElement) input.value = v.name;
    up.disabled = i === 0;
    down.disabled = i === variables.length - 1;
  });
  const list = $("ul", PANEL);
  list.hidden = !variables.length;
  settle(list, [...rows.values()].map(({ row }) => row));
}
