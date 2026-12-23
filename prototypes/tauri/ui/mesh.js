// Four linked views of one mesh in a single WebGL2 canvas.

const VERTEX = `#version 300 es
uniform mat3 rotation;
uniform vec3 scale, shift;
uniform vec4 placement;
layout(location = 0) in vec3 position;
layout(location = 1) in vec3 normal;
out vec3 n;
void main() {
  gl_Position = vec4(rotation * (position * placement.w + placement.xyz) * scale + shift, 1.0);
  n = rotation * normal;
}`;
const FRAGMENT = `#version 300 es
precision highp float;
uniform vec3 color;
in vec3 n;
out vec4 result;
void main() {
  float light = abs(dot(normalize(n), normalize(vec3(0.3, 0.4, 1.0))));
  result = vec4(color * (0.25 + 0.75 * light), 1.0);
}`;
const COLORS = [[0.75, 0.7, 0.6], [0.5, 0.7, 0.85], [0.6, 0.8, 0.55], [0.8, 0.6, 0.75]];
/** Space between views in CSS pixels. */
export const GAP = 4;

// 3x3 matrices, column-major as WebGL wants them.
const multiply = (a, b) =>
  [0, 1, 2].flatMap((c) =>
    [0, 1, 2].map((r) => a[r] * b[3 * c] + a[r + 3] * b[3 * c + 1] + a[r + 6] * b[3 * c + 2]),
  );
const turn = (yaw, pitch) => {
  const [sy, cy, sx, cx] = [Math.sin(yaw), Math.cos(yaw), Math.sin(pitch), Math.cos(pitch)];
  return multiply([cy, 0, -sy, 0, 1, 0, sy, 0, cy], [1, 0, 0, 0, cx, sx, 0, -sx, cx]);
};
/** Applies the inverse of a rotation. */
const unrotate = (m, v) => [0, 1, 2].map((c) => m[3 * c] * v[0] + m[3 * c + 1] * v[1] + m[3 * c + 2] * v[2]);

export class MeshView {
  /** `data` is an ArrayBuffer laid out as Api::mesh describes. */
  constructor(canvas, data, pick, status) {
    Object.assign(this, { canvas, pick, status, landmarks: [], zoom: 0.9, pan: [0, 0] });
    this.rotation = turn(0, 0);
    const gl = (this.gl = canvas.getContext("webgl2", { antialias: true }));
    if (!gl) throw new Error("WebGL2를 쓸 수 없습니다");

    const program = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    this.uniform = (name) => gl.getUniformLocation(program, name);

    const [vertices, indices] = new Uint32Array(data, 0, 2);
    this.mesh = this.upload(
      new Float32Array(data, 8, vertices * 6),
      new Uint32Array(data, 8 + vertices * 24, indices),
    );
    this.ball = this.upload(...sphere(12));
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.SCISSOR_TEST);
    this.listen();
  }

  upload(vertices, indices) {
    const gl = this.gl;
    const array = gl.createVertexArray();
    gl.bindVertexArray(array);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, vertices, gl.STATIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, indices, gl.STATIC_DRAW);
    for (const i of [0, 1]) {
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i, 3, gl.FLOAT, false, 24, 12 * i);
    }
    return { array, count: indices.length };
  }

  /** Size of one view in CSS pixels. */
  get size() {
    return [this.canvas.clientWidth, this.canvas.clientHeight].map((v) => (v - GAP) / 2);
  }

  draw() {
    if (this.pending) return;
    this.pending = requestAnimationFrame(() => {
      this.pending = null;
      this.paint();
    });
  }

  paint() {
    const { gl, canvas, uniform } = this;
    const ratio = devicePixelRatio;
    const [w, h] = [canvas.clientWidth, canvas.clientHeight].map((v) => Math.round(v * ratio));
    if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
    const size = this.size;
    const fit = this.zoom * Math.min(...size);
    gl.uniformMatrix3fv(uniform("rotation"), false, this.rotation);
    gl.uniform3f(uniform("scale"), fit / size[0], fit / size[1], -0.1);
    gl.uniform3f(uniform("shift"), (2 * this.pan[0]) / size[0], (-2 * this.pan[1]) / size[1], 0);
    gl.clearColor(0.08, 0.09, 0.11, 1);
    COLORS.forEach((color, i) => {
      const x = (i % 2) * (size[0] + GAP) * ratio;
      const y = (i < 2 ? size[1] + GAP : 0) * ratio;
      const box = [x, y, size[0] * ratio, size[1] * ratio].map(Math.round);
      gl.viewport(...box);
      gl.scissor(...box);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      this.put(this.mesh, [0, 0, 0, 1], color);
      for (const p of this.landmarks) this.put(this.ball, [...p, 0.025], [1, 0.2, 0.1]);
    });
    this.status(`삼각형 ${this.mesh.count / 3}개, 랜드마크 ${this.landmarks.length}개.`);
  }

  put(geometry, placement, color) {
    const { gl, uniform } = this;
    gl.bindVertexArray(geometry.array);
    gl.uniform4f(uniform("placement"), ...placement);
    gl.uniform3f(uniform("color"), ...color);
    gl.drawElements(gl.TRIANGLES, geometry.count, gl.UNSIGNED_INT, 0);
  }

  clear() {
    this.landmarks = [];
    this.draw();
  }

  listen() {
    const canvas = this.canvas;
    let down = null;
    canvas.addEventListener("pointerdown", (e) => {
      down = { button: e.button, x: e.offsetX, y: e.offsetY, moved: false };
      canvas.setPointerCapture(e.pointerId);
      if (e.button === 1) e.preventDefault();
    });
    canvas.addEventListener("pointermove", (e) => {
      if (!down) return;
      const [dx, dy] = [e.offsetX - down.x, e.offsetY - down.y];
      if (!down.moved && Math.hypot(dx, dy) < 4) return;
      Object.assign(down, { x: e.offsetX, y: e.offsetY, moved: true });
      if (down.button === 0) {
        const k = 4 / Math.min(...this.size);
        this.rotation = multiply(turn(dx * k, dy * k), this.rotation);
      } else if (down.button === 1) {
        this.pan = [this.pan[0] + dx, this.pan[1] + dy];
      }
      this.draw();
    });
    canvas.addEventListener("pointerup", async (e) => {
      const click = down && !down.moved && down.button === 0;
      down = null;
      if (!click) return;
      const point = await this.pick(this.ray(e.offsetX, e.offsetY));
      if (point) this.landmarks.push(point);
      this.draw();
    });
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.zoom = Math.min(40, Math.max(0.1, this.zoom * Math.exp(-e.deltaY * 0.002)));
      this.draw();
    });
  }

  ray(x, y) {
    const [w, h] = this.size;
    const fit = (this.zoom * Math.min(w, h)) / 2;
    const u = (x % (w + GAP)) - w / 2 - this.pan[0];
    const v = h / 2 - (y % (h + GAP)) + this.pan[1];
    return {
      origin: unrotate(this.rotation, [u / fit, v / fit, 5]),
      direction: unrotate(this.rotation, [0, 0, -10]),
    };
  }
}

function sphere(n) {
  const [vertices, indices] = [[], []];
  for (let ring = 0; ring <= n; ring++) {
    for (let step = 0; step <= 2 * n; step++) {
      const [p, t] = [(Math.PI * ring) / n, (Math.PI * step) / n];
      const v = [Math.sin(p) * Math.cos(t), Math.sin(p) * Math.sin(t), Math.cos(p)];
      vertices.push(...v, ...v);
      if (ring < n && step < 2 * n) {
        const a = ring * (2 * n + 1) + step;
        const b = a + 2 * n + 1;
        indices.push(a, b, a + 1, a + 1, b, b + 1);
      }
    }
  }
  return [new Float32Array(vertices), new Uint32Array(indices)];
}
