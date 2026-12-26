// Saving, as far as the page has a part in it: landmarks and curves go to Rust after every change,
// and from there comes how all of it is doing. Also what follows from that: the notices below the
// top bar, and why something cannot be changed.

import { held, onRelease } from "./hands.js";
import { $, flying, inTurn, invoke, known, library, report, state, tell } from "./state.js";

/** How saving is doing; see Status in src/saving.rs. `of` is the set that was shown then. */
export let status = { of: null, words: null, failed: false, trouble: null, left_out: null, unsaved: null, aside: { words: null, copies: [] } };

// What Rust has to know ---------------------------------------------------------------------

/** The requests that are under way, by the specimen or the set that they are about. */
const sending = new Map();
/** Sends what Rust does not have yet of a specimen or a set. `next` does that and says `null` if
 *  there is nothing. Commands run side by side, so the next one waits for the answer: otherwise an
 *  older state could be the last that arrives. */
function send(whose, next) {
  if (sending.has(whose)) return;
  const first = next();
  if (!first) return;
  const all = async () => {
    for (let request = first; request; request = next()) {
      try {
        await request;
      } catch (e) {
        report(e);
      }
    }
    // Right here, so that no change can come between the last look and this.
    sending.delete(whose);
    if (!asking) attend();
  };
  sending.set(whose, all());
}

const given = ({ landmarks, absent, traces }) => ({ landmarks: [...landmarks], absent: [...absent], traces: traces.map((t) => [...t]) });
/** Points are never changed in place. */
const alike = (a, b) => a.length === b.length && a.every((v, i) => v === b[i]);
const unchanged = (s, { landmarks, absent, traces }) => alike(s.landmarks, landmarks) && alike(s.absent, absent) && s.traces.every((t, c) => alike(t, traces[c]));

/** Notes what Rust has of a set that has just been loaded. */
export function begin(set) {
  set.kept = [...set.counts];
  for (const s of set.specimens) s.kept = given(s);
}
/** Call after every change of the landmarks or curves of a specimen. */
export const keepMarks = (s) =>
  send(s, () => {
    if (!known(s.set) || unchanged(s, s.kept)) return null;
    s.kept = given(s);
    return invoke("keep_marks", packed(s));
  });
/** Call after every change of the numbers of semi-landmarks. */
export const keepCounts = (set) =>
  send(set, () => {
    if (!known(set) || alike(set.counts, set.kept)) return null;
    set.kept = [...set.counts];
    return invoke("keep_counts", { set: set.id, counts: set.counts });
  });

/** See Drawn::read in src/drawn.rs. */
function packed({ set, index, landmarks, absent, traces }) {
  const numbers = [set.id, index, landmarks.length, traces.length, ...traces.map((t) => t.length)];
  landmarks.forEach((p, i) => numbers.push(...(p ?? Array(set.dimension).fill(absent[i] ? Infinity : NaN))));
  for (const p of traces.flat()) numbers.push(...p);
  // Not the numbers themselves: where Tauri has to send text it only knows bytes.
  return new Uint8Array(new Float64Array(numbers).buffer);
}

/** What will change something when it is done. */
const underway = new Set();
export function during(work) {
  underway.add(work);
  work.catch(() => {}).then(() => underway.delete(work));
}
/** Resolves when Rust has everything that was changed until now. */
export async function settled() {
  do {
    await inTurn(() => {});
    await Promise.allSettled([...underway, ...sending.values()]);
  } while (underway.size || sending.size || flying);
}

// How it is doing ---------------------------------------------------------------------------

let asking = false;
let more = false;
/** Ends the time until the next question. */
let rouse = () => {};
/** Until when it asks again and again in any case. */
let end = 0;
/** Asks how saving is doing, and goes on as long as that can change by itself, or for so many
 *  milliseconds. */
export async function attend(least = 0) {
  end = Math.max(end, performance.now() + least);
  more = true;
  rouse();
  if (asking) return;
  asking = true;
  while (more) {
    more = false;
    const { set } = state;
    try {
      const { again, refused, ...now } = await invoke("status", { set: set?.id ?? 0 });
      if (set) set.refused = refused;
      hear({ of: set, ...now });
      const next = again ?? (performance.now() < end ? 250 : null);
      if (next === null || more) continue;
      more = true;
      await new Promise((done) => {
        const timer = setTimeout(done, next);
        rouse = () => (clearTimeout(timer), done());
      });
    } catch (e) {
      report(e);
    }
  }
  asking = false;
}
function hear(now) {
  const same = now.of === status.of && JSON.stringify({ ...now, of: 0 }) === JSON.stringify({ ...status, of: 0 });
  status = now;
  if (same) return;
  notice();
  tell("status");
}

// The notices below the top bar ----------------------------------------------------------------

/** The last thing that went wrong, until the user closes it. */
let wrong = "";
export function say(text) {
  wrong = text;
  notice();
}

/** Shows the most important one. What it covers comes back. */
function notice() {
  const box = $("#notice");
  // Nothing may move below the pointer.
  if (held) return;
  const { trouble, left_out } = status;
  const text = trouble ?? left_out ?? wrong;
  const before = box.offsetHeight;
  $("span", box).textContent = text;
  // That one goes when it is not true any more.
  $("button", box).hidden = Boolean(trouble);
  box.hidden = !text;
  if (box.offsetHeight !== before) tell("room");
}
onRelease(notice);
/** Closes the one that is shown. */
export function close() {
  if (status.left_out && !status.trouble) {
    status = { ...status, left_out: null };
    invoke("forget_left_out").then(attend, report);
  } else {
    wrong = "";
  }
  notice();
}

// Whether something may be changed ----------------------------------------------------------------

/** Whether the imported sets are being replaced. Until the new ones are there nobody can change
 *  anything in the old ones: it would be lost. */
let replacing = false;
export const replace = (on) => (replacing = on);

let unsay = () => {};
for (const what of ["pointerdown", "keydown"]) {
  addEventListener(
    what,
    () => {
      unsay();
      unsay = () => {};
    },
    true,
  );
}
/** Whether a key, or what it does with the clipboard, would change the text of a field. */
export function writes(e) {
  if (e.ctrlKey || e.metaKey) return !e.altKey && (["KeyV", "KeyX"].includes(e.code) || ["v", "x"].includes(e.key.toLowerCase()));
  // What a Korean keyboard sends has another name.
  return !e.altKey && (e.key.length === 1 || e.keyCode === 229 || ["Backspace", "Delete", "Process"].includes(e.key));
}
/** Lets nobody write in a field as long as `set` must not be changed. */
export function guard(input, set, say) {
  const stop = (e) => refused(set(), say) && e.preventDefault();
  input.addEventListener("mousedown", stop);
  input.addEventListener("keydown", (e) => writes(e) && stop(e));
  input.addEventListener("beforeinput", stop);
}

/** Every way to change something in a set asks this before it begins: whether it must not. Then
 *  `say` is given the reason, at length and in short, and with the next press or key nothing. */
export function refused(set, say) {
  if (replacing && library.sets.some((row) => row.id === set.id && row.imported)) return true;
  if (!set.refused) return false;
  if (say) {
    unsay();
    unsay = () => say();
    say(...set.refused);
  }
  return true;
}
