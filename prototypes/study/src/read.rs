//! Reading the sets of a copy, and with them what the keeper has to know to write into it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use modan3_core::Error;
use modan3_core::library::{
    AttachmentKind, CurveId, Dataset, DatasetId, LandmarkId, LandmarkValue, Library, SpecimenId,
    Trace, Variable,
};

use crate::changed;
use crate::set::variable;
use crate::{Curve, Entry, Landmark, Mark, Model, Picture, Set};

/// The rows of the database behind a [`Set`], in its order.
pub(crate) struct Rows {
    pub dataset: DatasetId,
    pub uuid: String,
    pub dimension: usize,
    /// Nobody has said which landmarks there are: [`Set::landmarks`] is empty, whatever is in
    /// `landmarks` here.
    pub free: bool,
    pub specimens: Vec<SpecimenId>,
    /// By [`crate::Variable::key`].
    pub variables: HashMap<u64, Variable>,
    pub landmarks: Vec<LandmarkId>,
    pub shapes: Vec<Arc<Shape>>,
    /// Only those that are shown, see [`set`].
    pub curves: Vec<CurveId>,
    /// Semi-landmarks. `None` for a closed curve.
    pub counts: Vec<Option<usize>>,
}

/// What is recorded of the shape of a specimen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    /// `None` is still to be placed. In a set without a list the last one is always recorded.
    pub landmarks: Vec<Option<LandmarkValue>>,
    /// Of each curve that is shown.
    pub traces: Vec<Option<Trace>>,
}

impl Shape {
    /// Without what is open at the end.
    pub fn trim(&mut self) {
        while self.landmarks.last().is_some_and(Option::is_none) {
            self.landmarks.pop();
        }
    }
}

/// Every data set of a copy, those inside another one right after it. The database is closed
/// again.
pub(crate) fn copy(folder: &Path) -> Result<(Vec<Set>, Vec<Rows>), Error> {
    let mut library = Library::open(folder)?;
    // As it is at one moment, while another window may be writing. That needs a lock, which a disk
    // that can only be read does not give.
    let all = library.change(|library| sets(library, folder));
    let all = all.or_else(|_| sets(&library, folder))?;
    drop(library);
    let (mut sets, rows): (Vec<Set>, Vec<Rows>) = all.into_iter().unzip();
    look_at_pictures(&mut sets);
    Ok((sets.into_iter().map(Set::finish).collect(), rows))
}

fn sets(library: &Library, folder: &Path) -> Result<Vec<(Set, Rows)>, Error> {
    let all = library.datasets()?;
    let mut inside: HashMap<Option<DatasetId>, Vec<&Dataset>> = HashMap::new();
    for d in &all {
        inside.entry(d.parent).or_default().push(d);
    }
    let mut out = Vec::new();
    let mut open: Vec<(&Dataset, usize)> = Vec::new();
    let below = |parent, depth| {
        let children = inside.get(&parent).into_iter().flatten();
        children.rev().map(move |d| (*d, depth))
    };
    open.extend(below(None, 0));
    while let Some((d, depth)) = open.pop() {
        out.push(set(library, d, depth, folder)?);
        open.extend(below(Some(d.id), depth + 1));
    }
    Ok(out)
}

fn set(
    library: &Library,
    dataset: &Dataset,
    depth: usize,
    folder: &Path,
) -> Result<(Set, Rows), Error> {
    let mut set = Set::new(dataset.name.clone(), depth, dataset.dimension);
    let defs = library.landmark_defs(dataset.id)?;
    // The list may only have come from placing landmarks. The mark that says so was written before
    // the first of them, so it is read after them.
    let free = defs.is_empty() || changed::free(folder).contains(&dataset.uuid);
    let place: HashMap<_, _> = defs.iter().enumerate().map(|(i, d)| (d.id, i)).collect();
    if !free {
        set.landmarks = (defs.iter().enumerate())
            .map(|(i, d)| landmark(i, d.name.trim(), d.description.trim()))
            .collect();
        set.edges = (library.edges(dataset.id)?.into_iter())
            .filter_map(|[a, b]| Some([*place.get(&a)?, *place.get(&b)?]))
            .collect();
    }

    let specimens = library.specimens(dataset.id)?;
    let mut values: HashMap<_, HashMap<SpecimenId, String>> = HashMap::new();
    for (specimen, variable, value) in library.values(dataset.id)? {
        values.entry(variable).or_default().insert(specimen, value);
    }
    let mut own_values = vec![Vec::new(); specimens.len()];
    let mut variables = HashMap::new();
    for v in library.variables(dataset.id)? {
        let known = values.remove(&v.id).unwrap_or_default();
        let column: Vec<Option<&str>> = (specimens.iter())
            .map(|s| known.get(&s.id).map(|v| v.trim()).filter(|v| !v.is_empty()))
            .collect();
        let (variable, column) = variable(&v.name, &column);
        variables.insert(variable.key, v);
        set.variables.push(variable);
        for (all, value) in own_values.iter_mut().zip(column) {
            all.push(value);
        }
    }

    // Curves in space are not shown yet.
    let curves = if set.solid() {
        Vec::new()
    } else {
        library.curve_defs(dataset.id)?
    };
    let mut shapes = Vec::new();
    for s in &specimens {
        let mut shape = Shape {
            landmarks: vec![None; defs.len()],
            traces: vec![None; curves.len()],
        };
        for (id, value) in library.landmarks(s.id)? {
            if let Some(i) = place.get(&id) {
                shape.landmarks[*i] = Some(value);
            }
        }
        if free {
            shape.trim();
        }
        if !curves.is_empty() {
            for (id, trace) in library.traces(s.id)? {
                if let Some(i) = curves.iter().position(|c| c.id == id) {
                    shape.traces[i] = Some(trace);
                }
            }
        }
        shapes.push(shape);
    }
    // A curve that nobody has traced would only keep every specimen out of the analysis.
    let traced = |i: usize| shapes.iter().any(|s| s.traces[i].is_some());
    let traced: Vec<bool> = (0..curves.len()).map(traced).collect();
    for shape in &mut shapes {
        let mut traced = traced.iter();
        shape.traces.retain(|_| traced.next() == Some(&true));
    }
    let curves = curves.into_iter().enumerate().filter(|(i, _)| traced[*i]);
    let mut rows = Rows {
        dataset: dataset.id,
        uuid: dataset.uuid.clone(),
        dimension: dataset.dimension,
        free,
        specimens: specimens.iter().map(|s| s.id).collect(),
        variables,
        landmarks: defs.iter().map(|d| d.id).collect(),
        shapes: Vec::new(),
        curves: Vec::new(),
        counts: Vec::new(),
    };
    for (i, c) in curves {
        rows.curves.push(c.id);
        rows.counts.push((!c.closed).then_some(c.semi_landmarks));
        set.curves.push(Curve {
            name: match c.name.trim() {
                "" => format!("곡선 {}", i + 1),
                name => name.to_owned(),
            },
            closed: c.closed,
            count: if c.closed { 0 } else { c.semi_landmarks },
        });
    }

    for ((s, values), shape) in specimens.into_iter().zip(own_values).zip(shapes) {
        let mut entry = Entry::new(s.name);
        entry.note = s.description;
        entry.values = values;
        entry.pixels_per_mm = s.pixels_per_mm;
        entry.landmarks = (shape.landmarks.iter())
            .map(|value| value.as_ref().map_or(Mark::Open, mark))
            .collect();
        entry.traces = (shape.traces.iter())
            .map(|trace| {
                let points = trace.iter().flat_map(|t| t.points.iter());
                points.map(|p| [p[0], p[1]]).collect()
            })
            .collect();
        for file in library.attachments(s.id)? {
            match file.kind {
                // Landmarks in space do not lie on a picture.
                AttachmentKind::Image if set.solid() => {}
                AttachmentKind::Image => entry.picture = Some(Picture::unread(file.path)),
                AttachmentKind::Model => entry.model = Some(Model::File(file.path)),
                AttachmentKind::ImageOriginal => {}
            }
        }
        set.entries.push(entry);
        rows.shapes.push(Arc::new(shape));
    }
    Ok((set, rows))
}

/// Modan2 has a name and a description, and people write either into either.
fn landmark(index: usize, name: &str, description: &str) -> Landmark {
    let short = name.chars().count() <= 5;
    let long = match (short, name, description) {
        (_, "", "") => format!("랜드마크 {}", index + 1),
        (true, name, "") => name.to_owned(),
        (true, _, description) => description.to_owned(),
        (false, name, _) => name.to_owned(),
    };
    Landmark {
        code: if short {
            name.to_owned()
        } else {
            String::new()
        },
        name: long,
    }
}

/// What the windows show of a landmark that is recorded.
pub(crate) fn mark(value: &LandmarkValue) -> Mark {
    match value {
        LandmarkValue::At(at) if at.iter().all(|c| c.is_finite()) => {
            let at = |k: usize| at.get(k).copied().unwrap_or(0.0);
            Mark::At([at(0), at(1), at(2)])
        }
        _ => Mark::Absent,
    }
}

/// Finds out how large the pictures are, several at a time. One that cannot be read is left
/// out, and the note of the specimen says so.
fn look_at_pictures(sets: &mut [Set]) {
    let mut entries: Vec<&mut Entry> = (sets.iter_mut().flat_map(|s| &mut s.entries))
        .filter(|e| e.picture.is_some())
        .collect();
    let share = entries.len().div_ceil(8).max(1);
    std::thread::scope(|scope| {
        for some in entries.chunks_mut(share) {
            scope.spawn(|| {
                for entry in some {
                    let Some(picture) = entry.picture.take() else {
                        continue;
                    };
                    match picture.looked_at() {
                        Ok(picture) => entry.picture = Some(picture),
                        Err(why) => entry.problem = Some(format!("사진을 열지 못했습니다. {why}")),
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landmark_always_has_a_name() {
        let name = |name, description| {
            let l = landmark(6, name, description);
            (l.code, l.name)
        };
        let is = |code: &str, name: &str| (code.to_owned(), name.to_owned());
        assert_eq!(name("", ""), is("", "랜드마크 7"));
        assert_eq!(name("GL", "왼쪽 볼 모서리"), is("GL", "왼쪽 볼 모서리"));
        assert_eq!(
            name("Anterior tip", "in dorsal view"),
            is("", "Anterior tip")
        );
        assert_eq!(name("", "앞쪽 끝"), is("", "앞쪽 끝"));
    }
}
