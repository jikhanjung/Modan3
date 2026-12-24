//! An invented trilobite, described by a dozen numbers. From the same numbers follow its
//! picture, its mesh, its landmarks and its outline, so every screen of the prototypes
//! shows the same specimen and none of the data belong to anyone.
//!
//! Lengths are in half widths of the head; x points right, y points backwards.

use std::collections::HashMap;

use modan3_core::mesh::Mesh;
use modan3_core::shape::Points;

mod study;
pub use study::{At, CURVES, Entry, Kind, PICTURE, Study, around, strokes};

/// What differs between specimens.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    pub head_length: f64,
    /// Half width of the glabella, the swelling in the middle of the head.
    pub glabella: f64,
    pub eye_x: f64,
    pub eye_y: f64,
    pub spine: f64,
    pub thorax_length: f64,
    pub tail_length: f64,
    pub tail_width: f64,
    /// How far the specimen is turned on its picture, in radians.
    pub turn: f64,
    /// Half width of the head in pixels.
    pub size: f64,
    pub seed: u32,
}

pub const GROUPS: [&str; 3] = ["Estaingia", "Redlichia", "Olenellus"];

pub struct Specimen {
    pub name: String,
    pub group: usize,
    pub locality: &'static str,
    pub form: Form,
}

pub const LANDMARK_NAMES: [(&str, &str); 18] = [
    ("A", "머리 앞쪽 끝"),
    ("G1", "글라벨라 앞쪽 끝"),
    ("O", "후두환 뒤쪽 가운데"),
    ("E1L", "왼눈 앞쪽 끝"),
    ("E1R", "오른눈 앞쪽 끝"),
    ("E2L", "왼눈 뒤쪽 끝"),
    ("E2R", "오른눈 뒤쪽 끝"),
    ("GL", "왼쪽 볼 모서리"),
    ("GR", "오른쪽 볼 모서리"),
    ("SL", "왼쪽 볼침 끝"),
    ("SR", "오른쪽 볼침 끝"),
    ("X1L", "축엽 앞쪽 왼편"),
    ("X1R", "축엽 앞쪽 오른편"),
    ("X2L", "축엽 뒤쪽 왼편"),
    ("X2R", "축엽 뒤쪽 오른편"),
    ("PL", "꼬리 앞쪽 왼편"),
    ("PR", "꼬리 앞쪽 오른편"),
    ("P", "꼬리 뒤쪽 끝"),
];

/// Lines between landmarks, numbered from 0.
pub const EDGES: [[usize; 2]; 18] = [
    [0, 1],
    [1, 2],
    [3, 5],
    [4, 6],
    [7, 9],
    [8, 10],
    [7, 11],
    [8, 12],
    [2, 11],
    [2, 12],
    [11, 13],
    [12, 14],
    [13, 15],
    [14, 16],
    [15, 17],
    [16, 17],
    [0, 7],
    [0, 8],
];

/// 60 specimens in three groups; the same every time.
pub fn specimens() -> Vec<Specimen> {
    let base = [
        //  head  glab  eyeX  eyeY  spine thorax tailL tailW
        [0.92, 0.27, 0.46, 0.52, 0.55, 1.10, 0.40, 0.44],
        [1.02, 0.31, 0.50, 0.46, 0.95, 1.28, 0.30, 0.36],
        [0.84, 0.23, 0.38, 0.58, 0.75, 1.42, 0.22, 0.27],
    ];
    let localities = ["태백 직운산", "영월 마차리", "문경 가은"];
    let mut random = Random(0x9E37_79B9);
    (0..60)
        .map(|i| {
            let group = [0, 0, 1, 0, 2, 1, 1, 0, 2, 1, 0, 2][i % 12];
            let growth = random.normal();
            let mut v = base[group];
            for (k, value) in v.iter_mut().enumerate() {
                // Larger animals have longer spines and thoraxes and smaller eyes.
                let allometry = [0.01, -0.02, 0.0, 0.02, 0.10, 0.05, 0.02, 0.02][k];
                *value *= 1.0 + allometry * growth + 0.035 * random.normal();
            }
            Specimen {
                name: format!("{}-{:03}", ["KE", "KR", "KO"][group], i + 1),
                group,
                locality: localities[(random.unit() * 3.0) as usize % 3],
                form: Form {
                    head_length: v[0],
                    glabella: v[1],
                    eye_x: v[2],
                    eye_y: v[3],
                    spine: v[4],
                    thorax_length: v[5],
                    tail_length: v[6],
                    tail_width: v[7],
                    turn: 0.12 * random.normal(),
                    size: 250.0 * (0.16 * growth).exp(),
                    seed: i as u32 + 1,
                },
            }
        })
        .collect()
}

const SEGMENTS: f64 = 13.0;

impl Form {
    fn tail_start(&self) -> f64 {
        self.thorax_length
    }

    /// From front to back. The back edge of the head is at y = 0.
    fn length(&self) -> f64 {
        self.head_length + self.thorax_length + self.tail_length
    }

    fn middle(&self) -> f64 {
        self.length() / 2.0 - self.head_length
    }

    /// Half width of the thorax without its ragged edge.
    fn thorax_width(&self, y: f64) -> f64 {
        let t = (y / self.thorax_length).clamp(0.0, 1.0);
        0.84 + (self.tail_width - 0.84) * t.powf(1.6)
    }

    /// Half width of the raised lobe along the middle of the body.
    fn axis_width(&self, y: f64) -> f64 {
        let t = (y / (self.thorax_length + 0.8 * self.tail_length)).clamp(0.0, 1.0);
        0.86 * self.glabella * (1.0 - 0.62 * t)
    }

    /// Height of the surface, or `None` beside the animal.
    pub fn height(&self, x: f64, y: f64) -> Option<f64> {
        let a = x.abs();
        let spine = self.spine_height(a, y);
        let body = if y < 0.0 {
            self.head(a, y)
        } else if y < self.tail_start() {
            self.thorax(a, y)
        } else {
            self.tail(a, y - self.tail_start())
        };
        match (body, spine) {
            (Some(b), Some(s)) => Some(b.max(s)),
            (b, s) => b.or(s),
        }
    }

    fn spine_height(&self, a: f64, y: f64) -> Option<f64> {
        let t = y / self.spine;
        if !(0.0..1.0).contains(&t) {
            return None;
        }
        // Its outer side goes on where the edge of the head ends.
        let centre = 0.946 + 0.07 * t - 0.16 * t * t;
        let half = 0.052 * (1.0 - t).powf(0.8);
        let d = (a - centre) / half;
        (d.abs() < 1.0).then(|| 0.01 + 0.075 * (1.0 - d * d).sqrt() * (1.0 - 0.6 * t))
    }

    fn head(&self, a: f64, y: f64) -> Option<f64> {
        let v = -y / self.head_length;
        // A little squarer than an ellipse.
        let r = (a.powf(2.25) + v.powf(2.25)).powf(1.0 / 2.25);
        if r >= 1.0 {
            return None;
        }
        let mut h = 0.30 * (1.0 - r.powf(2.4)).max(0.0).powf(0.62);
        // The border: a furrow and a raised rim.
        h -= 0.045 * bell(r - 0.865, 0.022);
        h += 0.040 * bell(r - 0.945, 0.034);
        // The back edge has a rim of its own.
        h -= 0.035 * bell(y + 0.105, 0.018) * smooth(0.95, 0.6, r);
        // The glabella widens forwards and stops before the border.
        let front = 0.80 * self.head_length;
        let along = (-y / front).clamp(0.0, 1.0);
        let wide = self.glabella * (0.90 + 0.22 * (along * 2.6 - 0.6).sin().max(0.0));
        let cap = ((-y - 0.70 * front) / (0.30 * front)).max(0.0);
        let d = ((a / wide).powi(2) + cap * cap).sqrt();
        if d < 1.0 {
            h += 0.17 * (1.0 - d.powi(4)).sqrt();
            for f in [0.30, 0.48, 0.66] {
                let line = -y - f * front + 0.10 * (a - 0.4 * wide);
                h -= 0.040 * bell(line, 0.013) * smooth(0.28, 0.5, a / wide);
            }
            h -= 0.055 * bell(y + 0.125, 0.016);
        }
        h -= 0.05 * bell(d - 1.05, 0.05);
        // The eyes are crescents, open towards the middle.
        let (ex, ey) = (a - self.eye_x, -y - self.eye_y * self.head_length);
        let e = ((ex + 0.10).powi(2) + (ey * 0.72).powi(2)).sqrt();
        let arc = smooth(0.24, 0.17, ey.abs()) * smooth(-0.07, 0.0, ex);
        h += 0.12 * bell(e - 0.155, 0.032) * arc;
        h += 0.05 * bell(ex + 0.06, 0.06) * bell(ey, 0.10);
        Some(h.max(0.004))
    }

    fn thorax(&self, a: f64, y: f64) -> Option<f64> {
        let pitch = self.thorax_length / SEGMENTS;
        let axis = self.axis_width(y);
        // The ribs bend backwards towards their tips.
        let out = ((a - axis) / 0.6).max(0.0);
        let bent = y - 0.10 * out * out;
        let s = (bent / pitch).rem_euclid(1.0);
        let rib = (std::f64::consts::PI * s).sin().max(0.0);
        let width = self.thorax_width(y) * (0.93 + 0.07 * rib.powf(0.5));
        let u = a / width;
        if u >= 1.0 {
            return None;
        }
        let mut h = 0.25 * (1.0 - u.powf(3.0)).powf(0.7);
        h += 0.055 * rib.powf(0.55) - 0.030;
        if a < axis {
            h += 0.13 * (1.0 - (a / axis).powi(3)).sqrt();
            h += 0.02 * bell(a, 0.03) * rib;
        } else {
            // A furrow along each rib.
            h -= 0.022 * bell(s - 0.48, 0.09) * smooth(0.98, 0.75, u) * smooth(0.0, 0.12, a - axis);
        }
        h -= 0.045 * bell(a - axis, 0.022);
        // The front of the first segment lies under the head.
        h -= 0.05 * bell(y, 0.02);
        Some(h.max(0.004))
    }

    fn tail(&self, a: f64, y: f64) -> Option<f64> {
        let v = y / self.tail_length;
        let r = ((a / self.tail_width).powf(2.1) + v.powf(2.1)).powf(1.0 / 2.1);
        if r >= 1.0 {
            return None;
        }
        let axis = self.axis_width(self.thorax_length + y);
        let mut h = 0.22 * (1.0 - r.powf(3.0)).powf(0.7);
        h -= 0.03 * bell(r - 0.84, 0.03);
        let end = ((v - 0.55) / 0.22).max(0.0);
        let d = ((a / axis).powi(2) + end * end).sqrt();
        if d < 1.0 {
            h += 0.12 * (1.0 - d.powi(4)).sqrt();
        }
        let ring =
            (std::f64::consts::PI * (v * 5.0 - 0.5 * (a - axis).max(0.0) / self.tail_width)).sin();
        h += 0.018 * ring * smooth(0.82, 0.6, r);
        h -= 0.035 * bell(d - 1.06, 0.07);
        h -= 0.04 * bell(y, 0.018);
        Some(h.max(0.004))
    }

    /// From the animal to the picture, whose size is `picture`.
    fn place(&self, picture: [usize; 2], x: f64, y: f64) -> [f64; 2] {
        let (sin, cos) = self.turn.sin_cos();
        let y = y - self.middle();
        [
            picture[0] as f64 / 2.0 + self.size * (x * cos - y * sin),
            picture[1] as f64 / 2.0 + self.size * (x * sin + y * cos),
        ]
    }

    /// The landmarks of [`LANDMARK_NAMES`] in pixels of the picture.
    pub fn landmarks(&self, picture: [usize; 2]) -> Vec<[f64; 2]> {
        let eye = self.eye_y * self.head_length;
        let spine_x = 0.946 + 0.07 - 0.16;
        let axis = self.axis_width(0.0);
        let axis_end = self.axis_width(self.thorax_length);
        let half = |x: f64, y: f64| [[-x, y], [x, y]];
        let mut at = vec![
            [0.0, -self.head_length],
            [0.0, -0.80 * self.head_length],
            [0.0, 0.0],
        ];
        for pair in [
            half(self.eye_x + 0.02, -eye - 0.17),
            half(self.eye_x + 0.02, -eye + 0.17),
            half(0.93, 0.0),
            half(spine_x, self.spine),
            half(axis, 0.03),
            half(axis_end, self.thorax_length),
            half(self.tail_width, self.thorax_length),
        ] {
            at.extend(pair);
        }
        at.push([0.0, self.thorax_length + self.tail_length]);
        let mut random = Random(self.seed.wrapping_mul(0x9E37_79B9) | 1);
        at.into_iter()
            .map(|[x, y]| {
                let jitter = [0.008 * random.normal(), 0.008 * random.normal()];
                self.place(picture, x + jitter[0], y + jitter[1])
            })
            .collect()
    }

    /// The front edge of the head from one corner to the other, as if traced by hand.
    pub fn front_edge(&self, picture: [usize; 2]) -> Vec<[f64; 2]> {
        (0..=24)
            .map(|i| {
                let t = std::f64::consts::PI * (1.0 - f64::from(i) / 24.0);
                let power = 2.0 / 2.25;
                let x = t.cos().signum() * t.cos().abs().powf(power);
                let y = -self.head_length * t.sin().max(0.0).powf(power);
                self.place(picture, x, y)
            })
            .collect()
    }

    /// The back edge of the tail from left to right. It stops short of the corners, which are
    /// landmarks: two points at one place would tear a deformation.
    pub fn tail_edge(&self, picture: [usize; 2]) -> Vec<[f64; 2]> {
        (0..=18)
            .map(|i| {
                let t = std::f64::consts::PI * (0.1 + 0.8 * f64::from(i) / 18.0);
                let power = 2.0 / 2.1;
                let x = -self.tail_width * t.cos().signum() * t.cos().abs().powf(power);
                let y = self.thorax_length + self.tail_length * t.sin().max(0.0).powf(power);
                self.place(picture, x, y)
            })
            .collect()
    }

    /// The same specimen on a picture that is smaller by this factor.
    pub fn scaled(&self, factor: f64) -> Self {
        Self {
            size: self.size * factor,
            ..*self
        }
    }

    /// The landmarks on the surface of [`Form::mesh`].
    pub fn landmarks_3d(&self) -> Vec<[f64; 3]> {
        // Without the turn and the size of the picture.
        let flat = Self {
            turn: 0.0,
            size: 1.0,
            ..*self
        };
        flat.landmarks([0, 0])
            .into_iter()
            .map(|[x, y]| {
                // The outermost landmarks lie on the edge; look a little further in.
                let inner = (0..40).map(|i| 1.0 - 0.005 * f64::from(i));
                let height = inner
                    .filter_map(|k| self.height(x * k, (y * k) + self.middle()))
                    .next();
                [x, -y, 1.15 * height.unwrap_or(0.0)]
            })
            .collect()
    }

    /// Around the whole animal without its spines, closed.
    pub fn outline(&self, picture: [usize; 2]) -> Vec<[f64; 2]> {
        let mut half = Vec::new();
        for i in 0..=20 {
            let t = std::f64::consts::FRAC_PI_2 * f64::from(i) / 20.0;
            let power = 2.0 / 2.25;
            half.push([
                t.sin().powf(power),
                -self.head_length * t.cos().max(0.0).powf(power),
            ]);
        }
        for i in 1..=16 {
            let y = self.thorax_length * f64::from(i) / 16.0;
            half.push([0.98 * self.thorax_width(y), y]);
        }
        for i in 1..=12 {
            let t = std::f64::consts::FRAC_PI_2 * f64::from(i) / 12.0;
            half.push([
                self.tail_width * t.cos().max(0.0).powf(0.95),
                self.thorax_length + self.tail_length * t.sin().powf(0.95),
            ]);
        }
        let back = half
            .iter()
            .rev()
            .skip(1)
            .take(half.len() - 2)
            .map(|[x, y]| [-x, *y]);
        let all: Vec<_> = half.iter().copied().chain(back).collect();
        all.into_iter()
            .map(|[x, y]| self.place(picture, x, y))
            .collect()
    }

    /// A photograph: whitened as for publication, lit from the upper left, on dark rock.
    /// RGBA, 4 bytes per pixel.
    pub fn picture(&self, size: [usize; 2]) -> Vec<u8> {
        self.render(size, false)
    }

    /// The same photograph with the rock cut away: transparent beside the animal, and its
    /// colours not multiplied by that.
    pub fn cutout(&self, size: [usize; 2]) -> Vec<u8> {
        self.render(size, true)
    }

    fn render(&self, [width, height]: [usize; 2], cut: bool) -> Vec<u8> {
        let (sin, cos) = self.turn.sin_cos();
        let mut surface = vec![0.0_f32; width * height];
        let mut inside = vec![0.0_f32; width * height];
        for j in 0..height {
            for i in 0..width {
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let px = (i as f64 + dx - width as f64 / 2.0) / self.size;
                    let py = (j as f64 + dy - height as f64 / 2.0) / self.size;
                    let (x, y) = (px * cos + py * sin, py * cos - px * sin + self.middle());
                    let k = j * width + i;
                    let rock = 0.02 * self.noise(px * 3.0, py * 3.0) - 0.03;
                    if let Some(h) = self.height(x, y) {
                        inside[k] += 0.25;
                        surface[k] +=
                            (0.25 * (h + 0.035 + 0.0035 * self.noise(px * 40.0, py * 40.0))) as f32;
                    } else {
                        let grain = 0.004 * self.noise(px * 26.0, py * 26.0);
                        surface[k] += (0.25 * (rock + grain)) as f32;
                    }
                }
            }
        }
        let soft = blur(&surface, width, height, (self.size * 0.05) as usize);
        let at =
            |i: usize, j: usize| f64::from(surface[j.min(height - 1) * width + i.min(width - 1)]);
        let mut out = Vec::with_capacity(4 * width * height);
        for j in 0..height {
            for i in 0..width {
                let k = j * width + i;
                let gx = (at(i + 1, j) - at(i.saturating_sub(1), j)) * self.size / 2.0;
                let gy = (at(i, j + 1) - at(i, j.saturating_sub(1))) * self.size / 2.0;
                let length = (gx * gx + gy * gy + 1.0).sqrt();
                let light = |l: [f64; 3]| ((-gx * l[0] - gy * l[1] + l[2]) / length).max(0.0);
                let key = light([-0.52, -0.58, 0.63]);
                let fill = light([0.60, 0.35, 0.72]);
                // Hollows are darker.
                let hollow = (1.0 + 7.0 * f64::from(surface[k] - soft[k])).clamp(0.35, 1.25);
                let cover = f64::from(inside[k]);
                let px = i as f64 / width as f64 - 0.5;
                let py = j as f64 / height as f64 - 0.5;
                let corner = 1.0 - 0.55 * (px * px + py * py);
                let white = (0.05 + 0.86 * key + 0.20 * fill) * hollow;
                let rock = (0.035 + 0.17 * key + 0.05 * fill) * hollow * corner;
                for (w, r) in [(1.0, 1.0), (0.985, 1.02), (0.955, 1.06)] {
                    let v = if cut {
                        white * w
                    } else {
                        cover * white * w + (1.0 - cover) * rock * r
                    };
                    // To sRGB, with the highlights held back.
                    let v = v / (1.0 + 0.25 * v);
                    out.push((255.0 * v.clamp(0.0, 1.0).powf(1.0 / 2.2)) as u8);
                }
                out.push(if cut { (255.0 * cover) as u8 } else { 255 });
            }
        }
        out
    }

    /// The upper surface up to its outline, at most `2 * n * n` triangles and those at the edge.
    /// z points towards the viewer and y up.
    pub fn mesh(&self, n: usize) -> Mesh {
        let half = self.length().max(2.1) / 2.0;
        let step = 2.0 * half / n as f64;
        let at = |k: usize| [(k % (n + 1)) as f64, (k / (n + 1)) as f64].map(|v| v * step - half);
        let surface = |[x, y]: [f64; 2]| {
            let h = self.height(x, y + self.middle())?;
            Some([x, -y, 1.15 * h])
        };
        let mut vertices = Vec::new();
        let mut add = |vertex: Option<[f64; 3]>| {
            vertices.push(vertex?);
            Some(vertices.len() as u32 - 1)
        };
        let index: Vec<Option<u32>> = (0..(n + 1) * (n + 1))
            .map(|k| add(surface(at(k))))
            .collect();
        // Where the outline crosses an edge between a corner inside and one outside.
        let mut crossings = HashMap::new();
        let mut crossing = |inside: usize, outside: usize| {
            *crossings.entry((inside, outside)).or_insert_with(|| {
                let (a, b) = (at(inside), at(outside));
                let on = |t: f64| [0, 1].map(|k| a[k] + t * (b[k] - a[k]));
                let (mut low, mut high) = (0.0, 1.0);
                for _ in 0..12 {
                    let t = (low + high) / 2.0;
                    if surface(on(t)).is_some() {
                        low = t;
                    } else {
                        high = t;
                    }
                }
                add(surface(on(low)))
            })
        };
        let mut triangles = Vec::new();
        for j in 0..n {
            for i in 0..n {
                let k = j * (n + 1) + i;
                let [a, b, c, d] = [k, k + 1, k + n + 1, k + n + 2];
                for t in [[a, c, b], [b, c, d]] {
                    let mut corners = Vec::with_capacity(4);
                    for (p, q) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                        corners.extend(index[p]);
                        match (index[p], index[q]) {
                            (Some(_), None) => corners.extend(crossing(p, q)),
                            (None, Some(_)) => corners.extend(crossing(q, p)),
                            _ => {}
                        }
                    }
                    for k in 2..corners.len() {
                        triangles.push([corners[0], corners[k - 1], corners[k]]);
                    }
                }
            }
        }
        Mesh::new(vertices, triangles).expect("the model has a surface")
    }

    /// Smooth random values around 0, about 1 apart.
    fn noise(&self, x: f64, y: f64) -> f64 {
        let value = |i: i64, j: i64| {
            let mut h = (i as u32).wrapping_mul(0x9E37_79B1)
                ^ (j as u32).wrapping_mul(0x85EB_CA77)
                ^ self.seed.wrapping_mul(0xC2B2_AE3D);
            h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
            h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
            f64::from(h ^ (h >> 15)) / f64::from(u32::MAX) * 2.0 - 1.0
        };
        let octave = |x: f64, y: f64| {
            let (i, j) = (x.floor(), y.floor());
            let ease = |t: f64| t * t * (3.0 - 2.0 * t);
            let (u, v) = (ease(x - i), ease(y - j));
            let (i, j) = (i as i64, j as i64);
            let top = value(i, j) * (1.0 - u) + value(i + 1, j) * u;
            let bottom = value(i, j + 1) * (1.0 - u) + value(i + 1, j + 1) * u;
            top * (1.0 - v) + bottom * v
        };
        octave(x, y) + 0.5 * octave(2.1 * x + 7.0, 2.1 * y) + 0.25 * octave(4.3 * x, 4.3 * y + 3.0)
    }
}

/// The landmarks of a specimen as the core library takes them.
pub fn points(at: &[[f64; 2]]) -> Points {
    Points::new(2, at.concat()).expect("finite coordinates")
}

fn bell(x: f64, width: f64) -> f64 {
    (-(x / width).powi(2)).exp()
}

/// 0 at `from`, 1 at `to`, whichever is larger.
fn smooth(from: f64, to: f64, x: f64) -> f64 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Three box blurs, close to a Gaussian.
fn blur(values: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut a = values.to_vec();
    for _ in 0..3 {
        for (count, length, stride, step) in [(height, width, width, 1), (width, height, 1, width)]
        {
            for line in 0..count {
                let start = line * stride;
                let old: Vec<f32> = (0..length).map(|i| a[start + i * step]).collect();
                let mut sum = 0.0_f64;
                let mut n = 0.0_f64;
                for v in old.iter().take(radius) {
                    sum += f64::from(*v);
                    n += 1.0;
                }
                for i in 0..length {
                    if let Some(v) = old.get(i + radius) {
                        sum += f64::from(*v);
                        n += 1.0;
                    }
                    if i > radius {
                        sum -= f64::from(old[i - radius - 1]);
                        n -= 1.0;
                    }
                    a[start + i * step] = (sum / n.max(1.0)) as f32;
                }
            }
        }
    }
    a
}

struct Random(u32);

impl Random {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        f64::from(self.0) / f64::from(u32::MAX)
    }

    /// Nearly normal, never far out.
    fn normal(&mut self) -> f64 {
        (0..6).map(|_| self.unit()).sum::<f64>() * 1.414 - 4.243
    }
}
