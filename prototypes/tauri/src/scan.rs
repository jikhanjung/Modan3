//! A model as the window draws it: centred, of the radius 1, with its furrows darker.

use std::sync::Arc;

use modan3_core::mesh::Mesh;
use modan3_study::eye_distance;

use crate::Result;

pub struct Scan {
    mesh: Arc<Mesh>,
    centre: [f64; 3],
    radius: f64,
    /// Where it is looked at from in perspective, in radii from its centre.
    eye: f64,
}

impl Scan {
    pub fn new(mesh: Arc<Mesh>) -> Result<Self> {
        let (centre, radius, sides) = bounds(&mesh);
        let far = centre.iter().fold(0.0_f64, |far, v| far.max(v.abs()));
        // Smaller than that is what rounding leaves of one place.
        if !(radius.is_finite() && radius > 1e-12 * far) {
            return Err("모델의 크기가 없거나 너무 큽니다.".into());
        }
        Ok(Self {
            mesh,
            centre,
            radius,
            eye: eye_distance(sides, radius),
        })
    }

    /// Little-endian: vertex count and index count (u32), centre, radius and distance of the
    /// eye (f64), then position, normal and hollowness (f32) of each vertex, then the indices
    /// (u32).
    pub fn bytes(&self) -> Vec<u8> {
        let indices = self.mesh.triangles().as_flattened();
        let normals = self.mesh.normals();
        let hollow = hollows(&self.mesh, &normals);
        let mut out = Vec::with_capacity(48 + 28 * normals.len() + 4 * indices.len());
        for n in [normals.len(), indices.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        for v in self.centre.iter().chain([&self.radius, &self.eye]) {
            out.extend(v.to_le_bytes());
        }
        for ((v, n), h) in self.mesh.vertices().iter().zip(&normals).zip(hollow) {
            let at = [0, 1, 2].map(|k| (v[k] - self.centre[k]) / self.radius);
            for c in at.iter().chain(n) {
                out.extend((*c as f32).to_le_bytes());
            }
            out.extend(h.to_le_bytes());
        }
        for i in indices {
            out.extend(i.to_le_bytes());
        }
        out
    }

    /// Where a ray meets it. The ray is given for the mesh as [`Scan::bytes`] has it, the
    /// answer is in the units of the model.
    pub fn pick(&self, origin: [f64; 3], direction: [f64; 3]) -> Option<[f64; 3]> {
        let origin = [0, 1, 2].map(|k| origin[k] * self.radius + self.centre[k]);
        let direction = direction.map(|v| v * self.radius);
        self.mesh.pick(origin, direction).map(|h| h.point)
    }
}

/// Centre and radius of what is seen, and the sides of the box around it: some files also hold
/// vertices that no face uses.
fn bounds(mesh: &Mesh) -> ([f64; 3], f64, [f64; 3]) {
    let used = || {
        let corners = mesh.triangles().as_flattened().iter();
        corners.map(|i| mesh.vertices()[*i as usize])
    };
    let ends = |pick: fn(f64, f64) -> f64| {
        [0, 1, 2].map(|k| used().map(|v| v[k]).reduce(pick).unwrap_or(f64::NAN))
    };
    let (low, high) = (ends(f64::min), ends(f64::max));
    let centre = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
    let from_centre = |v: [f64; 3]| (0..3).map(|k| (v[k] - centre[k]).powi(2)).sum::<f64>();
    let radius = used().map(from_centre).fold(0.0, f64::max).sqrt();
    (centre, radius, [0, 1, 2].map(|k| high[k] - low[k]))
}

/// How far each vertex lies below its neighbours, in edge lengths: furrows are shaded
/// darker, as light from all sides would leave them.
fn hollows(mesh: &Mesh, normals: &[[f64; 3]]) -> Vec<f32> {
    let vertices = mesh.vertices();
    let edges = || {
        let sides = |t: &[u32; 3]| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]];
        mesh.triangles()
            .iter()
            .flat_map(sides)
            .map(|e| e.map(|i| i as usize))
    };
    let mut count = vec![1e-9_f64; vertices.len()];
    let mut depth = vec![0.0; vertices.len()];
    for [a, b] in edges() {
        let step = [0, 1, 2].map(|k| vertices[b][k] - vertices[a][k]);
        let length = step.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-12);
        let up = |n: [f64; 3]| (0..3).map(|k| n[k] * step[k]).sum::<f64>() / length;
        depth[a] += up(normals[a]);
        depth[b] -= up(normals[b]);
        count[a] += 1.0;
        count[b] += 1.0;
    }
    for (d, n) in depth.iter_mut().zip(&count) {
        *d /= n;
    }
    // A scan is rough at the scale of its triangles.
    for _ in 0..3 {
        let mut sum = depth.clone();
        for [a, b] in edges() {
            sum[a] += depth[b];
            sum[b] += depth[a];
        }
        for ((d, s), n) in depth.iter_mut().zip(sum).zip(&count) {
            *d = s / (1.0 + n);
        }
    }
    depth.into_iter().map(|d| d as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_without_a_size_is_refused_and_stray_vertices_do_not_count() {
        let scan = |scale: f64, stray: &str| {
            let v = [[0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]]
                .map(|v| v.map(|c| (f64::from(c) * scale).to_string()).join(" "));
            let text = format!("v {}\n{stray}f 1 2 3\nf 1 2 4\n", v.join("\nv "));
            Scan::new(Arc::new(Mesh::from_obj(&text).unwrap()))
        };
        let plain = scan(1.0, "\n").ok().unwrap();
        let stray = scan(1.0, "v 5000 5000 5000\n").ok().unwrap();
        assert_eq!((plain.centre, plain.radius), (stray.centre, stray.radius));
        assert_eq!(plain.eye, stray.eye);
        assert!(scan(1e-9, "\n").is_ok() && scan(1e9, "\n").is_ok());
        assert!(scan(0.0, "\n").is_err() && scan(1e200, "\n").is_err());
    }

    #[test]
    fn the_bytes_match_their_declared_layout() {
        let text = "v 10 0 0\nv 14 0 0\nv 10 2 0\nv 10 0 6\nf 1 2 3\nf 1 2 4\n";
        let scan = Scan::new(Arc::new(Mesh::from_obj(text).unwrap())).unwrap();
        let bytes = scan.bytes();
        let int = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let float = |at: usize| f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        assert_eq!((int(0), int(4)), (4, 6));
        assert_eq!(bytes.len(), 48 + 28 * 4 + 4 * 6);
        assert_eq!(bytes[8..16], 12.0_f64.to_le_bytes());
        assert_eq!(bytes[32..40], scan.radius.to_le_bytes());
        // Twice the longest side of the box, in radii.
        assert_eq!(bytes[40..48], (12.0 / scan.radius).to_le_bytes());
        // The second vertex, then the last index.
        assert!((f64::from(float(48 + 28)) - 2.0 / scan.radius).abs() < 1e-6);
        assert_eq!(int(bytes.len() - 4), 3);
        for v in 0..4 {
            let n = [3, 4, 5].map(|k| f64::from(float(48 + 28 * v + 4 * k)));
            assert!((n.iter().map(|c| c * c).sum::<f64>() - 1.0).abs() < 1e-5);
        }
    }
}
