// The window: screens, top bar, theme and keys.

import * as hands from "./hands.js";
import { $, $$, current, enter, flying, icon, invoke, known, library as sets, listen, look, lookAgain, make, report, state, tell } from "./state.js";
import { attend, close, replace, settled, status } from "./saving.js";
import { readColours } from "./draw.js";
import { FONT, nameIn, widthOf } from "./names.js";
import { prune as prunePictures } from "./pictures.js";
import * as library from "./library.js";
import * as landmarks from "./landmarks.js";
import * as space from "./space.js";
import * as closing from "./closing.js";
import { canRedo, canUndo, prune as pruneHistory } from "./history.js";

const screens = { library, landmarks, space };
let screen = "library";

export function show(name) {
  // What is still being written goes in.
  screens[screen].leave?.();
  screen = name;
  for (const key of Object.keys(screens)) $(`#${key}`).hidden = key !== name;
  for (const button of $$("#bar nav button")) {
    if (button.dataset.screen === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  now();
  screens[name].refresh();
}

/** What is being looked at, in the top bar. In the library its title says so. */
function now() {
  const s = current();
  const { name, specimens, analysis } = state.set;
  $("#shown").hidden = screen !== "landmarks" || !s;
  // Of all tables in the library, also while a set without specimens is shown, and of the
  // landmarks where they are changed.
  $("#history").hidden = screen === "space" || (screen === "landmarks" && !s);
  undoable();
  $("#now").hidden = screen === "library" || (screen === "landmarks" && !s);
  if (screen !== "landmarks") saving(true);
  if ($("#now").hidden) return;

  const quiet = (text) => make("span", { className: "quiet" }, text);
  const n = (v) => v.toLocaleString("ko");
  // The name takes what the rest of the bar leaves.
  const room = $("#bar").clientWidth - $("#bar nav").offsetWidth - ($("#actions").offsetWidth - SAVING.offsetWidth) - 70;
  if (screen === "landmarks") {
    const count = specimens.length > 1 ? `${n(s.index + 1)} / ${n(specimens.length)}` : "";
    const free = room - 72 - widthOf(count, FONT.text);
    const long = widthOf(s.name, FONT.bold);
    // Rather nothing about the saving than half a name.
    const left = free - (saving(long <= free - savingWidth()) ? savingWidth() : 0);
    const group = library.groupMark(s, state.set.grouping, 200);
    // Beside a long name there is no room for its group.
    const both = group.length && left - 28 - widthOf(group[1].textContent, FONT.text) >= Math.min(long, 200);
    const rest = both ? 28 + widthOf(group[1].textContent, FONT.text) : 0;
    $("#now").replaceChildren(
      arrow("이전 표본 (Page Up)", "M12 5 7 10l5 5", -1),
      arrow("다음 표본 (Page Down)", "m8 5 5 5-5 5", 1),
      nameIn("b", s.name, FONT.bold, left - rest),
      ...(both ? group : []),
      quiet(count),
    );
  } else {
    const analysed = `표본 ${n(analysis ? specimens.filter((s) => s.analysed).length : specimens.length)}개`;
    $("#now").replaceChildren(nameIn("b", name, FONT.bold, room - widthOf(analysed, FONT.text)), quiet(analysed));
  }
}
const SAVING = $("#saving");
/** The room for whatever there can be to say about the saving of this set, so that nothing moves when
 *  that changes. The last 12 pixels are between it and the button. */
const savingWidth = () => {
  const { sayings } = state.set;
  return sayings.length && Math.ceil(Math.max(...sayings.map((text) => widthOf(text, FONT.text)))) + 12;
};
/** Shows how the changes of the set are doing if there is `room`. Returns whether there is
 *  something to show. */
function saving(room) {
  const width = room && savingWidth();
  SAVING.hidden = !width;
  if (!width) return false;
  SAVING.style.width = `${width}px`;
  sayHow();
  return true;
}
function sayHow() {
  const { of, words, failed } = status;
  SAVING.textContent = (of === state.set && words) || "";
  SAVING.className = failed ? "alert" : "quiet";
}
/** Whether there is something to take back or to do again. What is being written is the last change
 *  as soon as one of the buttons is pressed. */
function undoable() {
  const fresh = screen === "library" && (library.unfinished() || flying > 0);
  const [undo, redo] = screen === "library" ? sets.history : [canUndo(), canRedo()];
  $("#undo").disabled = !undo && !fresh;
  $("#redo").disabled = !redo || fresh;
}
function arrow(text, path, by) {
  const button = make("button", { className: "button bare", title: text }, icon(path));
  button.setAttribute("aria-label", text);
  button.disabled = !state.set.specimens[current().index + by];
  button.addEventListener("click", () => landmarks.leaf(by));
  return button;
}

// Theme: the system's until the user chooses ----------------------------------------------

const system = matchMedia("(prefers-color-scheme: light)");
let theme = new URLSearchParams(location.search).get("theme");
function setTheme() {
  const light = theme ? theme === "light" : system.matches;
  document.documentElement.dataset.theme = light ? "light" : "dark";
  $("#theme").title = light ? "어두운 테마로" : "밝은 테마로";
  $("#theme").setAttribute("aria-label", $("#theme").title);
  readColours();
}
$("#theme").addEventListener("click", () => {
  theme = document.documentElement.dataset.theme === "light" ? "dark" : "light";
  setTheme();
  tell("repaint");
});
system.addEventListener("change", () => {
  setTheme();
  tell("repaint");
});
setTheme();

// Start -------------------------------------------------------------------------------------

for (const button of $$("#bar nav button")) button.addEventListener("click", () => show(button.dataset.screen));
$("#notice button").addEventListener("click", close);
const takeBack = (again) => (screen === "library" ? library.back(again) : again ? landmarks.redo() : landmarks.undo());
const MOD = /Mac/.test(navigator.platform) ? "Cmd" : "Ctrl";
for (const [button, keys, again] of [["#undo", "Z", false], ["#redo", "Shift+Z", true]]) {
  $(button).title += ` (${MOD}+${keys})`;
  $(button).addEventListener("click", () => takeBack(again));
}

const FIELD = "input:not([type=checkbox], [type=radio])";
// The menu of the web view can load the page anew, which forgets what can be taken back.
addEventListener("contextmenu", (e) => e.target.closest(FIELD) || e.preventDefault());
addEventListener("keydown", (e) => {
  // Fields have their own keys, and their own undo.
  if (e.target.closest(FIELD) || e.isComposing || screen === "space") return;
  const letter = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && (letter === "z" || letter === "y")) {
    e.preventDefault();
    takeBack(letter === "y" || e.shiftKey);
  } else if (screen === "landmarks" && !e.ctrlKey && !e.metaKey && !e.altKey) {
    landmarks.key(e);
  }
});

// Ctrl+S puts in what is being written, and tries again if something could not be saved. It is
// heard before every field, and also while the keyboard writes Korean.
addEventListener(
  "keydown",
  (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || (e.code !== "KeyS" && e.key.toLowerCase() !== "s")) return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) save().catch(report);
  },
  true,
);
const putIn = () => screens[screen].putIn?.();
async function save() {
  if (!closing.asking()) putIn();
  await settled();
  await invoke("retry");
  attend();
}

/** The set that the last question about saving was for. */
let attended = null;
/** Whether something could not be written. */
let troubled = false;
let arriving = Promise.resolve();
listen((what, whose, more) => {
  if (!state.set) return;
  if (what === "draft") return undoable();
  if (what === "room") return resized();
  if (what === "status") {
    sayHow();
    // The folder is there again.
    if (troubled && !status.trouble) lookAgain();
    troubled = Boolean(status.trouble);
  }
  if (what === "chosen" && whose) lookAgain([whose]);
  if (["chosen", "specimen", "table", "library"].includes(what)) now();
  for (const s of Object.values(screens)) s.changed(what, whose, more);
  if (what === "chosen" && attended !== state.set) {
    attended = state.set;
    attend();
  }
  if (what === "library") {
    arriving = arrive();
    Promise.all([follow(), arriving]).catch(report);
  }
});
// Somebody may have been away to bring back a disk, or to close another window that showed a copy. The
// shelf hears of that within seconds.
addEventListener("focus", () => {
  lookAgain();
  attend(5000);
});
const resized = () => {
  now();
  screens[screen].resized();
};
addEventListener("resize", resized);
// Moving to a screen with another scale does not always resize the window.
function watchScale() {
  // The second name is that of WebKit before Safari 16.
  const scale = matchMedia(`(resolution: ${devicePixelRatio}dppx), (-webkit-device-pixel-ratio: ${devicePixelRatio})`);
  scale.addEventListener("change", () => (resized(), watchScale()), { once: true });
}
watchScale();

/** Whether the user has begun to do something here. */
let busy = false;
for (const event of ["pointerdown", "keydown", "wheel"]) addEventListener(event, () => (busy = true), { capture: true, once: true });

let following = false;
/** Asks how far an import is until it is done, and then takes the new sets. */
async function follow() {
  if (following) return;
  following = true;
  try {
    while (sets.opening) {
      const { ended, brings } = sets.opening;
      // New sets wait until the hands rest, and as long as the window is about to close.
      if (ended && (!brings || (!hands.rest() && !closing.going()))) {
        await takeOver(brings);
        continue;
      }
      // Also until then it can be stopped.
      await new Promise((done) => setTimeout(done, Math.min(150, hands.rest() || 150)));
      await look();
      await arriving;
    }
  } finally {
    following = false;
  }
}
/** Takes what an opening has brought. If it `brings` new sets nothing can be begun any more in the
 *  imported ones that they replace. */
async function takeOver(brings) {
  const before = state.set;
  // Whether another set will be shown, as `arrive` decides it. If not, nobody is disturbed.
  const others = brings && (sets.asked || !busy || sets.sets.some((row) => row.id === before.id && row.imported));
  // On that screen the keys are for a landmark as soon as there is one.
  const writing = Boolean(document.activeElement?.matches(FIELD)) || (busy && screen === "landmarks");
  try {
    if (others) {
      // What is being written goes into the old set, and the new one begins without a hand in it.
      putIn();
      screens[screen].leave?.();
      if (document.activeElement?.matches(FIELD)) document.activeElement.blur();
      hands.ignore(busy);
    }
    if (brings) {
      replace(true);
      await settled();
    }
    await invoke("take_over");
    // Another copy may have been put aside.
    attend();
    await look();
    await arriving;
  } finally {
    replace(false);
    if (others) hands.hear(state.set !== before, writing && !closing.going());
  }
}

const firstFull = (rows) => rows.find((row) => row.specimens)?.id;
/** The first of the imported sets. */
let brought;
/** Chooses it when there is another one. */
async function arrive() {
  const first = firstFull(sets.sets.filter((row) => row.imported));
  if (first !== undefined && first === brought) return;
  brought = first;
  prunePictures();
  pruneHistory();
  // A copy from the last time must not interrupt anybody. Imported sets come first in the tree.
  const wanted = first !== undefined && (sets.asked || !busy);
  if (wanted || !known(state.set)) await enter(firstFull(sets.sets));
}

try {
  // Text on a canvas and the widths of names do not wait for their fonts.
  const fonts = Object.values(FONT).map((font) => document.fonts.load(font, "가A"));
  await Promise.all([look(), ...fonts]);
  // Nobody has written anything yet.
  if (sets.opening?.ended) {
    await invoke("take_over");
    await look();
  }
  closing.start({ putIn });
  library.start(() => show("landmarks"));
  landmarks.start();
  space.start();
  if (sets.notice) report(sets.notice);
  const { given } = sets;
  // What is given at the start is what the user wants to see.
  busy ||= given !== null;
  brought = firstFull(sets.sets.filter((row) => row.imported));
  await enter(given ?? firstFull(sets.sets));
  show(given === null ? "library" : "landmarks");
  // What stands there depends on the set and on the views, and the name takes the rest.
  new ResizeObserver(now).observe($("#actions"));
  tell("library");
  const test = await invoke("self_test");
  if (test !== null) (await import("./self_test.js")).run(show, test);
} catch (e) {
  report(e);
}
