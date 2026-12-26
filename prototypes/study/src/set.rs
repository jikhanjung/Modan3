//! A data set as the screens need it.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use modan3_core::curve::{CurveSpec, with_semilandmarks};
use modan3_core::shape::Points;

use crate::keeper::Place;
use crate::{Model, Picture, Study};

/// Marks and colours for groups. What comes after them shares one sign.
pub const GROUPS: usize = 6;

/// Two corners, the smaller values first.
pub type Region = [[f64; 2]; 2];

/// Sets follow each other as in the tree: those inside a set come right after it.
#[derive(Debug, Clone)]
pub struct Set {
    /// Unlike that of any other set in this process.
    pub id: u64,
    pub name: String,
    /// How many sets it lies in.
    pub depth: usize,
    /// 2 for photographs, 3 for models.
    pub dimension: usize,
    /// Empty if nobody has said which there are. Then every specimen may have more.
    pub landmarks: Vec<Landmark>,
    /// The wireframe, as indices into `landmarks`.
    pub edges: Vec<[usize; 2]>,
    pub curves: Vec<Curve>,
    pub variables: Vec<Variable>,
    pub entries: Vec<Entry>,
    /// The unit of the centroid sizes.
    pub unit: Unit,
    /// How many decimals the centroid sizes need.
    pub decimals: usize,
    /// Or why the shapes cannot be compared, for the user.
    pub study: Result<Study, String>,
    /// Its place in a copy on the shelf, whose files must not be removed as long as anyone shows it.
    /// `None` if nothing of it is kept.
    pub(crate) kept: Option<Place>,
}

#[derive(Debug, Clone)]
pub struct Landmark {
    /// Short enough for a list of numbers. Can be empty.
    pub code: String,
    /// What it is. Never empty.
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct Curve {
    pub name: String,
    /// A closed one is for elliptic Fourier analysis and not part of the shapes.
    pub closed: bool,
    /// Semi-landmarks on it, the same for all specimens. 0 for a closed one.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    /// At first the most frequent come first. While the table is edited each keeps its place,
    /// which gives its mark and colour, and an empty text is a place that is free: see
    /// [`Variable::used`].
    pub values: Vec<String>,
    /// Names of genera and species are written in italics.
    pub taxon: bool,
    /// Its own through every move and rename, and when it is brought back after it was removed.
    pub(crate) key: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mark {
    /// Still to be placed.
    Open,
    /// Looked for and not there.
    Absent,
    /// The third coordinate is 0 on photographs.
    At([f64; 3]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Pixels,
    Millimetres,
    Nothing,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub note: String,
    /// For each of [`Set::variables`] an index into its values.
    pub values: Vec<Option<usize>>,
    /// One for each of [`Set::landmarks`]. If that is empty, as many as were placed here.
    pub landmarks: Vec<Mark>,
    /// As traced, for each of [`Set::curves`]. Empty if it is not traced.
    pub traces: Vec<Vec<[f64; 2]>>,
    pub picture: Option<Picture>,
    pub model: Option<Model>,
    /// What is wrong with its files, for the user.
    pub problem: Option<String>,
    pub pixels_per_mm: Option<f64>,
    /// From the units of the landmarks to [`Set::unit`].
    pub scale: f64,
}

/// Specimens that share a value.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub name: String,
    pub members: Vec<usize>,
    /// Its mark and colour, less than [`GROUPS`]. `None` for all that have none of their own.
    pub sign: Option<usize>,
}

impl Mark {
    pub fn at(self) -> Option<[f64; 3]> {
        match self {
            Self::At(at) => Some(at),
            _ => None,
        }
    }

    fn flat(self) -> Option<[f64; 2]> {
        self.at().map(|[x, y, _]| [x, y])
    }
}

impl Unit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pixels => "px",
            Self::Millimetres => "mm",
            Self::Nothing => "단위 없음",
        }
    }
}

impl Variable {
    /// The values that specimens have, with their places.
    pub fn used(&self) -> impl Iterator<Item = (usize, &str)> {
        let all = self.values.iter().map(String::as_str).enumerate();
        all.filter(|(_, v)| !v.is_empty())
    }
}

impl Set {
    /// One that holds nothing yet. Fill it in and call [`Set::finish`].
    pub(crate) fn new(name: impl Into<String>, depth: usize, dimension: usize) -> Self {
        Self {
            id: next_id(),
            name: name.into(),
            depth,
            dimension,
            landmarks: Vec::new(),
            edges: Vec::new(),
            curves: Vec::new(),
            variables: Vec::new(),
            entries: Vec::new(),
            unit: Unit::Nothing,
            decimals: 0,
            study: Err(String::new()),
            kept: None,
        }
    }

    /// What follows from the rest.
    pub(crate) fn finish(mut self) -> Self {
        let entries = &self.entries;
        let measured = |e: &Entry| e.pixels_per_mm.is_some_and(|s| s.is_finite() && s > 0.0);
        self.unit = if self.solid() || entries.is_empty() {
            Unit::Nothing
        } else if entries.iter().all(measured) {
            Unit::Millimetres
        } else if entries.iter().any(|e| e.picture.is_some()) {
            Unit::Pixels
        } else {
            Unit::Nothing
        };
        if self.unit == Unit::Millimetres {
            for e in &mut self.entries {
                e.scale = 1.0 / e.pixels_per_mm.unwrap_or(1.0);
            }
        }
        let mut sizes: Vec<f64> = self.entries.iter().filter_map(Entry::size).collect();
        sizes.sort_by(f64::total_cmp);
        if let Some(middle) = sizes.get(sizes.len() / 2).filter(|s| **s > 0.0) {
            self.decimals = (2.0 - middle.log10().floor()).clamp(0.0, 9.0) as usize;
        }
        self.study = Study::of(&self);
        self
    }

    pub fn solid(&self) -> bool {
        self.dimension == 3
    }

    /// Semi-landmarks on each open curve.
    pub fn counts(&self) -> Vec<usize> {
        let open = self.curves.iter().filter(|c| !c.closed);
        open.map(|c| c.count).collect()
    }

    /// Lines to draw a shape with: the wireframe between landmarks, then each open curve.
    pub fn strokes(&self) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = self.edges.iter().map(|e| e.to_vec()).collect();
        let mut first = self.landmarks.len();
        for count in self.counts() {
            out.push((first..first + count).collect());
            first += count;
        }
        out
    }

    /// Landmarks and semi-landmarks, if the specimen is complete. Landmarks that the set does not
    /// know are not part of the shapes.
    pub fn configuration(&self, entry: &Entry) -> Option<Points> {
        let all: Vec<f64> = (entry.landmarks.iter().take(self.landmarks.len()))
            .map(|m| m.at().map(|at| at[..self.dimension].to_vec()))
            .collect::<Option<Vec<_>>>()?
            .concat();
        let landmarks = Points::new(self.dimension, all).ok()?;
        let open = entry.traces.iter().zip(&self.curves);
        let open: Vec<(Points, usize)> = open
            .filter(|(_, c)| !c.closed)
            .map(|(trace, c)| (points(trace), c.count))
            .collect();
        let curves: Vec<CurveSpec> = open
            .iter()
            .map(|(trace, count)| CurveSpec {
                trace,
                count: *count,
                closed: false,
            })
            .collect();
        with_semilandmarks(&landmarks, &curves).ok()
    }

    /// The variables that sort the specimens into groups. One that is different for nearly
    /// every specimen, such as a number, does not.
    pub fn groupings(&self) -> Vec<usize> {
        let sorts = |v: &usize| {
            let filled = self.entries.iter().filter(|e| e.values[*v].is_some());
            let values = self.variables[*v].used().count();
            values >= 2 && 2 * values <= filled.count()
        };
        (0..self.variables.len()).filter(sorts).collect()
    }

    /// The one to begin with: a taxon if there is one.
    pub fn grouping(&self) -> Option<usize> {
        let all = self.groupings();
        let taxon = all.iter().find(|v| self.variables[**v].taxon);
        taxon.or(all.first()).copied()
    }

    /// Every value of a variable that specimens have, then those that have none. Without a variable all
    /// specimens are one group without a name.
    pub fn by_value(&self, variable: Option<usize>) -> Vec<Group> {
        let Some(v) = variable else {
            return vec![Group {
                name: String::new(),
                members: (0..self.entries.len()).collect(),
                sign: None,
            }];
        };
        let mut groups: Vec<Group> = (self.variables[v].values.iter().enumerate())
            .map(|(i, name)| Group {
                name: name.clone(),
                members: Vec::new(),
                sign: (i < GROUPS).then_some(i),
            })
            .collect();
        let mut rest = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            match e.values[v] {
                Some(value) => groups[value].members.push(i),
                None => rest.push(i),
            }
        }
        groups.retain(|g| !g.members.is_empty());
        if !rest.is_empty() {
            groups.push(Group {
                name: "값 없음".to_owned(),
                members: rest,
                sign: None,
            });
        }
        groups
    }

    /// The groups that a plot can tell apart, then all the others as one.
    pub fn legend(&self, variable: Option<usize>) -> Vec<Group> {
        let mut groups = self.by_value(variable);
        let others = groups.iter().filter(|g| g.sign.is_none()).count();
        if variable.is_some() && others > 1 {
            let rest = groups.split_off(groups.len() - others);
            let mut members: Vec<usize> = rest.into_iter().flat_map(|g| g.members).collect();
            members.sort_unstable();
            groups.push(Group {
                name: "그 밖".to_owned(),
                members,
                sign: None,
            });
        }
        groups
    }
}

impl Entry {
    pub(crate) fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            note: String::new(),
            values: Vec::new(),
            landmarks: Vec::new(),
            traces: Vec::new(),
            picture: None,
            model: None,
            problem: None,
            pixels_per_mm: None,
            scale: 1.0,
        }
    }

    pub fn placed(&self) -> usize {
        self.landmarks.iter().filter_map(|m| m.at()).count()
    }

    /// Centroid size of the landmarks in [`Set::unit`]. `None` until every landmark is
    /// placed, since it would not be comparable.
    pub fn size(&self) -> Option<f64> {
        let all: Option<Vec<[f64; 3]>> = self.landmarks.iter().map(|m| m.at()).collect();
        let all = all.filter(|a| a.len() > 1)?;
        Some(self.scale * Points::new(3, all.concat()).ok()?.centroid_size())
    }

    /// The part of the plane with the landmarks and curves, wider by a share of its larger
    /// side. On a picture it stays inside and keeps to whole pixels, and it is all of the
    /// picture if there is too little to go by. `None` if there is nothing at all.
    pub fn region(&self, margin: f64) -> Option<Region> {
        let marks = self.landmarks.iter().filter_map(|m| m.flat());
        let all: Vec<[f64; 2]> = marks.chain(self.traces.iter().flatten().copied()).collect();
        let whole = self
            .picture
            .as_ref()
            .map(|p| [[0.0; 2], p.size.map(|v| v as f64)]);
        let Some([_, edge]) = whole else {
            let [low, high] = around(&all, margin)?;
            // One point, or points on a line along an axis, still need some room.
            let side = (high[0] - low[0]).max(high[1] - low[1]);
            let room = if side > 0.0 { 0.05 * side } else { 1.0 };
            let more = [0, 1].map(|k| if high[k] > low[k] { 0.0 } else { room });
            return Some([
                [low[0] - more[0], low[1] - more[1]],
                [high[0] + more[0], high[1] + more[1]],
            ]);
        };
        let clipped = around(&all, margin).map(|[low, high]| {
            [
                [0, 1].map(|k| low[k].floor().max(0.0)),
                [0, 1].map(|k| high[k].ceil().min(edge[k])),
            ]
        });
        // Landmarks that lie beside the picture or all in one corner say nothing.
        let enough = |r: &Region| (0..2).all(|k| r[1][k] - r[0][k] >= 0.02 * edge[k].min(500.0));
        clipped.filter(|r| all.len() > 2 && enough(r)).or(whole)
    }

    /// Where landmarks can be: on the picture, or else around those that there are.
    pub fn extent(&self) -> Region {
        match &self.picture {
            Some(p) => [[0.0; 2], p.size.map(|v| v as f64)],
            None => self.region(0.15).unwrap_or([[0.0; 2], [1000.0, 800.0]]),
        }
    }

    /// The smallest useful change of a coordinate: a pixel of the picture.
    pub fn step(&self) -> f64 {
        if self.picture.is_some() {
            return 1.0;
        }
        let [low, high] = self.extent();
        let side = (high[0] - low[0]).max(high[1] - low[1]);
        10.0_f64.powf((side / 1000.0).log10().round())
    }
}

/// The box around points, wider by a share of its larger side.
pub fn around(points: &[[f64; 2]], margin: f64) -> Option<Region> {
    if points.is_empty() {
        return None;
    }
    let end = |k: usize, start: f64, pick: fn(f64, f64) -> f64| {
        points.iter().map(|p| p[k]).fold(start, pick)
    };
    let low = [0, 1].map(|k| end(k, f64::INFINITY, f64::min));
    let high = [0, 1].map(|k| end(k, f64::NEG_INFINITY, f64::max));
    let more = margin * (high[0] - low[0]).max(high[1] - low[1]);
    Some([low.map(|v| v - more), high.map(|v| v + more)])
}

/// The smallest part with the given height for its width that holds a region. It keeps
/// `within` as long as it is not larger than that.
pub fn fitted([low, high]: Region, tall: f64, within: Option<Region>) -> Region {
    let [w, h] = [high[0] - low[0], high[1] - low[1]];
    let size = if h > tall * w {
        [h / tall, h]
    } else {
        [w, tall * w]
    };
    let start = [0, 1].map(|k| {
        let start = (low[k] + high[k] - size[k]) / 2.0;
        match within {
            Some([from, to]) if size[k] <= to[k] - from[k] => start.clamp(from[k], to[k] - size[k]),
            Some([from, to]) => (from[k] + to[k] - size[k]) / 2.0,
            None => start,
        }
    });
    [start, [start[0] + size[0], start[1] + size[1]]]
}

/// Points on a picture as the core library takes them. Those that are no numbers give none.
pub fn points(at: &[[f64; 2]]) -> Points {
    Points::new(2, at.concat())
        .or_else(|_| Points::new(2, Vec::new()))
        .unwrap_or_else(|_| unreachable!("no points are always fine"))
}

/// A number that nothing else in this process has.
pub(crate) fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// A variable and which of its values each specimen has.
pub(crate) fn variable(name: &str, column: &[Option<&str>]) -> (Variable, Vec<Option<usize>>) {
    let mut count: HashMap<&str, usize> = HashMap::new();
    for value in column.iter().flatten() {
        *count.entry(value).or_default() += 1;
    }
    let mut values: Vec<(&str, usize)> = count.into_iter().collect();
    values.sort_unstable_by_key(|(value, n)| (Reverse(*n), *value));
    let place: HashMap<&str, usize> = (values.iter().enumerate()).map(|(i, v)| (v.0, i)).collect();
    let variable = Variable {
        name: name.to_owned(),
        values: values.iter().map(|v| v.0.to_owned()).collect(),
        taxon: is_taxon(name),
        key: next_id(),
    };
    let own = column.iter().map(|v| v.and_then(|v| place.get(v).copied()));
    (variable, own.collect())
}

/// Whether the values of a variable are names of genera or species, going by its own name.
pub(crate) fn is_taxon(variable: &str) -> bool {
    let taxa = [
        "genus",
        "species",
        "taxon",
        "binomen",
        "속",
        "종",
        "속명",
        "종명",
        "학명",
        "분류군",
    ];
    taxa.contains(&variable.trim().to_lowercase().as_str())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Numbers below the one that is asked for, the same in every run.
    pub fn random(mut state: u32) -> impl FnMut(usize) -> usize {
        move |below| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (state >> 16) as usize % below
        }
    }

    fn with_values(column: &[Option<&str>]) -> Set {
        let mut set = Set::new("s", 0, 2);
        let (variable, values) = variable("Species", column);
        set.variables.push(variable);
        for value in values {
            let mut e = Entry::new("e");
            e.values.push(value);
            set.entries.push(e);
        }
        set.finish()
    }

    #[test]
    fn groups_come_by_size_and_the_rest_together() {
        let mut column = vec![Some("b"), Some("a"), Some("b"), None];
        let set = with_values(&column);
        assert!(set.variables[0].taxon);
        assert_eq!(set.variables[0].values, ["b", "a"]);
        assert_eq!(set.groupings(), [] as [usize; 0], "two values among three");
        let names: Vec<_> = (set.legend(Some(0)).into_iter())
            .map(|g| (g.name, g.members, g.sign))
            .collect();
        let expected = [
            ("b".to_owned(), vec![0, 2], Some(0)),
            ("a".to_owned(), vec![1], Some(1)),
            ("값 없음".to_owned(), vec![3], None),
        ];
        assert_eq!(names, expected);
        assert_eq!(set.by_value(None)[0].members, [0, 1, 2, 3]);

        let many = ["c", "d", "e", "f", "g", "h"].map(Some);
        for _ in 0..3 {
            column.extend(many);
        }
        let set = with_values(&column);
        assert_eq!(set.grouping(), Some(0));
        assert_eq!(set.by_value(Some(0)).len(), 9);
        let legend = set.legend(Some(0));
        assert_eq!(legend.len(), GROUPS + 1);
        // Two values that are rarer, and the one without a value.
        assert_eq!(legend[GROUPS].name, "그 밖");
        assert_eq!(legend[GROUPS].members, [0, 1, 2, 3]);
        assert_eq!(legend.iter().map(|g| g.members.len()).sum::<usize>(), 22);
    }

    #[test]
    fn a_region_stays_on_its_picture() {
        let mut e = Entry::new("e");
        assert_eq!(e.region(0.1), None);
        e.landmarks = vec![Mark::At([5.0, 5.0, 0.0])];
        assert_eq!(e.region(0.1), Some([[4.0, 4.0], [6.0, 6.0]]));
        e.landmarks.push(Mark::At([25.0, 5.0, 0.0]));
        assert_eq!(e.region(0.0), Some([[5.0, 4.0], [25.0, 6.0]]));
        assert_eq!(e.step(), 0.01);

        e.picture = Some(Picture::blank([100, 80]));
        let whole = Some([[0.0, 0.0], [100.0, 80.0]]);
        assert_eq!(e.region(0.1), whole, "two landmarks are too few");
        e.landmarks.push(Mark::At([15.5, 40.0, 0.0]));
        assert_eq!(e.region(0.2), Some([[0.0, 0.0], [32.0, 47.0]]));
        e.landmarks.push(Mark::At([900.0, 40.0, 0.0]));
        assert_eq!(e.region(0.0), Some([[5.0, 5.0], [100.0, 40.0]]));
        e.landmarks = vec![Mark::At([-50.0, -9.0, 0.0]); 4];
        assert_eq!(e.region(0.0), whole);
    }

    #[test]
    fn a_part_is_fitted_into_the_picture() {
        let inside = Some([[0.0, 0.0], [100.0, 80.0]]);
        let part = [[0.0, 10.0], [10.0, 40.0]];
        assert_eq!(fitted(part, 1.0, inside), [[0.0, 10.0], [30.0, 40.0]]);
        assert_eq!(fitted(part, 1.0, None), [[-10.0, 10.0], [20.0, 40.0]]);
        let all = [[0.0, 0.0], [100.0, 80.0]];
        assert_eq!(fitted(all, 1.0, inside), [[0.0, -10.0], [100.0, 90.0]]);
    }

    #[test]
    fn sizes_are_in_millimetres_if_every_scale_is_known() {
        let mut set = Set::new("s", 0, 2);
        for scale in [Some(10.0), None] {
            let mut e = Entry::new("e");
            e.landmarks = vec![Mark::At([0.0; 3]), Mark::At([30.0, 40.0, 0.0])];
            e.pixels_per_mm = scale;
            e.picture = Some(Picture::blank([100, 80]));
            set.entries.push(e);
        }
        let mixed = set.clone().finish();
        assert_eq!(mixed.unit, Unit::Pixels);
        set.entries.pop();
        let known = set.finish();
        assert_eq!((known.unit, known.decimals), (Unit::Millimetres, 2));
        let sizes = [&mixed, &known].map(|s| s.entries[0].size().unwrap());
        assert!((sizes[0] / sizes[1] - 10.0).abs() < 1e-12);
    }
}
