use std::path::PathBuf;
use std::time::Instant;

use serde_json::json;

use super::*;

mod saving;

/// The example, and with it the small library for tests.
fn with_library(name: &str) -> (Api, PathBuf) {
    let folder = std::env::temp_dir().join(format!("modan3-tauri-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let api = Api::open(Some(Shelf::at(folder.clone())), None);
    api.import(fixture());
    wait(&api);
    (api, folder)
}

/// Removes the folder of a window that is not needed any more. What it still has to do there may
/// take a moment.
fn clear(api: Api, folder: &Path) {
    drop(api);
    until("an empty folder", || {
        let _ = std::fs::remove_dir_all(folder);
        !folder.exists()
    });
}

fn fixture() -> PathBuf {
    let fixture = "../../crates/modan3-core/tests/fixtures/modan2_library/Modan2.db";
    Path::new(env!("CARGO_MANIFEST_DIR")).join(fixture)
}

/// Until nothing is being opened any more, and what was opened is there.
fn wait(api: &Api) {
    until("the end of the opening", || {
        api.take_over();
        api.overview().opening.is_none()
    });
}

fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(60);
    while !done() {
        assert!(Instant::now() < end, "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn numbers(bytes: &[u8]) -> Vec<f64> {
    let (numbers, rest) = bytes.as_chunks::<8>();
    assert!(rest.is_empty());
    numbers.iter().map(|b| f64::from_le_bytes(*b)).collect()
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
    clear(again, &folder);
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
    clear(api, &folder);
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
        let marks: usize = details.specimens.iter().map(|s| s.landmarks).sum();
        assert_eq!(marks, details.landmarks.len() * set.entries.len());
        let numbers = numbers(&api.coordinates(set.id).unwrap());
        assert_eq!(numbers.len(), set.dimension * marks + 2 * points);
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
    clear(api, &folder);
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

/// The set with the photographs has the variables 속 and 산지.
fn edit(what: serde_json::Value) -> Edit {
    serde_json::from_value(what).unwrap()
}
fn text(set: &Set, specimen: usize, variable: usize) -> &str {
    set.text(specimen, modan3_study::Field::Value(variable))
}

#[test]
fn a_table_is_changed_and_taken_back_in_order() {
    let api = Api::open(None, None);
    let before = photos(&api);
    let id = before.id;
    let old = [0, 1].map(|s| text(&before, s, 1).to_owned());
    assert_eq!(api.overview().history, [false, false]);

    let fill = json!({ "fill": { "text": " 울산 ", "entries": [0, 1], "fields": [1, "note"] } });
    let made = api.change(id, edit(fill), &[]).unwrap();
    assert_eq!((made.lost, made.history), (0, [true, false]));
    let table = json!(made.table);
    let done = json!(made.done);
    assert_eq!(done["cells"], 4);
    assert_eq!((&done["entry"], &done["field"]), (&json!(0), &json!(1)));
    assert_eq!(done["places"], json!([0, 1]));
    assert_eq!(table["words"][1], json!(["KE-002", "울산"]));
    let place = &table["variables"][1];
    let own = place["own"][0].as_u64().unwrap();
    assert_eq!(place["values"][own as usize], "울산");
    assert!(
        place["counted"]
            .as_array()
            .unwrap()
            .contains(&json!([own, 2]))
    );

    // Whoever was reading the set still has it as it was, and all others see the change.
    assert_eq!(text(&before, 0, 1), old[0]);
    let now = photos(&api);
    assert_eq!((text(&now, 0, 1), &*now.entries[1].note), ("울산", "울산"));
    let copied = |fields| api.copied(id, &[0, 1], fields).unwrap();
    let note = serde_json::from_value(json!([1, "name"])).unwrap();
    assert_eq!(copied(note), "울산\tKE-001\n울산\tKE-002");

    // The same again is no change, and what is wrong says why.
    let fill = json!({ "fill": { "text": "울산", "entries": [0], "fields": [1] } });
    let made = api.change(id, edit(fill), &[]).unwrap();
    assert!(made.table.is_none() && made.done.is_none() && made.history == [true, false]);
    for wrong in [
        json!({ "add": "산지" }),
        json!({ "add": " " }),
        json!({ "remove": 7 }),
    ] {
        assert!(api.change(id, edit(wrong), &[]).is_err());
    }
    let why = api.change(id + 99, edit(json!({ "remove": 0 })), &[]);
    assert_eq!(why.err().unwrap(), GONE);

    // The last change of all sets comes first.
    let scans = api.state().own[2].id;
    api.change(scans, edit(json!({ "remove": 0 })), &[])
        .unwrap();
    let made = json!(api.back(false, &[]).unwrap());
    assert_eq!(made["done"]["set"], scans);
    assert_eq!(made["history"], json!([true, true]));
    let made = json!(api.back(false, &[]).unwrap());
    assert_eq!(
        (&made["done"]["set"], &made["history"]),
        (&json!(id), &json!([false, true]))
    );
    assert_eq!([0, 1].map(|s| text(&photos(&api), s, 1).to_owned()), old);
    let made = json!(api.back(false, &[]).unwrap());
    assert_eq!(
        (&made["done"], &made["history"]),
        (&json!(null), &json!([false, true]))
    );
    api.back(true, &[]).unwrap();
    assert_eq!(text(&photos(&api), 1, 1), "울산");
}

#[test]
fn a_change_that_is_asked_for_twice_is_made_once() {
    let api = Api::open(None, None);
    let id = photos(&api).id;
    let names = || -> Vec<String> {
        let set = photos(&api);
        set.variables.iter().map(|v| v.name.clone()).collect()
    };
    let before = names();
    let [first, second] = [&*before[0], &*before[1]];
    let ask = |turn, what: &serde_json::Value| {
        let made = api.once(turn, || api.change(id, edit(what.clone()), &[]));
        made.map(|made| json!(made))
    };
    let back = |turn, again| json!(api.once(turn, || api.back(again, &[])).unwrap());
    // A page counts from any number on.
    let mut turn = (7, 40);
    let mut twice = |what| {
        turn.1 += 1;
        let made = ask(turn, &what);
        let after = names();
        assert_eq!((ask(turn, &what), names()), (made.clone(), after.clone()));
        (made, after)
    };

    // Each of these would do something else the second time.
    let (made, after) = twice(json!({ "add": "층" }));
    assert_eq!(made.unwrap()["table"]["variables"][2]["name"], "층");
    assert_eq!(after, [first, second, "층"]);
    let (_, after) = twice(json!({ "move": { "variable": 0, "to": 1 } }));
    assert_eq!(after, [second, first, "층"]);
    let (_, after) = twice(json!({ "remove": 0 }));
    assert_eq!(after, [first, "층"]);
    let (made, after) = twice(json!({ "add": "층" }));
    assert!(made.is_err() && after.len() == 2);
    let turn = |number: u64| (7, 44 + number);
    let made = back(turn(1), false);
    assert_eq!((back(turn(1), false), names().len()), (made, 3));
    let made = back(turn(2), true);
    assert_eq!((back(turn(2), true), names().len()), (made, 2));

    // An older one that comes late is not made, and the last one is still known.
    assert!(ask(turn(1), &json!({ "remove": 0 })).is_err());
    back(turn(2), true);
    assert_eq!(names(), [first, "층"]);
    // Both at once.
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| back(turn(3), false));
        }
    });
    assert_eq!(names(), [second, first, "층"]);
    // A page that is loaded anew begins to count again.
    ask((8, 1), &json!({ "remove": 2 })).unwrap();
    assert_eq!(names(), [second, first]);
}

#[test]
fn a_block_goes_into_the_cells_from_the_first_on() {
    let api = Api::open(None, None);
    let id = photos(&api).id;
    let paste = |text: &str, chosen: [usize; 2]| {
        let rows =
            json!({ "text": text, "entries": [5, 3], "fields": [1, "note"], "chosen": chosen });
        api.change(id, edit(json!({ "paste": rows })), &[]).unwrap()
    };
    let made = paste("a\tb\tc\r\nd\te\tf\r\ng\th\ti\r\n", [1, 1]);
    assert_eq!(made.lost, 5);
    let set = photos(&api);
    let row = |s: usize| (text(&set, s, 1), &*set.entries[s].note);
    assert_eq!((row(5), row(3)), (("a", "b"), ("d", "e")));
    // One value goes into all that are chosen.
    assert_eq!(paste("x", [2, 2]).lost, 0);
    let set = photos(&api);
    assert!(
        [5, 3]
            .iter()
            .all(|s| text(&set, *s, 1) == "x" && set.entries[*s].note == "x")
    );
}

/// The page has to show the groups of the variable that it sorts by, whatever becomes of it.
#[test]
fn the_groups_of_a_chosen_variable_are_always_told() {
    let api = Api::open(None, None);
    let id = photos(&api).id;
    let all: Vec<usize> = (0..60).collect();
    let fill = json!({ "fill": { "text": "하나", "entries": all, "fields": [1] } });
    let made = json!(api.change(id, edit(fill), &[(id, 1), (id + 1, 0)]).unwrap());
    let place = &made["table"]["variables"][1];
    assert_eq!(
        (&place["sorts"], &place["groups"][0]["name"]),
        (&json!(false), &json!("하나"))
    );
    assert_eq!(place["groups"][0]["members"].as_array().unwrap().len(), 60);

    // It is found at its new place, as long as it is there.
    let step = json!({ "move": { "variable": 1, "to": 0 } });
    let made = json!(api.change(id, edit(step), &[(id, 1)]).unwrap());
    assert_eq!(made["done"]["places"], json!([1, 0]));
    assert!(made["table"]["variables"][0]["groups"].is_array());
    let made = json!(
        api.change(id, edit(json!({ "remove": 0 })), &[(id, 0)])
            .unwrap()
    );
    assert_eq!(made["done"]["places"], json!([null, 0]));
    // The page may sort by it again when its removal is taken back.
    let made = json!(api.back(false, &[]).unwrap());
    let variables = &made["table"]["variables"];
    assert_eq!(
        (&variables[0]["name"], &variables[0]["sorts"]),
        (&json!("산지"), &json!(false))
    );
    assert_eq!(variables[0]["groups"][0]["name"], "하나");
    // The plot and the page that asks later know it all.
    let request = json!({ "axes": [0, 1], "by": 0, "size": [400, 300] });
    let plot = json!(
        api.plot(id, serde_json::from_value(request).unwrap())
            .unwrap()
    );
    let group = &plot["groups"][0];
    assert_eq!(
        (&group["name"], group["members"].as_array().unwrap().len()),
        (&json!("하나"), 57)
    );
    let details = json!(api.details(id).unwrap());
    assert_eq!(details["variables"][0]["name"], "산지");
    assert_eq!(details["variables"][0]["counted"], json!([[0, 60]]));
}

#[test]
fn the_changes_of_a_library_that_is_replaced_are_forgotten() {
    let (api, folder) = with_library("changes");
    let id = |api: &Api| api.overview().sets[0].id;
    let example = photos(&api).id;
    let write = |set| {
        let fill = json!({ "fill": { "text": "새 이름", "entries": [0], "fields": ["name"] } });
        api.change(set, edit(fill), &[]).unwrap()
    };
    write(example);
    let old = id(&api);
    write(old);
    assert_eq!(api.state().imported[0].entries[0].name, "새 이름");
    api.import(fixture());
    wait(&api);
    assert_ne!(id(&api), old);
    assert_ne!(api.state().imported[0].entries[0].name, "새 이름");
    // Only that of the example is left.
    assert_eq!(api.overview().history, [true, false]);
    let made = json!(api.back(false, &[]).unwrap());
    assert_eq!(
        (&made["done"]["set"], &made["history"]),
        (&json!(example), &json!([false, true]))
    );
    assert_eq!(photos(&api).entries[0].name, "KE-001");
    clear(api, &folder);
}
