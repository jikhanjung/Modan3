//! The sets that are always there: invented trilobites, as photographs and as scans.

use std::path::Path;
use std::sync::Arc;

use modan3_demo::{EDGES, GROUPS, LANDMARK_NAMES, Specimen, specimens};

use crate::files::read_mesh;
use crate::set::variable;
use crate::{Curve, Entry, Landmark, Mark, Model, Picture, Set};

/// Width and height of the photographs.
const PICTURE: [usize; 2] = [900, 1100];

/// Even numbers of semi-landmarks: with an odd one the middle one lies almost on the landmark
/// at the middle of the edge, and two points so close that move apart fold every
/// deformation grid.
const CURVES: [(&str, usize); 2] = [("머리 앞 가장자리", 14), ("꼬리 뒤 가장자리", 8)];

/// A folder with the photographs and with scans of the first six specimens.
pub fn demo() -> Vec<Set> {
    let all = specimens();
    let mut photos = named("등쪽 사진", 2, &all);
    photos.curves = (CURVES.iter())
        .map(|(name, count)| Curve {
            name: (*name).to_owned(),
            closed: false,
            count: *count,
        })
        .collect();
    photos.curves.push(Curve {
        name: "몸 윤곽".to_owned(),
        closed: true,
        count: 0,
    });
    for (i, (entry, s)) in photos.entries.iter_mut().zip(&all).enumerate() {
        // Some work is always unfinished.
        let missing: &[usize] = match i {
            2 => &[17],
            13 => &[9, 15],
            32 => &[17],
            _ => &[],
        };
        let marks = s.form.landmarks(PICTURE).into_iter().enumerate();
        entry.landmarks = marks
            .map(|(k, [x, y])| match missing.contains(&k) {
                true => Mark::Open,
                false => Mark::At([x, y, 0.0]),
            })
            .collect();
        entry.traces = vec![
            s.form.front_edge(PICTURE),
            s.form.tail_edge(PICTURE),
            s.form.outline(PICTURE),
        ];
        // As after importing a TPS file without its pictures.
        if ![9, 21, 37, 46].contains(&i) {
            entry.picture = Some(Picture::invented(s.form, PICTURE));
        }
    }

    let mut scans = named("3D 스캔", 3, &all[..6]);
    for (entry, s) in scans.entries.iter_mut().zip(&all) {
        entry.landmarks = s.form.landmarks_3d().into_iter().map(Mark::At).collect();
        entry.model = Some(Model::Invented(s.form));
    }
    let folder = Set::new("예: 지어낸 삼엽충", 0, 2);
    vec![folder.finish(), photos.finish(), scans.finish()]
}

/// A model that the user opened by itself. An error is for the user.
pub fn opened(path: &Path) -> Result<Set, String> {
    let mesh = read_mesh(path)?;
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    let mut set = Set::new(name.clone(), 0, 3);
    let mut entry = Entry::new(name);
    entry.model = Some(Model::Loaded(Arc::new(mesh)));
    set.entries.push(entry);
    Ok(set.finish())
}

fn named(name: &str, dimension: usize, specimens: &[Specimen]) -> Set {
    let mut set = Set::new(name, 1, dimension);
    set.landmarks = (LANDMARK_NAMES.iter())
        .map(|(code, name)| Landmark {
            code: (*code).to_owned(),
            name: (*name).to_owned(),
        })
        .collect();
    set.edges = EDGES.to_vec();
    let genera: Vec<_> = specimens.iter().map(|s| Some(GROUPS[s.group])).collect();
    let places: Vec<_> = specimens.iter().map(|s| Some(s.locality)).collect();
    let (genus, genera) = variable("속", &genera);
    let (locality, places) = variable("산지", &places);
    set.variables = vec![genus, locality];
    for ((s, genus), place) in specimens.iter().zip(genera).zip(places) {
        let mut entry = Entry::new(s.name.clone());
        entry.values = vec![genus, place];
        set.entries.push(entry);
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Unit;

    #[test]
    fn unfinished_specimens_are_not_in_the_analysis() {
        let sets = demo();
        let depths: Vec<_> = sets.iter().map(|s| (s.depth, s.entries.len())).collect();
        assert_eq!(depths, [(0, 0), (1, 60), (1, 6)]);
        let photos = &sets[1];
        let study = photos.study.as_ref().unwrap();
        assert_eq!(study.analysed.len(), 57);
        assert!(!study.analysed.contains(&2));
        assert_eq!(photos.entries[2].placed(), 17);
        assert_eq!(photos.entries[2].size(), None);
        assert_eq!(study.mean.len(), 18 + 14 + 8);
        assert_eq!((photos.unit, photos.decimals), (Unit::Pixels, 0));
        assert_eq!(photos.variables[0].values, GROUPS);
        assert_eq!(photos.groupings(), [0, 1]);
        assert_eq!(photos.strokes().len(), 18 + 2);
        assert_eq!(photos.strokes()[19], (32..40).collect::<Vec<_>>());
    }

    #[test]
    fn landmarks_in_3d_lie_on_the_mesh() {
        let scans = &demo()[2];
        let mesh = scans.entries[0].model.as_ref().unwrap().mesh().unwrap();
        for at in &scans.entries[0].landmarks {
            let at = at.at().unwrap();
            let gap = |v: &[f64; 3]| (v[0] - at[0]).hypot(v[1] - at[1]) + (v[2] - at[2]).abs();
            let nearest = mesh
                .vertices()
                .iter()
                .map(gap)
                .fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.06, "{at:?}: {nearest}");
        }
    }
}
