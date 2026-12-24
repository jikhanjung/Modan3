//! The comparison of the shapes in a set.

use modan3_core::pca::Pca;
use modan3_core::plot;
use modan3_core::procrustes::{gpa, rotation};
use modan3_core::shape::{Points, ShapeMatrix};
use modan3_core::warp::{Grid, Warp};

use crate::{Mark, Region, Set, around, points};

/// Shapes of models are compared in space and drawn from the side where the mean is widest.
#[derive(Debug, Clone)]
pub struct Study {
    /// The specimens in the analysis, those that are complete, as indices into the entries.
    pub analysed: Vec<usize>,
    /// Their superimposed shapes in the same order, as they are drawn: landmarks, then the
    /// semi-landmarks of each open curve.
    pub aligned: Vec<Vec<[f64; 2]>>,
    pub mean: Vec<[f64; 2]>,
    /// At least two components.
    pub pca: Pca,
    /// False if the shapes were still moving when the superimposition was given up.
    settled: bool,
    dimension: usize,
    landmarks: usize,
    shapes: Vec<Vec<f64>>,
}

/// The shape at a position in the plot, and what is worth knowing about it.
#[derive(Debug, Clone)]
pub struct At {
    /// As it is drawn.
    pub shape: Vec<[f64; 2]>,
    /// Procrustes distance from the mean, before any exaggeration.
    pub distance: f64,
    /// Indices into the entries with their distances, nearest first.
    pub nearest: Vec<(usize, f64)>,
    /// Landmarks with their distances from the mean, farthest first.
    pub moved: Vec<(usize, f64)>,
}

/// More semi-landmarks than this make a grid slow and not better.
const KNOTS: usize = 150;

impl Study {
    /// An error is for the user.
    pub(crate) fn of(set: &Set) -> Result<Self, String> {
        let points = set.landmarks.len() + set.counts().iter().sum::<usize>();
        if set.entries.is_empty() {
            return Err("표본이 없습니다.".to_owned());
        }
        if points == 0 {
            return Err("랜드마크를 정하지 않은 자료입니다.".to_owned());
        }
        if points < 3 {
            return Err("형상을 비교하려면 랜드마크가 3개 이상 있어야 합니다.".to_owned());
        }
        let complete: Vec<(usize, Points)> = (set.entries.iter().enumerate())
            .filter_map(|(i, e)| Some((i, set.configuration(e)?)))
            // One whose points all lie at one place has no shape.
            .filter(|(_, c)| gpa(std::slice::from_ref(c)).is_ok())
            .collect();
        if complete.len() < 3 {
            return Err(format!(
                "모두 찍은 표본이 {}개입니다. 3개부터 형상을 비교할 수 있습니다.",
                complete.len()
            ));
        }
        let (analysed, configurations): (Vec<_>, Vec<_>) = complete.into_iter().unzip();
        let failed = |e: modan3_core::Error| format!("형상을 비교하지 못했습니다. ({e})");
        let gpa = gpa(&configurations).map_err(failed)?;
        let mut shapes: Vec<Vec<f64>> = (gpa.aligned.iter()).map(|a| a.coords().to_vec()).collect();
        if set.solid() {
            let view = widest(&gpa.mean).ok_or("랜드마크가 모두 한 줄에 있습니다.")?;
            for shape in &mut shapes {
                for p in shape.as_chunks_mut::<3>().0 {
                    *p = view.map(|axis| (0..3).map(|k| axis[k] * p[k]).sum());
                }
            }
        }
        let rows = ShapeMatrix::from_rows(shapes.iter().map(Vec::as_slice)).map_err(failed)?;
        let pca = Pca::fit(&rows).map_err(|_| "표본의 형상이 모두 같습니다.")?;
        if pca.components.len() < 2 {
            return Err("형상의 차이가 한 방향뿐이라 산점도를 그릴 수 없습니다.".to_owned());
        }
        Ok(Self {
            aligned: shapes.iter().map(|s| drawn(s, set.dimension)).collect(),
            mean: drawn(&pca.mean, set.dimension),
            settled: gpa.converged,
            dimension: set.dimension,
            landmarks: set.landmarks.len(),
            analysed,
            pca,
            shapes,
        })
    }

    /// What the user should know about the result, as a sentence.
    pub fn caution(&self) -> Option<&'static str> {
        let words = "형상을 겹치는 계산이 수렴하지 않아 결과가 조금 부정확합니다.";
        (!self.settled).then_some(words)
    }

    /// Whether shapes lie in the plane, so that grids and photographs can be bent to them.
    pub fn flat(&self) -> bool {
        self.dimension == 2
    }

    /// Position of an analysed specimen in the plot of two components.
    pub fn score(&self, analysed: usize, axes: [usize; 2]) -> [f64; 2] {
        axes.map(|k| self.pca.scores[analysed].get(k).copied().unwrap_or(0.0))
    }

    /// The shape at a position in the plot of two components; the others are 0.
    pub fn at(&self, axes: [usize; 2], position: [f64; 2]) -> At {
        let mut scores = vec![0.0; self.pca.components.len()];
        for (axis, value) in axes.into_iter().zip(position) {
            if let Some(score) = scores.get_mut(axis) {
                *score = value;
            }
        }
        self.describe(&self.pca.shape_at(&scores))
    }

    /// The same for an analysed specimen itself, with all its components.
    pub fn of_specimen(&self, analysed: usize) -> At {
        self.describe(&self.shapes[analysed])
    }

    fn describe(&self, shape: &[f64]) -> At {
        let d = self.dimension;
        let mean = &self.pca.mean;
        let mut nearest: Vec<(usize, f64)> = (self.analysed.iter().zip(&self.shapes))
            .map(|(&i, other)| (i, distance(shape, other)))
            .collect();
        nearest.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut moved: Vec<(usize, f64)> = (0..self.landmarks)
            .map(|i| (i, d * i..d * (i + 1)))
            .map(|(i, own)| (i, distance(&shape[own.clone()], &mean[own])))
            .collect();
        moved.sort_by(|a, b| b.1.total_cmp(&a.1));
        At {
            distance: distance(shape, mean),
            nearest,
            moved,
            shape: drawn(shape, d),
        }
    }

    /// The directions in which a specimen in space is seen like the mean is drawn: right, down
    /// and away from the viewer. Landmarks may be missing. `None` if there are fewer than 3.
    pub fn turn(&self, landmarks: &[Mark]) -> Option<[[f64; 3]; 3]> {
        if self.flat() {
            return None;
        }
        let known = landmarks.iter().zip(self.pca.mean.as_chunks::<3>().0);
        let known = known.filter_map(|(m, mean)| Some((m.at()?, *mean)));
        let (own, mean): (Vec<_>, Vec<_>) = known.unzip();
        if own.len() < 3 {
            return None;
        }
        let [own, mean] = [own, mean].map(|p| Points::new(3, p.concat()));
        rotation(&own.ok()?, &mean.ok()?).ok()
    }

    /// A shape with its difference from the mean multiplied.
    pub fn exaggerated(&self, shape: &[[f64; 2]], factor: f64) -> Vec<[f64; 2]> {
        (shape.iter().zip(&self.mean))
            .map(|(s, m)| [0, 1].map(|k| m[k] + factor * (s[k] - m[k])))
            .collect()
    }

    /// The mean on squared paper, bent to a shape. Square cells, `across` of them. `None` for
    /// shapes in space and for landmarks that all lie on one line.
    pub fn grid(&self, to: &[[f64; 2]], across: usize) -> Option<Grid> {
        // What lies farther out is extrapolated from landmarks that are not there.
        let [low, high] = around(&self.mean, 0.15)?;
        let step = (high[0] - low[0]) / across as f64;
        let down = ((high[1] - low[1]) / step).ceil() as usize;
        let high = [high[0], low[1] + step * down as f64];
        self.bent(&self.mean, to, [low, high], [across, down])
    }

    /// The same bent to a specimen where it lies, on its picture. Cells that grew only
    /// because the specimen is larger than the mean count as unchanged.
    pub fn grid_on(&self, placed: &[[f64; 2]], across: usize) -> Option<Grid> {
        let mut grid = self.grid(placed, across)?;
        let larger = points(placed).centroid_size() / points(&self.mean).centroid_size();
        for area in &mut grid.area {
            *area /= larger * larger;
        }
        Some(grid)
    }

    /// Part of a picture bent to a shape: corners of a lattice over the part, whose texture
    /// coordinates are simply even. `placed` is the specimen on the picture.
    pub fn draped(
        &self,
        placed: &[[f64; 2]],
        part: Region,
        to: &[[f64; 2]],
        cells: [usize; 2],
    ) -> Option<Grid> {
        self.bent(placed, to, part, cells)
    }

    fn bent(
        &self,
        from: &[[f64; 2]],
        to: &[[f64; 2]],
        on: Region,
        cells: [usize; 2],
    ) -> Option<Grid> {
        if !self.flat() || from.len() != to.len() {
            return None;
        }
        let warp = warp(from, to, self.landmarks)?;
        warp.grid(on[0], on[1], cells).ok()
    }

    /// Where every landmark should be on a picture, going by the mean and by the landmarks and
    /// semi-landmarks that are there. `None` if they are too few.
    pub fn expected(&self, placed: &[Option<[f64; 2]>]) -> Option<Vec<[f64; 2]>> {
        if !self.flat() {
            return None;
        }
        let known = self.mean.iter().zip(placed);
        let (mean, here): (Vec<_>, Vec<_>) = known.filter_map(|(m, a)| Some((*m, (*a)?))).unzip();
        if here.len() < 3 {
            return None;
        }
        let all = &self.mean[..self.landmarks];
        if !spread(&mean, all) {
            return similar(&mean, &here, all);
        }
        let landmarks = placed.iter().take(self.landmarks).flatten().count();
        let there = warp(&mean, &here, landmarks)?.apply(&points(all)).ok()?;
        Some(there.iter().map(|p| [p[0], p[1]]).collect())
    }

    /// Around the given specimens, as positions in `analysed`, in the plot of two components.
    pub fn hull(&self, members: &[usize], axes: [usize; 2]) -> Vec<[f64; 2]> {
        let at: Vec<[f64; 2]> = members.iter().map(|&i| self.score(i, axes)).collect();
        plot::convex_hull(&at).into_iter().map(|i| at[i]).collect()
    }
}

/// Takes landmarks, which come first, and semi-landmarks to their new places. Where a curve ends on
/// a landmark or on another curve before, it ends there afterwards too. No deformation takes one
/// place to two, and hardly anyone hits the end of a curve exactly.
fn warp(from: &[[f64; 2]], to: &[[f64; 2]], landmarks: usize) -> Option<Warp> {
    let size = points(from).centroid_size();
    // A few pixels on a photograph, however many points there are.
    let beside = 0.02 * size / (from.len() as f64).sqrt();
    let mut kept: Vec<usize> = Vec::with_capacity(from.len());
    for i in 0..from.len() {
        // Two landmarks so close together are still two.
        let near = if i < landmarks { 1e-6 * size } else { beside };
        let same = |j: &usize| (0..2).all(|k| (from[*j][k] - from[i][k]).abs() <= near);
        if !kept.iter().any(same) {
            kept.push(i);
        }
    }
    // Others on the same curve stand in for a semi-landmark, but nothing for a landmark.
    let semi = kept.split_off(kept.partition_point(|i| *i < landmarks));
    kept.extend(semi.iter().step_by(semi.len().div_ceil(KNOTS).max(1)));
    let [from, to] = [from, to].map(|all| {
        let some: Vec<_> = kept.iter().map(|i| all[*i]).collect();
        points(&some)
    });
    Warp::new(&from, &to).ok()
}

/// Whether some points spread at least half as far as all do across the line along which they lie.
/// If not, a deformation that follows them stretches that direction without any limit.
fn spread(some: &[[f64; 2]], all: &[[f64; 2]]) -> bool {
    let middle = points(some).centroid();
    let from = |p: &[f64; 2]| [p[0] - middle[0], p[1] - middle[1]];
    let (mut level, mut slanting) = (0.0, 0.0);
    for [x, y] in some.iter().map(from) {
        level += x * x - y * y;
        slanting += 2.0 * x * y;
    }
    let (sin, cos) = (slanting.atan2(level) / 2.0).sin_cos();
    let across = |p: &[[f64; 2]]| {
        let squares = p.iter().map(from).map(|[x, y]| (cos * y - sin * x).powi(2));
        (squares.sum::<f64>() / p.len() as f64).sqrt()
    };
    across(some) > 0.5 * across(all)
}

/// Only moves, turns and scales points, as it takes `from` closest to `to`. `None` if `from` is one
/// place.
fn similar(from: &[[f64; 2]], to: &[[f64; 2]], all: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let [a, b] = [from, to].map(|p| points(p).centroid());
    let (mut along, mut across, mut size) = (0.0, 0.0, 0.0);
    for (p, q) in from.iter().zip(to) {
        let ([x, y], [u, v]) = ([p[0] - a[0], p[1] - a[1]], [q[0] - b[0], q[1] - b[1]]);
        along += x * u + y * v;
        across += x * v - y * u;
        size += x * x + y * y;
    }
    let (along, across) = (along / size, across / size);
    let there = all.iter().map(|p| {
        let [x, y] = [p[0] - a[0], p[1] - a[1]];
        [b[0] + along * x - across * y, b[1] + across * x + along * y]
    });
    (along.is_finite() && across.is_finite()).then(|| there.collect())
}

/// The directions of the screen (right, down, away from the viewer) in which a shape shows
/// most, turned as little as possible from how a model is seen first. `None` for a line.
fn widest(mean: &Points) -> Option<[[f64; 3]; 3]> {
    let rows = ShapeMatrix::from_rows(mean.iter()).ok()?;
    let axes = Pca::fit(&rows).ok()?.components;
    let [a, b] = [0, 1].map(|i| axes.get(i).map(|v| [v[0], v[1], v[2]]));
    let (a, b) = (a?, b?);
    let back = |v: [f64; 3]| v.map(|c| -c);
    let mut best: Option<(f64, [[f64; 3]; 3])> = None;
    for (right, down) in [(a, b), (b, a)] {
        for right in [right, back(right)] {
            for down in [down, back(down)] {
                // Never a mirror image.
                let away = [0, 1, 2].map(|k| {
                    let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                    right[i] * down[j] - right[j] * down[i]
                });
                let like = right[0] - down[1] - away[2];
                if best.is_none_or(|(most, _)| like > most) {
                    best = Some((like, [right, down, away]));
                }
            }
        }
    }
    best.map(|b| b.1)
}

fn drawn(shape: &[f64], dimension: usize) -> Vec<[f64; 2]> {
    shape
        .chunks_exact(dimension)
        .map(|p| [p[0], p[1]])
        .collect()
}

fn distance(a: &[f64], b: &[f64]) -> f64 {
    let squares = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b));
    squares.sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entry, Mark, demo};

    #[test]
    fn a_specimen_is_nearest_to_itself() {
        let photos = &demo()[1];
        let study = photos.study.as_ref().unwrap();
        let at = study.of_specimen(5);
        assert_eq!(at.nearest[0], (study.analysed[5], 0.0));
        assert!(at.moved[0].1 >= at.moved[17].1);
        // Two components show most of it, but not all.
        let flat = study.at([0, 1], study.score(5, [0, 1]));
        assert!((flat.distance - at.distance).abs() < 0.05);
        assert!(study.exaggerated(&at.shape, 0.0) == study.mean);
    }

    #[test]
    fn grids_and_photographs_can_be_bent() {
        let photos = &demo()[1];
        let study = photos.study.as_ref().unwrap();
        for i in 0..study.analysed.len() {
            let grid = study.grid(&study.aligned[i], 16).unwrap();
            assert!(grid.area.iter().all(|a| *a > 0.0), "{i}");
        }
        let entry = &photos.entries[0];
        let placed = drawn(photos.configuration(entry).unwrap().coords(), 2);
        let on = study.grid_on(&placed, 14).unwrap();
        let mean = on.area.iter().sum::<f64>() / on.area.len() as f64;
        assert!((mean - 1.0).abs() < 0.1, "{mean}");
        let part = entry.region(0.15).unwrap();
        let sheet = study.draped(&placed, part, &study.aligned[20], [18, 22]);
        assert_eq!(sheet.unwrap().nodes.len(), 19 * 23);
        assert!(
            study
                .draped(&placed[1..], part, &study.aligned[20], [18, 22])
                .is_none()
        );

        let mut some: Vec<_> = placed.iter().copied().map(Some).collect();
        some[17] = None;
        let there = study.expected(&some).unwrap();
        let gap = |i: usize| (there[i][0] - placed[i][0]).hypot(there[i][1] - placed[i][1]);
        assert_eq!(there.len(), photos.landmarks.len());
        assert!(gap(17) < 30.0 && gap(4) < 1e-6);
        assert!(study.expected(&some[..2]).is_none());
    }

    /// In the mean a curve ends on a landmark. On a specimen it does so only nearly.
    #[test]
    fn a_landmark_beside_the_end_of_its_curve_is_no_obstacle() {
        let mut photos = demo().remove(1);
        for e in &mut photos.entries {
            if let (Mark::At([x, y, _]), [start, ..]) = (e.landmarks[0], &mut e.traces[0][..]) {
                *start = [x, y];
            }
        }
        let study = Study::of(&photos).unwrap();
        let same = |a: &[f64; 2], b: &[f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6;
        let (first, last) = (0, photos.landmarks.len());
        assert!(same(&study.mean[first], &study.mean[last]));
        let placed = photos.configuration(&photos.entries[0]).unwrap();
        let mut placed = drawn(placed.coords(), 2);
        placed[last][0] += 3.0;
        let grid = study.grid_on(&placed, 14).unwrap();
        assert!(grid.area.iter().all(|a| a.is_finite()));
        let mut some: Vec<_> = placed.iter().copied().map(Some).collect();
        some[5] = None;
        let there = study.expected(&some).unwrap();
        assert!(same(&there[first], &placed[first]));
        let part = photos.entries[0].region(0.15).unwrap();
        assert!(study.draped(&placed, part, &study.mean, [4, 4]).is_some());
    }

    /// People begin with the landmarks on the midline, and these say nothing about the sides.
    #[test]
    fn landmarks_on_one_line_do_not_send_the_others_far_away() {
        let photos = &demo()[1];
        let study = photos.study.as_ref().unwrap();
        for known in [&[0, 1, 2][..], &[0, 2, 17], &[0, 1, 17], &[0, 7, 8]] {
            for &i in &study.analysed {
                let placed = photos.configuration(&photos.entries[i]).unwrap();
                let placed = drawn(placed.coords(), 2);
                let mut some = vec![None; placed.len()];
                for &k in known {
                    some[k] = Some(placed[k]);
                }
                let there = study.expected(&some).unwrap();
                for (a, b) in there.iter().zip(&placed) {
                    let gap = (a[0] - b[0]).hypot(a[1] - b[1]);
                    assert!(gap < 150.0, "{i} with {known:?}: {gap}");
                }
            }
        }
        // A quarter turn to the right and twice as large.
        let (from, to) = ([[0.0; 2], [1.0, 0.0]], [[5.0; 2], [5.0, 7.0]]);
        let [x, y] = similar(&from, &to, &[[2.0, 1.0]]).unwrap()[0];
        assert!((x - 3.0).abs() < 1e-9 && (y - 9.0).abs() < 1e-9, "{x} {y}");
        assert!(similar(&to[..1], &from[..1], &to).is_none());
    }

    /// Only semi-landmarks have others beside them that move in the same way.
    #[test]
    fn a_grid_follows_every_landmark_however_many_points_there_are() {
        let mut photos = demo().remove(1);
        (photos.curves[0].count, photos.curves[1].count) = (300, 200);
        let study = Study::of(&photos).unwrap();
        for i in 0..photos.landmarks.len() {
            let mut to = study.mean.clone();
            to[i][0] += 0.01;
            let warp = warp(&study.mean, &to, photos.landmarks.len()).unwrap();
            let there = warp.apply(&points(&study.mean[i..=i])).unwrap();
            assert!((there.coords()[0] - to[i][0]).abs() < 1e-9, "{i}");
        }
    }

    /// Nobody begins a curve exactly on its landmark, and that must not look like a change of shape.
    #[test]
    fn a_curve_that_begins_beside_its_landmark_folds_no_grid() {
        let mut photos = demo().remove(1);
        for (i, e) in photos.entries.iter_mut().enumerate() {
            if let (Mark::At([x, y, _]), [start, ..]) = (e.landmarks[7], &mut e.traces[0][..]) {
                let off = |k: f64| 4.0 * (k * i as f64).sin();
                *start = [x + off(2.4), y + off(1.7)];
            }
        }
        let study = Study::of(&photos).unwrap();
        for (i, shape) in study.aligned.iter().enumerate() {
            let grid = study.grid(shape, 16).unwrap();
            assert!(grid.area.iter().all(|a| *a > 0.0), "{i}");
        }
    }

    /// Whichever way a scan lies, its shapes are not mirrored and stand as in the scan.
    #[test]
    fn models_are_compared_in_space() {
        let scans = &demo()[2];
        let study = scans.study.as_ref().unwrap();
        assert!(!study.flat() && study.analysed.len() == 6);
        assert!(study.grid(&study.mean, 9).is_none());
        // Front end above the back end, left landmarks at the left.
        let (front, back) = (study.mean[0], study.mean[17]);
        assert!(front[1] < back[1] - 0.2, "{front:?} {back:?}");
        assert!(study.mean[7][0] < study.mean[8][0] - 0.2);
        let mut marks = scans.entries[3].landmarks.clone();
        let size = scans.entries[3].size().unwrap() / scans.entries[3].scale;
        let from = |at: [f64; 3], turn: &[[f64; 3]; 3], k: usize| -> f64 {
            (0..3).map(|i| turn[k][i] * at[i] / size).sum()
        };
        let all = study.turn(&marks).unwrap();
        for i in 1..marks.len() {
            let [a, b] = [i, 0].map(|i| (marks[i].at().unwrap(), study.aligned[3][i]));
            for k in 0..2 {
                let own = from(a.0, &all, k) - from(b.0, &all, k);
                assert!((own - (a.1[k] - b.1[k])).abs() < 0.02, "{i}");
            }
        }
        // Nearly the same with a few of them.
        marks[4..].fill(Mark::Absent);
        let some = study.turn(&marks).unwrap();
        for (a, b) in all.iter().flatten().zip(some.iter().flatten()) {
            assert!((a - b).abs() < 0.2, "{all:?} {some:?}");
        }
        marks[2..].fill(Mark::Open);
        assert!(study.turn(&marks).is_none());
        let whole = study.of_specimen(3).distance;
        let flat: f64 = (study.aligned[3].iter().zip(&study.mean))
            .map(|(a, m)| (a[0] - m[0]).powi(2) + (a[1] - m[1]).powi(2))
            .sum();
        assert!(flat.sqrt() < whole);

        // Lying on its side: the same analysis.
        let mut turned = scans.clone();
        for e in &mut turned.entries {
            for m in &mut e.landmarks {
                if let Mark::At([x, y, z]) = m {
                    *m = Mark::At([*z, *x, *y]);
                }
            }
        }
        let other = Study::of(&turned).unwrap();
        for (a, b) in study.pca.eigenvalues.iter().zip(&other.pca.eigenvalues) {
            assert!((a - b).abs() < 1e-9);
        }
    }

    #[test]
    fn the_reason_is_given_if_shapes_cannot_be_compared() {
        let mut set = demo().remove(1);
        let why = |set: &Set| Study::of(set).unwrap_err();
        set.entries.truncate(3);
        assert!(why(&set).contains("2개"), "the third is unfinished");
        let same = set.entries[0].clone();
        set.entries = vec![same.clone(), same.clone(), same];
        assert!(why(&set).contains("같습니다"));
        // One with all landmarks at one place does not spoil the others.
        let mut set = demo().remove(1);
        set.entries[0].landmarks.fill(Mark::At([3.0, 3.0, 0.0]));
        set.entries[0].traces = vec![vec![[3.0, 3.0]; 4]; 3];
        assert_eq!(Study::of(&set).unwrap().analysed.len(), 56);
        set.entries = vec![Entry::new("e")];
        set.landmarks.clear();
        set.curves.clear();
        assert!(why(&set).contains("정하지 않은"));
        set.entries.clear();
        assert!(why(&set).contains("표본이 없습니다"));
    }
}
