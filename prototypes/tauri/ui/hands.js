// What the user's hands do. Sets are replaced only while they rest, and what was still meant for the
// old ones must not reach the new ones; see "자료 열기" in docs/design.md. main.js loads this before
// everything else, so that it hears of every press and key first.

/** How long nobody may have pressed or typed before the sets are replaced, in milliseconds. */
const QUIET = 2000;
/** How long after that nobody can have seen yet that others are there. */
const MOMENT = 500;

/** Whether a button of the mouse is held. */
export let held = false;
/** When something was pressed, let go or typed for the last time. */
let last = -Infinity;
/** Until when all of that is dropped. */
let deaf = -Infinity;
/** Whether the press of the button that is held was dropped: its end must not be heard either. */
let missed = false;
/** Whether the keys do nothing until the user looks up. */
let astray = false;
/** Whether they do nothing from the moment on when something was dropped. */
let wary = false;
let released = () => {};

/** Calls back when the last button was let go and everybody else has heard of it. */
export const onRelease = (callback) => (released = callback);
/** Call when the user begins to open something: only what comes after it can delay the new sets. */
export const begin = () => (last = -Infinity);
/** How long the hands must still rest. */
export const rest = () => (held ? QUIET : Math.max(0, last + QUIET - performance.now()));

/** Drops all that is pressed and typed until `hear`. If the user is in the middle of something
 *  (`busy`) he believes that he was heard, and what he types next would go somewhere else: then the
 *  keys do nothing either, as in `hear`. */
export function ignore(busy) {
  deaf = Infinity;
  wary = busy;
}
/** Listens again. If `others` are shown now it takes a moment, and whoever was `writing` may go on
 *  without looking: then the keys do nothing until something is pressed, or Escape. */
export function hear(others, writing) {
  deaf = others ? performance.now() + MOMENT : -Infinity;
  astray ||= others && writing;
}
/** Call when the keys are for something that asks for them. */
export const wake = () => (astray = false);

/** Notes that the user does something. Returns whether that is dropped. */
function drops() {
  last = performance.now();
  const dropped = last < deaf;
  astray ||= dropped && wary;
  return dropped;
}
function drop(e) {
  e.preventDefault();
  e.stopImmediatePropagation();
}

const first = (names, callback) => names.forEach((name) => addEventListener(name, callback, true));
first(["pointerdown"], (e) => {
  held = e.buttons > 0;
  const dropped = drops();
  missed = held && dropped;
  if (dropped) e.stopImmediatePropagation();
  else astray = false;
});
first(["pointerup", "pointercancel", "pointermove"], (e) => {
  if (missed && e.type !== "pointermove") e.stopImmediatePropagation();
  if (!held || e.buttons) return;
  held = false;
  last = performance.now();
  // The click still follows, and whoever hears of it now still measures where the pointer is.
  setTimeout(() => {
    if (held) return;
    missed = false;
    released();
  });
});
first(["mousedown", "mouseup", "click", "auxclick", "dblclick", "contextmenu"], (e) => missed && drop(e));
first(["keydown"], (e) => {
  const dropped = drops();
  if (!dropped && e.key === "Escape") astray = false;
  if (!dropped && !astray) return;
  e.stopImmediatePropagation();
  // The system has keys of its own, such as the one that closes the window.
  if (!e.altKey && !e.metaKey) e.preventDefault();
});
first(["beforeinput", "copy", "cut", "paste"], (e) => (drops() || astray) && drop(e));
// What an input method writes cannot be dropped, but then no field has the focus.
first(["input"], drops);
