//! A data set as the page gets it when it is chosen.

use modan3_study::{Entry, Mark, Region, Set};
use serde::Serialize;

use crate::Table;

/// Components that are listed.
const LISTED: usize = 6;

/// Everything but the coordinates, which follow as [`coordinates`].
#[derive(Serialize)]
pub struct Details {
    id: u64,
    name: String,
    dimension: usize,
    /// Code and name of each. Empty if every specimen may have more.
    pub(crate) landmarks: Vec<[String; 2]>,
    /// Lines between places of a full configuration: first `edges` between two landmarks,
    /// then one for each open curve.
    strokes: Vec<Vec<usize>>,
    edges: usize,
    curves: Vec<Curve>,
    /// Changes of it are told in the same form.
    #[serde(flatten)]
    pub(crate) table: Table,
    unit: &'static str,
    decimals: usize,
    pub(crate) specimens: Vec<Specimen>,
    pub(crate) analysis: Option<Analysis>,
    /// Why the shapes cannot be compared, if there is no analysis.
    pub(crate) why: Option<String>,
}

#[derive(Serialize)]
struct Curve {
    name: String,
    closed: bool,
    count: usize,
}

#[derive(Serialize)]
pub(crate) struct Specimen {
    size: Option<f64>,
    /// From the units of the landmarks to the unit of the sizes.
    scale: f64,
    /// Width and height.
    picture: Option<[usize; 2]>,
    model: bool,
    problem: Option<String>,
    /// The part with the specimen.
    frame: Option<Region>,
    /// Where landmarks can be.
    extent: Region,
    step: f64,
    pub(crate) analysed: bool,
    /// Points of each curve.
    pub(crate) traces: Vec<usize>,
}

#[derive(Serialize)]
pub(crate) struct Analysis {
    /// What the user should know about it.
    caution: Option<&'static str>,
    explained: Vec<f64>,
    mean: Vec<[f64; 2]>,
}

impl From<&Set> for Details {
    fn from(set: &Set) -> Self {
        let study = set.study.as_ref();
        let analysed = |i: usize| study.is_ok_and(|s| s.analysed.binary_search(&i).is_ok());
        let specimen = |(i, e): (usize, &Entry)| Specimen {
            size: e.size(),
            scale: e.scale,
            picture: e.picture.as_ref().map(|p| p.size),
            model: e.model.is_some(),
            problem: e.problem.clone(),
            frame: e.region(0.04),
            extent: e.extent(),
            step: e.step(),
            analysed: analysed(i),
            traces: e.traces.iter().map(Vec::len).collect(),
        };
        Self {
            id: set.id,
            name: set.name.clone(),
            dimension: set.dimension,
            landmarks: (set.landmarks.iter())
                .map(|l| [l.code.clone(), l.name.clone()])
                .collect(),
            strokes: set.strokes(),
            edges: set.edges.len(),
            curves: (set.curves.iter())
                .map(|c| Curve {
                    name: c.name.clone(),
                    closed: c.closed,
                    count: c.count,
                })
                .collect(),
            table: Table::of(set, &[]),
            unit: set.unit.label(),
            decimals: set.decimals,
            specimens: set.entries.iter().enumerate().map(specimen).collect(),
            analysis: study.ok().map(|s| Analysis {
                caution: s.caution(),
                explained: s.pca.explained.iter().take(LISTED).copied().collect(),
                mean: s.mean.clone(),
            }),
            why: study.err().cloned(),
        }
    }
}

/// Little-endian f64: the landmarks of every specimen, each with as many coordinates as the
/// set has dimensions, then both coordinates of every point of the curves, specimen after
/// specimen. A landmark still to be placed is not a number, an absent one is infinite.
pub fn coordinates(set: &Set) -> Vec<u8> {
    let landmarks: usize = set.entries.iter().map(|e| e.landmarks.len()).sum();
    let points: usize = (set.entries.iter().flat_map(|e| &e.traces))
        .map(Vec::len)
        .sum();
    let mut out = Vec::with_capacity(8 * (set.dimension * landmarks + 2 * points));
    for mark in set.entries.iter().flat_map(|e| &e.landmarks) {
        let at = match mark {
            Mark::At(at) => *at,
            Mark::Open => [f64::NAN; 3],
            Mark::Absent => [f64::INFINITY; 3],
        };
        for v in &at[..set.dimension] {
            out.extend(v.to_le_bytes());
        }
    }
    for v in (set.entries.iter())
        .flat_map(|e| e.traces.iter().flatten())
        .flatten()
    {
        out.extend(v.to_le_bytes());
    }
    out
}
