//! Principal component analysis of shape vectors.

use nalgebra::DMatrix;

use crate::error::{Error, Result};
use crate::shape::ShapeMatrix;

#[derive(Debug, Clone)]
pub struct Pca {
    pub mean: Vec<f64>,
    /// Variance along each component, divided by n like Modan2 (not n - 1).
    pub eigenvalues: Vec<f64>,
    /// Fraction of the total variance, per component.
    pub explained: Vec<f64>,
    /// One unit vector per component. There are only as many components as directions
    /// in which the specimens differ, at most one fewer than there are specimens.
    pub components: Vec<Vec<f64>>,
    /// One row per specimen, one value per component.
    pub scores: Vec<Vec<f64>>,
}

impl Pca {
    pub fn fit(shapes: &ShapeMatrix) -> Result<Self> {
        let (n, p) = (shapes.rows(), shapes.columns());
        if n < 2 {
            return Err(Error::invalid("PCA needs at least 2 specimens"));
        }
        let mut x = DMatrix::from_row_slice(n, p, shapes.data());
        let magnitude = x.amax();
        let mean: Vec<f64> = x.row_mean().iter().copied().collect();
        for (mut column, m) in x.column_iter_mut().zip(&mean) {
            column.add_scalar_mut(-m);
        }
        // The mean carries rounding errors, so equal specimens rarely give exactly 0.
        let spread = x.amax();
        if spread <= 1e-13 * magnitude {
            return Err(Error::invalid("all specimens have the same shape"));
        }

        // Not nalgebra's SVD: with fewer specimens than columns, version 0.33 returns
        // wrong axes now and then. The smaller of the two products has the same
        // information; scaling keeps its squares in range.
        let y = &x / spread;
        let y_t = y.transpose();
        let few = n < p;
        let product = if few { &y * &y_t } else { &y_t * &y };
        let eigen = product.symmetric_eigen();
        // Below this is rounding noise, and an axis made from it means nothing.
        let noise = 1e-13 * eigen.eigenvalues.max();
        let mut found: Vec<(f64, Vec<f64>, Vec<f64>)> = eigen
            .eigenvectors
            .column_iter()
            .zip(&eigen.eigenvalues)
            .filter(|(_, size)| **size > noise)
            .map(|(v, _)| {
                let axis = if few { &y_t * v } else { v.into_owned() };
                // The sign of a component is arbitrary; fix it so results repeat.
                let largest = axis
                    .iter()
                    .fold(0.0_f64, |m, v| if v.abs() > m.abs() { *v } else { m });
                let axis = &axis * (largest.signum() / axis.norm());
                let scores = &x * &axis;
                let variance = scores.norm_squared() / n as f64;
                (
                    variance,
                    axis.iter().copied().collect(),
                    scores.iter().copied().collect(),
                )
            })
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));

        let total: f64 = found.iter().map(|f| f.0).sum();
        if !total.is_finite() || total <= 0.0 {
            return Err(Error::invalid("the shape differences are out of range"));
        }
        let scores = (0..n)
            .map(|i| found.iter().map(|f| f.2[i]).collect())
            .collect();
        Ok(Self {
            mean,
            eigenvalues: found.iter().map(|f| f.0).collect(),
            explained: found.iter().map(|f| f.0 / total).collect(),
            scores,
            components: found.into_iter().map(|f| f.1).collect(),
        })
    }

    /// The shape vector at a position in PC space; missing scores count as 0.
    pub fn shape_at(&self, scores: &[f64]) -> Vec<f64> {
        let mut shape = self.mean.clone();
        for (score, axis) in scores.iter().zip(&self.components) {
            for (s, a) in shape.iter_mut().zip(axis) {
                *s += score * a;
            }
        }
        shape
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Random;

    #[test]
    fn finds_the_long_axis_and_reconstructs_specimens() {
        let rows = [[0.0, 0.0, 1.0], [2.0, 2.1, 1.0], [4.0, 3.9, 1.2]];
        let m = ShapeMatrix::from_rows(rows.iter().map(|r| r.as_slice())).unwrap();
        let p = Pca::fit(&m).unwrap();
        assert!(p.explained[0] > 0.99);
        assert!((p.explained.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        for (row, scores) in rows.iter().zip(&p.scores) {
            for (a, b) in row.iter().zip(p.shape_at(scores)) {
                assert!((a - b).abs() < 1e-12);
            }
        }
    }

    /// Few specimens with many coordinates: nalgebra 0.33's SVD silently returned
    /// wrong axes for some of these.
    #[test]
    fn fewer_specimens_than_coordinates() {
        let mut random = Random(7);
        for (n, columns) in [(2, 42), (3, 80), (10, 80), (12, 12), (30, 6)] {
            for case in 0..100 {
                let rows: Vec<Vec<f64>> = (0..n).map(|_| random.vec(columns)).collect();
                let m = ShapeMatrix::from_rows(rows.iter().map(Vec::as_slice)).unwrap();
                let p = Pca::fit(&m).unwrap();
                assert!(
                    p.components.len() <= columns.min(n - 1).max(1),
                    "{n}x{columns}"
                );
                for (row, scores) in rows.iter().zip(&p.scores) {
                    for (a, b) in row.iter().zip(p.shape_at(scores)) {
                        assert!((a - b).abs() < 1e-9, "{n}x{columns}, case {case}");
                    }
                }
                for (i, a) in p.components.iter().enumerate() {
                    for (j, b) in p.components.iter().enumerate() {
                        let dot: f64 = a.iter().zip(b).map(|(a, b)| a * b).sum();
                        let expected = f64::from(u8::from(i == j));
                        assert!((dot - expected).abs() < 1e-9, "axes {i} and {j}");
                        let shared: f64 = p.scores.iter().map(|s| s[i] * s[j]).sum();
                        assert!(i == j || shared.abs() < 1e-9, "scores {i} and {j}");
                    }
                }
            }
        }
    }

    #[test]
    fn identical_specimens_are_refused() {
        for row in [[1.0, 2.0, 3.0], [0.1, 0.7, 0.3], [1234.567, 0.0, -9.87]] {
            for n in 2..12 {
                let m = ShapeMatrix::from_rows((0..n).map(|_| row.as_slice())).unwrap();
                assert!(Pca::fit(&m).is_err(), "{n} times {row:?}");
            }
        }
    }
}
