//! Specimens without a picture or a model: their landmarks, their curves and the grid that takes
//! the mean to them.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use eframe::egui::epaint::{ClippedShape, Primitive};
use eframe::egui::layers::ShapeIdx;
use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke};
use glam::{Mat3, Quat, Vec3};
use modan3_core::warp::Grid;
use modan3_study::{Entry, Set, Study, around, eye_distance, points};

use crate::draw::{self, Map};
use crate::pictures::Ball;
use crate::state::State;
use crate::theme::LANDMARK_ON_MOUNT;

/// Squares of the deformation grid across a shape.
pub const SQUARES: usize = 16;

/// One specimen as it is drawn, in its own units or, from space, turned like the mean.
struct Sketch {
    version: u64,
    /// Landmarks, then the semi-landmarks of each open curve.
    at: Vec<Option<[f64; 2]>>,
    /// The landmarks alone, also those that nobody has named.
    marks: Vec<Option<[f64; 2]>>,
    grid: OnceCell<Option<Grid>>,
}

/// What was drawn last of one specimen in one size, as triangles: a full sheet has tens of
/// thousands of landmarks, too many to be cut into triangles in every frame.
struct Drawn {
    mesh: Arc<Mesh>,
    /// Where its upper left corner is.
    at: Pos2,
    /// The version of the specimen, the size of the texture with the round dots, and the pixels
    /// in a point.
    made_for: (u64, [usize; 2], f32),
    /// The frame that needed it last.
    used: u64,
}

/// So many are kept, and all that are on the screen.
const DRAWN: usize = 200;

/// Drawings of specimens, made once and again after a change.
#[derive(Default)]
pub struct Sketches {
    /// By set and specimen.
    kept: HashMap<(u64, usize), Sketch>,
    /// By set, specimen and size.
    drawn: HashMap<(u64, usize, [u32; 2]), Drawn>,
    /// The last one that was drawn turned like the mean.
    upright: Option<((u64, usize), Sketch)>,
}

impl Sketches {
    /// Drops those of sets that are gone.
    pub fn keep(&mut self, sets: &HashSet<u64>) {
        self.kept.retain(|k, _| sets.contains(&k.0));
        self.drawn.retain(|k, _| sets.contains(&k.0));
    }

    /// Draws a specimen of the chosen set into `rect`. Nothing if nothing of it is placed.
    pub fn draw(&mut self, p: &Painter, state: &State, item: usize, rect: Rect) {
        let set = state.set();
        let version = state.version(item);
        let now = p.ctx().cumulative_frame_nr();
        let atlas = p.ctx().fonts(|f| f.font_image_resolution());
        let made_for = (version, atlas, p.pixels_per_point());
        let key = (
            set.id,
            item,
            [rect.width(), rect.height()].map(f32::to_bits),
        );
        if self.drawn.get(&key).is_none_or(|d| d.made_for != made_for) {
            let sketch = self.kept.entry((set.id, item));
            let sketch = sketch.or_insert_with(|| Sketch::of(state, item, version));
            if sketch.version != version {
                *sketch = Sketch::of(state, item, version);
            }
            if self.drawn.len() >= DRAWN {
                self.drawn.retain(|_, d| d.used + 1 >= now);
            }
            let drawn = Drawn {
                mesh: Arc::new(triangles(p, rect, |p| sketch.draw(p, set, rect))),
                at: rect.min,
                made_for,
                used: now,
            };
            self.drawn.insert(key, drawn);
        }
        let Some(drawn) = self.drawn.get_mut(&key) else {
            return;
        };
        drawn.used = now;
        if drawn.at != rect.min {
            Arc::make_mut(&mut drawn.mesh).translate(rect.min - drawn.at);
            drawn.at = rect.min;
        }
        let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
        p.add(Shape::Mesh(drawn.mesh.clone()));
    }

    /// Draws a specimen as the analysis found it, turned like the mean.
    pub fn draw_upright(&mut self, p: &Painter, state: &State, item: usize, rect: Rect) {
        let set = state.set();
        let (Ok(study), Some(k)) = (&set.study, state.analysed(item)) else {
            return;
        };
        let key = (set.id, item);
        if self.upright.as_ref().is_none_or(|u| u.0 != key) {
            let at: Vec<_> = study.aligned[k].iter().copied().map(Some).collect();
            let sketch = Sketch {
                version: 0,
                marks: at[..set.landmarks.len()].to_vec(),
                at,
                grid: OnceCell::new(),
            };
            self.upright = Some((key, sketch));
        }
        if let Some((_, sketch)) = &self.upright {
            sketch.draw(p, set, rect);
        }
    }
}

/// What `draw` paints within `rect`, without painting it.
fn triangles(p: &Painter, rect: Rect, draw: impl FnOnce(&Painter)) -> Mesh {
    // Not `with_clip_rect`: what is scrolled out of sight now will be seen later.
    let own = Painter::new(p.ctx().clone(), p.layer_id(), rect);
    let first = own.add(Shape::Noop);
    draw(&own);
    let shapes: Vec<ClippedShape> = p.ctx().graphics_mut(|g| {
        let list = g.entry(p.layer_id());
        let end = list.next_idx();
        let mut out = Vec::with_capacity(end.0 - first.0);
        for i in first.0..end.0 {
            list.mutate_shape(ShapeIdx(i), |s| {
                let shape = std::mem::replace(&mut s.shape, Shape::Noop);
                out.push(ClippedShape { shape, ..s.clone() });
            });
        }
        out
    });
    let mut all = Mesh::default();
    for part in p.ctx().tessellate(shapes, p.pixels_per_point()) {
        if let Primitive::Mesh(mesh) = part.primitive {
            all.append(mesh);
        }
    }
    all
}

impl Sketch {
    fn of(state: &State, item: usize, version: u64) -> Self {
        let set = state.set();
        let entry = &set.entries[item];
        let (at, marks) = if set.solid() {
            let marks = turned(set, entry);
            (marks.clone(), marks)
        } else {
            let marks = entry.landmarks.iter();
            let marks = marks.map(|m| m.at().map(|[x, y, _]| [x, y]));
            (state.configuration(entry), marks.collect())
        };
        Self {
            version,
            at,
            marks,
            grid: OnceCell::new(),
        }
    }

    /// If all of the specimen is there to compare it with the mean.
    fn grid(&self, study: &Study) -> Option<Grid> {
        let all: Vec<[f64; 2]> = self.at.iter().copied().collect::<Option<_>>()?;
        study.grid_on(&all, SQUARES)
    }

    fn draw(&self, p: &Painter, set: &Set, rect: Rect) {
        let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
        let placed: Vec<[f64; 2]> = self
            .at
            .iter()
            .chain(&self.marks)
            .copied()
            .flatten()
            .collect();
        let tiny = rect.width() < 48.0;
        let study = set.study.as_ref().ok().filter(|_| !tiny);
        let grid = study.and_then(|s| self.grid.get_or_init(|| self.grid(s)).as_ref());
        let around = match grid {
            Some(grid) => around(&grid.nodes, 0.0),
            None => around(&placed, 0.15),
        };
        let Some(around) = around else { return };
        let map = Map::fit(around, rect.shrink(0.03 * rect.width()), 1.0);
        let at: Vec<Option<Pos2>> = self.at.iter().map(|s| s.map(|s| map.to(s))).collect();
        // Lines as heavy as the drawing is large.
        let spread = points(&placed).centroid_size() / (placed.len() as f64).sqrt();
        let k = ((map.scale * spread / 47.0) as f32).clamp(0.6, 1.4);
        if let Some(grid) = grid {
            let line = Stroke::new(k.min(1.0), Color32::from_white_alpha(89));
            draw::grid(&p, grid, &map, line, true);
        }
        for curve in draw::curves(set, &at) {
            draw::curve_on_mount(&p, &curve, false, 1.75 * k);
        }
        draw::wireframe(&p, &set.edges, &at, 1.4 * k, 0.0, |_| true);
        // As small as a letter the lines are enough, if there are any.
        if tiny && !set.edges.is_empty() {
            return;
        }
        let factor = if tiny {
            0.4
        } else {
            draw::crowded(self.marks.len())
        };
        for at in self.marks.iter().flatten() {
            draw::small_dot(&p, map.to(*at), 2.5 * k, LANDMARK_ON_MOUNT, factor);
        }
    }
}

/// The landmarks of a specimen in space from where the mean is seen best, or from its front if
/// there is no mean.
fn turned(set: &Set, entry: &Entry) -> Vec<Option<[f64; 2]>> {
    let turn = side(set, entry);
    let flat = |at: [f64; 3]| {
        let at = turn * Vec3::from_array(at.map(|v| v as f32));
        [f64::from(at.x), -f64::from(at.y)]
    };
    // Around the middle, or small shapes far from the origin would lose their digits.
    let middle = ball(entry).centre;
    (entry.landmarks.iter())
        .map(|m| m.at().map(|at| flat([0, 1, 2].map(|k| at[k] - middle[k]))))
        .collect()
}

/// Around the landmarks. The radius is 0 if they lie at one place or if there are none.
pub fn ball(entry: &Entry) -> Ball {
    let placed = || entry.landmarks.iter().filter_map(|m| m.at());
    let end =
        |k: usize, start: f64, pick: fn(f64, f64) -> f64| placed().map(|p| p[k]).fold(start, pick);
    let ends = [0, 1, 2].map(|k| {
        let (low, high) = (
            end(k, f64::INFINITY, f64::min),
            end(k, f64::NEG_INFINITY, f64::max),
        );
        if low <= high { [low, high] } else { [0.0; 2] }
    });
    let centre = ends.map(|[low, high]| 0.5 * low + 0.5 * high);
    let far = placed().map(|p| {
        let squares = [0, 1, 2].map(|k| (p[k] - centre[k]).powi(2));
        squares.iter().sum::<f64>().sqrt()
    });
    let radius = far.fold(0.0, f64::max);
    Ball {
        centre,
        radius,
        eye: eye_distance(ends.map(|[low, high]| high - low), radius),
    }
}

/// How to turn a specimen in space so that it lies like the mean when it is drawn. Some of its
/// landmarks may be missing.
pub fn side(set: &Set, entry: &Entry) -> Quat {
    let turn = set
        .study
        .as_ref()
        .ok()
        .and_then(|s| s.turn(&entry.landmarks));
    turn.map_or(Quat::IDENTITY, |[right, down, away]| {
        // For the camera y points up and z to the viewer.
        let rows = [(right, 1.0), (down, -1.0), (away, -1.0)]
            .map(|(row, sign)| sign * Vec3::from_array(row.map(|v| v as f32)));
        Quat::from_mat3(&Mat3::from_cols_array_2d(&rows.map(|r| r.to_array())).transpose())
    })
}

#[cfg(test)]
mod tests {
    use modan3_study::Mark;

    use super::*;

    #[test]
    fn a_specimen_from_space_is_drawn_like_the_mean() {
        let set = &modan3_study::demo()[2];
        let study = set.study.as_ref().unwrap();
        let shape = |at: &[[f64; 2]]| {
            let at = points(at);
            let (c, size) = (at.centroid(), at.centroid_size());
            let moved = at.iter().map(|p| [0, 1].map(|k| (p[k] - c[k]) / size));
            moved.collect::<Vec<_>>()
        };
        for (entry, aligned) in set.entries.iter().zip(&study.aligned) {
            // However it lay in its file.
            let mut entry = entry.clone();
            for m in &mut entry.landmarks {
                if let Mark::At([x, y, z]) = m {
                    *m = Mark::At([*z + 100.0, *x, *y]);
                }
            }
            let at: Vec<[f64; 2]> = turned(set, &entry).into_iter().flatten().collect();
            for (a, b) in shape(&at).iter().zip(shape(aligned)) {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 0.02, "{a:?} {b:?}");
            }
        }
    }
}
