//! Elliptic Fourier analysis of closed 2D outlines (Kuhl & Giardina 1982).
//!
//! Outlines are described one specimen at a time; there is no superimposition.
//! The coefficients are not standardized before PCA, so the low harmonics (the
//! overall form) dominate. That is the usual practice, and users should know it.

use std::f64::consts::{PI, TAU};

use crate::error::{Error, Result};
use crate::shape::{Points, ShapeMatrix};

/// What to remove from the coefficients. Position is always removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Normalization {
    /// Keep size, orientation and starting point.
    None,
    /// Remove size only. Starting points must then correspond between specimens.
    Size,
    /// Remove size, rotation and starting point using the first harmonic. Unstable
    /// for outlines whose first harmonic is nearly a circle.
    Full,
}

/// Harmonics 1..=H, each `[a, b, c, d]`:
/// `x = a cos + b sin`, `y = c cos + d sin`.
#[derive(Debug, Clone, PartialEq)]
pub struct Efa {
    harmonics: Vec<[f64; 4]>,
}

impl Efa {
    /// Describes a closed outline. The last point joins the first; a repeated end
    /// point is fine. Direction of tracing does not matter.
    pub fn from_outline(outline: &Points, harmonics: usize) -> Result<Self> {
        if outline.dim() != 2 {
            return Err(Error::invalid(
                "elliptic Fourier analysis needs a 2D outline",
            ));
        }
        if harmonics == 0 {
            return Err(Error::invalid("at least 1 harmonic is needed"));
        }
        let mut points: Vec<[f64; 2]> = outline.iter().map(|p| [p[0], p[1]]).collect();
        points.dedup();
        while points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() < 3 {
            return Err(Error::invalid(
                "an outline needs at least 3 distinct points",
            ));
        }
        let area: f64 = closed_pairs(&points)
            .map(|(p, q)| p[0] * q[1] - q[0] * p[1])
            .sum();
        if area < 0.0 {
            // Keep the starting point while reversing the direction.
            points[1..].reverse();
        }

        let mut steps = Vec::with_capacity(points.len());
        let mut total = 0.0;
        for (p, q) in closed_pairs(&points) {
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            let dt = dx.hypot(dy);
            steps.push((dx / dt, dy / dt, total, total + dt));
            total += dt;
        }
        let harmonics = (1..=harmonics)
            .map(|n| {
                let n = n as f64;
                let w = TAU * n / total;
                let k = total / (2.0 * n * n * PI * PI);
                let mut h = [0.0; 4];
                for &(vx, vy, t0, t1) in &steps {
                    let (s0, c0) = (w * t0).sin_cos();
                    let (s1, c1) = (w * t1).sin_cos();
                    h[0] += k * vx * (c1 - c0);
                    h[1] += k * vx * (s1 - s0);
                    h[2] += k * vy * (c1 - c0);
                    h[3] += k * vy * (s1 - s0);
                }
                h
            })
            .collect();
        Ok(Self { harmonics })
    }

    /// Reads coefficients back from a shape vector, e.g. a point in PCA space.
    pub fn from_vector(vector: &[f64]) -> Result<Self> {
        let chunks = vector.chunks_exact(4);
        if vector.is_empty() || !chunks.remainder().is_empty() {
            return Err(Error::invalid("the vector is not a set of harmonics"));
        }
        let harmonics = chunks.map(|c| [c[0], c[1], c[2], c[3]]).collect();
        Ok(Self { harmonics })
    }

    pub fn harmonics(&self) -> &[[f64; 4]] {
        &self.harmonics
    }

    pub fn to_vector(&self) -> Vec<f64> {
        self.harmonics.iter().flatten().copied().collect()
    }

    pub fn normalized(&self, mode: Normalization) -> Result<Self> {
        if mode == Normalization::None {
            return Ok(self.clone());
        }
        let [a, b, c, d] = self.harmonics[0];
        // Phase at which the first-harmonic ellipse is furthest from its centre.
        let theta = 0.5 * (2.0 * (a * b + c * d)).atan2(a * a + c * c - b * b - d * d);
        let (s, co) = theta.sin_cos();
        let (ax, ay) = (a * co + b * s, c * co + d * s);
        let size = ax.hypot(ay);
        if !size.is_finite() || size <= f64::EPSILON {
            return Err(Error::invalid("the outline has no usable first harmonic"));
        }
        let (theta, psi) = match mode {
            Normalization::Full => (theta, ay.atan2(ax)),
            _ => (0.0, 0.0),
        };
        let (sp, cp) = psi.sin_cos();
        let harmonics = self
            .harmonics
            .iter()
            .enumerate()
            .map(|(i, &[a, b, c, d])| {
                let (s, co) = ((i + 1) as f64 * theta).sin_cos();
                let (a, b) = (a * co + b * s, b * co - a * s);
                let (c, d) = (c * co + d * s, d * co - c * s);
                [
                    (cp * a + sp * c) / size,
                    (cp * b + sp * d) / size,
                    (cp * c - sp * a) / size,
                    (cp * d - sp * b) / size,
                ]
            })
            .collect();
        Ok(Self { harmonics })
    }

    /// The same outline started half a turn later and rotated by 180 degrees. Full
    /// normalization cannot tell the two apart: the ellipse has two far ends.
    fn half_turn(&self) -> Self {
        let mut harmonics = self.harmonics.clone();
        for h in harmonics.iter_mut().skip(1).step_by(2) {
            *h = h.map(|v| -v);
        }
        Self { harmonics }
    }

    /// Draws the outline back as `n` points around the origin.
    pub fn outline(&self, n: usize) -> Result<Points> {
        let mut coords = Vec::with_capacity(n * 2);
        for i in 0..n {
            let t = TAU * i as f64 / n as f64;
            let (mut x, mut y) = (0.0, 0.0);
            for (k, [a, b, c, d]) in self.harmonics.iter().enumerate() {
                let (s, co) = ((k + 1) as f64 * t).sin_cos();
                x += a * co + b * s;
                y += c * co + d * s;
            }
            coords.extend([x, y]);
        }
        Points::new(2, coords)
    }
}

/// Normalized coefficients of a whole dataset, one row per specimen.
///
/// With `Full`, each specimen takes whichever of its two equivalent half-turn
/// versions lies closer to the mean, so that otherwise identical outlines do not
/// split into two clusters. Where the even harmonics are too weak to tell the versions
/// apart, the choice can depend on the order of the specimens.
pub fn efa_matrix(
    outlines: &[Points],
    harmonics: usize,
    mode: Normalization,
) -> Result<ShapeMatrix> {
    let mut all = Vec::with_capacity(outlines.len());
    for (i, o) in outlines.iter().enumerate() {
        let efa = Efa::from_outline(o, harmonics)
            .and_then(|e| e.normalized(mode))
            .map_err(|e| Error::invalid(format!("specimen {}: {e}", i + 1)))?;
        all.push(efa);
    }
    if mode == Normalization::Full && !all.is_empty() {
        let mut reference = all[0].to_vector();
        for pass in 0..20 {
            let mut changed = false;
            for e in &mut all {
                let other = e.half_turn();
                if squared(&other.to_vector(), &reference) < squared(&e.to_vector(), &reference) {
                    *e = other;
                    changed = true;
                }
            }
            reference = mean(&all);
            // The first pass compared with the first specimen, not with the mean.
            if pass > 0 && !changed {
                break;
            }
        }
    }
    let rows: Vec<Vec<f64>> = all.iter().map(Efa::to_vector).collect();
    ShapeMatrix::from_rows(rows.iter().map(Vec::as_slice))
}

fn mean(all: &[Efa]) -> Vec<f64> {
    let mut sum = vec![0.0; all[0].harmonics.len() * 4];
    for e in all {
        for (s, v) in sum.iter_mut().zip(e.harmonics.iter().flatten()) {
            *s += v / all.len() as f64;
        }
    }
    sum
}

fn squared(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum()
}

fn closed_pairs(points: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    let next = points.iter().cycle().skip(1);
    points.iter().zip(next).map(|(p, q)| (*p, *q))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An asymmetric closed curve, sampled from phase `start`, then transformed.
    fn blob(start: f64, angle: f64, scale: f64, reverse: bool) -> Points {
        let n = 4000;
        let (s, c) = angle.sin_cos();
        let coords = (0..n)
            .flat_map(|i| {
                let i = if reverse { n - i } else { i };
                let t = start + TAU * i as f64 / n as f64;
                let x = 3.0 * t.cos() + 0.4 * (2.0 * t).cos() + 0.1 * (3.0 * t).sin();
                let y = 1.5 * t.sin() + 0.3 * (2.0 * t).sin();
                [
                    scale * (c * x - s * y) + 11.0,
                    scale * (s * x + c * y) - 4.0,
                ]
            })
            .collect();
        Points::new(2, coords).unwrap()
    }

    #[test]
    fn a_circle_is_one_harmonic() {
        let n = 2000;
        let coords = (0..n)
            .flat_map(|i| {
                let (s, c) = (TAU * f64::from(i) / f64::from(n)).sin_cos();
                [5.0 * c + 1.0, 5.0 * s - 2.0]
            })
            .collect();
        let e = Efa::from_outline(&Points::new(2, coords).unwrap(), 5).unwrap();
        for (v, expected) in e.harmonics()[0].iter().zip([5.0, 0.0, 0.0, 5.0]) {
            assert!((v - expected).abs() < 1e-4);
        }
        assert!(e.harmonics()[1..].iter().flatten().all(|v| v.abs() < 1e-4));
    }

    #[test]
    fn a_square_has_the_closed_form_coefficients() {
        // Unit-speed square of side 1 from a corner: x rises on the first quarter
        // and falls on the third, so a_n = (cos(n pi/2) - 1 - cos(3n pi/2)
        // + cos(n pi)) * 4 / (2 n^2 pi^2) and b_n likewise with sines.
        let square = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]).unwrap();
        let e = Efa::from_outline(&square, 3).unwrap();
        for (i, h) in e.harmonics().iter().enumerate() {
            let n = (i + 1) as f64;
            let k = 2.0 / (n * n * PI * PI);
            let q = n * PI / 2.0;
            let a = k * (q.cos() - 1.0 - (3.0 * q).cos() + (2.0 * q).cos());
            let b = k * (q.sin() - (3.0 * q).sin() + (2.0 * q).sin());
            assert!((h[0] - a).abs() < 1e-12 && (h[1] - b).abs() < 1e-12);
        }
    }

    #[test]
    fn enough_harmonics_redraw_the_outline() {
        let original = blob(0.0, 0.0, 1.0, false);
        let e = Efa::from_outline(&original, 30).unwrap();
        let even = crate::curve::resample(&original, 4000, true).unwrap();
        let c = even.centroid();
        for p in e.outline(200).unwrap().iter() {
            let nearest = even
                .iter()
                .map(|q| (p[0] + c[0] - q[0]).hypot(p[1] + c[1] - q[1]))
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.01, "{nearest}");
        }
    }

    #[test]
    fn full_normalization_ignores_position_size_rotation_start_and_direction() {
        let outlines = [
            blob(0.0, 0.0, 1.0, false),
            blob(1.0, 0.7, 2.5, false),
            blob(PI, 2.9, 0.3, true),
            blob(4.5, -2.0, 9.0, true),
        ];
        let m = efa_matrix(&outlines, 8, Normalization::Full).unwrap();
        for i in 1..4 {
            let (a, b) = (m.row(0).unwrap(), m.row(i).unwrap());
            assert!(squared(a, b).sqrt() < 1e-4, "specimen {i}");
        }
        let first = Efa::from_vector(m.row(0).unwrap()).unwrap().harmonics()[0];
        assert!((first[0] - 1.0).abs() < 1e-12);
        assert!(first[1].abs() < 1e-12 && first[2].abs() < 1e-12);
    }

    #[test]
    fn every_specimen_is_the_half_turn_nearer_the_mean() {
        let outline = |a2: f64, c2: f64| {
            let coords = (0..2000).flat_map(|i| {
                let t = TAU * f64::from(i) / 2000.0;
                let second = (2.0 * t).cos();
                [3.0 * t.cos() + a2 * second, 1.5 * t.sin() + c2 * second]
            });
            Points::new(2, coords.collect()).unwrap()
        };
        let outlines = [(0.3, 0.0), (0.05, 0.3), (0.05, 0.3), (0.05, -0.3)];
        let outlines = outlines.map(|(a2, c2)| outline(a2, c2));
        let m = efa_matrix(&outlines, 4, Normalization::Full).unwrap();
        let rows: Vec<Efa> = (0..4)
            .map(|i| Efa::from_vector(m.row(i).unwrap()).unwrap())
            .collect();
        let centre = mean(&rows);
        for (i, e) in rows.iter().enumerate() {
            let other = e.half_turn().to_vector();
            assert!(
                squared(&e.to_vector(), &centre) <= squared(&other, &centre),
                "specimen {i}"
            );
        }
    }

    #[test]
    fn size_normalization_keeps_orientation() {
        let a = Efa::from_outline(&blob(0.0, 0.0, 1.0, false), 6).unwrap();
        let bigger = Efa::from_outline(&blob(0.0, 0.0, 4.0, false), 6).unwrap();
        let turned = Efa::from_outline(&blob(0.0, 1.0, 1.0, false), 6).unwrap();
        let v = |e: &Efa| e.normalized(Normalization::Size).unwrap().to_vector();
        assert!(squared(&v(&a), &v(&bigger)) < 1e-20);
        assert!(squared(&v(&a), &v(&turned)) > 0.1);
    }

    #[test]
    fn degenerate_outlines_are_refused() {
        let line = Points::new(2, vec![0.0, 0.0, 1.0, 1.0, 0.0, 0.0]).unwrap();
        assert!(Efa::from_outline(&line, 4).is_err());
        assert!(Efa::from_vector(&[1.0, 2.0, 3.0]).is_err());
    }
}
