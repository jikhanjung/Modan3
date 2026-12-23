//! Generalized Procrustes analysis for complete configurations.

use nalgebra::DMatrix;

use crate::error::{Error, Result};
use crate::shape::{Points, ShapeMatrix};

const MAX_ITERATIONS: usize = 100;
const TOLERANCE: f64 = 1e-10;

#[derive(Debug, Clone)]
pub struct Gpa {
    pub aligned: Vec<Points>,
    pub mean: Points,
    pub centroid_sizes: Vec<f64>,
    pub iterations: usize,
    /// False if the iteration limit was reached first. Show this to the user.
    pub converged: bool,
}

impl Gpa {
    pub fn shape_matrix(&self) -> Result<ShapeMatrix> {
        ShapeMatrix::from_rows(self.aligned.iter().map(Points::coords))
    }
}

/// Removes position, size and orientation. Reflections are never used.
pub fn gpa(configurations: &[Points]) -> Result<Gpa> {
    let Some(first) = configurations.first() else {
        return Err(Error::invalid("there are no specimens to align"));
    };
    for (i, c) in configurations.iter().enumerate() {
        if c.dim() != first.dim() || c.len() != first.len() {
            return Err(Error::invalid(format!(
                "specimen {} has {} {}D landmarks but the first has {} {}D",
                i + 1,
                c.len(),
                c.dim(),
                first.len(),
                first.dim()
            )));
        }
    }
    let centroid_sizes = configurations.iter().map(Points::centroid_size).collect();
    let mut aligned = Vec::with_capacity(configurations.len());
    for (i, c) in configurations.iter().enumerate() {
        aligned.push(
            c.centred_unit()
                .map_err(|e| Error::invalid(format!("specimen {}: {e}", i + 1)))?,
        );
    }

    let mut mean = aligned[0].clone();
    let mut iterations = 0;
    let mut converged = false;
    while iterations < MAX_ITERATIONS && !converged {
        iterations += 1;
        for shape in &mut aligned {
            *shape = rotate_onto(shape, &mean)?;
        }
        let next = mean_shape(&aligned)?;
        let change = crate::curve::distance(next.coords(), mean.coords());
        converged = change < TOLERANCE;
        mean = next;
    }
    Ok(Gpa {
        aligned,
        mean,
        centroid_sizes,
        iterations,
        converged,
    })
}

fn mean_shape(shapes: &[Points]) -> Result<Points> {
    let n = shapes.len() as f64;
    let mut sum = vec![0.0; shapes[0].coords().len()];
    for s in shapes {
        for (a, v) in sum.iter_mut().zip(s.coords()) {
            *a += v / n;
        }
    }
    Points::new(shapes[0].dim(), sum)?.centred_unit()
}

/// Least-squares rotation of `shape` onto `target` (Kabsch). When the best
/// orthogonal fit is a reflection, the axis with the smallest singular value is
/// given up, not a coordinate axis (Modan2 devlog 291 is about getting this wrong).
fn rotate_onto(shape: &Points, target: &Points) -> Result<Points> {
    let d = shape.dim();
    let s = DMatrix::from_row_slice(shape.len(), d, shape.coords());
    let t = DMatrix::from_row_slice(target.len(), d, target.coords());
    let svd = (s.transpose() * t).svd(true, true);
    let (Some(mut u), Some(v_t)) = (svd.u, svd.v_t) else {
        return Err(Error::invalid("the rotation could not be computed"));
    };
    if (&u * &v_t).determinant() < 0.0 {
        let smallest = svd.singular_values.imin();
        u.column_mut(smallest).neg_mut();
    }
    let rotated = s * (u * v_t);
    Points::new(d, rotated.transpose().as_slice().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn similar(p: &Points, angle: f64, scale: f64, shift: f64) -> Points {
        let (s, c) = angle.sin_cos();
        let coords = p
            .iter()
            .flat_map(|q| {
                [
                    scale * (c * q[0] - s * q[1]) + shift,
                    scale * (s * q[0] + c * q[1]) - shift,
                ]
            })
            .collect();
        Points::new(2, coords).unwrap()
    }

    fn quad() -> Points {
        Points::new(2, vec![0.0, 0.0, 4.0, 0.5, 3.0, 3.0, 0.5, 2.0]).unwrap()
    }

    #[test]
    fn similar_shapes_become_identical() {
        let shapes = [
            quad(),
            similar(&quad(), 1.0, 3.0, 5.0),
            similar(&quad(), 3.0, 0.2, -7.0),
        ];
        let g = gpa(&shapes).unwrap();
        assert!(g.converged);
        for a in &g.aligned {
            assert!(crate::curve::distance(a.coords(), g.mean.coords()) < 1e-12);
        }
        assert!((g.centroid_sizes[1] / g.centroid_sizes[0] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn a_mirror_image_stays_different() {
        let mirrored: Vec<f64> = quad().iter().flat_map(|p| [-p[0], p[1]]).collect();
        let g = gpa(&[quad(), Points::new(2, mirrored).unwrap()]).unwrap();
        assert!(crate::curve::distance(g.aligned[0].coords(), g.aligned[1].coords()) > 0.1);
    }

    #[test]
    fn mismatched_landmark_counts_are_refused() {
        let three = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(gpa(&[quad(), three]).is_err());
    }
}
