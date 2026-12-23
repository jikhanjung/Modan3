//! Stand-in data for when no file is given.

use modan3_core::mesh::Mesh;

/// A unit sphere with `n` rings.
pub fn sphere(n: u32) -> Mesh {
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for ring in 0..=n {
        let (s, c) = (std::f64::consts::PI * f64::from(ring) / f64::from(n)).sin_cos();
        for step in 0..=2 * n {
            let (y, x) = (std::f64::consts::PI * f64::from(step) / f64::from(n)).sin_cos();
            vertices.push([s * x, s * y, c]);
            if ring < n && step < 2 * n {
                let a = ring * (2 * n + 1) + step;
                let b = a + 2 * n + 1;
                triangles.extend([[a, b, a + 1], [a + 1, b, b + 1]]);
            }
        }
    }
    Mesh::new(vertices, triangles).expect("the sphere is valid")
}

/// Centres a mesh and scales it to the unit sphere.
pub fn fit(mesh: &Mesh) -> Mesh {
    let (centre, radius) = mesh.bounds();
    let radius = if radius > 0.0 { radius } else { 1.0 };
    let vertices = mesh
        .vertices()
        .iter()
        .map(|v| [0, 1, 2].map(|k| (v[k] - centre[k]) / radius))
        .collect();
    Mesh::new(vertices, mesh.triangles().to_vec()).expect("same faces as before")
}
