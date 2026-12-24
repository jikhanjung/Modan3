// WebGL: meshes for the 3D views and photographs bent to a shape. Everything is painted on
// one hidden canvas and copied from there, so that marks, lines and numbers are drawn by the
// same code on photographs and on scans.

import { invoke, report, tell } from "./state.js";

const MESH = [
  `#version 300 es
uniform mat3 rotation;
uniform vec3 scale;
uniform vec2 shift;
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in float hollow;
out vec3 n;
out float deep;
void main() {
  gl_Position = vec4(rotation * position * scale + vec3(shift, 0.0), 1.0);
  n = rotation * normal;
  deep = hollow;
}`,
  // Lit like the photographs: whitened, from the upper left, hollows darker.
  `#version 300 es
precision highp float;
uniform bool measure;
in vec3 n;
in float deep;
out vec4 result;
void main() {
  if (measure) {
    float z = gl_FragCoord.z * 255.0;
    result = vec4(floor(z) / 255.0, fract(z), 0.0, 1.0);
    return;
  }
  vec3 m = normalize(n);
  if (m.z < 0.0) m = -m;
  float key = max(0.0, dot(m, vec3(-0.52, 0.58, 0.63)));
  float fill = max(0.0, dot(m, vec3(0.60, -0.35, 0.72)));
  float light = (0.05 + 0.92 * key + 0.24 * fill) * clamp(1.0 - 2.4 * deep, 0.35, 1.25);
  light /= 1.0 + 0.25 * light;
  result = vec4(pow(light * vec3(1.0, 0.985, 0.955), vec3(1.0 / 2.2)), 1.0);
}`,
];
const SHEET = [
  `#version 300 es
layout(location = 0) in vec4 corner;
out vec2 at;
void main() {
  gl_Position = vec4(corner.xy, 0.0, 1.0);
  at = corner.zw;
}`,
  `#version 300 es
precision highp float;
uniform sampler2D picture;
in vec2 at;
out vec4 result;
void main() { result = texture(picture, at); }`,
];

let gl;
/** Between a reset of the graphics driver and the new start. */
let lost = false;
let meshProgram;
let sheetProgram;
let probe;
let textures;
/** Meshes on the graphics card, or "waiting" or "failed". */
const meshes = new Map();
const uniforms = {};

function start() {
  if (gl === undefined) {
    const canvas = document.createElement("canvas");
    gl = canvas.getContext("webgl2", { antialias: true, alpha: true });
    canvas.addEventListener("webglcontextlost", (e) => {
      // Without this it would never be restored.
      e.preventDefault();
      lost = true;
      tell("repaint");
    });
    canvas.addEventListener("webglcontextrestored", () => {
      lost = false;
      meshes.clear();
      prepare();
      tell("repaint");
    });
    if (gl) prepare();
  }
  if (!gl) throw new Error("이 컴퓨터에서는 WebGL2를 쓸 수 없어 3D 모델과 휜 사진을 보여 줄 수 없습니다.");
}

function prepare() {
  probe = null;
  textures = new WeakMap();
  meshProgram = program(MESH);
  sheetProgram = program(SHEET);
  for (const name of ["rotation", "scale", "shift", "measure"]) uniforms[name] = gl.getUniformLocation(meshProgram, name);
}

function program(sources) {
  const made = gl.createProgram();
  [gl.VERTEX_SHADER, gl.FRAGMENT_SHADER].forEach((type, i) => {
    const shader = gl.createShader(type);
    gl.shaderSource(shader, sources[i]);
    gl.compileShader(shader);
    gl.attachShader(made, shader);
  });
  gl.linkProgram(made);
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(made));
  return made;
}

let told = "";
/** Reports what fails at every painting only once. */
export function trouble(error) {
  if (told === String(error)) return;
  told = String(error);
  report(error);
}

export function renderer() {
  start();
  const info = gl.getExtension("WEBGL_debug_renderer_info");
  return gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER);
}

/** Makes the hidden canvas large enough and paints on its upper left corner. */
function area(width, height) {
  const { canvas } = gl;
  if (canvas.width < width) canvas.width = width;
  if (canvas.height < height) canvas.height = height;
  gl.viewport(0, canvas.height - height, width, height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
}

// Meshes --------------------------------------------------------------------

/** Whether a scan can be painted now. If not it is loaded, and everything painted again. */
export function ready(scan) {
  if (lost) return false;
  if (!meshes.has(scan)) {
    meshes.set(scan, "waiting");
    loadMesh(scan).then(
      (mesh) => meshes.set(scan, mesh),
      (e) => {
        meshes.set(scan, "failed");
        trouble(e);
      },
    ).then(() => tell("repaint"));
  }
  return Boolean(meshes.get(scan).array);
}
export const failed = (scan) => meshes.get(scan) === "failed";

/** See Api::mesh in src/lib.rs. */
async function loadMesh(scan) {
  start();
  const bytes = await invoke("mesh", { scan });
  const [vertices, indices] = new Uint32Array(bytes, 0, 2);
  const mesh = { array: gl.createVertexArray(), count: indices };
  gl.bindVertexArray(mesh.array);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(bytes, 8, 28 * vertices), gl.STATIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(bytes, 8 + 28 * vertices, 4 * indices), gl.STATIC_DRAW);
  for (const [i, size] of [[0, 3], [1, 3], [2, 1]]) {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, size, gl.FLOAT, false, 28, 12 * i);
  }
  gl.bindVertexArray(null);
  return mesh;
}

/** Looks along z at a mesh of radius 1; `scale` is that radius in CSS pixels. */
export class Camera {
  constructor(rotation, scale, width, height, pan = [0, 0]) {
    Object.assign(this, { rotation, scale, width, height, pan });
  }
  /** Place on the view in CSS pixels, then the distance towards the viewer. */
  project(p) {
    const m = this.rotation;
    const [x, y, z] = [0, 1, 2].map((r) => m[r] * p[0] + m[r + 3] * p[1] + m[r + 6] * p[2]);
    return [this.width / 2 + this.pan[0] + x * this.scale, this.height / 2 + this.pan[1] - y * this.scale, z];
  }
  ray(x, y) {
    const u = (x - this.width / 2 - this.pan[0]) / this.scale;
    const v = (this.height / 2 + this.pan[1] - y) / this.scale;
    return { origin: unrotate(this.rotation, [u, v, 5]), direction: unrotate(this.rotation, [0, 0, -1]) };
  }
}

function drawMesh(scan, camera, measure) {
  const { array, count } = meshes.get(scan);
  const { rotation, scale, width, height, pan } = camera;
  gl.useProgram(meshProgram);
  gl.uniformMatrix3fv(uniforms.rotation, false, rotation);
  gl.uniform3f(uniforms.scale, (2 * scale) / width, (2 * scale) / height, -0.5);
  gl.uniform2f(uniforms.shift, (2 * pan[0]) / width, (-2 * pan[1]) / height);
  gl.uniform1i(uniforms.measure, Number(measure));
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.BLEND);
  gl.bindVertexArray(array);
  gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, 0);
}

/** Paints a scan at a place of a 2D canvas. */
export function paintMesh(g, x, y, scan, camera) {
  const [w, h] = [camera.width, camera.height].map((v) => Math.round(v * devicePixelRatio));
  area(w, h);
  drawMesh(scan, camera, false);
  g.drawImage(gl.canvas, 0, 0, w, h, x, y, camera.width, camera.height);
}

const PROBE = 256;
/** Which places, given as `Camera.project` returns them, lie behind the surface. */
export function behind(scan, camera, places) {
  if (!probe) {
    probe = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, probe);
    for (const [format, attachment] of [[gl.RGBA8, gl.COLOR_ATTACHMENT0], [gl.DEPTH_COMPONENT16, gl.DEPTH_ATTACHMENT]]) {
      gl.bindRenderbuffer(gl.RENDERBUFFER, gl.createRenderbuffer());
      gl.renderbufferStorage(gl.RENDERBUFFER, format, PROBE, PROBE);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, attachment, gl.RENDERBUFFER, gl.getParameter(gl.RENDERBUFFER_BINDING));
    }
  }
  gl.bindFramebuffer(gl.FRAMEBUFFER, probe);
  gl.viewport(0, 0, PROBE, PROBE);
  gl.clearColor(1, 1, 1, 1);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  drawMesh(scan, camera, true);
  const pixels = new Uint8Array(4 * PROBE * PROBE);
  gl.readPixels(0, 0, PROBE, PROBE, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  return places.map((place) => {
    if (!place) return false;
    const i = Math.floor((place[0] / camera.width) * PROBE);
    const j = Math.floor((1 - place[1] / camera.height) * PROBE);
    // The farthest surface around it: a landmark on a steep slope is not behind that slope.
    let far = 0;
    for (const [u, v] of [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]]) {
      const inside = i + u >= 0 && i + u < PROBE && j + v >= 0 && j + v < PROBE;
      const k = 4 * ((j + v) * PROBE + i + u);
      far = Math.max(far, inside ? pixels[k] / 255 + pixels[k + 1] / 65025 : 1);
    }
    return 0.5 - place[2] / 4 > far + 0.008;
  });
}

// Photographs -----------------------------------------------------------------

/** Paints a picture whose corners lie on the nodes of a grid (Lattice in src/lib.rs). */
export function paintSheet(g, picture, { cells: [across, down], nodes }, to) {
  start();
  if (lost) return;
  if (!textures.has(picture)) {
    const texture = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    textures.set(picture, texture);
  }
  const corners = [];
  for (let j = 0; j < down; j++) {
    for (let i = 0; i < across; i++) {
      for (const [u, v] of [[0, 0], [1, 0], [0, 1], [0, 1], [1, 0], [1, 1]]) {
        const [x, y] = to(nodes[(j + v) * (across + 1) + i + u]);
        corners.push((2 * x) / g.w - 1, 1 - (2 * y) / g.h, (i + u) / across, (j + v) / down);
      }
    }
  }
  const [w, h] = [g.w, g.h].map((v) => Math.round(v * devicePixelRatio));
  area(w, h);
  gl.useProgram(sheetProgram);
  gl.bindTexture(gl.TEXTURE_2D, textures.get(picture));
  gl.bindVertexArray(null);
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(corners), gl.STREAM_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
  gl.disable(gl.DEPTH_TEST);
  gl.drawArrays(gl.TRIANGLES, 0, corners.length / 4);
  gl.deleteBuffer(buffer);
  g.drawImage(gl.canvas, 0, 0, w, h, 0, 0, g.w, g.h);
}

// Rotations: 3x3 matrices, column by column as WebGL wants them ---------------

export const multiply = (a, b) =>
  [0, 1, 2].flatMap((c) =>
    [0, 1, 2].map((r) => a[r] * b[3 * c] + a[r + 3] * b[3 * c + 1] + a[r + 6] * b[3 * c + 2]),
  );
export const turn = (yaw, pitch) => {
  const [sy, cy, sx, cx] = [Math.sin(yaw), Math.cos(yaw), Math.sin(pitch), Math.cos(pitch)];
  return multiply([1, 0, 0, 0, cx, sx, 0, -sx, cx], [cy, 0, -sy, 0, 1, 0, sy, 0, cy]);
};
export const transpose = (m) => [m[0], m[3], m[6], m[1], m[4], m[7], m[2], m[5], m[8]];
/** Applies the inverse of a rotation. */
const unrotate = (m, v) => [0, 1, 2].map((c) => m[3 * c] * v[0] + m[3 * c + 1] * v[1] + m[3 * c + 2] * v[2]);
