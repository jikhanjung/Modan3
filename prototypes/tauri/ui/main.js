// The window: screens, top bar, theme and keys.

import { $, $$, current, data, icon, invoke, listen, load, make, report, sets, state, tell } from "./state.js";
import { readColours } from "./draw.js";
import { onPicture } from "./pictures.js";
import * as library from "./library.js";
import * as landmarks from "./landmarks.js";
import * as space from "./space.js";
import { canRedo, canUndo } from "./history.js";

const screens = { library, landmarks, space };
let screen = "library";

export function show(name) {
  screen = name;
  for (const key of Object.keys(screens)) $(`#${key}`).hidden = key !== name;
  for (const button of $$("#bar nav button")) {
    if (button.dataset.screen === name) button.setAttribute("aria-current", "page");
    else button.removeAttribute("aria-current");
  }
  $("#shown").hidden = name !== "landmarks";
  now();
  screens[name].refresh();
}

/** What is being looked at, in the top bar. In the library its title says so. */
function now() {
  const s = current();
  const { name, specimens } = sets[state.set];
  const quiet = (text) => make("span", { className: "quiet" }, text);
  const analysed = data.photos.filter((p) => p.analysed).length;
  $("#now").hidden = screen === "library";
  $("#now").replaceChildren(
    ...(screen === "landmarks"
      ? [
          arrow("이전 표본", "M12 5 7 10l5 5", -1),
          arrow("다음 표본", "m8 5 5 5-5 5", 1),
          make("b", {}, s.name),
          ...library.genus(s),
          quiet(state.set === "file" ? name : `${s.index + 1} / ${specimens.length}`),
        ]
      : [make("b", {}, name), quiet(state.set === "photos" ? `표본 ${analysed}개` : "")]),
  );
  $("#undo").disabled = !canUndo();
  $("#redo").disabled = !canRedo();
}
function arrow(text, path, by) {
  const button = make("button", { className: "button bare", title: text }, icon(path));
  button.setAttribute("aria-label", text);
  button.disabled = sets[state.set].specimens.length < 2;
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
$("#notice button").addEventListener("click", () => ($("#notice").hidden = true));
$("#undo").addEventListener("click", landmarks.undo);
$("#redo").addEventListener("click", landmarks.redo);

addEventListener("keydown", (e) => {
  // Fields have their own keys, and their own undo.
  if (e.target.closest("input:not([type=checkbox], [type=radio])") || e.isComposing || screen !== "landmarks") return;
  const letter = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && (letter === "z" || letter === "y")) {
    e.preventDefault();
    if (letter === "y" || e.shiftKey) landmarks.redo();
    else landmarks.undo();
  } else if (!e.ctrlKey && !e.metaKey && !e.altKey) {
    landmarks.key(e);
  }
});

listen((what, specimen) => {
  if (what !== "repaint") now();
  for (const s of Object.values(screens)) s.changed(what, specimen);
});
onPicture((photo) => {
  for (const s of Object.values(screens)) s.pictureArrived(photo);
});
const resized = () => screens[screen].resized();
addEventListener("resize", resized);
// Moving to a screen with another scale does not always resize the window.
function watchScale() {
  // The second name is that of WebKit before Safari 16.
  const scale = matchMedia(`(resolution: ${devicePixelRatio}dppx), (-webkit-device-pixel-ratio: ${devicePixelRatio})`);
  scale.addEventListener("change", () => (resized(), watchScale()), { once: true });
}
watchScale();

try {
  // Text on a canvas does not wait for its font.
  const fonts = ["400 13px Plex", "600 13px Plex", "italic 400 13px Plex", "italic 600 16px Plex"].map((font) => document.fonts.load(font, "가A"));
  await Promise.all([load(), ...fonts]);
  library.start(() => show("landmarks"));
  landmarks.start();
  space.start();
  if (data.notice) report(data.notice);
  if (sets.file) state.set = "file";
  show(sets.file ? "landmarks" : "library");
  if (await invoke("self_test")) (await import("./self_test.js")).run(show);
} catch (e) {
  report(e);
}
