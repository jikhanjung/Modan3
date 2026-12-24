//! The shape space: the plot of the scores and the shape at a position in it.

use modan3_core::plot::{ellipse, ticks};
use modan3_demo::{GROUPS, LANDMARK_NAMES, around};
use serde::{Deserialize, Serialize};

use crate::{Api, Lattice, Result, short};

#[derive(Deserialize)]
pub struct PlotRequest {
    axes: [usize; 2],
    by_locality: bool,
    /// Of the plot, in pixels.
    size: [f64; 2],
}

#[derive(Serialize)]
pub struct Plot {
    /// Specimens in the analysis, with their positions.
    members: Vec<usize>,
    points: Vec<[f64; 2]>,
    groups: Vec<Group>,
    /// The corners of the plot; one unit is as long across as it is upwards.
    low: [f64; 2],
    high: [f64; 2],
    /// Round numbers on both axes, with one step.
    ticks: [Vec<f64>; 2],
    /// Where the specimens begin and end on each axis.
    ends: [[End; 2]; 2],
}

#[derive(Serialize)]
struct Group {
    name: &'static str,
    /// Indices into [`Plot::points`].
    members: Vec<usize>,
    hull: Vec<[f64; 2]>,
    ellipse: Vec<[f64; 2]>,
}

/// A position on an axis and the shape there.
#[derive(Serialize)]
struct End {
    value: f64,
    shape: Vec<[f32; 2]>,
}

#[derive(Deserialize)]
pub struct ShapeRequest {
    axes: [usize; 2],
    position: [f64; 2],
    /// The shape of this specimen itself instead, with all its components.
    specimen: Option<usize>,
    factor: f64,
    /// Width by height of the drawing.
    aspect: f64,
    /// The specimen whose photograph is bent to the shape.
    photograph: Option<usize>,
}

#[derive(Serialize)]
pub struct Shape {
    shape: Vec<[f32; 2]>,
    /// The corners of the drawing.
    low: [f64; 2],
    high: [f64; 2],
    grid: Lattice,
    photograph: Option<Lattice>,
    distance: f64,
    nearest: Vec<(usize, f64)>,
    moved: Vec<(usize, f64)>,
}

impl Api {
    pub fn plot(&self, request: PlotRequest) -> Result<Plot> {
        let PlotRequest {
            axes,
            by_locality,
            size,
        } = request;
        self.check(axes)?;
        let study = &self.study;
        let at: Vec<[f64; 2]> = (0..study.analysed.len())
            .map(|i| study.score(i, axes))
            .collect();
        let entry = |i: usize| &study.entries[study.analysed[i]];
        let mut names: Vec<&'static str> = GROUPS.to_vec();
        if by_locality {
            names.clear();
            for e in &study.entries {
                if !names.contains(&e.locality) {
                    names.push(e.locality);
                }
            }
        }
        let groups: Vec<Group> = names
            .into_iter()
            .map(|name| {
                let belongs = |i: &usize| {
                    let e = entry(*i);
                    name == if by_locality {
                        e.locality
                    } else {
                        GROUPS[e.group]
                    }
                };
                let members: Vec<usize> = (0..at.len()).filter(belongs).collect();
                let places: Vec<[f64; 2]> = members.iter().map(|&i| at[i]).collect();
                Group {
                    name,
                    hull: study.hull(&members, axes),
                    ellipse: ellipse(&places, 0.9, 90).unwrap_or_default(),
                    members,
                }
            })
            .collect();

        // The ellipses reach farther than the points; the plot must not change with them.
        let all: Vec<[f64; 2]> = groups
            .iter()
            .flat_map(|g| g.ellipse.iter().chain(&g.hull))
            .copied()
            .collect();
        let (low, high) = widened(around(&all, 0.04), size[0] / size[1]);
        let count = |k: usize, step: f64| ((high[k] - low[k]) / step).round().max(1.0) as usize;
        // Not more than nine numbers.
        let across = ticks(
            low[0],
            high[0],
            count(0, (high[0] - low[0]) * (90.0 / size[0]).max(0.11)),
        );
        // The same step upwards.
        let step = across.get(1).map_or(0.05, |v| v - across[0]);
        let up = ticks(low[1], high[1], count(1, step));
        let ends = [0, 1].map(|k| {
            let scores = || at.iter().map(|p| p[k]);
            let ends = [
                scores().fold(f64::INFINITY, f64::min),
                scores().fold(f64::NEG_INFINITY, f64::max),
            ];
            ends.map(|value| {
                let mut position = [0.0; 2];
                position[k] = value;
                End {
                    value,
                    shape: short(&study.at(axes, position).shape),
                }
            })
        });
        Ok(Plot {
            members: study.analysed.clone(),
            points: at,
            groups,
            low,
            high,
            ticks: [across, up],
            ends,
        })
    }

    pub fn shape(&self, request: ShapeRequest) -> Result<Shape> {
        self.check(request.axes)?;
        let study = &self.study;
        let analysed = |entry: usize| study.analysed.iter().position(|&i| i == entry);
        let at = match request.specimen {
            Some(entry) => study.of_specimen(analysed(entry).ok_or("not in the analysis")?),
            None => study.at(request.axes, request.position),
        };
        let shape = study.exaggerated(&at.shape, request.factor);
        // As wide as the grid of the mean itself.
        let (low, high) = widened(around(&study.mean, 0.17), request.aspect);
        let photograph = request
            .photograph
            .filter(|i| *i < study.entries.len())
            .and_then(|i| study.draped(i, &shape, [27, 33]));
        Ok(Shape {
            shape: short(&shape),
            low,
            high,
            grid: study.grid(&shape, 16).into(),
            photograph: photograph.map(|g| Lattice {
                area: Vec::new(),
                ..g.into()
            }),
            distance: at.distance,
            nearest: at.nearest.into_iter().take(12).collect(),
            moved: at.moved.into_iter().take(LANDMARK_NAMES.len()).collect(),
        })
    }

    fn check(&self, axes: [usize; 2]) -> Result<()> {
        let known = self.study.pca.components.len();
        if axes[0] == axes[1] || axes.iter().any(|a| *a >= known) {
            return Err("no such axes".into());
        }
        Ok(())
    }
}

/// A box made wider or higher around its middle until its sides have this ratio.
fn widened((low, high): ([f64; 2], [f64; 2]), aspect: f64) -> ([f64; 2], [f64; 2]) {
    let [w, h] = [high[0] - low[0], high[1] - low[1]];
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let more = [(h * aspect - w).max(0.0), (w / aspect - h).max(0.0)].map(|v| v / 2.0);
    (
        [low[0] - more[0], low[1] - more[1]],
        [high[0] + more[0], high[1] + more[1]],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_axes_of_the_plot_have_one_scale_and_one_step() {
        let api = Api::open(None).unwrap();
        for size in [[640.0, 700.0], [400.0, 560.0], [1700.0, 1200.0]] {
            for by_locality in [false, true] {
                let axes = [0, 1];
                let plot = api
                    .plot(PlotRequest {
                        axes,
                        by_locality,
                        size,
                    })
                    .unwrap();
                let scale = [0, 1].map(|k| size[k] / (plot.high[k] - plot.low[k]));
                assert!((scale[0] / scale[1] - 1.0).abs() < 1e-9);
                let step = plot.ticks.each_ref().map(|t| t[1] - t[0]);
                assert!((step[0] / step[1] - 1.0).abs() < 1e-9, "{step:?}");
                for (k, [from, to]) in plot.ends.iter().enumerate() {
                    let inside = |p: &[f64; 2]| from.value <= p[k] && p[k] <= to.value;
                    assert!(plot.points.iter().all(inside));
                    assert!(plot.low[k] < from.value && to.value < plot.high[k]);
                }
                let members: usize = plot.groups.iter().map(|g| g.members.len()).sum();
                assert_eq!(members, 57);
            }
        }
    }

    #[test]
    fn the_shape_of_a_specimen_carries_its_photograph() {
        let api = Api::open(None).unwrap();
        let ask = |specimen, factor| ShapeRequest {
            axes: [0, 1],
            position: [0.0; 2],
            specimen,
            factor,
            aspect: 1.0,
            photograph: specimen,
        };
        let own = api.shape(ask(Some(5), 1.0)).unwrap();
        assert!(own.photograph.is_some() && own.nearest[0].0 == 5);
        let mean = api.shape(ask(None, 3.0)).unwrap();
        assert!(mean.distance < 1e-9 && mean.grid.area.iter().all(|a| (a - 1.0).abs() < 1e-6));
        assert!(api.shape(ask(Some(2), 1.0)).is_err());
        let mut same = ask(None, 1.0);
        same.axes = [1, 1];
        assert!(api.shape(same).is_err());
    }
}
