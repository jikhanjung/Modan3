// The field over a cell: what is written goes into it, and below it stand the values that others
// have there. The table and the facts of a specimen have one each.

import { clean, make, tell, textOf } from "./state.js";
import { FONT, holds, nameIn, widthOf } from "./names.js";
import { refused } from "./saving.js";

/** Values that are offered at once. */
const OFFERED = 7;
const LIST = make("div", { id: "offers", hidden: true });
LIST.setAttribute("role", "listbox");
LIST.setAttribute("aria-label", "이 변수의 값");
document.body.append(LIST);
// A click on it must not take the focus from the field.
LIST.addEventListener("mousedown", (e) => e.preventDefault());

/** The values of a variable but one that hold a text: those that begin with it, then the others. */
function fitting(variable, but, text, composing) {
  const others = variable.counted.map(([i, count]) => ({ text: variable.values[i], count })).filter((v) => v.text !== but);
  const all = others.map((v) => ({ ...v, at: holds(v.text, text, composing) }));
  return [...all.filter((v) => v.at === 0), ...all.filter((v) => v.at > 0)];
}

export class Writer {
  /** `on` is told: `key`, a key in the field; `began`, that somebody writes; `wrote`, every time
   *  they do; `left`, that the focus has gone elsewhere; and `offer`, a value that was clicked. */
  constructor(host, on) {
    this.on = on;
    /** The cell, if there is one. */
    this.s = this.field = null;
    /** Whether something is being written. Until then all of the text is selected. */
    this.typing = false;
    this.composing = false;
    /** The text that was there when it was opened, and whether anything has been written since,
     *  even if that is the same again. */
    this.was = "";
    this.touched = false;
    this.offers = [];
    this.offered = -1;
    /** What was written before one of them was picked. */
    this.typed = "";
    /** The width of the cell, and how wide the field may become. */
    this.width = this.most = 0;
    // One is in use. See `turn`.
    this.inputs = [this.made(), this.made()];
    this.input = this.inputs[0];
    this.inputs[1].hidden = true;
    this.sign = make("span");
    this.box = make("div", { className: "writer", hidden: true }, this.sign, ...this.inputs);
    host.append(this.box);
  }

  made() {
    const input = make("input", { type: "text", spellcheck: false, autocomplete: "off" });
    // What still comes to the one that was in use before is not for this cell.
    const listen = (what, run) => input.addEventListener(what, (e) => input === this.input && this.s && run(e));
    listen("compositionstart", () => {
      this.composing = true;
      this.begin();
    });
    listen("compositionend", () => {
      this.composing = false;
      this.offer();
    });
    listen("input", () => {
      this.begin();
      this.offer();
    });
    // 229 is a key that an input method has taken. It has none in a field that cannot be written in.
    listen("keydown", (e) => (e.keyCode !== 229 || input.readOnly) && this.on.key(e));
    // While the sets are being replaced.
    listen("beforeinput", (e) => refused(this.s.set) && e.preventDefault());
    // If only the window has lost the focus it comes back here.
    listen("blur", () => (document.activeElement === input ? this.withdraw() : this.on.left()));
    return input;
  }

  /** Whether an event is about this field. */
  has = (e) => this.box.contains(e.target);
  get text() {
    return this.input.value;
  }
  /** Whether a text is another one than what the field began with. The cell may have another one by
   *  now, but nobody has seen that here. */
  differs(text = this.text) {
    return clean(text) !== this.was;
  }
  /** Whether something else is written. */
  get unfinished() {
    return this.typing && this.differs();
  }

  /** Takes a cell in hand: all of its text is selected, so that what is written next replaces it.
   *  With `several` others are chosen too. */
  open(s, field, name, several = false) {
    if (this.composing) this.turn();
    // What is there needs not be offered, but others that are chosen could be given it.
    Object.assign(this, { s, field, typing: false, touched: false, own: several ? null : textOf(s, field) });
    this.withdraw();
    this.box.hidden = false;
    const variable = typeof field === "object";
    // Not all of them: that its column is not shown stays true.
    const looks = { typing: false, name: field === "name", taxon: variable && field.taxon, number: variable && field.numeric };
    for (const [name, on] of Object.entries(looks)) this.box.classList.toggle(name, on);
    this.input.setAttribute("aria-label", name);
    this.input.placeholder = field === "note" ? "메모 쓰기" : "";
    this.input.readOnly = Boolean(s.set.refused);
    // What is written while Rust has not answered may still have several lines.
    this.was = clean(textOf(s, field));
    if (this.input.value !== this.was) this.input.value = this.was;
    this.input.focus({ preventScroll: true });
    this.input.select();
    tell("draft");
  }
  /** Begins to change the text that is there, with the caret at a place in it or all selected. */
  edit(caret = null) {
    this.begin(false);
    if (caret !== null) this.input.setSelectionRange(caret, caret);
    this.offer(true);
  }
  begin(touched = true) {
    this.touched ||= touched;
    if (!this.typing) {
      this.typing = true;
      // The mark is that of the value before.
      this.box.classList.add("typing");
      this.on.began();
    }
    this.on.wrote();
    this.fit();
    tell("draft");
  }
  close() {
    if (!this.s) return;
    this.s = this.field = null;
    // Not `composing`: the input method does not know of this, and `open` must.
    this.typing = false;
    this.withdraw();
    this.box.hidden = true;
    tell("draft");
  }

  /** Puts it at a place in its list. What is written there may take up to `most`. */
  lie(left, top, width, most = width) {
    // Not as `left` and `top`: then the whole list would be laid out anew.
    this.box.style.transform = `translate(${left}px, ${top}px)`;
    Object.assign(this, { width, most });
    this.fit();
  }
  /** Makes it as wide as its cell, or wider if not all that is being written could be read. */
  fit() {
    // With the caret, the borders and the room of the mark.
    const needed = this.typing ? Math.ceil(widthOf(this.input.value, this.font)) + 20 + 18 * this.sign.children.length : 0;
    this.box.style.width = `${Math.max(this.width, Math.min(this.most, needed))}px`;
    this.place();
  }

  /** Goes on in the other input. An input method still composes in this one, and would put the
   *  rest of its syllable into the next cell. For it this is a click into another field. */
  turn() {
    const old = this.input;
    this.input = this.inputs.find((input) => input !== old);
    this.input.hidden = false;
    this.input.focus({ preventScroll: true });
    old.hidden = true;
    old.value = "";
    this.composing = false;
  }

  get font() {
    return this.field === "name" ? FONT.bold : this.field.taxon ? FONT.taxon : FONT.text;
  }
  /** Where in the text a pointer is. */
  caret(x) {
    const { left, right } = this.input.getBoundingClientRect();
    const text = this.input.value;
    const start = this.field.numeric ? Math.max(left, right - widthOf(text, this.font)) : left;
    let [best, least] = [0, Infinity];
    for (let i = 0; i <= text.length; i++) {
      const off = Math.abs(start + widthOf(text.slice(0, i), this.font) - x);
      if (off < least) [best, least] = [i, off];
    }
    return best;
  }

  // The values that are offered -----------------------------------------------------------

  /** Shows the values that fit what is written, or `all` of them. */
  offer(all = false) {
    if (!this.typing || typeof this.field === "string") return;
    const text = this.input.value.trim();
    const found = fitting(this.field, this.own, all ? "" : text, this.composing);
    // It would offer what is there already.
    const same = found.length === 1 && found[0].text === text;
    this.offers = same ? [] : found.slice(0, OFFERED);
    this.offered = -1;
    LIST.hidden = !this.offers.length;
    this.input.setAttribute("aria-expanded", String(!LIST.hidden));
    if (LIST.hidden) return;
    const [tag, font] = this.field.taxon ? ["i", FONT.taxon] : ["span", FONT.text];
    const count = (n) => n.toLocaleString("ko");
    const needed = this.offers.map((v) => widthOf(v.text, font) + widthOf(count(v.count), FONT.text) + 48);
    this.wide = Math.min(320, Math.max(160, ...needed));
    LIST.replaceChildren(
      ...this.offers.map((v) => {
        const row = make("div", { className: "row" }, nameIn(tag, v.text, font, this.wide - widthOf(count(v.count), FONT.text) - 40), make("span", { className: "end quiet" }, count(v.count)));
        row.setAttribute("role", "option");
        // The first press of a double click may have opened the list below the pointer.
        row.addEventListener("click", (e) => e.detail > 1 || this.on.offer(v.text));
        return row;
      }),
    );
    this.place();
  }
  /** Takes the next value that is offered into the field, or what was written before. Whether
   *  there are any. */
  step(by) {
    const n = this.offers.length;
    if (!n) return false;
    if (this.offered < 0) this.typed = this.input.value;
    this.offered = ((this.offered + 1 + by + n + 1) % (n + 1)) - 1;
    [...LIST.children].forEach((row, i) => row.setAttribute("aria-selected", String(i === this.offered)));
    const text = this.offers[this.offered]?.text ?? this.typed;
    this.input.value = text;
    this.input.setSelectionRange(text.length, text.length);
    this.begin();
    return true;
  }
  withdraw() {
    if (!this.offers.length) return;
    this.offers = [];
    this.offered = -1;
    LIST.hidden = true;
    this.input.setAttribute("aria-expanded", "false");
  }
  /** Puts them below the field, or above it if there is no room. */
  place() {
    if (!this.offers.length) return;
    const { left, top, bottom, width } = this.box.getBoundingClientRect();
    const wide = Math.max(this.wide, width);
    Object.assign(LIST.style, { width: `${wide}px`, left: `${Math.max(8, Math.min(left, innerWidth - wide - 8))}px` });
    const height = LIST.offsetHeight;
    LIST.style.top = `${bottom + 4 + height > innerHeight - 8 ? top - 4 - height : bottom + 4}px`;
  }
}
