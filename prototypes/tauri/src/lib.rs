//! What the window asks of `modan3-core`. No GUI here.

use modan3_core::efa::Efa;
use modan3_core::mesh::Mesh;
use modan3_core::pca::Pca;
use modan3_core::shape::Points;
use modan3_core::{curve, procrustes, tps};
use serde::Serialize;

const TPS: &str = include_str!("../../../crates/modan3-core/tests/fixtures/phacops_flat.tps");

pub struct Api {
    mesh: Mesh,
    notice: Option<String>,
}

#[derive(Serialize)]
pub struct Outline {
    /// Flat `x y x y ...`
    semi: Vec<f64>,
    drawn: Vec<f64>,
}

#[derive(Serialize)]
pub struct Scores {
    pc1: Vec<f64>,
    pc2: Vec<f64>,
    explained: [f64; 2],
}

impl Api {
    /// A file that cannot be read gives the default mesh and a notice for the window: on
    /// Windows nobody sees what a program prints.
    pub fn open(path: Option<&str>) -> Result<Self, String> {
        match (Self::load(path), path) {
            (Err(e), Some(p)) => Ok(Self {
                notice: Some(format!("{p}: {e}")),
                ..Self::load(None)?
            }),
            (loaded, _) => loaded,
        }
    }

    /// Why the file given at the start could not be opened.
    pub fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    fn load(path: Option<&str>) -> Result<Self, String> {
        let text = match path {
            Some(p) => {
                let bytes = std::fs::read(p).map_err(|e| e.to_string())?;
                String::from_utf8_lossy(&bytes).into_owned()
            }
            None => CUBE.to_owned(),
        };
        let mesh = Mesh::from_obj(&text).map_err(|e| e.to_string())?;
        let (centre, radius) = mesh.bounds();
        let radius = if radius > 0.0 { radius } else { 1.0 };
        let vertices = mesh
            .vertices()
            .iter()
            .map(|v| [0, 1, 2].map(|k| (v[k] - centre[k]) / radius))
            .collect();
        let mesh = Mesh::new(vertices, mesh.triangles().to_vec()).map_err(|e| e.to_string())?;
        Ok(Self { mesh, notice: None })
    }

    /// Little-endian: vertex count, index count, position and normal (f32) of each
    /// vertex, then the indices (u32).
    pub fn mesh(&self) -> Vec<u8> {
        let indices = self.mesh.triangles().as_flattened();
        let mut out = Vec::new();
        for n in [self.mesh.vertices().len(), indices.len()] {
            out.extend((n as u32).to_le_bytes());
        }
        for (v, n) in self.mesh.vertices().iter().zip(self.mesh.normals()) {
            for c in v.iter().chain(&n) {
                out.extend((*c as f32).to_le_bytes());
            }
        }
        for i in indices {
            out.extend(i.to_le_bytes());
        }
        out
    }

    pub fn pick(&self, origin: [f64; 3], direction: [f64; 3]) -> Option<[f64; 3]> {
        self.mesh.pick(origin, direction).map(|h| h.point)
    }

    pub fn outline(
        &self,
        points: Vec<f64>,
        semi: usize,
        harmonics: usize,
    ) -> Result<Outline, String> {
        let run = || {
            let trace = Points::new(2, points)?;
            let even = curve::resample(&trace, 720, true)?.centroid();
            let drawn = Efa::from_outline(&trace, harmonics)?.outline(360)?;
            Ok(Outline {
                semi: curve::resample(&trace, semi, true)?.coords().to_vec(),
                drawn: drawn
                    .iter()
                    .flat_map(|p| [p[0] + even[0], p[1] + even[1]])
                    .collect(),
            })
        };
        run().map_err(|e: modan3_core::Error| e.to_string())
    }

    pub fn scores(&self) -> Result<Scores, String> {
        let run = || {
            let shapes: Vec<Points> = tps::parse(TPS)?.into_iter().map(|s| s.landmarks).collect();
            let pca = Pca::fit(&procrustes::gpa(&shapes)?.shape_matrix()?)?;
            Ok(Scores {
                pc1: pca.scores.iter().map(|s| s[0]).collect(),
                pc2: pca.scores.iter().map(|s| s[1]).collect(),
                explained: [pca.explained[0], pca.explained[1]],
            })
        };
        run().map_err(|e: modan3_core::Error| e.to_string())
    }
}

const CUBE: &str = "v -1 -1 -1\nv 1 -1 -1\nv 1 1 -1\nv -1 1 -1\nv -1 -1 1\nv 1 -1 1\nv 1 1 1\n\
v -1 1 1\nf 4 3 2 1\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n";
