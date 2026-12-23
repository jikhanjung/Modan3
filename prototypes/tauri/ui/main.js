import { GAP, MeshView } from "./mesh.js";

const { invoke } = window.__TAURI__.core;
const $ = (selector) => document.querySelector(selector);

/** Matches a canvas to its size on screen and returns a context in CSS pixels. */
function context2d(canvas) {
  const scale = devicePixelRatio;
  canvas.width = Math.round(canvas.clientWidth * scale);
  canvas.height = Math.round(canvas.clientHeight * scale);
  const g = canvas.getContext("2d");
  g.scale(scale, scale);
  return g;
}

// 2D outline ---------------------------------------------------------------
const outline = {
  canvas: $("#outline canvas"),
  points: Array.from({ length: 14 }, (_, i) => {
    const t = (i * 2 * Math.PI) / 14;
    const r = 170 + 50 * Math.sin(3 * t) + 25 * Math.cos(2 * t);
    return [400 + 1.4 * r * Math.cos(t), 300 + r * Math.sin(t)];
  }),
  derived: null,
  busy: false,
  stale: false,
  dragged: -1,

  /** Asks Rust for the derived points; only the latest state is ever queued. */
  async update() {
    this.draw();
    if (this.busy) {
      this.stale = true;
      return;
    }
    this.busy = true;
    do {
      this.stale = false;
      const semi = Number($("#semi").value);
      const harmonics = Number($("#harmonics").value);
      const started = performance.now();
      try {
        this.derived = await invoke("outline", { points: this.points.flat(), semi, harmonics });
        $("#outline-status").textContent = `${(performance.now() - started).toFixed(1)} ms`;
      } catch (e) {
        this.derived = null;
        $("#outline-status").textContent = String(e);
      }
      this.draw();
    } while (this.stale);
    this.busy = false;
  },

  draw() {
    const g = context2d(this.canvas);
    const path = (flat, color, width) => {
      g.beginPath();
      for (let i = 0; i < flat.length; i += 2) g.lineTo(flat[i], flat[i + 1]);
      g.closePath();
      g.strokeStyle = color;
      g.lineWidth = width;
      g.stroke();
    };
    const dot = (x, y, r, color) => {
      g.beginPath();
      g.arc(x, y, r, 0, 7);
      g.fillStyle = color;
      g.fill();
    };
    path(this.points.flat(), "gray", 1);
    if (this.derived) {
      const { semi, drawn } = this.derived;
      path(drawn, "#5aaaff", 2.5);
      for (let i = 0; i < semi.length; i += 2) dot(semi[i], semi[i + 1], 3, "yellow");
    }
    for (const [x, y] of this.points) dot(x, y, 5, "#e6503c");
  },

  near(x, y) {
    const distances = this.points.map((p) => Math.hypot(p[0] - x, p[1] - y));
    const i = distances.indexOf(Math.min(...distances));
    return distances[i] < 10 ? i : -1;
  },
};
outline.canvas.addEventListener("pointerdown", (e) => {
  const i = outline.near(e.offsetX, e.offsetY);
  if (e.button === 2 && i >= 0) outline.points.splice(i, 1);
  if (e.button === 0) {
    outline.dragged = i >= 0 ? i : outline.points.push([e.offsetX, e.offsetY]) - 1;
    outline.canvas.setPointerCapture(e.pointerId);
  }
  outline.update();
});
outline.canvas.addEventListener("pointermove", (e) => {
  if (outline.dragged < 0) return;
  outline.points[outline.dragged] = [e.offsetX, e.offsetY];
  outline.update();
});
outline.canvas.addEventListener("pointerup", () => (outline.dragged = -1));
outline.canvas.addEventListener("contextmenu", (e) => e.preventDefault());
$("#clear-outline").addEventListener("click", () => {
  outline.points = [];
  outline.update();
});
for (const input of document.querySelectorAll("input[type=range]")) {
  const show = () => (input.nextElementSibling.textContent = input.value);
  input.addEventListener("input", () => {
    show();
    outline.update();
  });
  show();
}

// 3D mesh ------------------------------------------------------------------
let mesh;
let loading;
const meshStatus = (text) => ($("#mesh-status").textContent = text);
async function loadMesh() {
  meshStatus("여는 중…");
  const data = await invoke("mesh");
  mesh = new MeshView($("#mesh canvas"), data, (ray) => invoke("pick", ray), meshStatus);
  $("#clear-mesh").addEventListener("click", () => mesh.clear());
}
async function showMesh() {
  try {
    // One view only, however often the tab is clicked while a large mesh loads.
    await (loading ??= loadMesh());
  } catch (e) {
    meshStatus(String(e));
    return;
  }
  if (current === "mesh") mesh.draw();
}

// Table --------------------------------------------------------------------
const body = $("#table tbody");
for (let i = 1; i <= 300; i++) {
  const row = body.insertRow();
  row.insertCell().textContent = i;
  for (const value of [`표본 ${String(i).padStart(3, "0")}`, `삼엽충 ${i % 5}`, ""]) {
    const input = document.createElement("input");
    input.value = value;
    row.insertCell().append(input);
  }
  row.cells[0].addEventListener("click", () => {
    row.classList.toggle("on");
    $("#table-status").textContent = `${body.querySelectorAll(".on").length}행 선택`;
  });
}

// Shape space --------------------------------------------------------------
async function showSpace() {
  const { pc1, pc2, explained } = await invoke("scores");
  const canvas = $("#space canvas");
  const g = context2d(canvas);
  const [w, h] = [canvas.clientWidth, canvas.clientHeight];
  const middle = (v) => (Math.min(...v) + Math.max(...v)) / 2;
  const span = (v) => Math.max(...v) - Math.min(...v);
  const scale = 0.9 * Math.min(w / span(pc1), h / span(pc2));
  const at = (x, y) => [w / 2 + (x - middle(pc1)) * scale, h / 2 - (y - middle(pc2)) * scale];
  const [x0, y0] = at(0, 0);
  g.strokeStyle = "#555";
  g.strokeRect(-1, y0, w + 2, 0);
  g.strokeRect(x0, -1, 0, h + 2);
  g.fillStyle = "#c85050";
  pc1.forEach((x, i) => {
    g.beginPath();
    g.arc(...at(x, pc2[i]), 4, 0, 7);
    g.fill();
  });
  g.fillStyle = "#ccc";
  g.font = "14px system-ui, sans-serif";
  g.fillText(`PC1 (${(explained[0] * 100).toFixed(1)}%)`, w / 2, h - 8);
  g.fillText(`PC2 (${(explained[1] * 100).toFixed(1)}%)`, 8, 18);
}

// Tabs ---------------------------------------------------------------------
const show = { outline: () => outline.update(), mesh: showMesh, table: () => {}, space: showSpace };
let current = "outline";
for (const button of document.querySelectorAll("nav button")) {
  button.addEventListener("click", () => {
    current = button.dataset.tab;
    for (const b of document.querySelectorAll("nav button")) b.classList.toggle("on", b === button);
    for (const s of document.querySelectorAll("section")) s.hidden = s.id !== current;
    show[current]();
  });
}
addEventListener("resize", () => show[current]());
// Moving to a screen with another scale does not always resize the window.
function watchScale() {
  const scale = matchMedia(`(resolution: ${devicePixelRatio}dppx)`);
  scale.addEventListener("change", () => (show[current](), watchScale()), { once: true });
}
watchScale();
show.outline();

const notice = await invoke("notice");
if (notice) {
  $("#notice").textContent = notice;
  $("#notice").hidden = false;
  $("nav button[data-tab=mesh]").click();
}

// Self-test (--self-test, see src/main.rs) ---------------------------------
async function selfTest() {
  const report = [navigator.userAgent];
  let passed = true;
  const save = async (name, canvas) => {
    const blob = await new Promise((done) => canvas.toBlob(done));
    const bytes = Array.from(new Uint8Array(await blob.arrayBuffer()));
    await invoke("self_test_save", { name, bytes });
  };
  const open = async (tab) => {
    $(`nav button[data-tab=${tab}]`).click();
    await new Promise((done) => setTimeout(done, 1000));
  };
  const check = (ok, what) => {
    report.push(`${ok ? "ok" : "FAILED"}: ${what}`);
    passed &&= Boolean(ok);
  };
  try {
    await open("outline");
    check(outline.derived?.drawn.length === 720, `outline, ${$("#outline-status").textContent}`);
    await save("outline", outline.canvas);

    await open("mesh");
    await showMesh();
    if (!mesh) throw new Error($("#mesh-status").textContent);
    const { gl, size } = mesh;
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    report.push(`WebGL: ${gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER)}`);
    check(mesh.canvas.width > 600 && mesh.canvas.height > 400, `canvas ${mesh.canvas.width}x${mesh.canvas.height}`);
    const views = [[0, 0], [1, 0], [0, 1], [1, 1]];
    /** The colour at an offset in CSS pixels from the middle of a view. */
    const pixel = ([i, j], offset) => {
      const at = [i * (size[0] + GAP) + size[0] / 2, j * (size[1] + GAP) + size[1] / 2];
      const rgba = new Uint8Array(4);
      gl.readPixels(...at.map((v) => Math.floor((v + offset) * devicePixelRatio)), 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
      return rgba;
    };
    mesh.paint();
    for (const view of views) {
      const [r, g, b] = pixel(view, Math.min(...size) / 10);
      check(r + g + b > 200, `surface in view ${view}: ${[r, g, b]}`);
    }
    // A landmark picked in the middle of one view must show in the middle of all four.
    const point = await mesh.pick(mesh.ray(size[0] / 2, size[1] / 2));
    check(point, `picked ${point}`);
    if (point) mesh.landmarks.push(point);
    mesh.paint();
    for (const view of views) {
      const [r, g, b] = pixel(view, 0);
      check(r > 120 && r > 2 * g, `landmark in view ${view}: ${[r, g, b]}`);
    }
    mesh.paint();
    await save("mesh", mesh.canvas);

    await open("table");
    check(body.rows.length === 300 && body.rows[0].offsetHeight > 0, "table");

    await open("space");
    const canvas = $("#space canvas");
    const { data } = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height);
    let red = 0;
    for (let i = 0; i < data.length; i += 4) red += data[i] > 150 && data[i + 1] < 120;
    check(red > 100, `shape space, ${red} marked pixels`);
    await save("space", canvas);
  } catch (e) {
    check(false, String(e));
  }
  await invoke("self_test_done", { passed, report: report.join("\n") });
}
if (await invoke("self_test")) selfTest();
