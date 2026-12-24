//! Thin-plate splines: the smoothest deformation that takes one set of landmarks to
//! another, for deformation grids and for bending pictures and meshes (Bookstein 1989).

use nalgebra::{DMatrix, DVector};

use crate::curve::distance;
use crate::error::{Error, Result};
use crate::shape::Points;

#[derive(Debug, Clone)]
pub struct Warp {
    from: Points,
    /// For each output coordinate: one weight per landmark, then the affine part
    /// `1, x, y(, z)`.
    weights: Vec<DVector<f64>>,
}

impl Warp {
    /// The landmarks of `from` must not lie on one line (one plane in 3D). Two at one place
    /// must arrive at one place too, like a landmark and the end of a curve traced to it.
    pub fn new(from: &Points, to: &Points) -> Result<Self> {
        if to.dim() != from.dim() || to.len() != from.len() {
            return Err(Error::invalid(
                "a deformation needs the same landmarks on both sides",
            ));
        }
        let (from, to) = without_twins(from, to)?;
        let (n, dim) = (from.len(), from.dim());
        // Work at size 1 so that the rank test below does not depend on the units.
        let unit = from.centred_unit()?;
        let size = n + dim + 1;
        let mut system = DMatrix::zeros(size, size);
        for (i, a) in unit.iter().enumerate() {
            for (j, b) in unit.iter().enumerate() {
                system[(i, j)] = kernel(distance(a, b), dim);
            }
            for (k, v) in std::iter::once(&1.0).chain(a).enumerate() {
                system[(i, n + k)] = *v;
                system[(n + k, i)] = *v;
            }
        }
        let solver = system.clone().full_piv_lu();
        let pivots = solver.u().diagonal().map(f64::abs);
        if pivots.min() <= 1e-10 * pivots.max() {
            return Err(Error::invalid(
                "the landmarks do not span a deformation: they all lie on one line or plane",
            ));
        }
        let mut weights = Vec::with_capacity(dim);
        for k in 0..dim {
            let mut target = DVector::zeros(size);
            for (i, p) in to.iter().enumerate() {
                target[i] = p[k];
            }
            weights.push(
                solver
                    .solve(&target)
                    .ok_or_else(|| Error::invalid("the deformation cannot be computed"))?,
            );
        }
        Ok(Self { from, weights })
    }

    /// Moves any points, not only landmarks.
    pub fn apply(&self, points: &Points) -> Result<Points> {
        let dim = self.from.dim();
        if points.dim() != dim {
            return Err(Error::invalid("cannot bend 2D points in 3D or the reverse"));
        }
        let centre = self.from.centroid();
        let size = self.from.centroid_size();
        let n = self.from.len();
        let mut out = Vec::with_capacity(points.coords().len());
        for p in points.iter() {
            let bends: Vec<f64> = self
                .from
                .iter()
                .map(|a| kernel(distance(a, p) / size, dim))
                .collect();
            for w in &self.weights {
                let bent: f64 = bends.iter().zip(w.iter()).map(|(b, w)| b * w).sum();
                let affine: f64 = (0..dim)
                    .map(|k| w[n + 1 + k] * (p[k] - centre[k]) / size)
                    .sum();
                out.push(w[n] + affine + bent);
            }
        }
        Points::new(dim, out)
    }

    /// Bends the lattice that is spanned by `low` and `high` with `cells` across and down:
    /// the deformation grid of D'Arcy Thompson. For 2D only.
    pub fn grid(&self, low: [f64; 2], high: [f64; 2], cells: [usize; 2]) -> Result<Grid> {
        let [across, down] = cells;
        if !(1..=1000).contains(&across) || !(1..=1000).contains(&down) {
            return Err(Error::invalid(
                "a grid needs from 1 to 1000 cells in each direction",
            ));
        }
        let step = [
            (high[0] - low[0]) / across as f64,
            (high[1] - low[1]) / down as f64,
        ];
        if !step.iter().all(|s| s.is_normal()) {
            return Err(Error::invalid("a grid needs a width and a height"));
        }
        let mut flat = Vec::with_capacity(2 * (across + 1) * (down + 1));
        for j in 0..=down {
            for i in 0..=across {
                flat.push(low[0] + step[0] * i as f64);
                flat.push(low[1] + step[1] * j as f64);
            }
        }
        let bent = self.apply(&Points::new(2, flat)?)?;
        let nodes: Vec<[f64; 2]> = bent.iter().map(|p| [p[0], p[1]]).collect();
        let area = (0..across * down)
            .map(|cell| {
                let a = cell / across * (across + 1) + cell % across;
                let [p, q, r, s] = [a, a + 1, a + across + 2, a + across + 1].map(|k| nodes[k]);
                let cross = (r[0] - p[0]) * (s[1] - q[1]) - (r[1] - p[1]) * (s[0] - q[0]);
                0.5 * cross / (step[0] * step[1])
            })
            .collect();
        Ok(Grid { cells, nodes, area })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    /// Across and down.
    pub cells: [usize; 2],
    /// Row by row, one more in each direction than there are cells.
    pub nodes: Vec<[f64; 2]>,
    /// How many times larger each cell has become. Negative where the grid folds over.
    pub area: Vec<f64>,
}

/// Leaves out landmarks that lie on an earlier one before and after.
fn without_twins(from: &Points, to: &Points) -> Result<(Points, Points)> {
    let near =
        |all: &[&[f64]], size: f64, i: usize, j: usize| distance(all[i], all[j]) <= 1e-9 * size;
    let (a, b): (Vec<&[f64]>, Vec<&[f64]>) = (from.iter().collect(), to.iter().collect());
    let sizes = (from.centroid_size(), to.centroid_size());
    let mut kept: Vec<usize> = Vec::with_capacity(a.len());
    for i in 0..a.len() {
        match kept.iter().find(|&&j| near(&a, sizes.0, i, j)) {
            None => kept.push(i),
            Some(&j) if near(&b, sizes.1, i, j) => {}
            Some(_) => {
                return Err(Error::invalid(
                    "two landmarks at one place cannot move to different places",
                ));
            }
        }
    }
    let of = |all: &[&[f64]]| kept.iter().flat_map(|&i| all[i].iter().copied()).collect();
    Ok((
        Points::new(from.dim(), of(&a))?,
        Points::new(to.dim(), of(&b))?,
    ))
}

fn kernel(r: f64, dim: usize) -> f64 {
    if dim == 3 {
        -r
    } else if r > 0.0 {
        r * r * r.ln()
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    fn close(a: &Points, b: &Points, tolerance: f64) -> bool {
        a.coords()
            .iter()
            .zip(b.coords())
            .all(|(a, b)| (a - b).abs() < tolerance)
    }

    #[test]
    fn landmarks_arrive_exactly_in_both_dimensions_and_any_units() {
        let mut random = Random(11);
        for dim in [2, 3] {
            for scale in [1e-6, 1.0, 1e6] {
                let mut points = |n: usize| {
                    let coords = random
                        .vec(n * dim)
                        .iter()
                        .map(|v| (v + 3.0) * scale)
                        .collect();
                    Points::new(dim, coords).unwrap()
                };
                let (from, to) = (points(20), points(20));
                let moved = Warp::new(&from, &to).unwrap().apply(&from).unwrap();
                assert!(close(&moved, &to, 1e-8 * scale), "{dim}D at {scale}");
            }
        }
    }

    /// A linear map needs no bending, so it holds everywhere, also far outside.
    #[test]
    fn affine_maps_are_reproduced_everywhere() {
        let mut random = Random(5);
        let from = Points::new(2, random.vec(16)).unwrap();
        let far = Points::new(2, random.vec(40).iter().map(|v| v * 50.0).collect()).unwrap();
        let map = |p: &Points| {
            let coords = p
                .iter()
                .flat_map(|p| [2.0 * p[0] - 0.5 * p[1] + 7.0, 0.3 * p[0] + p[1] - 1.0])
                .collect();
            Points::new(2, coords).unwrap()
        };
        let warp = Warp::new(&from, &map(&from)).unwrap();
        assert!(close(&warp.apply(&far).unwrap(), &map(&far), 1e-8));
    }

    /// One corner of a square moves: half way along the diagonal, the spline is known by symmetry.
    #[test]
    fn a_symmetric_change_bends_symmetrically() {
        let square = |k: f64| Points::new(2, vec![k, 0.0, 0.0, 1.0, -k, 0.0, 0.0, -1.0]).unwrap();
        let warp = Warp::new(&square(1.0), &square(1.5)).unwrap();
        let ask = Points::new(2, vec![0.0, 0.0, 0.4, 0.3, -0.4, 0.3, 0.4, -0.3]).unwrap();
        let got = warp.apply(&ask).unwrap();
        let [_, _, a, b, c, d, e, f] = got.coords() else {
            panic!("8 values")
        };
        assert!(got.coords()[0].abs() < 1e-12 && got.coords()[1].abs() < 1e-12);
        assert!((a + c).abs() < 1e-12 && (b - d).abs() < 1e-12);
        assert!((a - e).abs() < 1e-12 && (b + f).abs() < 1e-12);
    }

    #[test]
    fn landmarks_without_an_area_are_refused() {
        let to = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 5.0, 5.0]).unwrap();
        for from in [
            vec![0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0],
            vec![0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 3.0],
            vec![0.0; 8],
        ] {
            let from = Points::new(2, from).unwrap();
            assert!(Warp::new(&from, &to).is_err());
        }
    }

    #[test]
    fn a_curve_may_end_on_a_landmark() {
        let from = Points::new(2, vec![0.0, 0.0, 4.0, 0.0, 0.0, 3.0, 4.0, 0.0]).unwrap();
        let to = Points::new(2, vec![1.0, 1.0, 5.0, 2.0, 0.0, 4.0, 5.0, 2.0]).unwrap();
        let bent = Warp::new(&from, &to).unwrap().apply(&from).unwrap();
        for (a, b) in bent.coords().iter().zip(to.coords()) {
            assert!((a - b).abs() < 1e-9);
        }
    }

    #[test]
    fn a_grid_knows_how_its_cells_have_grown() {
        let from = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]).unwrap();
        let to = Points::new(2, vec![5.0, 5.0, 8.0, 5.0, 8.0, 7.0, 5.0, 7.0]).unwrap();
        let grid = Warp::new(&from, &to)
            .unwrap()
            .grid([-1.0, 0.0], [1.0, 1.0], [4, 3])
            .unwrap();
        assert_eq!((grid.nodes.len(), grid.area.len()), (20, 12));
        // 3 times as wide and 2 times as high.
        assert!(grid.area.iter().all(|a| (a - 6.0).abs() < 1e-9));
        assert!((grid.nodes[0][0] - 2.0).abs() < 1e-9);
        assert!((grid.nodes[19][1] - 7.0).abs() < 1e-9);
        assert!(
            Warp::new(&from, &to)
                .unwrap()
                .grid([0.0; 2], [1.0; 2], [0, 3])
                .is_err()
        );
        assert!(
            Warp::new(&from, &to)
                .unwrap()
                .grid([0.0; 2], [0.0, 1.0], [2, 3])
                .is_err()
        );
    }
}
