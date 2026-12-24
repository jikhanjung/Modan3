//! The shape space: the plot of the scores and the shape at a position in it.

use modan3_core::plot::{ellipse, ticks};
use modan3_study::{Region, Study, around};
use serde::{Deserialize, Serialize};

use crate::{Api, Lattice, Result, short};

#[derive(Deserialize)]
pub struct PlotRequest {
    axes: [usize; 2],
    /// The variable whose values have colours.
    by: Option<usize>,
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
    /// Empty if there is no variable.
    name: String,
    /// Its mark and colour, or none for all the others.
    sign: Option<usize>,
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
    /// The specimen whose photograph is bent to the shape. If it has none, or is not complete,
    /// that of the nearest one is.
    photograph: Option<usize>,
}

#[derive(Serialize)]
pub struct Shape {
    shape: Vec<[f32; 2]>,
    /// The corners of the drawing.
    low: [f64; 2],
    high: [f64; 2],
    /// Not for shapes in space.
    grid: Option<Lattice>,
    photograph: Option<Bent>,
    distance: f64,
    nearest: Vec<(usize, f64)>,
    moved: Vec<(usize, f64)>,
}

/// A part of the photograph of a specimen, whose corners lie on the nodes.
#[derive(Serialize)]
struct Bent {
    specimen: usize,
    part: Region,
    grid: Lattice,
}

impl Api {
    pub fn plot(&self, set: u64, request: PlotRequest) -> Result<Plot> {
        let PlotRequest { axes, by, size } = request;
        let set = self.set(set)?;
        let study = set.study.as_ref()?;
        check(study, axes)?;
        if by.is_some_and(|v| v >= set.variables.len()) {
            return Err("no such variable".into());
        }
        let at: Vec<[f64; 2]> = (0..study.analysed.len())
            .map(|i| study.score(i, axes))
            .collect();
        let groups: Vec<Group> = (set.legend(by).into_iter())
            .map(|group| {
                let members: Vec<usize> = (group.members.iter())
                    .filter_map(|i| study.analysed.binary_search(i).ok())
                    .collect();
                let places: Vec<[f64; 2]> = members.iter().map(|&i| at[i]).collect();
                Group {
                    name: group.name,
                    sign: group.sign,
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
            .chain(&at)
            .copied()
            .collect();
        let [low, high] = widened(around(&all, 0.04), size[0] / size[1]);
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

    pub fn shape(&self, set: u64, request: ShapeRequest) -> Result<Shape> {
        let set = self.set(set)?;
        let study = set.study.as_ref()?;
        check(study, request.axes)?;
        let at = match request.specimen {
            Some(entry) => {
                let analysed = study.analysed.binary_search(&entry);
                study.of_specimen(analysed.map_err(|_| "not in the analysis")?)
            }
            None => study.at(request.axes, request.position),
        };
        let shape = study.exaggerated(&at.shape, request.factor);
        // As wide as the grid of the mean itself.
        let [low, high] = widened(around(&study.mean, 0.17), request.aspect);
        let bent = |specimen: usize| {
            let entry = (set.entries.get(specimen)).filter(|e| e.picture.is_some())?;
            let own: Vec<[f64; 2]> = super::pairs(&set.configuration(entry)?);
            let part = entry.region(0.15)?;
            let grid = study.draped(&own, part, &shape, [27, 33])?;
            Some(Bent {
                specimen,
                part,
                grid: Lattice {
                    area: Vec::new(),
                    ..grid.into()
                },
            })
        };
        let photograph = request.photograph.and_then(|chosen| {
            let near = at.nearest.iter().map(|n| n.0);
            std::iter::once(chosen).chain(near).find_map(bent)
        });
        Ok(Shape {
            shape: short(&shape),
            low,
            high,
            grid: study.grid(&shape, 16).map(Lattice::from),
            photograph,
            distance: at.distance,
            nearest: at.nearest,
            moved: at.moved.into_iter().take(3).collect(),
        })
    }
}

fn check(study: &Study, axes: [usize; 2]) -> Result<()> {
    let known = study.pca.components.len();
    if axes[0] == axes[1] || axes.iter().any(|a| *a >= known) {
        return Err("no such axes".into());
    }
    Ok(())
}

/// A box made wider or higher around its middle until its sides have this ratio.
fn widened(region: Option<Region>, aspect: f64) -> Region {
    let [low, high] = region.unwrap_or([[0.0; 2], [1.0; 2]]);
    let [w, h] = [high[0] - low[0], high[1] - low[1]];
    let aspect = if aspect.is_finite() && aspect > 0.0 {
        aspect
    } else {
        1.0
    };
    let more = [(h * aspect - w).max(0.0), (w / aspect - h).max(0.0)].map(|v| v / 2.0);
    [
        [low[0] - more[0], low[1] - more[1]],
        [high[0] + more[0], high[1] + more[1]],
    ]
}

#[cfg(test)]
impl ShapeRequest {
    pub(crate) fn of_specimen(specimen: usize) -> Self {
        Self {
            axes: [0, 1],
            position: [0.0; 2],
            specimen: Some(specimen),
            factor: 1.0,
            aspect: 1.0,
            photograph: Some(specimen),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn photos(api: &Api) -> u64 {
        api.state().own[1].id
    }

    #[test]
    fn both_axes_of_the_plot_have_one_scale_and_one_step() {
        let api = Api::open(None, None);
        for size in [[640.0, 700.0], [400.0, 560.0], [1700.0, 1200.0]] {
            for by in [None, Some(0), Some(1)] {
                let axes = [0, 1];
                let request = PlotRequest { axes, by, size };
                let plot = api.plot(photos(&api), request).unwrap();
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
        let api = Api::open(None, None);
        let shape = |request| api.shape(photos(&api), request);
        let own = shape(ShapeRequest::of_specimen(5)).unwrap();
        let whose = |shape: &Shape| shape.photograph.as_ref().map(|p| p.specimen);
        assert!(whose(&own) == Some(5) && own.nearest[0].0 == 5);
        let mean = shape(ShapeRequest {
            specimen: None,
            factor: 3.0,
            ..ShapeRequest::of_specimen(5)
        });
        let mean = mean.unwrap();
        let same = |a: &f32| (a - 1.0).abs() < 1e-6;
        assert!(mean.distance < 1e-9 && mean.grid.unwrap().area.iter().all(same));
        let unfinished = shape(ShapeRequest::of_specimen(2));
        assert!(unfinished.is_err());
        // One without a picture shows that of the nearest with one.
        let drawn = shape(ShapeRequest::of_specimen(9)).unwrap();
        let with = |n: &&(usize, f64)| api.state().own[1].entries[n.0].picture.is_some();
        let near = drawn.nearest.iter().find(with).unwrap().0;
        assert!(near != 9 && whose(&drawn) == Some(near));
        let none = shape(ShapeRequest {
            photograph: None,
            ..ShapeRequest::of_specimen(5)
        });
        assert!(none.unwrap().photograph.is_none());
        let one_axis = shape(ShapeRequest {
            axes: [1, 1],
            ..ShapeRequest::of_specimen(5)
        });
        assert!(one_axis.is_err());
    }
}
