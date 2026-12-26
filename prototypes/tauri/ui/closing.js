// The end: what is being written goes in, and if something cannot be saved the user is asked. Rust
// calls `close` when somebody wants to close the window, and closes it when `leave` has nothing to
// ask; see src/main.rs.

import { wake } from "./hands.js";
import { $, $$, invoke, listen, report } from "./state.js";
import { attend, settled, status } from "./saving.js";

const BOX = $("#closing");
const [RETRY, ANYWAY, STAY] = $$("button", BOX);
let putIn = () => {};
/** Whether an answer from Rust is awaited. */
let leaving = false;
/** What had the focus. */
let before = null;
/** Lets nobody begin anything beside the question: it would not go in any more. */
function still(on) {
  for (const part of document.body.children) part.inert = on && part !== BOX;
}

export function start(on) {
  ({ putIn } = on);
  RETRY.addEventListener("click", retry);
  ANYWAY.addEventListener("click", () => leave(true));
  STAY.addEventListener("click", stay);
  // The keys are for the question only.
  addEventListener("keydown", key, true);
  listen((what) => {
    if (what !== "status" || BOX.hidden) return;
    // It was saved after all.
    if (!status.unsaved) return leave();
    $("p", BOX).textContent = status.unsaved;
  });
}
export const asking = () => !BOX.hidden;
/** Whether the window closes, or the user is being asked about it. */
export const going = () => asking() || leaving;

export async function close() {
  // If nothing is heard from here the window closes without us.
  invoke("heard", { asking: asking() }).catch(report);
  if (asking() || leaving) return;
  leaving = true;
  try {
    putIn();
  } catch (e) {
    report(e);
  }
  before = document.activeElement;
  still(true);
  await settled();
  leaving = false;
  await leave();
}
// Rust reaches nothing else.
window.modan3 = { close };

/** Closes the window, or asks if something is not saved. */
async function leave(anyway = false) {
  if (leaving) return;
  leaving = true;
  let question = null;
  let wrong = null;
  try {
    question = await invoke("leave", { anyway });
  } catch (e) {
    wrong = e;
  }
  leaving = false;
  if (question) ask(question);
  if (wrong === null) return;
  report(wrong);
  stay();
}
function ask({ what, why }) {
  $("h2", BOX).textContent = what;
  $("p", BOX).textContent = why;
  if (BOX.hidden) {
    BOX.hidden = false;
    wake();
    RETRY.focus();
  }
  // Somebody may have tried it once more meanwhile.
  invoke("heard", { asking: true }).catch(report);
  // From now on it hears when that has changed.
  attend();
}
function retry() {
  invoke("retry").then(attend, report);
}
function stay() {
  // The window closes at any moment.
  if (leaving) return;
  BOX.hidden = true;
  still(false);
  // A fact is made anew when it changes.
  (before.isConnected ? before : $$("#facts .value").find((value) => value.field === before.field))?.focus();
}

function key(e) {
  if (!going()) return;
  const all = [RETRY, ANYWAY, STAY];
  if (e.key === "Escape") BOX.hidden || stay();
  else if (e.key === "Tab") all[(all.indexOf(document.activeElement) + (e.shiftKey ? 2 : 1)) % 3].focus();
  // The system closes the window with a key too, and one of these presses a button.
  else if (e.metaKey || e.altKey || e.key === "Enter" || e.key === " ") return e.stopImmediatePropagation();
  e.preventDefault();
  e.stopImmediatePropagation();
}
