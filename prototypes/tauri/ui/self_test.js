// --self-test (see src/main.rs): goes through the screens and looks whether the content is
// really there. The release workflow runs it on the packaged programs.

import { $, $$, addVariable, ask, bytesOf, choose, copied, current, enter, inTurn, invoke, library, look, lookAgain, moveVariable, paste, rename, state, tell, textOf, trouble, write } from "./state.js";
import { wires } from "./draw.js";
import { inside as plate } from "./landmarks.js";
import { photograph } from "./pictures.js";
import { inside as plot } from "./space.js";
import * as hands from "./hands.js";
import { setMode } from "./library.js";
import { attend, settled, status } from "./saving.js";
import { Camera, ball, behind, multiply, normal, paintMesh, ready, renderer, transpose, turn } from "./surface.js";
import { hold } from "./table.js";

/** The program that is tested must bring the example itself; `imported` says whether a
 *  Modan2 library was given too. */
export async function run(show, imported) {
  const report = [navigator.userAgent];
  let passed = true;
  const check = (ok, what) => {
    report.push(`${ok ? "ok" : "FAILED"}: ${what}`);
    passed &&= Boolean(ok);
  };
  const until = async (ready, what) => {
    const end = performance.now() + 60000;
    while (!ready()) {
      if (performance.now() > end) throw new Error(`waited too long for ${what}`);
      await new Promise((done) => setTimeout(done, 50));
    }
    // What has just arrived is painted with the next frame.
    await new Promise((done) => setTimeout(done, 200));
  };
  const save = async (name, canvas) => {
    const blob = await new Promise((done) => canvas.toBlob(done));
    const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
    await invoke("self_test_save", { name, bytes });
  };
  /** How many pixels of a canvas pass, in a square around a place or everywhere. */
  const count = (canvas, passes, at, reach) => {
    const k = devicePixelRatio;
    const area = at ? [at[0] - reach, at[1] - reach, 2 * reach, 2 * reach].map((v) => Math.round(v * k)) : [0, 0, canvas.width, canvas.height];
    const { data: rgba } = canvas.getContext("2d").getImageData(...area);
    let n = 0;
    for (let i = 0; i < rgba.length; i += 4) n += passes(rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]);
    return n;
  };
  /** When Rust has answered all that it was asked for, also after its first answers, and that is
   *  seen. A busy computer takes its time for it. */
  const painted = async () => {
    await inTurn(() => {});
    await new Promise((done) => setTimeout(done, 200));
    await inTurn(() => {});
  };
  /** When presses and keys are heard again, after new sets have come. */
  const heard = () => new Promise((done) => setTimeout(done, 600));
  /** Switches something off and on again and counts, for each place, the pixels that it had. */
  const drawn = async (canvas, off, on, places) => {
    const all = () => canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height).data;
    const before = all();
    off.click();
    await painted();
    const after = all();
    on.click();
    await painted();
    const k = devicePixelRatio;
    const seen = (rgba, p, c) => (rgba[p + c] * rgba[p + 3]) / 255;
    return places.map(([[x, y], reach]) => {
      let n = 0;
      for (let j = Math.max(0, Math.round((y - reach) * k)); j < Math.min(canvas.height, (y + reach) * k); j++) {
        for (let i = Math.max(0, Math.round((x - reach) * k)); i < Math.min(canvas.width, (x + reach) * k); i++) {
          const p = 4 * (j * canvas.width + i);
          n += [0, 1, 2].reduce((sum, c) => sum + Math.abs(seen(before, p, c) - seen(after, p, c)), 0) > 60;
        }
      }
      return n;
    });
  };
  const least = (counts, n, what) => check(Math.min(...counts) >= n, `${what}: at least ${Math.min(...counts)} at ${counts.length} places`);
  const red = (r, g, b) => r > 170 && g < 110 && b < 110;
  const bright = (r, g, b) => r > 150 && g > 150 && b > 140;
  const something = (r, g, b, a) => a > 0;
  const canvas = $("#plate");
  /** The surface and the landmarks in front of it, in each view of a model. */
  const inViews = (s, how = "") =>
    plate.frames().forEach((f, i) => {
      const middle = [f.x + f.camera.width / 2, f.y + f.camera.height / 2];
      const n = count(canvas, bright, middle, 40);
      check(n > 300, `surface in view ${i + 1}${how}: ${n} pixels`);
      const inFront = s.landmarks.filter((_, k) => !plate.isHidden(i, k));
      const there = inFront.filter((p) => count(canvas, red, plate.inFrame(f, s, p), 5) > 15);
      check(inFront.length > 7 && there.length === inFront.length, `landmarks in view ${i + 1}${how}: ${there.length} of ${inFront.length}`);
    });
  /** Where the drawing in a view begins and ends: left, top, right and bottom. */
  const outline = ({ x, y, camera }) => {
    const k = devicePixelRatio;
    // Not as far as the line between two views.
    const [left, top, w, h] = [x + 1, y + 1, camera.width - 2, camera.height - 2].map((v) => Math.round(v * k));
    const { data: rgba } = canvas.getContext("2d").getImageData(left, top, w, h);
    const box = [w, h, 0, 0];
    for (let i = 0; i < w * h; i++) {
      if (rgba[4 * i + 3] < 128) continue;
      const [u, v] = [i % w, Math.floor(i / w)];
      [box[0], box[1], box[2], box[3]] = [Math.min(box[0], u), Math.min(box[1], v), Math.max(box[2], u + 1), Math.max(box[3], v + 1)];
    }
    return box.map((v) => v / k + 1);
  };
  /** Those of the tiles in the sheet that are in sight; the others are empty on purpose. */
  const inSight = () => {
    const { top, bottom } = $("#sheet").getBoundingClientRect();
    return $$("#sheet .tile canvas").filter((t) => {
      const box = t.getBoundingClientRect();
      return box.top < bottom && box.bottom > top;
    });
  };
  /** The mark of the first group in the plot. */
  const firstMark = () => {
    const mark = getComputedStyle(document.documentElement).getPropertyValue("--g0").trim();
    const [r0, g0, b0] = [1, 3, 5].map((i) => parseInt(mark.slice(i, i + 2), 16));
    return count($("#plot"), (r, g, b) => Math.abs(r - r0) + Math.abs(g - g0) + Math.abs(b - b0) < 30);
  };

  /** The invented example: what it holds is known, so everything can be counted. */
  async function example() {
    const [photos, scans] = library.sets.filter((row) => !row.imported && row.specimens);
    await enter(photos.id);
    const { set } = state;
    const first = set.specimens[0];
    choose(first);
    show("library");
    check($$("#sheet .tile").length === 60, `${$$("#sheet .tile").length} tiles`);
    await until(() => inSight().every((t) => t.width > 60 && count(t, something) > 100), "the tiles");
    check(count(inSight()[0], bright) > 500, "a specimen on its photograph");
    await save("sheet", together(inSight(), 6));
    await until(() => count($("#portrait"), red) > 50, "the portrait");
    await save("portrait", $("#portrait"));
    const [tile, next] = $$("#sheet .tile");
    tile.click();
    document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    check(next.getAttribute("aria-selected") === "true", "arrow keys go from tile to tile");
    choose(first);
    const menu = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    check(!$("#bar").dispatchEvent(menu), "no menu that loads the page anew");

    setMode("table");
    const rows = $$("#table tr.item");
    check(rows.length === 60 && rows[0].offsetHeight > 0, `table, ${rows.length} rows`);
    await changes(set);
    await follows(set);
    await keeps(set);
    await columns(set);
    await pointed(set);
    await unchanged(set);
    await givenUp(set);
    await names(set);
    await facts(set);
    await onlyShown(set);
    choose(first);
    setMode("sheet");
    const { picture } = first;
    trouble(first, "picture", "시험");
    check(!first.picture && first.problem.includes("시험"), first.problem);
    await lookAgain([first]);
    check(first.picture === picture && !first.problem, "a photograph that could not be read for a moment");
    // Also as Tauri gives them once the web view has refused bytes.
    const bytes = bytesOf(await invoke("coordinates", { set: set.id }));
    const numbers = new Float64Array(bytesOf(Array.from(new Uint8Array(bytes))));
    check(first.landmarks.flat().every((v, i) => v === numbers[i]), "coordinates that come as single bytes");

    show("landmarks");
    const { landmarks } = first;
    const seen = () => landmarks.filter((p) => count(canvas, red, plate.onScreen(p), 4) > 20).length;
    await until(() => photograph(first) && first.derived && count(canvas, bright) > 50000 && seen() === 18, "the photograph with its landmarks");
    // The screen of GitHub's Windows machines is 1024 x 768. An unsized canvas has 300 x 150.
    check(canvas.width > 400 && canvas.height > 400, `canvas ${canvas.width}x${canvas.height}`);
    check(count($("#loupe"), something) > 10000, "loupe");
    const at = landmarks.map(plate.onScreen);
    const layer = (key, places) => {
      const box = $(`#shown [data-show=${key}]`);
      return drawn(canvas, box, box, places);
    };
    // Not the chosen one, whose number stays.
    least(await layer("numbers", at.slice(1).map((p) => [p, 34])), 20, "numbers");
    const middles = wires(set).map(([a, b]) => [0, 1].map((k) => (at[a][k] + at[b][k]) / 2));
    least(await layer("wire", middles.map((p) => [p, 4])), 10, "wireframe");
    const open = set.curves.flatMap((c, i) => (c.closed ? [] : [i]));
    const semi = open.flatMap((c) => first.derived.curves[c]).map(plate.onScreen);
    check(semi.length === open.reduce((sum, c) => sum + set.counts[c], 0), `${semi.length} semi-landmarks`);
    const between = open.flatMap((c) => first.traces[c]).map(plate.onScreen);
    const far = between.filter((p) => [...semi, ...at].every((q) => Math.hypot(p[0] - q[0], p[1] - q[1]) > 10));
    const curves = await layer("curves", [...semi.map((p) => [p, 5]), ...far.map((p) => [p, 4])]);
    least(curves.slice(0, semi.length), 15, "semi-landmarks");
    least(curves.slice(semi.length), 10, "curves between them");
    await save("landmarks", canvas);

    const { zoom } = plate.flat;
    const key = (key, more) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, ...more }));
    const [x0, y0] = landmarks[0];
    // Far beyond what the picture was fitted to.
    for (let i = 0; i < 10; i++) key("ArrowUp", { shiftKey: true });
    await painted();
    const [x1, y1] = first.landmarks[0];
    check(x1 === x0 && Math.abs(y0 - y1 - 100) < 1e-6 && plate.flat.zoom === zoom, "a landmark moves and the picture does not");
    key("z", { ctrlKey: true });
    await painted();
    check(String(first.landmarks[0]) === String([x0, y0]), "undone");

    // As if other sets had come here while somebody types. He does not see that at once.
    const mouse = (what, buttons) => canvas.dispatchEvent(new PointerEvent(what, { bubbles: true, buttons }));
    const theme = () => document.documentElement.dataset.theme;
    const before = theme();
    hands.ignore(true);
    key("PageDown");
    mouse("pointerdown", 1);
    hands.hear(true, true);
    await heard();
    // The button that was pressed too early is let go now.
    $("#theme").click();
    mouse("pointerup", 0);
    key("PageDown");
    check(current() === first && theme() === before, "what was meant for other sets does nothing");
    key("Escape");
    key("PageDown");
    check(current() === set.specimens[1], "after Escape the keys are heard again");
    choose(first);
    // Nothing was in his hands when they came, but he has begun something a moment later.
    hands.ignore(true);
    hands.hear(true, false);
    mouse("pointerdown", 1);
    mouse("pointerup", 0);
    await heard();
    key("PageDown");
    check(current() === first, "nor does what follows a press that was dropped");
    key("Escape");
    key("PageDown");
    check(current() === set.specimens[1], "and after Escape the keys are heard once more");
    choose(first);

    report.push(`WebGL: ${renderer()}`);
    await enter(scans.id);
    const s = state.set.specimens[0];
    choose(s);
    await until(() => ready(s), "the mesh");
    $("#views").children[1].click();
    await until(() => plate.frames().length === 4, "four views");
    inViews(s);
    await save("mesh", canvas);
    cameras();
    await perspective(s, photos.id);
    $("#views").children[0].click();

    await enter(photos.id);
    show("space");
    await until(() => plot.points() === 57 && plot.ready(), "the plot and the shape");
    const marks = firstMark();
    check(marks > 300, `first group in the plot: ${marks} pixels`);
    const ink = (p) => count($("#plot"), (r, g, b, a) => a > 128, p, 9);
    const { x, y, w } = plot.box();
    least(plot.numbers().map(ink), 15, "numbers of the axes");
    least([[x + w - 57, $("#plot").clientHeight - 16], [x - 57, y - 20]].map(ink), 25, "names of the axes");
    // Points and names cover some of the sides.
    const sides = plot.borders().map((c) => c.map((p, i) => p.map((v, k) => (v + c[(i + 1) % c.length][k]) / 2)));
    const lines = await drawn($("#plot"), $("#edges").children[2], $("#edges").children[0], sides.flat().map((p) => [p, 3]));
    least(sides.map((s) => lines.splice(0, s.length).filter((n) => n >= 5).length), 2, "borders of the groups, sides");
    check(count($("#shape-box canvas"), red) > 100, "shape with its landmarks");
    await save("space", $("#plot"));
    await save("shape", $("#shape-box canvas"));
  }

  const press = (key, on = document.activeElement, more = {}) =>
    on.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...more }));
  /** Writes where the focus is. What is selected there makes room for it. */
  const letters = (text) => {
    const input = document.activeElement;
    input.setRangeText(text, input.selectionStart, input.selectionEnd, "end");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  };

  /** Presses something as with the mouse: whatever had the focus loses it. */
  const click = (on) => {
    on.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    document.activeElement.blur();
    on.click();
  };
  /** Presses something that is no button. */
  const outside = () => click($("#library .title"));

  /** Writes into a cell of the table, as with the keyboard, and adds a variable. Then both are
   *  taken back. */
  async function changes(set) {
    const { specimen: s } = $$("#table tr.item")[2];
    const [, v] = set.variables;
    const before = textOf(s, v);
    // In a narrow window only some of the columns are there: the one with the hand always is.
    const shown = () => $$("#table tr.item .cell").find((cell) => cell.field === v && cell.parentNode.specimen === s)?.textContent;
    const headings = () => $$("#table .variable").map((button) => button.textContent).join();
    const names = () => set.variables.map((v) => v.name).join();
    const old = names();
    choose(s);
    press("Enter", $("#table"));
    press("ArrowRight");
    press("ArrowRight");
    const input = document.activeElement;
    const selected = input.selectionStart === 0 && input.selectionEnd === before.length;
    check(before && input.value === before && shown() === before && selected, `the cell with ${before} is in hand`);
    // The first letter takes the place of all the text.
    letters("시험");
    check($("#table-foot").textContent.startsWith("Enter"), "the bar below says how to go on");
    press("Enter");
    check(shown() === "시험" && current() === $$("#table tr.item")[3].specimen, "written, and the hand is in the next row");
    await until(() => v.counted.some(([i, n]) => v.values[i] === "시험" && n === 1), "the changed value");

    $("#edit-variables").click();
    $("#variables form input").value = "새 변수";
    $("#variables form button").click();
    await until(() => set.variables.length === 3, "the new variable");
    check(names() === `${old},새 변수` && names().endsWith(headings()), `the last columns are ${headings()}`);
    $("#edit-variables").click();
    await save("table", painting($("#table")));
    $("#undo").click();
    $("#undo").click();
    await until(() => !library.history[0], "the end of what can be taken back");
    check(shown() === before && textOf(s, v) === before && names() === old, "both are taken back");
  }

  /** What must follow the hand and the changes of a table. In the end all of them are taken back. */
  async function follows(set) {
    const rows = $$("#table tr.item").map((row) => row.specimen);
    const chosen = () => $$("#table tr.item[aria-selected=true]").map((row) => row.specimen);
    const [, v] = set.variables;
    /** The cells of a variable, as far as they are there. */
    const column = () => $$("#table tr.item:not([hidden]) .cell").filter((cell) => cell.field === v);
    let done = 0;
    const change = async (made) => {
      const { why } = await made;
      if (why) throw new Error(why);
      done++;
      await painted();
    };

    // Two specimens leave their group, and the hand does not go with them.
    choose(rows[1]);
    press("Enter", $("#table"));
    for (let i = 0; i <= set.variables.indexOf(set.grouping); i++) press("ArrowRight");
    press("ArrowDown", undefined, { shiftKey: true });
    press("Delete");
    done++;
    await until(() => !rows[1].written.size && !rows[2].written.size, "two empty cells");
    check(current() === rows[3] && chosen().length === 1 && chosen()[0] === rows[3], "the specimen that has come below the hand is the chosen one");
    check($("#table-foot").textContent.startsWith("바로"), "the bar speaks of one cell again");

    // All cells of a variable look alike, also those that were not written in. In a narrow window
    // its column is only there with the hand.
    for (let i = set.variables.indexOf(set.grouping); i < set.variables.indexOf(v); i++) press("ArrowRight");
    await change(write(set, set.specimens, [v], "12.5"));
    check(column().length && column().every((cell) => cell.classList.contains("number")), `${column().length} numbers stand on the right`);
    await change(write(set, [rows[0]], [v], "모름"));
    check(column().length && !column().some((cell) => cell.classList.contains("number")), "none of them does beside a word");
    await change(rename(set, v, "species"));
    check(column().length && column().every((cell) => cell.querySelector("i")), "a variable that is a taxon now");

    // Long names leave room to write, and what is being written is always seen.
    await change(write(set, set.specimens, ["name"], "Estaingia bilobata 직운산 2024-06-12 오른쪽 03"));
    for (let i = 0; i < 6; i++) await change(addVariable(set, `변수 ${i}`));
    choose(rows[0]);
    press("Enter", $("#table"));
    for (let i = 0; i <= set.variables.indexOf(v); i++) press("ArrowRight");
    letters("가");
    const whole = column().length && column().every((cell) => !cell.textContent.includes("…"));
    check(whole && $("#table").scrollWidth <= $("#table").clientWidth, "beside long names there is room for the values");
    const next = () => $$("#table .page:not(.before)").find((button) => button.style.visibility !== "hidden");
    for (let i = 0; i < 9 && column().length && next(); i++) next().click();
    const away = !column().length;
    letters("나");
    check(column().length && document.activeElement.value === "가나" && getComputedStyle($("#table .writer")).opacity === "1", `what is written is seen, ${away ? "also after" : "without"} going to other columns`);
    letters("다라마바사아자차카타파하");
    const { clientWidth, scrollWidth } = document.activeElement;
    check(clientWidth >= scrollWidth, `all of it, ${scrollWidth} px in ${clientWidth}`);
    press("Escape");

    // The search field is not there for a set without specimens, but what was done can be undone.
    await enter(library.sets.find((row) => !row.specimens).id);
    check($("#history").offsetWidth && !$("#undo").disabled, "undo beside a set without specimens");
    await enter(set.id);
    check($("#search").placeholder.includes(","), `the search says where: ${$("#search").placeholder}`);

    // A list that closes must not take with it why a name was refused, or half a name.
    const panel = $("#variables");
    $("#edit-variables").click();
    // Without the focus of the system nobody is told that a field is left.
    if (document.hasFocus()) {
      $("li input", panel).focus();
      $("li input", panel).select();
      letters(v.name);
      outside();
      await until(() => $("p", panel).textContent, "why the name is refused");
      check(!panel.hidden && $("p", panel).textContent, `the list says: ${$("p", panel).textContent}`);
    }
    outside();
    await painted();
    check(panel.hidden, "the list is closed");
    $("#edit-variables").click();
    // Escape gives up what is written there, and only then closes it.
    $("form input", panel).value = "반";
    press("Escape", $("form input", panel));
    check(!panel.hidden && $("form input", panel).value === "", "Escape gives up the new name");
    press("Escape", $("form input", panel));
    await until(() => panel.hidden, "the list that closes");

    for (; done; done--) $("#undo").click();
    await until(() => !library.history[0], "the end of what can be taken back");
    check(set.variables.length === 2 && $$("#table tr.item").every((row, i) => row.specimen === rows[i]) && textOf(rows[1], set.grouping), "all is as before");
  }

  /** Goes back to the state without changes. */
  const takeOneBack = () => {
    $("#undo").click();
    return painted();
  };
  async function takeBack() {
    // One after the other, since the button does nothing once all is taken back.
    for (let i = 0; i < 50 && library.history[0]; i++) {
      $("#undo").click();
      await painted();
    }
    check(!library.history[0], "all of it is taken back");
  }

  /** What the table keeps while somebody writes in it. */
  async function keeps(set) {
    const rows = () => $$("#table tr.item").map((row) => row.specimen);
    const before = rows();
    const s = before[1];
    const v = set.grouping;
    const foot = () => $("#table-foot").textContent;
    /** Takes the cell of the grouping variable in hand. */
    const there = () => {
      choose(s);
      press("Enter", $("#table"));
      for (let i = 0; i <= set.variables.indexOf(v); i++) press("ArrowRight");
    };

    // What is written can be taken back at once, but there is nothing to do again.
    there();
    check($("#undo").disabled && $("#undo").title.startsWith("되돌리기 ("), `nothing to take back: ${$("#undo").title}`);
    letters("가");
    check(!$("#undo").disabled && $("#redo").disabled, "undo is for what is being written");
    press("Escape");
    check($("#undo").disabled && textOf(s, v), "Escape has given it up");

    // A suggestion that is picked stands in the field, and goes from there.
    press("Enter");
    const own = document.activeElement.value;
    press("ArrowDown");
    const picked = document.activeElement.value;
    check(picked && picked !== own, `${picked} is picked instead of ${own}`);
    press("ArrowUp");
    check(document.activeElement.value === own, "above the first one is what was written");
    press("Escape");

    // A specimen without a name stays as it was, and one can go on writing.
    press("Home");
    press("Enter");
    document.activeElement.select();
    letters("");
    press("Enter");
    await until(() => foot().includes("이름이 있어야"), "why it needs a name");
    check(document.activeElement.value === "" && current() === s && textOf(s, "name"), foot());
    press("Escape");
    check(!library.history[0], "nothing was changed by that");

    // The row stays while the hand is on what was cut, so that it can be pasted there again.
    there();
    await painted();
    const clip = (what, data) => new ClipboardEvent(what, { clipboardData: data, bubbles: true, cancelable: true });
    const data = new DataTransfer();
    if (clip("cut", data).clipboardData) {
      const value = textOf(s, v);
      document.activeElement.dispatchEvent(clip("cut", data));
      await until(() => !textOf(s, v), "the empty cell");
      await painted();
      check(rows().every((other, i) => other === before[i]) && current() === s, "the row stays after its value was cut");
      document.activeElement.dispatchEvent(clip("paste", data));
      await until(() => textOf(s, v) === value, "the value that is pasted");
      await painted();
      check(rows().every((other, i) => other === before[i]) && current() === s, "and when it is pasted again");
    }
    press("Escape");
    await takeBack();
    check(rows().every((other, i) => other === before[i]), "the rows are as before");
  }

  /** The cells below a heading belong to its variable, whatever has become of the variables. */
  async function columns(set) {
    const headings = () => $$("#table thead th").flatMap((cell) => cell.variable ?? []);
    const own = (row) => [...row.cells].flatMap((cell) => (typeof cell.field === "object" ? cell.field : []));
    const right = () => $$("#table tr.item:not([hidden])").every((row) => own(row).every((v, i) => v === headings()[i]));
    for (const name of ["하나", "둘"]) await addVariable(set, name);
    const [, , one, two] = set.variables;
    await moveVariable(set, two, -1);
    await painted();
    check(set.variables[2] === two && right(), `the cells below ${headings().map((v) => v.name)} after a move`);
    await takeBack();
    // Done again it is another one.
    await addVariable(set, "하나");
    setMode("sheet");
    for (const button of ["#undo", "#redo"]) {
      $(button).click();
      await painted();
    }
    setMode("table");
    check(set.variables[2].name === "하나" && right(), "and after a new one was taken back and done again");
    hold({ s: set.specimens[0], field: one });
    check($("#table .writer").hidden, "a cell that is gone cannot be taken in hand");
    await takeBack();
  }

  /** The rows can move below a pointer that does not. */
  async function pointed(set) {
    const v = set.grouping;
    const table = $("#table");
    const rows = () => $$("#table tr.item").map((row) => row.specimen);
    const pointer = (what, [x, y]) =>
      document.elementFromPoint(x, y).dispatchEvent(new PointerEvent(`pointer${what}`, { clientX: x, clientY: y, pointerId: 1, bubbles: true, cancelable: true }));
    const several = () => $$("#table .picked").length;
    /** Writes into the first row and presses the second one, which then stands higher. Returns
     *  where, and when. */
    const begin = async () => {
      table.scrollTop = 0;
      const [first, second, third] = rows();
      hold({ s: first, field: v });
      letters("시험");
      const cell = [...$$("#table tr.item")[1].cells].find((cell) => cell.field === v);
      const { left, top, width, height } = cell.getBoundingClientRect();
      const at = [left + width / 2, top + height / 2];
      const time = performance.now();
      pointer("down", at);
      await inTurn(() => {});
      const under = document.elementFromPoint(...at).closest("tr");
      check(current() === second && under.specimen === third, "another row lies under the pointer now");
      return { at, time, second };
    };

    const { at: [x, y] } = await begin();
    pointer("move", [x + 2, y + 2]);
    check(!several(), "a pointer that trembles chooses no other cells");
    pointer("move", [x + 4, y]);
    check(several() === 2, "one that moves does");
    pointer("up", [x + 4, y]);
    press("Escape");
    press("Escape");
    await takeBack();

    const { at, time, second } = await begin();
    pointer("up", at);
    const late = performance.now() - time;
    pointer("down", at);
    pointer("up", at);
    const typing = $("#table .writer").classList.contains("typing");
    // A slow computer makes two clicks of it.
    check(late > 400 || (current() === second && typing), `a double click is about one cell, after ${Math.round(late)} ms`);
    press("Escape");
    press("Escape");
    await takeBack();

    // After the wheel another cell lies below the pointer, and that one is meant.
    const [, , next] = rows();
    const over = [...$$("#table tr.item")[1].cells].find((cell) => cell.field === v).getBoundingClientRect();
    const there = [over.left + over.width / 2, over.top + over.height / 2];
    pointer("down", there);
    pointer("up", there);
    table.dispatchEvent(new WheelEvent("wheel", { deltaY: over.height, bubbles: true }));
    table.scrollTop += over.height;
    pointer("down", there);
    pointer("up", there);
    check(current() === next && !$("#table .writer").classList.contains("typing"), "a click right after the wheel takes the cell that has come there");
    press("Escape");
    press("Escape");
  }

  /** What is opened and left without a change stays as it was. */
  async function unchanged(set) {
    const [s, other] = set.specimens;
    const [, v] = set.variables;
    // As a spreadsheet copies a cell with two lines.
    await paste(set, [s], ["note"], [1, 1], '"왼쪽 부서짐\n재측정 필요"');
    // There is something to do again, which every other change would end.
    await write(set, [s], ["name"], "시험");
    await takeOneBack();
    const same = async () => {
      await painted();
      const text = await copied(set, [s], ["note"]);
      return text.includes("부서짐\n재측정") && s.note === "왼쪽 부서짐 재측정 필요" && String(library.history) === "true,true";
    };
    // In a field of macOS these delete what is selected, and in a cell in hand that is all of it.
    hold({ s, field: v });
    for (const key of ["k", "h", "d"]) if (press(key, undefined, { ctrlKey: true })) letters("");
    const { value } = document.activeElement;
    check(value && value === textOf(s, v) && !$("#table .writer").classList.contains("typing"), `keys that would delete it leave ${value} in the cell`);
    const passes = [["c", "ctrlKey"], ["x", "ctrlKey"], ["v", "ctrlKey"], ["c", "metaKey"], ["q", "metaKey"]];
    check(passes.every(([key, mod]) => press(key, undefined, { [mod]: true })), "those of the clipboard and of the system still arrive");
    hold({ s, field: "note" });
    press("Enter");
    check(document.activeElement.value === "왼쪽 부서짐 재측정 필요", `a note of two lines in one: ${document.activeElement.value}`);
    press("Enter");
    check(await same(), "it is left with Enter");
    if (document.hasFocus()) {
      hold({ s, field: "note" });
      press("Enter");
      outside();
      check(await same(), "and with a click elsewhere");
    }
    const fact = () => $$("#facts .value").find((value) => value.field === "note");
    choose(s);
    await painted();
    fact().click();
    press("Enter");
    check(await same(), "also among the facts");
    if (document.hasFocus()) {
      fact().click();
      outside();
      check(await same(), "and there with a click elsewhere");
    }
    await takeBack();

    // Somebody may begin to write before Rust has answered. The field still shows the old text.
    hold({ s: other, field: v });
    paste(set, [other], [v], [1, 1], "시험", { stay: true });
    press("Enter");
    await painted();
    press("Enter");
    await painted();
    check(textOf(other, v) === "시험", `what was pasted stays: ${textOf(other, v)}`);
    press("Escape");
    await takeBack();
  }

  /** Undo gives up what is being written. If that is no change it does nothing else. */
  async function givenUp(set) {
    // Without the focus of the system nobody is told that a field is left.
    if (!document.hasFocus()) return;
    const [s, other] = set.specimens;
    const [, v] = set.variables;
    const before = textOf(other, v);
    const undo = async (what) => {
      click($("#undo"));
      await painted();
      check(textOf(s, v) === "시험" && textOf(other, v) === before && library.history[0], `undo gives up ${what}`);
    };
    const over = (text) => {
      document.activeElement.select();
      letters(text);
    };
    await write(set, [s], [v], "시험");
    const cases = [["no name", "name", ""], ["a blank", v, `${before} `], ["the same text", v, before], ["a new text", v, "다른 곳"]];
    for (const [what, field, text] of cases) {
      hold({ s: other, field });
      press("Enter");
      over(text);
      await undo(`${what} in a cell`);
    }
    choose(other);
    await painted();
    for (const [what, , text] of cases.slice(1)) {
      $$("#facts .value").find((value) => value.field === v).click();
      over(text);
      await undo(`${what} in a fact`);
    }
    // Enter has opened the next one, but nobody has written there.
    const [next] = set.variables;
    $$("#facts .value").find((value) => value.field === next).click();
    over("다른 속");
    press("Enter");
    await painted();
    click($("#undo"));
    await painted();
    check(textOf(other, next) !== "다른 속" && textOf(s, v) === "시험", "undo is about the last fact if nothing is written in the next one");
    const old = set.variables.map((v) => v.name).join();
    for (const [what, name] of [["no name", ""], ["a name that is taken", set.variables[0].name], ["a blank", `${v.name} `], ["the same name", v.name], ["a new name", "이름"]]) {
      $("#edit-variables").click();
      $$("#variables li input")[1].focus();
      over(name);
      await undo(`${what} of a variable`);
      if (!$("#variables").hidden) outside();
      await painted();
      check(set.variables.map((v) => v.name).join() === old, `they are ${old}`);
    }
    for (const [what, name] of [["a blank", " "], ["a name that is taken", v.name], ["a name", "하나"]]) {
      $("#edit-variables").click();
      letters(name);
      check(name === " " || $("#redo").disabled, "there is nothing to do again");
      await undo(`${what} of a new variable`);
      if (!$("#variables").hidden) outside();
      await painted();
      check(set.variables.map((v) => v.name).join() === old, `they are still ${old}`);
    }
    // Also with a key, when the focus has gone on to the button.
    for (const [what, name] of [["a blank", " "], ["a name", "하나"]]) {
      $("#edit-variables").click();
      letters(name);
      $("#variables form button").focus();
      press("z", undefined, { ctrlKey: true });
      await painted();
      const left = !$("#variables").hidden && $("#variables form input").value === "";
      check(left && textOf(s, v) === "시험" && set.variables.length === 2, `Ctrl+Z gives up ${what} of a new variable`);
      if (!$("#variables").hidden) outside();
      await painted();
    }
    // Then it is again about the last change.
    click($("#undo"));
    await painted();
    check(!library.history[0], "the next one takes back the last change");
    press("Escape");

    // The very first change is only on its way to Rust when the button is released.
    choose(other);
    await painted();
    $$("#facts .value").find((value) => value.field === v).click();
    over("다른 곳");
    click($("#undo"));
    await painted();
    check(textOf(other, v) === before && !library.history[0], "undo takes back a fact also if that is the first change");
    await takeBack();
  }

  /** The names in the list of the variables. */
  async function names(set) {
    const panel = $("#variables");
    const field = $("form input", panel);
    const old = set.variables.map((v) => v.name).join();
    const now = () => set.variables.map((v) => v.name).join();
    // A new one goes in when something else is pressed.
    const leave = [["beside the list", outside], ["the words that open it", () => click($("#edit-variables"))], ["the sheet", () => click($("#mode").children[0])]];
    for (const [i, [what, go]] of leave.entries()) {
      $("#edit-variables").click();
      field.focus();
      letters(`새 ${i}`);
      go();
      await painted();
      check(panel.hidden && set.variables.length === 3 + i && now().endsWith(`새 ${i}`), `a new name, and then ${what}: ${now()}`);
      setMode("table");
      $("#edit-variables").click();
      check(field.value === "", "the list does not keep it");
      $("#edit-variables").click();
      await painted();
    }
    // If it is refused the list stays once.
    $("#edit-variables").click();
    field.focus();
    letters(set.variables[0].name);
    outside();
    await painted();
    check(!panel.hidden && $("p", panel).textContent.includes("이미"), `the list says: ${$("p", panel).textContent}`);
    outside();
    await painted();
    check(panel.hidden && set.variables.length === 5, "and closes with the next click");
    // It belongs to this screen. On another one the reason stands at the top.
    $("#edit-variables").click();
    field.focus();
    letters(set.variables[0].name);
    click($("#bar [data-screen=landmarks]"));
    await painted();
    const why = $("#notice").hidden ? "" : $("#notice span").textContent;
    $("#notice button").click();
    click($("#bar [data-screen=library]"));
    await painted();
    check(panel.hidden && why.includes("이미"), `and with another screen, which says: ${why}`);
    if (!panel.hidden) outside();
    await takeBack();

    // What is removed comes back, whatever is being written.
    const [, v] = set.variables;
    const values = set.specimens.map((s) => textOf(s, v)).join();
    for (const [what, begin] of [["a new name", () => (field.focus(), letters("반"))], ["a field with a name", () => $("li input", panel).focus()]]) {
      $("#edit-variables").click();
      [...$$("li", panel)[1].children].at(-1).click();
      await painted();
      check(now() !== old && $("p button", panel), $("p", panel).textContent);
      begin();
      click($("p button", panel));
      await painted();
      check(now() === old && set.specimens.map((s) => textOf(s, set.variables[1])).join() === values && field.value === "", `it is back, and ${what} is given up`);
      outside();
      await painted();
      check(panel.hidden && now() === old && !library.history[0], "nothing else has changed");
    }
  }

  /** The variables beside the pictures. */
  async function facts(set) {
    const values = () => $$("#facts .value");
    const old = set.variables.length;
    for (let i = 0; i < 12; i++) {
      const { why } = await addVariable(set, `변수 ${i}`);
      if (why) throw new Error(why);
    }
    const last = set.variables.at(-1);
    setMode("sheet");
    choose(set.specimens[0]);
    await painted();
    const link = () => $("#facts .rest .link");
    check(link() && !values().some((value) => value.field === last), `room for ${values().length} facts: ${link()?.textContent}`);

    // Enter puts in and goes on, and after the last one the writing ends.
    values()[0].click();
    letters("시험");
    press("Enter");
    const next = document.activeElement;
    check(next.matches("input, textarea") && next.value === textOf(current(), values()[1].field), "Enter goes to the next fact");
    press("Escape");
    await until(() => textOf(current(), set.variables[0]) === "시험", "the changed fact");

    // An input method that still composes puts the rest into the field where it began.
    const [first, second] = set.variables;
    values()[0].click();
    const composing = document.activeElement;
    composing.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
    letters("영월");
    values()[1].dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    const { value } = document.activeElement;
    composing.value = "월";
    composing.dispatchEvent(new CompositionEvent("compositionend", { bubbles: true }));
    composing.dispatchEvent(new Event("input", { bubbles: true }));
    check(document.activeElement !== composing && document.activeElement.value === value && value === textOf(current(), second), `the next fact is still ${value}`);
    press("Enter");
    await painted();
    check(textOf(current(), first).includes("영월") && textOf(current(), second) === value, "the syllable is in the first fact");
    press("Escape");

    // The second press of a double click is for the one that is open, whatever lies there by now.
    const others = [["another one", () => values()[2]], ["a suggestion", () => $("#offers .row")], ["the link to the table", link], ["the landmarks", () => $("#facts .primary")]];
    for (const [what, there] of others) {
      values()[0].click();
      const { value } = document.activeElement;
      const twice = (event) => there().dispatchEvent(new MouseEvent(event, { detail: 2, bubbles: true, cancelable: true }));
      if (twice("mousedown")) document.activeElement.blur();
      twice("click");
      const still = !$("#facts .writer").hidden && document.activeElement.getAttribute("aria-label") === first.name && textOf(current(), first) === value;
      check(still && !$("#sheet").hidden && !$("#library").hidden, `a double click opens only ${first.name}, not ${what}`);
      press("Escape");
      show("library");
      setMode("sheet");
    }

    // The words lead to the first one that has no room, in the table.
    const seen = values().map((value) => value.field);
    const left = set.variables.find((v) => !seen.includes(v));
    link().click();
    await painted();
    const label = document.activeElement.getAttribute("aria-label");
    check(!$("#table").hidden && $("#table").contains(document.activeElement) && label === left.name, `the others are in the table, from ${left.name}: ${label}`);
    press("Escape");
    setMode("sheet");
    await takeBack();
    check(set.variables.length === old && !$("#sheet").hidden, "taken back without leaving the sheet");
    setMode("table");
  }

  /** A set that another window changes. */
  async function onlyShown(set) {
    setMode("sheet");
    await painted();
    set.refused = ["까닭", "까닭"];
    const fact = $$("#facts .value").find((value) => textOf(current(), value.field));
    const text = textOf(current(), fact.field);
    fact.click();
    const input = document.activeElement;
    const selected = input.value?.slice(input.selectionStart, input.selectionEnd);
    check(input.readOnly && selected === text && $("#refusal").textContent === "까닭" && !$("#refusal").hidden, `${selected} can be copied, and why it cannot be changed stands below it`);
    press("Escape");
    check($("#refusal").hidden && $("#facts .writer").hidden, "until the next key");
    setMode("table");
    $("#edit-variables").click();
    check($("#variables > p").textContent === "까닭", "the list of the variables says it too");
    set.refused = null;
    $("#edit-variables").click();
    await painted();
    check($("#variables").hidden, "and closes");
  }

  /** What a camera calculates, for many of them: in perspective a place at the depth z is
   *  D / (D - z) times as far from the middle, if the eye is at D. */
  function cameras() {
    const turns = [turn(0, 0), turn(0.7, -0.4), turn(-2.5, 1.1), multiply(turn(1.3, 0.2), turn(0.4, 2.9))];
    const places = [[0.3, -0.5, 0.2], [-0.6, 0.1, -0.7], [0.1, 0.8, 0.5], [0, 0, 1], [-0.9, -0.4, 0]];
    const eyes = [Infinity, 2, 2.7, 4];
    const pictures = [[120, [0, 0]], [31, [40, -75]], [2600, [-900, 310]]];
    // Without a model it is as large as its landmarks.
    const box = { landmarks: [[0, 0, 0], null, [10, 10, 5]] };
    const found = ball(box).eye;
    check(Math.abs(found - 20 / 7.5) < 1e-12, `the eye for landmarks without a model: ${found}`);
    let [formula, back, ray, middle, plane] = [0, 0, 0, 0, 0];
    let kept = true;
    const apart = (a, b) => Math.hypot(...a.map((v, k) => v - b[k]));
    for (const [rotation, eye, [scale, pan]] of turns.flatMap((r) => eyes.flatMap((e) => pictures.map((p) => [r, e, p])))) {
      const camera = new Camera(rotation, scale, 500, 300, pan, eye);
      const inverse = new Camera(transpose(rotation), 1, 0, 0);
      /** From the directions of the view to a place on the specimen. */
      const seen = ([x, y, z]) => inverse.project([x, y, z]).map((v, k) => (k === 1 ? -v : v));
      const f = { x: 252, y: 0, camera };
      const [, , depth] = camera.project(normal(box, box.landmarks[2]));
      const moved = plate.inPlane(f, box, box.landmarks[2], [300, 40]);
      plane = Math.max(plane, apart([...plate.inFrame(f, box, moved), camera.project(normal(box, moved))[2]], [300, 40, depth]));
      for (const [x, y, z] of places) {
        const p = seen([x, y, z]);
        const k = eye === Infinity ? 1 : eye / (eye - z);
        const at = camera.project(p);
        formula = Math.max(formula, apart(at, [250 + pan[0] + k * x * scale, 150 + pan[1] - k * y * scale, z]));
        back = Math.max(back, apart(camera.place(...at), p));
        const { origin, direction } = camera.ray(...at);
        const [from, along] = [p.map((v, i) => v - origin[i]), direction].map((v) => v.map((c) => c / Math.hypot(...v)));
        ray = Math.max(ray, apart(from, along));
        const flat = new Camera(rotation, scale, 500, 300, pan);
        middle = Math.max(middle, apart(camera.project(seen([x, y, 0])), flat.project(seen([x, y, 0]))));
        // A landmark can lie anywhere, also where the eye is and behind it.
        for (const far of eye === Infinity ? [] : [0.97, 1, 1.5, 1e6]) {
          const [u, v, w] = camera.project(seen([x, y, far * eye]));
          const [right, up] = [u - 250 - pan[0], 150 + pan[1] - v];
          // On their own side, and not farther away than at a twentieth of the distance.
          kept &&= Number.isFinite(u + v + w) && Math.hypot(right - 20 * x * scale, up - 20 * y * scale) < 1e-3;
        }
      }
    }
    check(formula < 1e-9, `projection: ${formula} px from the formula`);
    check(plane < 1e-9, `moved in the plane of a view: ${plane} from the place and the depth`);
    check(back < 1e-12 && ray < 1e-12, `the way back: ${back}, rays ${ray}`);
    check(middle < 1e-9, `the plane through the middle: ${middle} px between the two projections`);
    check(kept, "places at the eye and behind it");
  }

  /** Asks at 100 places of a canvas, which `to` takes to the first view, for the surface that a
   *  click there means. It must be drawn there, and nothing where there is none. */
  async function clicks(s, f, on, [width, height], to) {
    let [wrong, far] = [0, 0];
    const hits = [];
    const places = Array.from({ length: 100 }, (_, i) => [(width * ((i % 10) + 0.5)) / 10, (height * (Math.floor(i / 10) + 0.5)) / 10]);
    const found = await Promise.all(places.map((at) => ask("pick", s.set, { specimen: s.index, ...f.camera.ray(...to(at)) })));
    places.forEach((at, i) => {
      const there = count(on, something, at, 1.5) / count(on, () => true, at, 1.5);
      // At the edge both are right.
      wrong += found[i] ? there === 0 : there === 1;
      if (!found[i]) return;
      const hit = f.camera.project(normal(s, found[i]));
      hits.push(hit);
      far = Math.max(far, ...to(at).map((v, k) => Math.abs(v - hit[k])));
    });
    check(hits.length > 10 && hits.length < 90 && !wrong && far < 1e-6, `${on.id}: ${hits.length} of 100 places on the surface, ${wrong} wrong, ${far} px off`);
    return hits;
  }

  /** The inner walls of an open scan, seen from below. A near eye also sees walls whose visible
   *  side is turned away from the z axis, and that side must be the one that is lit. */
  function walls(s, vertices, normals) {
    const k = devicePixelRatio;
    const picture = Object.assign(document.createElement("canvas"), { width: 400 * k, height: 400 * k });
    const g = picture.getContext("2d");
    g.scale(k, k);
    const camera = new Camera(turn(0, 2.6), 190, 400, 400, [0, 0], 2);
    paintMesh(g, 0, 0, s, camera);
    const straight = new Camera(camera.rotation, 1, 0, 0);
    const turned = (p) => straight.project(p).map((v, k) => (k === 1 ? -v : v));
    const places = [];
    vertices.forEach((p, i) => {
      if (i % 10) return;
      const [at, n] = [turned(p), turned(normals[i])];
      const towards = at.map((v, k) => (k === 2) - v / camera.eye);
      const slope = n.reduce((sum, v, k) => sum + v * towards[k], 0);
      const [x, y, z] = n.map((v) => v * Math.sign(slope));
      // Turned to the light, which comes from the upper left.
      if (Math.abs(slope) > 0.05 && z < -0.05 && y - x > 1) places.push(camera.project(p));
    });
    const hidden = behind(s, camera, places);
    const shown = places.filter((_, i) => !hidden[i]);
    const [light, all] = [bright, () => true].map((passes) => shown.reduce((sum, at) => sum + count(picture, passes, at, 1), 0));
    check(shown.length > 50 && light > 0.6 * all, `walls that only a near eye sees: ${Math.round((100 * light) / all)}% light at ${shown.length} places`);
  }

  /** The four views of a model in perspective: what the graphics card has drawn must lie where
   *  the page calculates it. */
  async function perspective(s, photos) {
    const [orthographic, perspective] = $("#projection").children;
    // In a narrow window it makes room for the words.
    const scale = () => getComputedStyle($("#scale")).visibility === "visible" && $("#scale small").textContent !== "";
    const eye = () => plate.frames()[0].camera.eye;
    check(eye() === Infinity && scale(), "orthographic at first, with a scale");
    const foot = () => ["#hint", "#zoom", "#fit"].map((part) => $(part).textContent + $(part).getBoundingClientRect().left).join();
    const before = foot();
    perspective.click();
    await painted();
    check(eye() >= 2 && eye() <= 4 && !scale(), `perspective without a scale, the eye at ${eye().toFixed(3)}`);
    check(foot() === before, "nothing else at the foot has changed");

    // Here the two projections differ much in all views.
    plate.solid.rotation = turn(0.5, -0.6);
    $("#points .row").click();
    // Fewer of them, so that nothing else is drawn beside the outline of the model.
    const { landmarks } = s;
    const only = (n) => {
      s.landmarks = landmarks.slice(0, n);
      tell("repaint");
      return painted();
    };
    await only(0);
    // See Scan::bytes in src/scan.rs.
    const bytes = await ask("mesh", s.set, { specimen: s.index });
    const [sent] = new Float64Array(bytes, 40, 1);
    const numbers = new Float32Array(bytes, 48, 7 * new Uint32Array(bytes, 0, 1)[0]);
    const vertices = Array.from({ length: numbers.length / 7 }, (_, i) => numbers.subarray(7 * i, 7 * i + 3));
    const views = plate.frames();
    check(views.every((f) => f.camera.eye === sent), `the eye is where the program says, at ${sent.toFixed(3)}`);
    walls(s, vertices, vertices.map((_, i) => numbers.subarray(7 * i + 3, 7 * i + 6)));
    views.forEach((f, i) => {
      const { rotation, scale, width, height, pan } = f.camera;
      const drawn = outline(f);
      const [should, without] = [f.camera, new Camera(rotation, scale, width, height, pan)].map((camera) => {
        const box = [Infinity, Infinity, -Infinity, -Infinity];
        for (const [x, y] of vertices.map((p) => camera.project(p))) {
          [box[0], box[1], box[2], box[3]] = [Math.min(box[0], x), Math.min(box[1], y), Math.max(box[2], x), Math.max(box[3], y)];
        }
        return box;
      });
      const off = (box) => Math.max(...box.map((v, k) => Math.abs(v - drawn[k])));
      check(off(should) < 1.5 && off(without) > 4, `outline in view ${i + 1}: ${off(should).toFixed(2)} px from the calculated one, ${off(without).toFixed(2)} from the orthographic one`);
    });

    // A click means the surface that is drawn there.
    const [f] = views;
    const hits = await clicks(s, f, canvas, [f.camera.width, f.camera.height], (p) => p);
    // The depth is that of the graphics card.
    const deeper = (by) => behind(s, f.camera, hits.map(([x, y, z]) => [x, y, z - by])).filter(Boolean).length;
    // Beside the outline nothing is hidden.
    check(!deeper(0) && deeper(0.1) > 0.5 * hits.length, `none of them is hidden, and ${deeper(0.1)} would be a little deeper`);

    // The first landmark lies at the edge, so that the loupe around it shows the outline.
    await only(1);
    const [x, y] = plate.inFrame(f, s, landmarks[0]);
    const loupe = $("#loupe");
    const size = [loupe.clientWidth, loupe.clientHeight];
    await clicks(s, f, loupe, size, (p) => p.map((v, k) => [x, y][k] + (v - size[k] / 2) / 4));

    await only(landmarks.length);
    inViews(s, " in perspective");
    await save("perspective", canvas);

    // What lies below the pointer stays there.
    const { left, top } = canvas.getBoundingClientRect();
    canvas.dispatchEvent(new WheelEvent("wheel", { clientX: left + x, clientY: top + y, deltaY: -400, cancelable: true }));
    const [zoomed] = plate.frames();
    const [x1, y1] = plate.inFrame(zoomed, s, landmarks[0]);
    check(zoomed.camera.scale > 1.5 * f.camera.scale && Math.hypot(x1 - x, y1 - y) < 1.5, `zoomed at a landmark, which moves by ${Math.hypot(x1 - x, y1 - y).toFixed(2)} px`);
    $("#fit").click();
    check(zoomed.camera.eye === f.camera.eye && eye() === f.camera.eye, "zoom and going back do not move the eye");

    choose(s.set.specimens[1]);
    await until(() => ready(current()), "the next mesh");
    check(eye() < Infinity && !scale(), "perspective for the next specimen");
    await enter(photos);
    await painted();
    check(scale() && !$("#projection").offsetWidth, "photographs have their scale");
    await enter(s.set.id);
    choose(s);
    await until(() => ready(s), "the mesh again");
    check(eye() < Infinity && !scale() && perspective.getAttribute("aria-pressed") === "true", "perspective after another set");
    orthographic.click();
    await painted();
    check(eye() === Infinity && scale(), "orthographic again");
  }

  /** The library of somebody: whatever it holds, the screens must show it. */
  async function brought() {
    const own = library.sets.filter((row) => row.imported);
    check(library.report && !library.failure && own.length, `import: ${library.failure ?? `${own.length} sets`}`);
    show("library");
    const sets = [];
    for (const row of own.filter((row) => row.specimens)) {
      await enter(row.id);
      sets.push(state.set);
    }
    // The one with the most to see of each kind.
    const best = (all) => all.sort((a, b) => Boolean(b.analysis) - Boolean(a.analysis) || b.specimens.length - a.specimens.length)[0];
    const flat = best(sets.filter((set) => !set.solid));
    const solid = best(sets.filter((set) => set.solid));

    if (flat) {
      await enter(flat.id);
      check($$("#sheet .tile").length === flat.specimens.length, `${$$("#sheet .tile").length} imported tiles`);
      // A single landmark is little to see.
      const full = (t) => t.width > 60 && count(t, something) > 20;
      const empty = ({ specimen: s }) => !s.picture && !s.landmarks.some(Boolean);
      await until(() => inSight().every((t) => full(t) || empty(t)), "the imported tiles");
      await save("imported-library", together(inSight(), 6));
      setMode("table");
      check($$("#table tr.item").length === flat.specimens.length, "imported table");
      setMode("sheet");

      const placed = (s) => s.landmarks.filter(Boolean).length;
      const richest = [...flat.specimens].sort((a, b) => Boolean(b.picture) - Boolean(a.picture) || placed(b) - placed(a))[0];
      choose(richest);
      show("landmarks");
      const seen = () => richest.landmarks.filter((p) => p && count(canvas, red, plate.onScreen(p), 4) > 5).length;
      await until(() => (!richest.picture || photograph(richest)) && seen() === placed(richest), "the imported landmarks");
      check(count(canvas, something) > 1000, `${seen()} imported landmarks`);
      await save("imported-landmarks", canvas);

      show("space");
      if (flat.analysis) {
        await until(() => plot.points() === flat.specimens.filter((s) => s.analysed).length && plot.ready(), "the plot of the import");
        check(count($("#plot"), something) > 1000 && count($("#shape-box canvas"), red) > 30, "imported shapes");
      } else {
        check($("#space .nothing").offsetHeight > 0 && flat.why, `no shapes: ${flat.why}`);
      }
      await save("imported-space", $("#plot"));
    }

    if (solid) {
      await enter(solid.id);
      choose(solid.specimens.find((s) => s.model) ?? current());
      show("landmarks");
      const s = current();
      await until(() => s.derived && (!s.model || ready(s)), "the imported model");
      check(count(canvas, s.model ? something : red) > (s.model ? 5000 : 20), s.model ? "imported model" : "imported landmarks in space");
      await save("imported-3d", canvas);
    }
  }

  /** All that is saved of a set, as the page has it. */
  const all = (set) =>
    JSON.stringify([
      set.variables.map((v) => v.name),
      set.counts,
      set.specimens.map((s) => [s.name, s.note, set.variables.map((v) => textOf(s, v)), s.landmarks.map((p, i) => p ?? s.absent[i]), s.traces]),
    ]);
  /** Through the disk: the library is changed as a user does it, let go of and read again. */
  async function saved() {
    const own = library.sets.filter((row) => row.imported && row.specimens).map((row) => row.name);
    let set;
    for (const row of library.sets.filter((row) => row.imported && row.specimens)) {
      await enter(row.id);
      // The one with the most to change.
      const { specimens, curves } = state.set;
      const rank = [!state.set.solid, curves.some((c) => !c.closed), specimens.some((s) => s.landmarks.filter(Boolean).length > 2)].filter(Boolean).length;
      if (!set || rank > set.rank) set = Object.assign(state.set, { rank });
    }
    const place = own.indexOf(set.name);
    await enter(set.id);
    show("library");
    setMode("table");
    const before = all(set);
    check($("#saving").textContent === "", "nothing is said about saving before a change");

    const { specimen: s } = $("#table tr.item");
    hold({ s, field: "note" });
    letters("저장 시험");
    press("Enter");
    const value = `값 ${Date.now()}`;
    await addVariable(set, "저장 시험");
    const v = set.variables[set.variables.length - 1];
    hold({ s, field: v });
    letters(value);
    // It goes in although nothing ends the writing.
    press("s", undefined, { code: "KeyS", ctrlKey: true });
    await settled();
    await write(set, set.specimens, [v], "이것은 되돌린다");
    await takeOneBack();
    check(textOf(s, v) === value && s.note === "저장 시험", "a note, a variable and its value");

    const marked = [...set.specimens].sort((a, b) => b.landmarks.filter(Boolean).length - a.landmarks.filter(Boolean).length)[0];
    choose(marked);
    show("landmarks");
    await painted();
    const key = (key, more) => document.body.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, ...more }));
    const row = (i) => $$("#points .row")[i];
    const [first, second] = marked.landmarks.flatMap((p, i) => (p && row(i) ? [i] : []));
    if (first !== undefined) {
      const [x] = marked.landmarks[first];
      row(first).click();
      key("ArrowRight");
      key("ArrowDown", { shiftKey: true });
      check(marked.landmarks[first][0] > x, `a landmark goes from ${x} to ${marked.landmarks[first][0]}`);
    }
    if (second !== undefined) {
      row(second).click();
      $("#erase").click();
      await painted();
      $$("#hint button").find((button) => button.textContent === "없는 점으로 두기")?.click();
      check(!marked.landmarks[second] && (set.free || marked.absent[second]), "a landmark that is not there");
    }
    const curve = set.curves.findIndex((c) => !c.closed);
    if (curve >= 0 && !set.solid) {
      const [, more] = $$(`#curves .row:nth-child(${curve + 1}) .stepper button`);
      const { count } = set.curves[curve];
      for (let i = 0; i < 3; i++) more.click();
      check(set.counts[curve] === count + 3, `${count + 3} semi-landmarks`);
      // The three are one step.
      $("#undo").click();
      check(set.counts[curve] === count, "taken back");
      more.click();
    }
    const now = all(set);
    await settled();
    attend();
    await until(() => status.of === set && status.words === "저장됨" && !status.unsaved, "the disk");
    check(!status.trouble && !status.left_out && now !== before, "all of it is saved");

    await invoke("self_test_reopen");
    await look();
    await until(() => !library.opening && library.sets.some((row) => row.imported), "the copy");
    const rows = library.sets.filter((row) => row.imported && row.specimens);
    await enter(rows[place].id);
    check(state.set !== set && !state.set.refused && all(state.set) === now, "everything is there again");
    check(!state.set.specimens.some((s) => s.changed), "and is what is analysed now");
    show("library");
    setMode("table");
    await painted();
    await save("saved-table", painting($("#table")));
    setMode("sheet");
  }

  try {
    check(korean(), "Korean glyphs");
    if (imported) {
      await until(() => !library.opening && library.sets.some((row) => row.imported && row.id === state.set.id), "the import");
      await heard();
    }
    await example();
    if (imported) {
      await brought();
      await saved();
    }
  } catch (e) {
    check(false, String(e));
  }
  await invoke("self_test_done", { passed, report: report.join("\n") });
}

/** Two syllables look different only if the font has them; a missing glyph is always a box. */
function korean() {
  const drawn = ["표", "본"].map((text) => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 40, height: 40 });
    const g = canvas.getContext("2d");
    g.font = "32px Plex";
    g.fillText(text, 2, 32);
    return g.getImageData(0, 0, 40, 40).data.join();
  });
  return document.fonts.check("13px Plex", "표본") && drawn[0] !== drawn[1];
}

/** An element with its texts and pictures: a page cannot take a picture of itself. */
function painting(element) {
  const box = element.getBoundingClientRect();
  const k = devicePixelRatio;
  const canvas = Object.assign(document.createElement("canvas"), { width: Math.round(box.width * k), height: Math.round(box.height * k) });
  const g = canvas.getContext("2d");
  g.scale(k, k);
  g.translate(-box.left, -box.top);
  g.textBaseline = "middle";
  g.fillStyle = getComputedStyle(document.body).backgroundColor;
  g.fillRect(box.left, box.top, box.width, box.height);
  for (const part of element.querySelectorAll("*")) {
    const { left, top, width, height } = part.getBoundingClientRect();
    const style = getComputedStyle(part);
    if (!width || !height || top > box.bottom || style.visibility !== "visible" || style.opacity === "0") continue;
    g.fillStyle = style.backgroundColor;
    g.fillRect(left, top, width, height);
    if (part.tagName === "CANVAS" && part.width) g.drawImage(part, left, top, width, height);
    if (part.tagName === "path") {
      const { a, d, e, f } = part.getScreenCTM();
      g.save();
      g.translate(e, f);
      g.scale(a, d);
      g.fillStyle = style.fill;
      if (style.fill !== "none") g.fill(new Path2D(part.getAttribute("d")));
      g.restore();
    }
    g.fillStyle = style.color;
    g.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
    if (part.value) g.fillText(part.value, left, top + height / 2);
    for (const text of part.childNodes) {
      if (text.nodeType !== Node.TEXT_NODE) continue;
      const range = document.createRange();
      range.selectNodeContents(text);
      const at = range.getBoundingClientRect();
      g.fillText(text.data, at.left, at.top + at.height / 2);
    }
  }
  return canvas;
}

/** Several canvases in one picture. */
function together(canvases, across) {
  const [w, h] = [canvases[0].width + 8, canvases[0].height + 8];
  const all = Object.assign(document.createElement("canvas"), { width: w * across, height: h * Math.ceil(canvases.length / across) });
  const g = all.getContext("2d");
  canvases.forEach((c, i) => g.drawImage(c, w * (i % across), h * Math.floor(i / across)));
  return all;
}
