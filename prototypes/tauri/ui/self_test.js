// --self-test (see src/main.rs): goes through the screens and looks whether the content is
// really there. The release workflow runs it on the packaged programs.

import { $, $$, choose, data, invoke, sets } from "./state.js";
import { inside as plate } from "./landmarks.js";
import { photograph } from "./pictures.js";
import { inside as plot } from "./space.js";
import { setMode } from "./library.js";
import { ready, renderer } from "./surface.js";

export async function run(show) {
  const report = [navigator.userAgent];
  let passed = true;
  const check = (ok, what) => {
    report.push(`${ok ? "ok" : "FAILED"}: ${what}`);
    passed &&= Boolean(ok);
  };
  const until = async (ready, what) => {
    const end = performance.now() + 30000;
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
  const painted = () => new Promise((done) => setTimeout(done, 200));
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
  const canvas = $("#plate");

  try {
    check(korean(), "Korean glyphs");

    choose(data.photos[0]);
    show("library");
    const tiles = $$("#sheet .tile canvas");
    check(tiles.length === 60, `${tiles.length} tiles`);
    await until(() => tiles.every((t) => t.width > 60 && count(t, (r, g, b, a) => a > 0) > 100), "the tiles");
    check(count(tiles[0], bright) > 500, "a specimen on its photograph");
    await save("sheet", together(tiles, 10));
    await until(() => count($("#portrait"), red) > 50, "the portrait");
    await save("portrait", $("#portrait"));

    setMode("table");
    const rows = $$("#table tr.item");
    check(rows.length === 60 && rows[0].offsetHeight > 0, `table, ${rows.length} rows`);
    setMode("sheet");

    choose(data.photos[0]);
    show("landmarks");
    const landmarks = data.photos[0].landmarks;
    const seen = () => landmarks.filter((p) => count(canvas, red, plate.onScreen(p), 4) > 20).length;
    await until(() => photograph(0) && count(canvas, bright) > 50000 && seen() === 18, "the photograph with its landmarks");
    // The screen of GitHub's Windows machines is 1024 x 768. An unsized canvas has 300 x 150.
    check(canvas.width > 400 && canvas.height > 400, `canvas ${canvas.width}x${canvas.height}`);
    check(count($("#loupe"), (r, g, b, a) => a > 0) > 10000, "loupe");
    const at = landmarks.map(plate.onScreen);
    const layer = (key, places) => {
      const box = $(`#shown [data-show=${key}]`);
      return drawn(canvas, box, box, places);
    };
    // Not the chosen one, whose number stays.
    least(await layer("numbers", at.slice(1).map((p) => [p, 34])), 20, "numbers");
    const middles = data.strokes.filter((l) => l.length === 2).map(([a, b]) => [0, 1].map((k) => (at[a][k] + at[b][k]) / 2));
    least(await layer("wire", middles.map((p) => [p, 4])), 10, "wireframe");
    const semi = data.photos[0].derived.semi.flat().map((p) => plate.onScreen(p));
    check(semi.length === data.counts[0] + data.counts[1], `${semi.length} semi-landmarks`);
    const between = data.photos[0].traces.slice(0, 2).flat().map((p) => plate.onScreen(p));
    const far = between.filter((p) => [...semi, ...at].every((q) => Math.hypot(p[0] - q[0], p[1] - q[1]) > 10));
    const curves = await layer("curves", [...semi.map((p) => [p, 5]), ...far.map((p) => [p, 4])]);
    least(curves.slice(0, semi.length), 15, "semi-landmarks");
    least(curves.slice(semi.length), 10, "curves between them");
    await save("landmarks", canvas);

    report.push(`WebGL: ${renderer()}`);
    choose(sets.scans.specimens[0]);
    await until(() => ready(0), "the mesh");
    $("#views").children[1].click();
    await until(() => plate.frames().length === 4, "four views");
    const views = plate.frames();
    views.forEach((f, i) => {
      const middle = [f.x + f.camera.width / 2, f.y + f.camera.height / 2];
      const n = count(canvas, bright, middle, 40);
      check(n > 300, `surface in view ${i + 1}: ${n} pixels`);
      const s = sets.scans.specimens[0];
      const inSight = s.landmarks.filter((_, k) => !plate.isHidden(i, k));
      const there = inSight.filter((p) => count(canvas, red, plate.inFrame(f, s, p), 5) > 15);
      check(inSight.length > 7 && there.length === inSight.length, `landmarks in view ${i + 1}: ${there.length} of ${inSight.length}`);
    });
    await save("mesh", canvas);

    choose(data.photos[0]);
    show("space");
    await until(() => plot.points() === 57 && plot.ready(), "the plot and the shape");
    const mark = getComputedStyle(document.documentElement).getPropertyValue("--g0").trim();
    const [r0, g0, b0] = [1, 3, 5].map((i) => parseInt(mark.slice(i, i + 2), 16));
    const same = (r, g, b) => Math.abs(r - r0) + Math.abs(g - g0) + Math.abs(b - b0) < 30;
    const marks = count($("#plot"), same);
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

/** Several canvases in one picture. */
function together(canvases, across) {
  const [w, h] = [canvases[0].width + 8, canvases[0].height + 8];
  const all = Object.assign(document.createElement("canvas"), { width: w * across, height: h * Math.ceil(canvases.length / across) });
  const g = all.getContext("2d");
  canvases.forEach((c, i) => g.drawImage(c, w * (i % across), h * Math.floor(i / across)));
  return all;
}
