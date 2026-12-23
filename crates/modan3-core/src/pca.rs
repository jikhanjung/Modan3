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
    /// One unit vector per component.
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
        let mean: Vec<f64> = x.row_mean().iter().copied().collect();
        for (mut column, m) in x.column_iter_mut().zip(&mean) {
            column.add_scalar_mut(-m);
        }
        let Some(v_t) = x.clone().svd(false, true).v_t else {
            return Err(Error::invalid("the components could not be computed"));
        };

        let mut found: Vec<(f64, Vec<f64>, Vec<f64>)> = v_t
            .row_iter()
            .map(|row| {
                // The sign of a component is arbitrary; fix it so results repeat.
                let largest = row
                    .iter()
                    .fold(0.0_f64, |m, v| if v.abs() > m.abs() { *v } else { m });
                let sign = if largest < 0.0 { -1.0 } else { 1.0 };
                let axis = row.transpose() * sign;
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
            return Err(Error::invalid("all specimens have the same shape"));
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

    #[test]
    fn identical_specimens_are_refused() {
        let row = [1.0, 2.0];
        let m = ShapeMatrix::from_rows([row.as_slice(), row.as_slice()]).unwrap();
        assert!(Pca::fit(&m).is_err());
    }
}
