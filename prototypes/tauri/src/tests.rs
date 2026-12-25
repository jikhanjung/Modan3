use std::path::PathBuf;

use super::*;

/// The example, and with it the small library for tests.
fn with_library(name: &str) -> (Api, PathBuf) {
    let folder = std::env::temp_dir().join(format!("modan3-tauri-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let api = Api::open(Some(Shelf::at(folder.clone())), None);
    api.import(fixture());
    wait(&api);
    (api, folder)
}

fn fixture() -> PathBuf {
    let fixture = "../../crates/modan3-core/tests/fixtures/modan2_library/Modan2.db";
    Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture)
}

fn wait(api: &Api) {
    while api.overview().opening.is_some() {
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn draft(set: &Set, specimen: usize) -> Draft {
    let e = &set.entries[specimen];
    Draft {
        landmarks: (e.landmarks.iter())
            .map(|m| m.at().map(|p| p[..set.dimension].to_vec()))
            .collect(),
        traces: e.traces.clone(),
        counts: (set.curves.iter())
            .map(|c| if c.closed { 8 } else { c.count })
            .collect(),
        grid: true,
    }
}

fn photos(api: &Api) -> Arc<Set> {
    api.state().own[1].clone()
}

#[test]
fn an_imported_library_comes_before_the_example() {
    let (api, folder) = with_library("import");
    let overview = api.overview();
    let rows: Vec<_> = (overview.sets.iter())
        .map(|r| (r.depth, r.specimens, r.imported))
        .collect();
    let expected = [
        (0, 6, true),
        (1, 1, true),
        (0, 0, false),
        (1, 60, false),
        (1, 6, false),
    ];
    assert_eq!(rows, expected);
    let report = overview.report.unwrap();
    let expected = [
        "자료 2개, 표본 7개를 가져왔습니다.",
        "사진과 모델 파일 1개가 data 폴더에 없습니다.",
    ];
    assert_eq!(report.sentences, expected);
    let old = overview.sets[0].id;

    // What is no library changes nothing.
    api.import(folder.join("missing.db"));
    wait(&api);
    let overview = api.overview();
    assert!(overview.report.is_none() && overview.failure.unwrap().contains("파일이 없습니다"));
    assert_eq!(overview.sets[0].id, old);

    // The copy is opened again, under other numbers and without a word.
    let again = Api::open(Some(Shelf::at(folder.clone())), None);
    wait(&again);
    let overview = again.overview();
    assert!(overview.report.is_none() && overview.failure.is_none());
    assert_eq!(overview.sets.len(), 5);
    let new = overview.sets[0].id;
    assert!(new != old && again.details(new).is_ok());
    let why = again.details(old).err().unwrap();
    assert_eq!(why, "이 자료는 이제 없습니다.");
    assert!(again.coordinates(old).is_err() && again.mesh(old, 0).is_err());
    assert!(again.derive(old, 0, draft(&photos(&again), 0)).is_err());
    std::fs::remove_dir_all(folder).unwrap();
}

/// As when the program is started with a library.
#[test]
fn the_last_copy_is_opened_if_an_import_brings_nothing() {
    let (api, folder) = with_library("older");
    let copied = |api: &Api| {
        let rows = api.overview().sets;
        rows.iter().filter(|row| row.imported).count()
    };
    assert_eq!(copied(&api), 2);
    let begin = |database| {
        let api = Api::open(Some(Shelf::at(folder.clone())), None);
        api.import(database);
        api
    };

    let api = begin(folder.join("missing.db"));
    wait(&api);
    assert_eq!(copied(&api), 2);
    let overview = api.overview();
    assert!(overview.report.is_none() && overview.failure.unwrap().contains("파일이 없습니다"));

    let api = begin(fixture());
    api.stop();
    wait(&api);
    assert_eq!(copied(&api), 2);
    assert!(api.overview().failure.is_none());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn every_command_answers_for_every_specimen() {
    let (api, folder) = with_library("commands");
    let sets: Vec<Arc<Set>> = {
        let state = api.state();
        state.imported.iter().chain(&state.own).cloned().collect()
    };
    for set in &sets {
        let details = api.details(set.id).unwrap();
        assert_eq!(details.specimens.len(), set.entries.len());
        assert_ne!(details.analysis.is_some(), details.why.is_some());
        let points: usize = details.specimens.iter().flat_map(|s| &s.traces).sum();
        let marks = set.dimension * details.landmarks.len() * set.entries.len();
        let bytes = api.coordinates(set.id).unwrap();
        assert_eq!(bytes.len(), 8 * (marks + 2 * points));
        let numbers: Vec<f64> = (bytes.as_chunks::<8>().0.iter())
            .map(|b| f64::from_le_bytes(*b))
            .collect();
        let each = set.dimension * set.landmarks.len();
        for (i, entry) in set.entries.iter().enumerate() {
            let own = numbers[i * each..(i + 1) * each].chunks(set.dimension);
            for (mark, at) in entry.landmarks.iter().zip(own) {
                match mark {
                    Mark::At(p) => assert_eq!(p[..set.dimension], *at),
                    Mark::Open => assert!(at.iter().all(|v| v.is_nan())),
                    Mark::Absent => assert!(at.iter().all(|v| v.is_infinite())),
                }
            }
            let derived = api.derive(set.id, i, draft(set, i)).unwrap();
            assert_eq!(derived.size, entry.size());
            assert_eq!(derived.curves.len(), set.curves.len());
            for (curve, drawn) in set.curves.iter().zip(&derived.curves) {
                assert!(
                    drawn.is_empty() || drawn.len() == if curve.closed { 360 } else { curve.count }
                );
            }
            let complete = details.specimens[i].analysed;
            assert_eq!(derived.grid.is_some(), complete && !set.solid());

            let part = entry.extent();
            let picture = api.picture(set.id, i, part, [30, 20], false);
            assert_eq!(picture.is_ok(), entry.picture.is_some());
            assert!(picture.is_err() || picture.unwrap().len() == 4 * 600);
            let mesh = api.mesh(set.id, i);
            assert_eq!(mesh.is_ok(), entry.model.is_some());
            let hit = api.pick(set.id, i, [0.0, 0.0, 5.0], [0.0, 0.0, -1.0]);
            assert_eq!(hit.is_ok(), entry.model.is_some());

            let shape = ShapeRequest::of_specimen(i);
            assert_eq!(api.shape(set.id, shape).is_ok(), complete);
        }
        assert!(api.scans.lock().unwrap().len() <= MODELS);
        let none = set.entries.len();
        assert!(api.mesh(set.id, none).is_err());
        assert!(
            api.picture(set.id, none, [[0.0; 2], [1.0; 2]], [1, 1], false)
                .is_err()
        );
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn pictures_have_limits() {
    let api = Api::open(None, None);
    let set = photos(&api).id;
    let whole = [[0.0, 0.0], [900.0, 1100.0]];
    let ask = |part, size| api.picture(set, 0, part, size, false);
    assert_eq!(ask(whole, [900, 1100]).unwrap().len(), 4 * 900 * 1100);
    assert_eq!(ask(whole, [1, LARGEST]).unwrap().len(), 4 * LARGEST);
    assert!(ask(whole, [LARGEST + 1, 10]).is_err() && ask(whole, [10, 0]).is_err());
    assert!(ask([[5.0, 5.0], [5.0, 9.0]], [10, 10]).is_err());
    assert!(ask([[f64::NAN, 5.0], [5.0, 9.0]], [10, 10]).is_err());
    // Beyond the picture there is nothing.
    let away = ask([[2000.0, 0.0], [2100.0, 100.0]], [10, 10]).unwrap();
    assert!(away.iter().all(|v| *v == 0));
}

#[test]
fn curves_size_and_grid_follow_a_draft() {
    let api = Api::open(None, None);
    let set = photos(&api);
    let mut moved = draft(&set, 0);
    let before = api.derive(set.id, 0, draft(&set, 0)).unwrap();
    let counts: Vec<usize> = before.curves.iter().map(Vec::len).collect();
    assert_eq!(counts, [14, 8, 360]);
    // As much larger as smaller: what the picture adds in size is not shown as growth.
    let area = before.grid.unwrap().area;
    let mean = area.iter().sum::<f32>() / area.len() as f32;
    assert!((mean - 1.0).abs() < 0.1, "{mean}");

    moved.counts = vec![5, 5, 8];
    moved.landmarks[3] = None;
    let after = api.derive(set.id, 0, moved).unwrap();
    assert_eq!(after.curves[0].len(), 5);
    assert!(after.size.is_none() && after.grid.is_none());
    // Its true place is not far.
    let [x, y] = after.expected[3].unwrap().map(f64::from);
    let truth = set.entries[0].landmarks[3].at().unwrap();
    assert!((x - truth[0]).hypot(y - truth[1]) < 30.0);
    assert_eq!(after.expected.iter().flatten().count(), 1);

    let mut short = draft(&set, 0);
    short.traces.pop();
    assert!(api.derive(set.id, 0, short).is_err());
}

#[test]
fn the_outline_from_many_harmonics_lies_on_the_trace() {
    let api = Api::open(None, None);
    let set = photos(&api);
    let mut fine = draft(&set, 0);
    fine.counts[2] = 40;
    let trace = pairs(&resample(&points(&fine.traces[2]), 720, true).unwrap());
    for p in &api.derive(set.id, 0, fine).unwrap().curves[2] {
        let gap = |q: &[f64; 2]| (q[0] - f64::from(p[0])).hypot(q[1] - f64::from(p[1]));
        assert!(trace.iter().map(gap).fold(f64::INFINITY, f64::min) < 8.0);
    }
}

#[test]
fn a_ray_from_the_front_meets_the_model_in_its_own_units() {
    let api = Api::open(None, None);
    let scans = api.state().own[2].clone();
    let pick = |x: f64| api.pick(scans.id, 0, [x, 0.0, 5.0], [0.0, 0.0, -1.0]);
    let at = pick(0.0).unwrap().unwrap();
    let nearest = (scans.entries[0].landmarks.iter())
        .map(|m| m.at().unwrap())
        .map(|p| (p[0] - at[0]).hypot(p[1] - at[1]))
        .fold(f64::INFINITY, f64::min);
    assert!(at[2] > 0.0 && nearest < 0.5);
    assert!(pick(3.0).unwrap().is_none());
}

/// In perspective all rays come from the eye, which the page places where the bytes say.
#[test]
fn a_ray_from_the_eye_meets_the_model_where_it_is_drawn() {
    let api = Api::open(None, None);
    let scans = api.state().own[2].id;
    let bytes = api.mesh(scans, 0).unwrap();
    let head = bytes[8..48].as_chunks::<8>().0;
    let head: Vec<f64> = head.iter().map(|b| f64::from_le_bytes(*b)).collect();
    let (radius, eye) = (head[3], head[4]);
    assert!((2.0..=4.0).contains(&eye), "{eye}");
    for (u, v) in [(0.0, 0.0), (0.3, 0.2), (-0.4, 0.5), (0.1, -0.7)] {
        let hit = api.pick(scans, 0, [0.0, 0.0, eye], [u / eye, v / eye, -1.0]);
        let hit = hit.unwrap().unwrap();
        let [x, y, z] = [0, 1, 2].map(|k| (hit[k] - head[k]) / radius);
        let larger = eye / (eye - z);
        assert!((x * larger - u).hypot(y * larger - v) < 1e-9);
    }
}

/// Without their models, scans that lie in different ways are shown from one side.
#[test]
fn specimens_without_a_model_are_turned_like_the_mean() {
    let mut set = Set::clone(&*Api::open(None, None).state().own[2]);
    for (i, e) in set.entries.iter_mut().enumerate() {
        e.model = None;
        for m in &mut e.landmarks {
            if let (Mark::At([x, y, z]), 1) = (*m, i % 2) {
                *m = Mark::At([z, x, y]);
            }
        }
    }
    let study = set.study.as_ref().unwrap();
    let entries = set.entries.iter();
    for (i, entry) in entries.enumerate() {
        for missing in [None, Some(4)] {
            let mut entry = entry.clone();
            if let Some(k) = missing {
                entry.landmarks[k] = Mark::Open;
            }
            let [right, up, near] = view(study, &entry).unwrap();
            let along = |axis: [f64; 3], p: [f64; 3]| (0..3).map(|k| axis[k] * p[k]).sum::<f64>();
            let all: Vec<[f64; 2]> = (entry.landmarks.iter().filter_map(|m| m.at()))
                .map(|p| [along(right, p), -along(up, p)])
                .collect();
            // Position and size do not count.
            let shape = |p: &[[f64; 2]]| {
                let p = points(p);
                let (c, size) = (p.centroid(), p.centroid_size());
                let moved = p
                    .iter()
                    .map(|q| [(q[0] - c[0]) / size, (q[1] - c[1]) / size]);
                moved.collect::<Vec<_>>()
            };
            let mut there = study.aligned[i].clone();
            if let Some(k) = missing {
                there.remove(k);
            }
            for (a, b) in shape(&all).iter().zip(shape(&there)) {
                assert!((a[0] - b[0]).hypot(a[1] - b[1]) < 0.02, "{i}: {a:?} {b:?}");
            }
            let mirrored = [0, 1, 2].map(|k| {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                right[i] * up[j] - right[j] * up[i] - near[k]
            });
            assert!(mirrored.iter().all(|v| v.abs() < 1e-9), "{mirrored:?}");
        }
    }
}

#[test]
fn a_file_that_cannot_be_read_gives_a_notice() {
    let api = Api::open(None, Some(Path::new("somewhere/missing.obj")));
    let overview = api.overview();
    let notice = overview.notice.unwrap();
    assert!(notice.starts_with("missing.obj 파일을"), "{notice}");
    assert_eq!(overview.sets.len(), 3);
}
