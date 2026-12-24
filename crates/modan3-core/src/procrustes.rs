//! Generalized Procrustes analysis for complete configurations.

use nalgebra::{
    Matrix2, Matrix3, Matrix4, Quaternion, Rotation2, UnitQuaternion, Vector2, Vector3,
};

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

/// The rotation of [`gpa`] that takes one configuration in space as closely as possible to
/// another, as the rows of a matrix. Position and size do not matter.
pub fn rotation(from: &Points, to: &Points) -> Result<[[f64; 3]; 3]> {
    if from.dim() != 3 || to.dim() != 3 || from.len() != to.len() {
        return Err(Error::invalid(
            "a rotation in space needs the same 3D landmarks on both sides",
        ));
    }
    let turn = turn_onto(&from.centred_unit()?, &to.centred_unit()?).to_rotation_matrix();
    Ok([0, 1, 2].map(|i| [0, 1, 2].map(|j| turn[(i, j)])))
}

/// Least-squares rotation of `shape` onto `target`, never a reflection: the angle in
/// 2D, Horn's (1987) quaternion in 3D.
fn rotate_onto(shape: &Points, target: &Points) -> Result<Points> {
    let pairs = || shape.iter().zip(target.iter());
    let coords = if shape.dim() == 2 {
        let h: Matrix2<f64> = pairs()
            .map(|(s, t)| Matrix2::from_fn(|i, j| s[i] * t[j]))
            .sum();
        let turn = Rotation2::new((h.m12 - h.m21).atan2(h.m11 + h.m22));
        let rotated = shape.iter().map(|p| turn * Vector2::new(p[0], p[1]));
        rotated.flat_map(|p| [p.x, p.y]).collect()
    } else {
        let turn = turn_onto(shape, target);
        let rotated = shape.iter().map(|p| turn * Vector3::new(p[0], p[1], p[2]));
        rotated.flat_map(|p| [p.x, p.y, p.z]).collect()
    };
    Points::new(shape.dim(), coords)
}

/// The usual way through an SVD failed on planar landmarks in 3D, where nalgebra 0.33 returns
/// wrong singular vectors now and then, and needs care when a reflection fits better (Modan2
/// devlog 291).
fn turn_onto(shape: &Points, target: &Points) -> UnitQuaternion<f64> {
    let h: Matrix3<f64> = (shape.iter().zip(target.iter()))
        .map(|(s, t)| Matrix3::from_fn(|i, j| s[i] * t[j]))
        .sum();
    let (yz, zx, xy) = (h.m23 - h.m32, h.m31 - h.m13, h.m12 - h.m21);
    let (sxy, szx, syz) = (h.m12 + h.m21, h.m31 + h.m13, h.m23 + h.m32);
    #[rustfmt::skip]
    let n = Matrix4::new(
        h.m11 + h.m22 + h.m33, yz, zx, xy,
        yz, h.m11 - h.m22 - h.m33, sxy, szx,
        zx, sxy, h.m22 - h.m11 - h.m33, syz,
        xy, szx, syz, h.m33 - h.m11 - h.m22,
    );
    let eigen = n.symmetric_eigen();
    let q = eigen.eigenvectors.column(eigen.eigenvalues.imax());
    UnitQuaternion::from_quaternion(Quaternion::new(q[0], q[1], q[2], q[3]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Random, turn};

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
        // The value is from numpy and from a fine search over all angles.
        let distance = crate::curve::distance(g.aligned[0].coords(), g.aligned[1].coords());
        assert!(g.converged && (distance - 1.111_397_931_892_042).abs() < 1e-9);
    }

    /// No other rotation may bring the shape closer, also when a reflection would fit
    /// better and when the landmarks lie in a plane.
    #[test]
    fn the_rotation_is_the_best_proper_one() {
        let mut random = Random(3);
        for case in 0..300 {
            let mut a = random.vec(24);
            let mut b = random.vec(24);
            match case % 3 {
                // Nearly a mirror image.
                0 => {
                    b = a.iter().zip(&b).map(|(a, b)| a + 0.05 * b).collect();
                    b.iter_mut().step_by(3).for_each(|x| *x = -*x);
                }
                1 => {
                    a.iter_mut().skip(2).step_by(3).for_each(|z| *z = 0.0);
                    b.iter_mut().skip(2).step_by(3).for_each(|z| *z = 0.0);
                    a = turn(&a, &random.rotation());
                    b = turn(&b, &random.rotation());
                }
                _ => {}
            }
            let unit = |v| Points::new(3, v).unwrap().centred_unit().unwrap();
            let (a, b) = (unit(a), unit(b));
            let fitted = rotate_onto(&a, &b).unwrap();
            assert!((fitted.centroid_size() - 1.0).abs() < 1e-9);
            let best = crate::curve::distance(fitted.coords(), b.coords());
            for _ in 0..500 {
                let other = turn(a.coords(), &random.rotation());
                let distance = crate::curve::distance(&other, b.coords());
                assert!(best <= distance + 1e-9, "case {case}: {best} > {distance}");
            }
        }
    }

    #[test]
    fn a_configuration_is_turned_back_however_it_lay() {
        let mut random = Random(17);
        let shape = random.vec(15);
        for case in 0..100 {
            // With three landmarks all lie in one plane.
            let shape = &shape[..if case % 2 == 0 { 15 } else { 9 }];
            let there: Vec<f64> = (turn(shape, &random.rotation()).iter())
                .map(|v| 30.0 * v + 100.0)
                .collect();
            let [from, to] = [&there[..], shape].map(|v| Points::new(3, v.to_vec()).unwrap());
            let back = rotation(&from, &to).unwrap();
            let [from, to] = [from, to].map(|p| p.centred_unit().unwrap());
            for (p, q) in from.iter().zip(to.iter()) {
                for (row, q) in back.iter().zip(q) {
                    let at: f64 = row.iter().zip(p).map(|(r, p)| r * p).sum();
                    assert!((at - q).abs() < 1e-9, "case {case}");
                }
            }
        }
        let line = |k: usize| {
            let at = |i: usize| if i % 3 == k { (i / 3) as f64 } else { 0.0 };
            Points::new(3, (0..9).map(at).collect()).unwrap()
        };
        let up = rotation(&line(0), &line(2)).unwrap();
        assert!((up[2][0] - 1.0).abs() < 1e-9, "{up:?}");
        let one = Points::new(3, vec![1.0; 9]).unwrap();
        assert!(rotation(&one, &line(0)).is_err());
        assert!(rotation(&quad(), &quad()).is_err());
    }

    #[test]
    fn planar_specimens_in_any_orientation_converge() {
        let mut random = Random(11);
        for case in 0..300 {
            let base = random.vec(30);
            let flat = |random: &mut Random| {
                let mut v: Vec<f64> = base.iter().map(|b| b + 0.1 * random.next()).collect();
                // Exactly flat, then nearly flat.
                let thickness = f64::from(case % 2) * 1e-6;
                v.iter_mut()
                    .skip(2)
                    .step_by(3)
                    .for_each(|z| *z *= thickness);
                v
            };
            let shapes: Vec<Vec<f64>> = (0..20).map(|_| flat(&mut random)).collect();
            let points = |v: Vec<f64>| Points::new(3, v).unwrap();
            let lying: Vec<Points> = shapes.iter().cloned().map(points).collect();
            let turned: Vec<Points> = shapes
                .iter()
                .map(|v| points(turn(v, &random.rotation())))
                .collect();
            let (a, b) = (gpa(&lying).unwrap(), gpa(&turned).unwrap());
            assert!(a.converged && b.converged, "case {case}");
            for i in 1..20 {
                let d =
                    |g: &Gpa| crate::curve::distance(g.aligned[0].coords(), g.aligned[i].coords());
                assert!((d(&a) - d(&b)).abs() < 1e-6, "case {case}, specimen {i}");
            }
        }
    }

    #[test]
    fn coincident_landmarks_are_refused_far_from_the_origin() {
        for at in [[0.0, 0.0], [1234.567, 987.654], [3000.1, 2000.7]] {
            for n in 1..30 {
                let p = Points::new(2, at.repeat(n)).unwrap();
                assert!(gpa(&[p]).is_err(), "{n} times {at:?}");
            }
        }
        let tiny = Points::new(2, vec![0.0, 0.0, 1e-20, 0.0, 0.0, 1e-20]).unwrap();
        assert!(gpa(&[tiny]).is_ok());
    }

    #[test]
    fn mismatched_landmark_counts_are_refused() {
        let three = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0]).unwrap();
        assert!(gpa(&[quad(), three]).is_err());
    }
}
