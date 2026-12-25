// --self-test (see src/main.rs): goes through the screens and looks whether the content is
// really there. The release workflow runs it on the packaged programs.

import { $, $$, ask, choose, current, enter, invoke, library, state, tell } from "./state.js";
import { wires } from "./draw.js";
import { inside as plate } from "./landmarks.js";
import { photograph } from "./pictures.js";
import { inside as plot } from "./space.js";
import { setMode } from "./library.js";
import { Camera, ball, behind, multiply, normal, paintMesh, ready, renderer, transpose, turn } from "./surface.js";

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
    setMode("sheet");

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
    check(!deeper(0) && deeper(0.1) > 0.8 * hits.length, `none of them is hidden, and ${deeper(0.1)} would be a little deeper`);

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

  try {
    check(korean(), "Korean glyphs");
    if (imported) {
      await until(() => !library.opening && library.sets.some((row) => row.imported && row.id === state.set.id), "the import");
    }
    await example();
    if (imported) await brought();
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
