// WebGL: meshes for the 3D views and photographs bent to a shape. Everything is painted on
// one hidden canvas and copied from there, so that marks, lines and numbers are drawn by the
// same code on photographs and on scans.

import { ask, bytesOf, known, report, tell, trouble } from "./state.js";

const MESH = [
  `#version 300 es
uniform mat3 rotation;
uniform vec3 scale;
uniform vec2 shift;
uniform float nearness;
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
layout(location = 2) in float hollow;
out vec3 at;
out vec3 n;
out float deep;
void main() {
  at = rotation * position;
  // As in Camera.project. The graphics card divides by the last one.
  float w = 1.0 - at.z * nearness;
  gl_Position = vec4(at * scale + vec3(shift, 0.0) * w, w);
  n = rotation * normal;
  deep = hollow;
}`,
  // Lit like the photographs: whitened, from the upper left, hollows darker.
  `#version 300 es
precision highp float;
uniform bool measure;
uniform float nearness;
in vec3 at;
in vec3 n;
in float deep;
out vec4 result;
void main() {
  if (measure) {
    // Not gl_FragCoord.z, which in perspective is not in proportion to the distance.
    float z = (0.5 - 0.25 * at.z) * 255.0;
    result = vec4(floor(z) / 255.0, fract(z), 0.0, 1.0);
    return;
  }
  vec3 m = normalize(n);
  // The side that the eye sees.
  if (dot(m, vec3(0.0, 0.0, 1.0) - at * nearness) < 0.0) m = -m;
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
/** How often WebGL has started. */
export let starts = 0;
let meshProgram;
let sheetProgram;
let probe;
let textures;
/** The models of specimens on the graphics card, or the promise of one. */
const meshes = new Map();
const MESHES = 3;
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
  starts++;
  probe = null;
  textures = new Map();
  meshProgram = program(MESH);
  sheetProgram = program(SHEET);
  for (const name of ["rotation", "scale", "shift", "nearness", "measure"]) uniforms[name] = gl.getUniformLocation(meshProgram, name);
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

let told = false;
/** Whether there is WebGL. That there is none is said once. */
export function usable() {
  try {
    start();
    return true;
  } catch (e) {
    if (!told) report(e);
    told = true;
    return false;
  }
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

/** Whether the model of a specimen can be painted now. If not it is loaded, and everything
 *  with the specimen painted again. */
export function ready(s) {
  if (!s.model || !usable() || lost) return false;
  const kept = meshes.get(s);
  if (kept?.array) {
    // The last ones used stay longest.
    meshes.delete(s);
    meshes.set(s, kept);
    return true;
  }
  if (!kept && known(s.set)) {
    const coming = load(s);
    meshes.set(s, coming);
    coming
      .then(
        (mesh) => {
          meshes.set(s, mesh);
          const old = [...meshes].filter(([, m]) => m.array).slice(0, -MESHES);
          for (const [other, mesh] of old) {
            free(mesh);
            meshes.delete(other);
          }
        },
        (e) => {
          meshes.delete(s);
          trouble(s, "model", e);
        },
      )
      .then(() => tell("picture", s));
  }
  return false;
}

/** See Scan::bytes in src/scan.rs. */
async function load(s) {
  const bytes = bytesOf(await ask("mesh", s.set, { specimen: s.index }));
  const [vertices, indices] = new Uint32Array(bytes, 0, 2);
  const [x, y, z, radius, eye] = new Float64Array(bytes, 8, 5);
  s.ball = { centre: [x, y, z], radius, eye };
  // It is taken from the landmarks, but there were none.
  if (!s.analysedAs.some(Boolean)) s.step = 10 ** Math.round(Math.log10((2 * radius) / 1000));
  s.triangles = indices / 3;
  const mesh = { array: gl.createVertexArray(), count: indices, buffers: [gl.createBuffer(), gl.createBuffer()] };
  gl.bindVertexArray(mesh.array);
  gl.bindBuffer(gl.ARRAY_BUFFER, mesh.buffers[0]);
  gl.bufferData(gl.ARRAY_BUFFER, new Uint8Array(bytes, 48, 28 * vertices), gl.STATIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, mesh.buffers[1]);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint8Array(bytes, 48 + 28 * vertices, 4 * indices), gl.STATIC_DRAW);
  for (const [i, size] of [[0, 3], [1, 3], [2, 1]]) {
    gl.enableVertexAttribArray(i);
    gl.vertexAttribPointer(i, size, gl.FLOAT, false, 28, 12 * i);
  }
  gl.bindVertexArray(null);
  return mesh;
}
function free({ array, buffers }) {
  gl.deleteVertexArray(array);
  for (const buffer of buffers) gl.deleteBuffer(buffer);
}

/** The model of a specimen from the front as a canvas of its own, without keeping the model. */
export async function snapshot(s, width, height) {
  const kept = await meshes.get(s);
  const mesh = kept ?? (await load(s));
  const canvas = Object.assign(document.createElement("canvas"), { width, height });
  if (!lost) paint(canvas.getContext("2d"), 0, 0, mesh, new Camera(turn(0, 0), 0.47 * height, width, height), 1);
  if (!kept) free(mesh);
  return canvas;
}

/** Centre and radius of a specimen in space, and how many radii from the centre the eye is in
 *  perspective: of its model, or else of its landmarks. */
export function ball(s) {
  if (s.ball) return s.ball;
  const all = s.landmarks.filter(Boolean);
  if (!all.length) return { centre: [0, 0, 0], radius: 1, eye: 4 };
  const [low, high] = [Math.min, Math.max].map((end) => [0, 1, 2].map((k) => end(...all.map((p) => p[k]))));
  const centre = low.map((v, k) => (v + high[k]) / 2);
  const radius = Math.max(...all.map((p) => Math.hypot(...p.map((v, k) => v - centre[k])))) || 1;
  // The same as eye_distance in prototypes/study/src/view.rs, which is asked only for models.
  const longest = Math.max(...low.map((v, k) => high[k] - v));
  const eye = Math.min(4, Math.max(2, (2 * longest) / radius || 4));
  const found = { centre, radius, eye };
  // It must not change while a landmark is moved.
  if (!s.model) s.ball = found;
  return found;
}
/** A place on a specimen where its model is drawn: centred, with the radius 1. */
export const normal = (s, p) => {
  const { centre, radius } = ball(s);
  return p.map((v, k) => (v - centre[k]) / radius);
};

/** Looks along z at a mesh of radius 1; `scale` is that radius in CSS pixels. In perspective
 *  the eye is `eye` radii from the middle, otherwise infinitely far. Scale and pan change only
 *  the picture, and the plane through the middle is as large for every eye. */
export class Camera {
  constructor(rotation, scale, width, height, pan = [0, 0], eye = Infinity) {
    Object.assign(this, { rotation, scale, width, height, pan, eye });
  }
  /** Place on the view in CSS pixels, then the distance towards the viewer. */
  project(p) {
    const m = this.rotation;
    const [x, y, z] = [0, 1, 2].map((r) => m[r] * p[0] + m[r + 3] * p[1] + m[r + 6] * p[2]);
    const k = this.scale / this.away(z);
    return [this.width / 2 + this.pan[0] + x * k, this.height / 2 + this.pan[1] - y * k, z];
  }
  /** How far something is from the eye, if the middle is 1 away. A landmark can lie beside the
   *  eye or behind it: it still has a place, and on its own side. */
  away(z) {
    return Math.max(0.05, 1 - z / this.eye);
  }
  /** The line of all that is drawn at a place of the view. It begins between the eye and the ball. */
  ray(x, y) {
    const [u, v] = this.middle(x, y);
    const origin = this.place(x, y, Math.min(5, 0.75 * this.eye));
    return { origin, direction: unrotate(this.rotation, [u / this.eye, v / this.eye, -1]) };
  }
  /** The place that `project` takes there. */
  place(x, y, z) {
    return unrotate(this.rotation, [...this.middle(x, y).map((v) => v * this.away(z)), z]);
  }
  /** The place on the plane through the middle, before the rotation is taken back. */
  middle(x, y) {
    return [(x - this.width / 2 - this.pan[0]) / this.scale, (this.height / 2 + this.pan[1] - y) / this.scale];
  }
}

function drawMesh({ array, count }, camera, measure) {
  const { rotation, scale, width, height, pan, eye } = camera;
  gl.useProgram(meshProgram);
  gl.uniformMatrix3fv(uniforms.rotation, false, rotation);
  gl.uniform3f(uniforms.scale, (2 * scale) / width, (2 * scale) / height, -0.5);
  gl.uniform2f(uniforms.shift, (2 * pan[0]) / width, (-2 * pan[1]) / height);
  gl.uniform1f(uniforms.nearness, 1 / eye);
  gl.uniform1i(uniforms.measure, Number(measure));
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.BLEND);
  gl.bindVertexArray(array);
  gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, 0);
}

function paint(g, x, y, mesh, camera, times) {
  const [w, h] = [camera.width, camera.height].map((v) => Math.round(v * times));
  area(w, h);
  drawMesh(mesh, camera, false);
  g.drawImage(gl.canvas, 0, 0, w, h, x, y, camera.width, camera.height);
}
/** Paints the model of a specimen that is `ready` at a place of a 2D canvas. */
export const paintMesh = (g, x, y, s, camera) => paint(g, x, y, meshes.get(s), camera, devicePixelRatio);

const PROBE = 256;
/** Which places, given as `Camera.project` returns them, lie behind the surface. */
export function behind(s, camera, places) {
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
  drawMesh(meshes.get(s), camera, true);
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

const TEXTURES = 2;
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
    for (const [old, texture] of [...textures].slice(0, -TEXTURES)) {
      gl.deleteTexture(texture);
      textures.delete(old);
    }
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
