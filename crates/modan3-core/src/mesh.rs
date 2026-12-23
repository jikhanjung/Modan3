//! Triangle meshes: reading OBJ and picking a point on the surface.

use std::borrow::Cow;

use crate::error::{Error, Result};
use crate::text::lines;

pub type Vec3 = [f64; 3];

#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    vertices: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
}

/// Where a ray meets the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub point: Vec3,
    pub triangle: usize,
    /// In multiples of the ray's direction vector.
    pub distance: f64,
}

impl Mesh {
    pub fn new(vertices: Vec<Vec3>, triangles: Vec<[u32; 3]>) -> Result<Self> {
        if vertices.iter().flatten().any(|v| !v.is_finite()) {
            return Err(Error::invalid("mesh coordinates must be finite numbers"));
        }
        if triangles
            .iter()
            .flatten()
            .any(|&i| i as usize >= vertices.len())
        {
            return Err(Error::invalid(
                "a face refers to a vertex that does not exist",
            ));
        }
        if triangles.is_empty() {
            return Err(Error::invalid("the mesh has no faces"));
        }
        Ok(Self {
            vertices,
            triangles,
        })
    }

    /// Reads the geometry of a Wavefront OBJ file. Materials, texture coordinates
    /// and stored normals are ignored. Polygons are split into triangles; those
    /// with more than 4 corners must be convex.
    pub fn from_obj(text: &str) -> Result<Self> {
        let mut vertices: Vec<Vec3> = Vec::new();
        let mut triangles = Vec::new();
        let mut unfinished: Option<(usize, String)> = None;
        for (number, line) in lines(text) {
            let line = line.split('#').next().unwrap_or_default().trim_end();
            let (number, line) = match unfinished.take() {
                Some((first, start)) => (first, Cow::Owned(start + line)),
                None => (number, Cow::Borrowed(line)),
            };
            if let Some(start) = line.strip_suffix('\\') {
                unfinished = Some((number, format!("{start} ")));
                continue;
            }
            let mut fields = line.split_whitespace();
            match fields.next() {
                Some("v") => {
                    let mut v = [0.0; 3];
                    for slot in &mut v {
                        *slot = fields
                            .next()
                            .and_then(|f| f.parse().ok())
                            .ok_or_else(|| Error::parse(number, "a vertex needs 3 numbers"))?;
                    }
                    vertices.push(v);
                }
                Some("f") => {
                    let face = fields
                        .map(|f| obj_index(f, vertices.len()))
                        .collect::<Option<Vec<u32>>>()
                        .filter(|f| f.len() >= 3)
                        .ok_or_else(|| Error::parse(number, "the face is not valid"))?;
                    let mut face = face;
                    if is_notched(&face, &vertices) {
                        face.rotate_left(1);
                    }
                    for k in 1..face.len() - 1 {
                        triangles.push([face[0], face[k], face[k + 1]]);
                    }
                }
                _ => {}
            }
        }
        if let Some((number, _)) = unfinished {
            return Err(Error::parse(number, "the file ends within this line"));
        }
        Self::new(vertices, triangles)
    }

    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.triangles
    }

    /// Centre of the bounding box and the radius of the sphere around it.
    pub fn bounds(&self) -> (Vec3, f64) {
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in &self.vertices {
            for k in 0..3 {
                low[k] = low[k].min(v[k]);
                high[k] = high[k].max(v[k]);
            }
        }
        let centre = [0, 1, 2].map(|k| (low[k] + high[k]) / 2.0);
        let radius = self
            .vertices
            .iter()
            .map(|v| length(sub(*v, centre)))
            .fold(0.0, f64::max);
        (centre, radius)
    }

    /// Area-weighted vertex normals, for smooth shading.
    pub fn normals(&self) -> Vec<Vec3> {
        let mut normals = vec![[0.0; 3]; self.vertices.len()];
        for t in &self.triangles {
            let [a, b, c] = self.corners(t);
            let n = cross(sub(b, a), sub(c, a));
            for &i in t {
                for k in 0..3 {
                    normals[i as usize][k] += n[k];
                }
            }
        }
        for n in &mut normals {
            let l = length(*n);
            if l > 0.0 {
                *n = n.map(|v| v / l);
            }
        }
        normals
    }

    /// The nearest point of the surface along a ray, seen from either side.
    /// Checks every triangle; add a spatial index if large meshes need it.
    pub fn pick(&self, origin: Vec3, direction: Vec3) -> Option<Hit> {
        let mut nearest: Option<Hit> = None;
        for (triangle, t) in self.triangles.iter().enumerate() {
            let [a, b, c] = self.corners(t);
            // Moeller-Trumbore
            let (e1, e2) = (sub(b, a), sub(c, a));
            let p = cross(direction, e2);
            let det = dot(e1, p);
            // Slivers and triangles seen edge-on give a meaningless intersection.
            if det.abs() <= 1e-10 * length(e1) * length(e2) * length(direction) {
                continue;
            }
            let s = sub(origin, a);
            let u = dot(s, p) / det;
            let q = cross(s, e1);
            let v = dot(direction, q) / det;
            let distance = dot(e2, q) / det;
            // A hair of tolerance, or rays slip through between two triangles.
            let edge = -1e-12;
            if u < edge || v < edge || u + v > 1.0 - edge || distance.is_nan() || distance < 0.0 {
                continue;
            }
            if nearest.is_none_or(|n| distance < n.distance) {
                nearest = Some(Hit {
                    point: [0, 1, 2].map(|k| origin[k] + distance * direction[k]),
                    triangle,
                    distance,
                });
            }
        }
        nearest
    }

    fn corners(&self, t: &[u32; 3]) -> [Vec3; 3] {
        t.map(|i| self.vertices[i as usize])
    }
}

/// OBJ indices start at 1; negative ones count back from the latest vertex.
fn obj_index(field: &str, count: usize) -> Option<u32> {
    let index: i64 = field.split('/').next()?.parse().ok()?;
    let zero_based = if index > 0 {
        index - 1
    } else if index < 0 {
        i64::try_from(count).ok()? + index
    } else {
        return None;
    };
    u32::try_from(zero_based).ok()
}

/// Whether splitting a quad from its first corner would cover the notch of a concave
/// one. Splitting it from the next corner is right then.
fn is_notched(face: &[u32], vertices: &[Vec3]) -> bool {
    let corner = |i: usize| face.get(i).and_then(|&i| vertices.get(i as usize));
    let (4, Some(&a), Some(&b), Some(&c), Some(&d)) =
        (face.len(), corner(0), corner(1), corner(2), corner(3))
    else {
        return false;
    };
    let across = sub(c, a);
    dot(cross(sub(b, a), across), cross(across, sub(d, a))) < 0.0
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two parallel unit squares, at z = 0 and z = 1.
    const OBJ: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nf 1 2 3 4\n\
                       v 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\nf -4/1/1 -3/2/1 -2//1 -1\n";

    #[test]
    fn reads_polygons_and_relative_indices() {
        let m = Mesh::from_obj(OBJ).unwrap();
        assert_eq!(m.vertices().len(), 8);
        assert_eq!(m.triangles(), &[[0, 1, 2], [0, 2, 3], [4, 5, 6], [4, 6, 7]]);
        assert_eq!(m.bounds().0, [0.5; 3]);
    }

    #[test]
    fn picks_the_nearest_surface_not_a_vertex() {
        let m = Mesh::from_obj(OBJ).unwrap();
        let hit = m.pick([0.3, 0.6, 5.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(hit.point, [0.3, 0.6, 1.0]);
        assert!(m.pick([2.0, 0.5, 5.0], [0.0, 0.0, -1.0]).is_none());
        assert!(m.pick([0.3, 0.6, 5.0], [0.0, 0.0, 1.0]).is_none());
    }

    #[test]
    fn the_shared_diagonal_has_no_gap() {
        let m = Mesh::from_obj(OBJ).unwrap();
        for i in 0..=100 {
            let t = f64::from(i) / 100.0;
            assert!(m.pick([t, t, 5.0], [0.0, 0.0, -1.0]).is_some(), "{t}");
        }
    }

    #[test]
    fn a_triangle_without_area_is_never_hit() {
        let sliver = vec![[0.0, 0.0, 1.0], [1e-17, 0.0, 1.0], [0.1, 1e-17, 0.9]];
        let m = Mesh::new(sliver, vec![[0, 1, 2]]).unwrap();
        assert!(m.pick([0.0, 0.0, 5.0], [0.0, 0.0, -10.0]).is_none());
    }

    #[test]
    fn reads_files_as_other_programs_write_them() {
        let plain = Mesh::from_obj("v 0 0 0\nv 1 0 0\nv 1 1 0\nv 9 9 9\nf 1 2 3\n").unwrap();
        for text in [
            "\u{feff}v 0 0 0\nv 1 0 0\nv 1 1 0\nv 9 9 9\nf 1 2 3\n",
            "v 0 0 0\rv 1 0 0\rv 1 1 0\rv 9 9 9\rf 1 2 3\r",
            "v 0 0 0\r\nv 1 0 0 # b\r\nv 1 1 \\\r\n0\r\nv 9 9 9\r\nf 1 2 \\\r\n 3 # a face\r\n",
        ] {
            assert_eq!(Mesh::from_obj(text).unwrap(), plain, "{text:?}");
        }
        let error = Mesh::from_obj("v 0 0 0\nf 1 \\\n x \\\n1\n").unwrap_err();
        assert!(matches!(error, Error::Parse { line: 2, .. }));
        assert!(Mesh::from_obj("v 0 0 0\nf 1 1 1\nf 1 1 \\").is_err());
    }

    #[test]
    fn the_notch_of_a_concave_quad_stays_open() {
        for face in ["1 2 3 4", "2 3 4 1", "3 4 1 2", "4 1 2 3", "4 3 2 1"] {
            let obj = format!("v 0 0 0\nv 1 0.5 0\nv 2 0 0\nv 1 2 0\nf {face}\n");
            let m = Mesh::from_obj(&obj).unwrap();
            let down = |x, y| m.pick([x, y, 5.0], [0.0, 0.0, -1.0]);
            assert!(down(1.0, 0.2).is_none(), "{face}");
            assert!(down(1.0, 1.0).is_some() && down(0.3, 0.3).is_some());
            let z = m.normals()[0][2];
            assert!(m.normals().iter().all(|n| (n[2] - z).abs() < 1e-12));
        }
    }

    #[test]
    fn broken_files_are_refused() {
        assert!(Mesh::from_obj("v 0 0\n").is_err());
        assert!(Mesh::from_obj("v 0 0 0\nf 1 2 3\n").is_err());
        assert!(Mesh::from_obj("v 0 0 0\nf 0 1 1\n").is_err());
        assert!(Mesh::from_obj("").is_err());
    }
}
