//! A data set as the page gets it when it is chosen.

use modan3_study::{Entry, Region, Set};
use serde::Serialize;

use crate::Table;
use crate::drawn::{Drawn, Now};
use crate::saving::{refused, sayings};

/// Components that are listed.
const LISTED: usize = 6;

/// Everything but the coordinates, which follow as [`crate::drawn::coordinates`].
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
    /// The numbers of semi-landmarks now. Those in `curves` are the ones of the analysis.
    pub(crate) counts: Vec<usize>,
    /// Changes of it are told in the same form.
    #[serde(flatten)]
    pub(crate) table: Table,
    unit: &'static str,
    decimals: usize,
    pub(crate) specimens: Vec<Specimen>,
    pub(crate) analysis: Option<Analysis>,
    /// Why the shapes cannot be compared, if there is no analysis.
    pub(crate) why: Option<String>,
    /// Why nothing can be changed here, at length and in short.
    refused: Option<[&'static str; 2]>,
    /// What there can be to say about how it is saved.
    sayings: Vec<&'static str>,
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
    /// How many there are, which differs if `Details::landmarks` is empty.
    pub(crate) landmarks: usize,
    /// The same as it was analysed, if they or the curves have been changed since.
    pub(crate) before: Option<usize>,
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

impl Details {
    /// `now` is what has been changed in it since it was analysed.
    pub(crate) fn new(set: &Set, now: Option<&Now>) -> Self {
        let study = set.study.as_ref();
        let analysed = |i: usize| study.is_ok_and(|s| s.analysed.binary_search(&i).is_ok());
        let drawn = |i: usize| now.and_then(|now| now.specimens.get(&i));
        let size = |drawn: &Drawn, e: &Entry| {
            let landmarks = drawn.landmarks.clone();
            Entry {
                landmarks,
                ..e.clone()
            }
            .size()
        };
        let specimen = |(i, e): (usize, &Entry)| Specimen {
            size: drawn(i).map_or_else(|| e.size(), |drawn| size(drawn, e)),
            scale: e.scale,
            picture: e.picture.as_ref().map(|p| p.size),
            model: e.model.is_some(),
            problem: e.problem.clone(),
            frame: e.region(0.04),
            extent: e.extent(),
            step: e.step(),
            analysed: analysed(i),
            landmarks: drawn(i).map_or(&e.landmarks, |d| &d.landmarks).len(),
            before: drawn(i).map(|_| e.landmarks.len()),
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
            counts: (now.and_then(|now| now.counts.clone()))
                .unwrap_or_else(|| set.curves.iter().map(|c| c.count).collect()),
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
            refused: refused(set),
            sayings: sayings(set),
        }
    }
}
