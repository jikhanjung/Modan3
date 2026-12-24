//! Specimens, shapes and grids as lines on a painter.

use eframe::egui::epaint::{Mesh, RectShape, Vertex};
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, TextureId, Vec2, pos2, vec2};
use modan3_core::warp::Grid;
use modan3_demo::{EDGES, LANDMARK_NAMES, Study, around, points, strokes};

use crate::theme::{CURVE_ON_MOUNT, DARK_ON_MOUNT, LANDMARK_ON_MOUNT, MOUNT, Theme};

/// Squares of the deformation grid across a shape.
pub const SQUARES: usize = 16;

/// From data to the window: one scale for both directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    pub scale: f64,
    /// Where (0, 0) lies.
    pub origin: Pos2,
    /// 1 if y grows downwards as in pictures, -1 if upwards as in plots.
    pub down: f64,
}

impl Map {
    /// The largest that shows the box between two corners within `rect`, in its middle.
    pub fn fit(low: [f64; 2], high: [f64; 2], rect: Rect, down: f64) -> Self {
        let size = [high[0] - low[0], high[1] - low[1]];
        let scale = (f64::from(rect.width()) / size[0]).min(f64::from(rect.height()) / size[1]);
        let middle = [(low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0];
        let origin = rect.center()
            - vec2(
                (middle[0] * scale) as f32,
                (middle[1] * scale * down) as f32,
            );
        Self {
            scale,
            origin,
            down,
        }
    }

    pub fn to(&self, at: [f64; 2]) -> Pos2 {
        let y = at[1] * self.scale * self.down;
        self.origin + vec2((at[0] * self.scale) as f32, y as f32)
    }

    pub fn all(&self, points: &[[f64; 2]]) -> Vec<Pos2> {
        points.iter().map(|p| self.to(*p)).collect()
    }

    pub fn from(&self, at: Pos2) -> [f64; 2] {
        let d = at - self.origin;
        [
            f64::from(d.x) / self.scale,
            f64::from(d.y) / self.scale * self.down,
        ]
    }

    /// Larger by `factor` while the point under `at` stays where it is.
    pub fn zoomed(self, at: Pos2, factor: f64) -> Self {
        Self {
            scale: self.scale * factor,
            origin: at + (self.origin - at) * factor as f32,
            ..self
        }
    }
}

/// Whether the line between two points goes through a rectangle. `Rect::intersects_ray` takes
/// every upright or level line for one that does.
pub fn crosses(rect: Rect, a: Pos2, b: Pos2) -> bool {
    let d = b - a;
    let (mut from, mut to) = (0.0_f32, 1.0_f32);
    for k in 0..2 {
        if d[k] == 0.0 {
            if a[k] < rect.min[k] || a[k] > rect.max[k] {
                return false;
            }
        } else {
            let ends = [rect.min[k], rect.max[k]].map(|v| (v - a[k]) / d[k]);
            from = from.max(ends[0].min(ends[1]));
            to = to.min(ends[0].max(ends[1]));
        }
    }
    from <= to
}

/// A picture with rounded corners.
pub fn image(p: &Painter, rect: Rect, radius: f32, texture: TextureId) {
    image_part(p, rect, radius, texture, 1.0);
}

/// Only the middle `share` of its height.
pub fn image_part(p: &Painter, rect: Rect, radius: f32, texture: TextureId, share: f32) {
    let top = 0.5 - 0.5 * share;
    let whole = Rect::from_min_max(pos2(0.0, top), pos2(1.0, 1.0 - top));
    let shape = RectShape::filled(rect, radius, Color32::WHITE);
    p.add(shape.with_texture(texture, whole));
}

/// A smooth line through points (Catmull-Rom). Curves and grids are known by few points, and
/// straight pieces between them would show corners that are not there.
pub fn smooth(points: &[Pos2], closed: bool) -> Vec<Pos2> {
    let count = points.len();
    if count < 3 {
        return points.to_vec();
    }
    let sections = if closed { count } else { count - 1 };
    let ends = |i: usize| [points[i], points[(i + 1) % count]];
    let longest = (0..sections).map(|i| ends(i)[0].distance(ends(i)[1]));
    // Where the points already lie close together there is nothing to round.
    let pieces = (longest.fold(0.0, f32::max) / 4.0).ceil().clamp(1.0, 8.0) as usize;
    let mut out = Vec::with_capacity(sections * pieces + 1);
    for i in 0..sections {
        let [b, c] = ends(i).map(Pos2::to_vec2);
        let [a, d] = if closed {
            [points[(i + count - 1) % count], points[(i + 2) % count]]
        } else {
            [points[i.saturating_sub(1)], points[(i + 2).min(count - 1)]]
        };
        let [a, d] = [a.to_vec2(), d.to_vec2()];
        for k in 0..pieces {
            let t = k as f32 / pieces as f32;
            let cubic = (3.0 * b - a - 3.0 * c + d) * t + 2.0 * a - 5.0 * b + 4.0 * c - d;
            out.push((b + 0.5 * t * (c - a + t * cubic)).to_pos2());
        }
    }
    if !closed {
        out.push(points[count - 1]);
    }
    out
}

/// Lines between landmarks and along the curves of a whole configuration.
pub fn figure(p: &Painter, at: &[Pos2], wire: Stroke, curve: Stroke) {
    for (i, stroke) in strokes().iter().enumerate() {
        let points: Vec<Pos2> = stroke.iter().map(|k| at[*k]).collect();
        if i < EDGES.len() {
            p.line(points, wire);
        } else {
            p.line(smooth(&points, false), curve);
        }
    }
}

/// The wireframe on a specimen: dark with a light rim, to be seen on black and on white.
/// Lines to missing landmarks are left out, and all end `gap` before the landmark. Only the
/// lines between the pairs of landmarks that `wanted` accepts.
pub fn wireframe(
    p: &Painter,
    at: &[Option<Pos2>],
    width: f32,
    gap: f32,
    wanted: impl Fn([usize; 2]) -> bool,
) {
    let end = |i: usize| at.get(i).copied().flatten();
    let lines: Vec<[Pos2; 2]> = EDGES
        .into_iter()
        .filter(|e| wanted(*e))
        .filter_map(|[a, b]| {
            let (a, b) = (end(a)?, end(b)?);
            let step = gap * (b - a).normalized();
            (a.distance(b) > 2.0 * gap).then_some([a + step, b - step])
        })
        .collect();
    let rim = Stroke::new(width + 1.75, Color32::from_white_alpha(150));
    for stroke in [rim, Stroke::new(width, DARK_ON_MOUNT)] {
        for l in &lines {
            p.line_segment(*l, stroke);
        }
    }
}

/// A curve on a specimen, through its points.
pub fn curve_on_mount(p: &Painter, points: &[Pos2], closed: bool, width: f32) {
    let points = smooth(points, closed);
    let rim = Stroke::new(width + 1.75, Color32::from_white_alpha(190));
    for stroke in [rim, Stroke::new(width, CURVE_ON_MOUNT)] {
        if closed {
            p.add(Shape::closed_line(points.clone(), stroke));
        } else {
            p.line(points.clone(), stroke);
        }
    }
}

/// A placed landmark, or a semi-landmark, on a specimen.
pub fn dot(p: &Painter, at: Pos2, radius: f32, color: Color32) {
    p.circle_filled(at, radius + 1.25, Color32::WHITE);
    p.circle_filled(at, radius, color);
}

/// Where a landmark is missing on a specimen: a broken ring.
pub fn missing_on_mount(p: &Painter, at: Pos2, radius: f32) {
    const DASHES: usize = 8;
    let casing = Stroke::new(3.5, Color32::WHITE);
    for stroke in [casing, Stroke::new(1.5, LANDMARK_ON_MOUNT)] {
        for i in 0..DASHES {
            let points = (0..=4).map(|k| {
                let turn = (i as f32 + 0.6 * k as f32 / 4.0) / DASHES as f32;
                at + radius * Vec2::angled(std::f32::consts::TAU * turn)
            });
            p.line(points.collect(), stroke);
        }
    }
}

/// The same beside text, where dashes would run together: an empty place.
pub fn empty_ring(p: &Painter, at: Pos2, color: Color32) {
    p.circle_stroke(at, 4.25, Stroke::new(1.5, color));
}

/// The sign of a group: its place in the order decides both form and colour.
pub fn marker(p: &Painter, group: usize, at: Pos2, r: f32, t: &Theme, rim: Color32) {
    let fill = t.groups[group.min(5)];
    let stroke = Stroke::new(1.0, rim);
    // Sizes that look the same, not that measure the same.
    let polygon = |points: &[(f32, f32)], k: f32| {
        let points = points.iter().map(|(x, y)| at + k * r * vec2(*x, *y));
        p.add(Shape::convex_polygon(points.collect(), fill, stroke));
    };
    match group {
        0 => {
            p.circle(at, r, fill, stroke);
        }
        1 => polygon(&[(0.0, -1.0), (0.95, 0.72), (-0.95, 0.72)], 1.18),
        2 => polygon(&[(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)], 0.88),
        3 => polygon(&[(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)], 1.22),
        4 => polygon(&[(0.0, 1.0), (-0.95, -0.72), (0.95, -0.72)], 1.18),
        _ => {
            for d in [vec2(1.05 * r, 0.0), vec2(0.0, 1.05 * r)] {
                p.line_segment([at - d, at + d], Stroke::new(0.6 * r, fill));
            }
        }
    }
}

/// Squared paper that was bent, on the ground of a specimen. Cells that have become smaller are
/// darker, the more the smaller; those that are folded over have no size and stay empty.
pub fn grid(p: &Painter, grid: &Grid, map: &Map, line: Stroke, shaded: bool) {
    let at = map.all(&grid.nodes);
    let [across, down] = grid.cells;
    let mut cells = Mesh::default();
    for (cell, area) in grid.area.iter().enumerate().filter(|_| shaded) {
        if !(0.0..0.985).contains(area) {
            continue;
        }
        let a = cell / across * (across + 1) + cell % across;
        let color = DARK_ON_MOUNT.gamma_multiply((1.1 * (1.0 - area)).min(0.35) as f32);
        let first = cells.vertices.len() as u32;
        for k in [a, a + 1, a + across + 1, a + across + 2] {
            cells.vertices.push(Vertex::untextured(at[k], color));
        }
        cells.add_triangle(first, first + 1, first + 2);
        cells.add_triangle(first + 1, first + 2, first + 3);
    }
    p.add(Shape::mesh(cells));
    for j in 0..=down {
        let row = j * (across + 1);
        p.line(smooth(&at[row..=row + across], false), line);
    }
    for i in 0..=across {
        let column: Vec<Pos2> = (0..=down).map(|j| at[j * (across + 1) + i]).collect();
        p.line(smooth(&column, false), line);
    }
}

/// A picture on a lattice of evenly spaced texture coordinates.
pub fn bent_picture(p: &Painter, grid: &Grid, map: &Map, texture: TextureId, tint: Color32) {
    let [across, down] = grid.cells;
    let mut mesh = Mesh::with_texture(texture);
    for (k, node) in grid.nodes.iter().enumerate() {
        let (i, j) = (k % (across + 1), k / (across + 1));
        mesh.vertices.push(Vertex {
            pos: map.to(*node),
            uv: pos2(i as f32 / across as f32, j as f32 / down as f32),
            color: tint,
        });
    }
    for j in 0..down {
        for i in 0..across {
            let a = (j * (across + 1) + i) as u32;
            let below = a + across as u32 + 1;
            mesh.add_triangle(a, a + 1, below);
            mesh.add_triangle(a + 1, below, below + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A specimen by its landmarks, its curves and the grid that takes the mean to it: in place of a
/// photograph, or to show how it differs from the mean. `shape` is a whole configuration in any
/// units; with landmarks missing there is no grid.
pub fn drawing(p: &Painter, study: &Study, shape: &[Option<[f64; 2]>], rect: Rect) {
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let placed: Vec<[f64; 2]> = shape.iter().copied().flatten().collect();
    if placed.len() < 2 {
        return;
    }
    let whole = (placed.len() == study.mean.len()).then(|| {
        let mut bent = study.grid(&placed, SQUARES);
        // Compared with the mean at the size of the specimen.
        let larger = points(&placed).centroid_size() / points(&study.mean).centroid_size();
        bent.area.iter_mut().for_each(|a| *a /= larger * larger);
        bent
    });
    let (low, high) = match &whole {
        Some(bent) => around(&bent.nodes, 0.0),
        None => around(&placed, 0.15),
    };
    let map = Map::fit(low, high, rect.shrink(0.03 * rect.width()), 1.0);
    let at: Vec<Option<Pos2>> = shape.iter().map(|s| s.map(|s| map.to(s))).collect();
    // Lines as heavy as the drawing is large.
    let k = (map.scale * points(&placed).centroid_size() / 300.0) as f32;
    let k = k.clamp(0.6, 1.4);
    let tiny = rect.width() < 48.0;
    if let Some(bent) = whole.filter(|_| !tiny) {
        let line = Stroke::new(k.min(1.0), Color32::from_white_alpha(89));
        grid(&p, &bent, &map, line, true);
    }
    for curve in curves(&at) {
        curve_on_mount(&p, &curve, false, 1.75 * k);
    }
    wireframe(&p, &at, 1.4 * k, 0.0, |_| true);
    for at in at[..LANDMARK_NAMES.len()]
        .iter()
        .flatten()
        .filter(|_| !tiny)
    {
        dot(&p, *at, 2.5 * k, LANDMARK_ON_MOUNT);
    }
}

/// The curves of a configuration, without points that are missing.
pub fn curves(at: &[Option<Pos2>]) -> Vec<Vec<Pos2>> {
    let curves = strokes().into_iter().skip(EDGES.len());
    curves
        .map(|c| c.iter().filter_map(|k| *at.get(*k)?).collect())
        .collect()
}

/// The ground of every specimen.
pub fn mount(p: &Painter, rect: Rect, radius: f32) {
    p.rect_filled(rect, radius, MOUNT);
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Rect, pos2};

    use super::crosses;

    #[test]
    fn a_line_crosses_a_rectangle_only_between_its_ends() {
        let rect = Rect::from_min_max(pos2(10.0, 10.0), pos2(30.0, 20.0));
        for (a, b, expected) in [
            (pos2(20.0, 0.0), pos2(20.0, 40.0), true),
            (pos2(40.0, 0.0), pos2(40.0, 40.0), false),
            (pos2(20.0, 30.0), pos2(20.0, 40.0), false),
            (pos2(0.0, 15.0), pos2(9.0, 15.0), false),
            (pos2(0.0, 15.0), pos2(12.0, 15.0), true),
            (pos2(0.0, 0.0), pos2(40.0, 30.0), true),
            (pos2(0.0, 30.0), pos2(12.0, 40.0), false),
            (pos2(15.0, 15.0), pos2(15.0, 15.0), true),
        ] {
            assert_eq!(crosses(rect, a, b), expected, "{a:?} {b:?}");
        }
    }
}
