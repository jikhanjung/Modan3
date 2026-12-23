//! What the prototypes show: a data set of the invented specimens and its analysis. Both
//! windows get every number and every shape from here, so they differ only in how they draw.

use modan3_core::curve::{CurveSpec, with_semilandmarks};
use modan3_core::pca::Pca;
use modan3_core::plot;
use modan3_core::procrustes::gpa;
use modan3_core::shape::Points;
use modan3_core::warp::{Grid, Warp};

use crate::{EDGES, Form, LANDMARK_NAMES, Specimen, points, specimens};

/// Width and height of the photographs.
pub const PICTURE: [usize; 2] = [900, 1100];

/// Name and number of semi-landmarks of each curve. They follow the landmarks in every shape.
/// Even numbers: with an odd one the middle semi-landmark lies almost on the landmark at the
/// middle of the edge, and two points so close that move apart fold every deformation grid.
pub const CURVES: [(&str, usize); 2] = [("머리 앞 가장자리", 14), ("꼬리 뒤 가장자리", 8)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Photograph,
    /// As after importing a TPS file without its pictures.
    LandmarksOnly,
}

pub struct Entry {
    pub name: String,
    /// Index into [`crate::GROUPS`].
    pub group: usize,
    pub locality: &'static str,
    pub kind: Kind,
    pub form: Form,
    /// `None` is still to be placed.
    pub landmarks: Vec<Option<[f64; 2]>>,
    /// As traced, for each of [`CURVES`].
    pub traces: Vec<Vec<[f64; 2]>>,
}

impl Entry {
    pub fn placed(&self) -> usize {
        self.landmarks.iter().flatten().count()
    }

    /// In pixels. `None` until every landmark is placed, since it would not be comparable.
    pub fn centroid_size(&self) -> Option<f64> {
        let all: Option<Vec<[f64; 2]>> = self.landmarks.iter().copied().collect();
        Some(points(&all?).centroid_size())
    }

    /// Landmarks and semi-landmarks, if the specimen is complete.
    pub fn configuration(&self) -> Option<Points> {
        let all: Option<Vec<[f64; 2]>> = self.landmarks.iter().copied().collect();
        let traces: Vec<Points> = self.traces.iter().map(|t| points(t)).collect();
        let curves: Vec<CurveSpec> = traces
            .iter()
            .zip(CURVES)
            .map(|(trace, (_, count))| CurveSpec {
                trace,
                count,
                closed: false,
            })
            .collect();
        with_semilandmarks(&points(&all?), &curves).ok()
    }
}

/// The shape at a position in the plot, and what is worth knowing about it.
pub struct At {
    /// Landmarks, then the semi-landmarks of each curve.
    pub shape: Vec<[f64; 2]>,
    /// Procrustes distance from the mean, before any exaggeration.
    pub distance: f64,
    /// Indices into [`Study::entries`] with their distances, nearest first.
    pub nearest: Vec<(usize, f64)>,
    /// Landmarks with their distances from the mean, farthest first.
    pub moved: Vec<(usize, f64)>,
}

pub struct Study {
    pub entries: Vec<Entry>,
    /// The specimens in the analysis: those that are complete.
    pub analysed: Vec<usize>,
    /// Their superimposed shapes, in the same order.
    pub aligned: Vec<Vec<[f64; 2]>>,
    pub pca: Pca,
    pub mean: Vec<[f64; 2]>,
}

impl Study {
    pub fn new() -> Self {
        let entries: Vec<Entry> = specimens().into_iter().enumerate().map(entry).collect();
        let complete: Vec<(usize, Points)> = entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| Some((i, e.configuration()?)))
            .collect();
        let shapes: Vec<Points> = complete.iter().map(|c| c.1.clone()).collect();
        let gpa = gpa(&shapes).expect("the specimens can be superimposed");
        // Upright on the screen: the photographs differ by a few degrees around 0.
        let pca = Pca::fit(&gpa.shape_matrix().expect("a matrix")).expect("they differ");
        Self {
            analysed: complete.iter().map(|c| c.0).collect(),
            aligned: gpa.aligned.iter().map(pairs).collect(),
            mean: pairs(&Points::new(2, pca.mean.clone()).expect("finite")),
            pca,
            entries,
        }
    }

    /// Position of an analysed specimen in the plot of two components.
    pub fn score(&self, analysed: usize, axes: [usize; 2]) -> [f64; 2] {
        axes.map(|k| self.pca.scores[analysed][k])
    }

    /// The shape at a position in the plot of two components; the others are 0.
    pub fn at(&self, axes: [usize; 2], position: [f64; 2]) -> At {
        let mut scores = vec![0.0; self.pca.components.len()];
        for (axis, value) in axes.into_iter().zip(position) {
            scores[axis] = value;
        }
        self.describe(self.pca.shape_at(&scores).as_chunks().0.to_vec())
    }

    /// The same for an analysed specimen itself, with all its components.
    pub fn of_specimen(&self, analysed: usize) -> At {
        self.describe(self.aligned[analysed].clone())
    }

    fn describe(&self, shape: Vec<[f64; 2]>) -> At {
        let mut nearest: Vec<(usize, f64)> = self
            .analysed
            .iter()
            .zip(&self.aligned)
            .map(|(&i, other)| (i, distance(&shape, other)))
            .collect();
        nearest.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut moved: Vec<(usize, f64)> = (0..LANDMARK_NAMES.len())
            .map(|i| (i, distance(&shape[i..=i], &self.mean[i..=i])))
            .collect();
        moved.sort_by(|a, b| b.1.total_cmp(&a.1));
        At {
            distance: distance(&shape, &self.mean),
            nearest,
            moved,
            shape,
        }
    }

    /// A shape with its difference from the mean multiplied.
    pub fn exaggerated(&self, shape: &[[f64; 2]], factor: f64) -> Vec<[f64; 2]> {
        shape
            .iter()
            .zip(&self.mean)
            .map(|(s, m)| [0, 1].map(|k| m[k] + factor * (s[k] - m[k])))
            .collect()
    }

    /// The mean on squared paper, bent to a shape. Square cells, `across` of them.
    pub fn grid(&self, to: &[[f64; 2]], across: usize) -> Grid {
        // What lies farther out is extrapolated from landmarks that are not there.
        let (low, high) = around(&self.mean, 0.15);
        let step = (high[0] - low[0]) / across as f64;
        let down = ((high[1] - low[1]) / step).ceil() as usize;
        let high = [high[0], low[1] + step * down as f64];
        Warp::new(&points(&self.mean), &points(to))
            .and_then(|w| w.grid(low, high, [across, down]))
            .expect("the mean spans the plane")
    }

    /// The photograph of an entry bent to a shape: corners of a lattice over the whole
    /// picture, whose texture coordinates are simply even. Use it with [`Form::cutout`].
    /// `None` for a specimen without a photograph or with landmarks missing.
    pub fn draped(&self, entry: usize, to: &[[f64; 2]], cells: [usize; 2]) -> Option<Grid> {
        let entry = &self.entries[entry];
        if entry.kind != Kind::Photograph {
            return None;
        }
        let high = PICTURE.map(|v| v as f64);
        Warp::new(&entry.configuration()?, &points(to))
            .and_then(|w| w.grid([0.0; 2], high, cells))
            .ok()
    }

    /// The members of a group, or of a locality, in the plot of two components.
    pub fn hull(&self, members: &[usize], axes: [usize; 2]) -> Vec<[f64; 2]> {
        let at: Vec<[f64; 2]> = members.iter().map(|&i| self.score(i, axes)).collect();
        plot::convex_hull(&at).into_iter().map(|i| at[i]).collect()
    }
}

impl Default for Study {
    fn default() -> Self {
        Self::new()
    }
}

/// Lines to draw a shape with: the wireframe between landmarks, then each curve.
pub fn strokes() -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = EDGES.iter().map(|e| e.to_vec()).collect();
    let mut first = LANDMARK_NAMES.len();
    for (_, count) in CURVES {
        out.push((first..first + count).collect());
        first += count;
    }
    out
}

fn entry((i, s): (usize, Specimen)) -> Entry {
    let mut landmarks: Vec<_> = s.form.landmarks(PICTURE).into_iter().map(Some).collect();
    // Some work is always unfinished.
    let missing: &[usize] = match i {
        2 => &[17],
        13 => &[9, 15],
        32 => &[17],
        _ => &[],
    };
    for k in missing {
        landmarks[*k] = None;
    }
    Entry {
        name: s.name,
        group: s.group,
        locality: s.locality,
        kind: if [9, 21, 37, 46].contains(&i) {
            Kind::LandmarksOnly
        } else {
            Kind::Photograph
        },
        traces: vec![s.form.front_edge(PICTURE), s.form.tail_edge(PICTURE)],
        form: s.form,
        landmarks,
    }
}

/// The corners of a box around points, wider by a share of its larger side.
pub fn around(points: &[[f64; 2]], margin: f64) -> ([f64; 2], [f64; 2]) {
    let low = [0, 1].map(|k| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
    let high = [0, 1].map(|k| {
        let values = points.iter().map(|p| p[k]);
        values.fold(f64::NEG_INFINITY, f64::max)
    });
    let more = margin * (high[0] - low[0]).max(high[1] - low[1]);
    (low.map(|v| v - more), high.map(|v| v + more))
}

fn pairs(points: &Points) -> Vec<[f64; 2]> {
    points.iter().map(|p| [p[0], p[1]]).collect()
}

fn distance(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
    let squares = a.iter().zip(b).map(|(a, b)| {
        let [x, y] = [a[0] - b[0], a[1] - b[1]];
        x * x + y * y
    });
    squares.sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_specimens_are_not_in_the_analysis() {
        let study = Study::new();
        assert_eq!((study.entries.len(), study.analysed.len()), (60, 57));
        assert!(!study.analysed.contains(&2));
        assert_eq!(study.entries[2].placed(), 17);
        assert_eq!(study.entries[2].centroid_size(), None);
        assert_eq!(study.mean.len(), 18 + 14 + 8);
        println!("{:?}", &study.pca.explained[..5]);
    }

    #[test]
    fn a_specimen_is_nearest_to_itself() {
        let study = Study::new();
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
        let study = Study::new();
        let shape = study.of_specimen(20).shape;
        for i in 0..study.analysed.len() {
            let grid = study.grid(&study.of_specimen(i).shape, 16);
            assert!(grid.area.iter().all(|a| *a > 0.0), "{i}");
        }
        let sheet = study.draped(0, &shape, [18, 22]).unwrap();
        assert_eq!(sheet.nodes.len(), 19 * 23);
        assert!(study.draped(9, &shape, [18, 22]).is_none());
        assert!(study.draped(2, &shape, [18, 22]).is_none());
    }

    #[test]
    fn landmarks_in_3d_lie_on_the_mesh() {
        let form = specimens()[0].form;
        let mesh = form.mesh(160);
        for at in form.landmarks_3d() {
            let gap =
                |v: &[f64; 3]| distance(&[[v[0], v[1]]], &[[at[0], at[1]]]) + (v[2] - at[2]).abs();
            let nearest = mesh
                .vertices()
                .iter()
                .map(gap)
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.06, "{at:?}: {nearest}");
        }
    }
}
