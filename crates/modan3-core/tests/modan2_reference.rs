//! Real Modan2 data, compared with what Modan2 itself computes from it.

use modan3_core::curve::{CurveSpec, with_semilandmarks};
use modan3_core::efa::{Efa, Normalization, efa_matrix};
use modan3_core::pca::Pca;
use modan3_core::procrustes::gpa;
use modan3_core::shape::Points;
use modan3_core::tps;

const TPS: &str = include_str!("fixtures/phacops_flat.tps");
const REFERENCE: &str = include_str!("fixtures/phacops_flat_modan2.txt");

fn reference(key: &str) -> Vec<f64> {
    let line = REFERENCE
        .lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap_or_else(|| panic!("no {key}"));
    line.split_whitespace()
        .map(|v| v.parse().unwrap_or_else(|e| panic!("{v}: {e}")))
        .collect()
}

fn assert_close(what: &str, ours: &[f64], theirs: &[f64], tolerance: f64) {
    assert_eq!(ours.len(), theirs.len(), "{what}");
    for (i, (a, b)) in ours.iter().zip(theirs).enumerate() {
        assert!((a - b).abs() <= tolerance, "{what}[{i}]: {a} vs {b}");
    }
}

#[test]
fn landmarks_to_pca_agree_with_modan2() {
    let specimens = tps::parse(TPS).unwrap();
    let shapes: Vec<Points> = specimens.into_iter().map(|s| s.landmarks).collect();
    let g = gpa(&shapes).unwrap();
    assert!(g.converged);
    let sizes = reference("centroid_sizes");
    for (a, b) in g.centroid_sizes.iter().zip(&sizes) {
        assert!((a / b - 1.0).abs() < 1e-12);
    }
    assert_eq!(g.centroid_sizes.len(), sizes.len());

    // Orientation is arbitrary, so compare quantities that do not depend on it.
    let first = g.aligned[0].coords();
    let distances: Vec<f64> = g
        .aligned
        .iter()
        .map(|s| {
            let sum: f64 = s
                .coords()
                .iter()
                .zip(first)
                .map(|(a, b)| (a - b).powi(2))
                .sum();
            sum.sqrt()
        })
        .collect();
    assert_close(
        "distance",
        &distances,
        &reference("distances_to_first"),
        1e-6,
    );

    let pca = Pca::fit(&g.shape_matrix().unwrap()).unwrap();
    assert_close(
        "eigenvalue",
        &pca.eigenvalues[..20],
        &reference("eigenvalues"),
        1e-8,
    );
    let pc1: Vec<f64> = pca.scores.iter().map(|s| s[0].abs()).collect();
    assert_close("PC1", &pc1, &reference("abs_pc1_scores"), 1e-6);
}

/// Traced outlines go through both routes and reach the same PCA.
#[test]
fn outlines_reach_pca_as_semilandmarks_and_as_efa() {
    let outline = |k: f64| {
        let coords = (0..300)
            .flat_map(|i| {
                let t = f64::from(i) * std::f64::consts::TAU / 300.0;
                [3.0 * t.cos() + k * (2.0 * t).cos(), 2.0 * t.sin()]
            })
            .collect();
        Points::new(2, coords).unwrap()
    };
    let traces: Vec<Points> = [0.1, 0.2, 0.3, 0.4, 0.5].map(outline).to_vec();

    let semi: Vec<Points> = traces
        .iter()
        .map(|trace| {
            let none = Points::new(2, vec![]).unwrap();
            let spec = CurveSpec {
                trace,
                count: 40,
                closed: true,
            };
            with_semilandmarks(&none, &[spec]).unwrap()
        })
        .collect();
    let semi = Pca::fit(&gpa(&semi).unwrap().shape_matrix().unwrap()).unwrap();
    let efa = Pca::fit(&efa_matrix(&traces, 12, Normalization::Full).unwrap()).unwrap();
    for pca in [&semi, &efa] {
        assert!(
            pca.explained[0] > 0.95,
            "one parameter varies, so one PC leads"
        );
        let pc1: Vec<f64> = pca.scores.iter().map(|s| s[0]).collect();
        assert!(pc1.is_sorted() || pc1.iter().rev().is_sorted());
    }
    // A position in PCA space can be drawn as an outline again.
    let shape = Efa::from_vector(&efa.shape_at(&[0.01])).unwrap();
    assert_eq!(shape.outline(100).unwrap().len(), 100);
}
