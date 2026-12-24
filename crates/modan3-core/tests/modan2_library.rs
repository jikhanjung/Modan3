//! Imports of databases that Modan2 itself made (fixtures/make_modan2_library.py).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use modan3_core::Error;
use modan3_core::library::{
    AttachmentKind, DatasetId, ImportProblem, ImportReport, ImportWarning, LandmarkValue, Library,
    Source, SpecimenId,
};
use tempfile::TempDir;

const CONFIGURATIONS: &str = include_str!("fixtures/modan2_library_configurations.json");

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn library() -> (TempDir, Library) {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::create(folder.path()).unwrap();
    (folder, library)
}

fn go_on(_done: usize, _total: usize) -> ControlFlow<()> {
    ControlFlow::Continue(())
}

fn words(report: &ImportReport) -> String {
    let all: Vec<String> = report.warnings.iter().map(|w| w.to_string()).collect();
    all.join("\n")
}

/// A copy of the fixture, changed by some SQL.
fn changed(sql: &str) -> (TempDir, PathBuf) {
    let copy = tempfile::tempdir().unwrap();
    copy_tree(&fixture("modan2_library"), copy.path());
    let database = copy.path().join("Modan2.db");
    let db = rusqlite::Connection::open(&database).unwrap();
    db.execute_batch(sql).unwrap();
    (copy, database)
}

/// Every file below a folder with its content.
fn contents(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(contents(&path));
        } else {
            out.insert(path.clone(), fs::read(path).unwrap());
        }
    }
    out
}

fn copy_tree(from: &Path, to: &Path) {
    for (path, bytes) in contents(from) {
        let target = to.join(path.strip_prefix(from).unwrap());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, bytes).unwrap();
    }
}

fn dataset(library: &Library, name: &str) -> DatasetId {
    let all = library.datasets().unwrap();
    all.iter().find(|d| d.name == name).unwrap().id
}

fn specimen(library: &Library, dataset: DatasetId, name: &str) -> SpecimenId {
    let all = library.specimens(dataset).unwrap();
    all.iter().find(|s| s.name == name).unwrap().id
}

#[test]
fn everything_in_a_modan2_library_arrives() {
    let source = fixture("modan2_library");
    let before = contents(&source);
    let (_folder, mut library) = library();
    let report = library
        .import_modan2(&source.join("Modan2.db"), None, go_on)
        .unwrap();
    assert_eq!(contents(&source), before, "the source must not change");

    assert_eq!((report.datasets, report.specimens), (2, 7));
    assert_eq!((report.attachments, report.analyses_left), (3, 1));
    let warnings = words(&report);
    assert_eq!(report.warnings.len(), 2, "{warnings}");
    assert!(warnings.contains("edge 4-9"), "{warnings}");
    assert!(warnings.contains(" / "), "{warnings}");
    let lost = |w: &ImportWarning| matches!(&w.problem, ImportProblem::FileMissing { file, .. } if file == "lost.jpg");
    assert!(report.warnings.iter().any(lost), "{warnings}");

    let flat = dataset(&library, "삼엽충");
    let read = library.dataset(flat).unwrap();
    assert_eq!((read.description.as_str(), read.dimension), ("머리, 2D", 2));
    assert_eq!(read.parent, None);
    let solid = dataset(&library, "solid");
    assert_eq!(library.dataset(solid).unwrap().parent, Some(flat));

    let defs = library.landmark_defs(flat).unwrap();
    let ids: Vec<_> = defs.iter().map(|d| d.id).collect();
    assert_eq!(defs.len(), 4);
    assert_eq!(
        (defs[0].name.as_str(), defs[0].description.as_str()),
        ("CR1", "앞쪽 끝")
    );
    assert_eq!((defs[1].name.as_str(), defs[2].name.as_str()), ("", "L"));
    assert_eq!(library.baseline(flat).unwrap(), ids[..2]);
    assert_eq!(
        library.edges(flat).unwrap(),
        [[ids[0], ids[1]], [ids[0], ids[2]], [ids[1], ids[2]]]
    );
    assert_eq!(library.polygons(flat).unwrap(), [ids[..3].to_vec()]);

    let curves = library.curve_defs(flat).unwrap();
    assert_eq!(curves.len(), 2);
    assert_eq!(
        (curves[0].name.as_str(), curves[0].semi_landmarks),
        ("가장자리", 5)
    );
    assert!(!curves[0].closed);

    let variables: Vec<_> = library
        .variables(flat)
        .unwrap()
        .into_iter()
        .map(|v| v.name)
        .collect();
    assert_eq!(variables, ["Sex", "산지", "Sex (2)", "Variable 4"]);

    // Modan2's order is that of `sequence`.
    let specimens = library.specimens(flat).unwrap();
    let names: Vec<_> = specimens.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["표본 6", "표본 5", "표본 4", "표본 3", "표본 2", "표본 1"]
    );
    let first = &specimens[5];
    assert_eq!(first.pixels_per_mm, Some(12.5));
    let values: Vec<_> = library
        .values(flat)
        .unwrap()
        .into_iter()
        .filter(|v| v.0 == first.id)
        .map(|v| v.2)
        .collect();
    assert_eq!(values, ["F", "태백", "x0", "덤"]);

    let traces = library.traces(first.id).unwrap();
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[0].1.points.len(), 4);
    assert_eq!(traces[0].1.anchors.as_ref().unwrap().len(), 2);
    assert_eq!(traces[1].1.anchors, None);

    // Missing, partly known, and never placed.
    let broken = library.landmarks(specimens[0].id).unwrap();
    assert_eq!(broken.len(), 3);
    assert_eq!(broken[0].1, LandmarkValue::At(vec![0.5, 0.1]));
    assert_eq!(broken[1].1, LandmarkValue::Missing(vec![None, None]));
    assert_eq!(broken[2].1, LandmarkValue::Missing(vec![None, Some(8.5)]));
}

#[test]
fn files_are_copied_with_the_pristine_original() {
    let source = fixture("modan2_library");
    let (folder, mut library) = library();
    library
        .import_modan2(&source.join("Modan2.db"), None, go_on)
        .unwrap();
    let flat = dataset(&library, "삼엽충");
    let files = library
        .attachments(specimen(&library, flat, "표본 1"))
        .unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0].kind, AttachmentKind::Image);
    assert_eq!(files[0].original_name, "표본 사진.PNG");
    // The date Modan2 has is that of the file; the picture has none.
    assert_eq!(files[0].captured_at, None);
    assert_eq!(files[1].kind, AttachmentKind::ImageOriginal);
    let of = |path: &str| fs::read(source.join("data").join(path)).unwrap();
    assert_eq!(fs::read(&files[0].path).unwrap(), of("1/1.PNG"));
    assert_eq!(fs::read(&files[1].path).unwrap(), of("1/originals/1.PNG"));
    let solid = dataset(&library, "solid");
    let model = library
        .attachments(specimen(&library, solid, "cube"))
        .unwrap()
        .remove(0);
    assert_eq!(model.kind, AttachmentKind::Model);
    assert_eq!(fs::read(&model.path).unwrap(), of("2/7.obj"));
    assert!(model.path.starts_with(folder.path()));

    let elsewhere = tempfile::tempdir().unwrap();
    let report = library
        .import_modan2(&source.join("Modan2.db"), Some(elsewhere.path()), go_on)
        .unwrap();
    assert_eq!(report.attachments, 0);
    assert_eq!(library.datasets().unwrap().len(), 4);
}

/// The same numbers go into the analysis as in Modan2, to the last digit but one.
#[test]
fn analyses_start_from_the_same_configurations() {
    let (_folder, mut library) = library();
    library
        .import_modan2(&fixture("modan2_library").join("Modan2.db"), None, go_on)
        .unwrap();
    let flat = dataset(&library, "삼엽충");
    let message = library
        .configurations(flat, Source::LandmarksAndCurves)
        .unwrap_err()
        .to_string();
    assert!(message.contains("표본 6"), "{message}");
    library
        .remove_specimens(&[specimen(&library, flat, "표본 6")])
        .unwrap();

    let theirs: serde_json::Value = serde_json::from_str(CONFIGURATIONS).unwrap();
    let ours = library
        .configurations(flat, Source::LandmarksAndCurves)
        .unwrap();
    assert_eq!(ours.len(), 5);
    for (id, points) in ours {
        let theirs = theirs[library.specimen(id).unwrap().name.as_str()]
            .as_array()
            .unwrap();
        assert_eq!(points.len(), theirs.len());
        for (a, b) in points.iter().zip(theirs) {
            for (i, a) in a.iter().enumerate() {
                assert!((a - b[i].as_f64().unwrap()).abs() < 1e-14);
            }
        }
    }
}

#[test]
fn the_first_schema_is_read_too() {
    let (_folder, mut library) = library();
    let report = library
        .import_modan2(&fixture("modan2_first.db"), None, go_on)
        .unwrap();
    assert_eq!((report.datasets, report.specimens), (1, 2));
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let old = dataset(&library, "old");
    let shapes = library.configurations(old, Source::Landmarks).unwrap();
    assert_eq!(shapes[1].1.coords(), [1.0, 2.0, 3.0, 5.0]);
}

#[test]
fn a_failed_import_leaves_the_library_as_it_was() {
    // Reading the analyses, the last step, fails after every file has been copied.
    let (_copy, database) = changed(
        "DROP TABLE mdanalysis; CREATE VIEW mdanalysis AS SELECT abs(-9223372036854775807 - 1) AS id",
    );
    let (folder, mut library) = library();
    library.add_dataset(None, "mine", 2).unwrap();
    let before = contents(folder.path());
    let error = library.import_modan2(&database, None, go_on);
    assert!(error.is_err(), "{error:?}");
    assert_eq!(contents(folder.path()), before);
    assert_eq!(library.datasets().unwrap().len(), 1);
}

/// Before anything is read, between two files and while the new database is written.
#[test]
fn an_import_can_be_stopped_at_any_time() {
    let database = fixture("modan2_library").join("Modan2.db");
    let (folder, mut library) = library();
    let before = contents(folder.path());
    let mut calls = 0;
    loop {
        let mut left = calls;
        let result = library.import_modan2(&database, None, |_, _| {
            if left == 0 {
                return ControlFlow::Break(());
            }
            left -= 1;
            ControlFlow::Continue(())
        });
        if result.is_ok() {
            break;
        }
        assert_eq!(result, Err(Error::Cancelled), "after {calls}");
        assert_eq!(contents(folder.path()), before, "after {calls}");
        assert!(library.datasets().unwrap().is_empty(), "after {calls}");
        calls += 1;
    }
    // The database, three files and their end, two datasets and their end.
    assert_eq!(calls, 1 + 4 + 3);
}

#[test]
fn progress_counts_the_files() {
    let (folder, mut library) = library();
    let before = contents(folder.path());
    let database = fixture("modan2_library").join("Modan2.db");
    let mut heard = Vec::new();
    let stopped = library.import_modan2(&database, None, |done, total| {
        heard.push((done, total));
        if done == 3 {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    assert_eq!(stopped, Err(Error::Cancelled));
    assert_eq!(heard, [(0, 0), (0, 3), (1, 3), (2, 3), (3, 3)]);
    assert_eq!(contents(folder.path()), before);
    // Nothing is in the way of the next attempt.
    library.import_modan2(&database, None, go_on).unwrap();
}

/// A window that shows the progress may crash without the program ending.
#[test]
fn an_import_that_panics_leaves_no_files() {
    let (folder, mut library) = library();
    let before = contents(folder.path());
    let database = fixture("modan2_library").join("Modan2.db");
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        library.import_modan2(&database, None, |done, total| {
            assert!(total == 0 || done < total, "on purpose");
            ControlFlow::Continue(())
        })
    }));
    assert!(caught.is_err());
    assert_eq!(contents(folder.path()), before);
}

#[test]
fn modan2_can_save_during_an_import() {
    let (_copy, database) = changed("");
    let modan2 = rusqlite::Connection::open(&database).unwrap();
    let (_folder, mut library) = library();
    library
        .import_modan2(&database, None, |_, total| {
            // The first time nothing has been read yet.
            let name = if total == 0 { "before" } else { "after" };
            let sql = format!("UPDATE mddataset SET dataset_name = '{name}'");
            modan2.execute_batch(&sql).unwrap();
            ControlFlow::Continue(())
        })
        .unwrap();
    // It still sees the moment at which it was read.
    let names: Vec<_> = library
        .datasets()
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, ["before"; 2]);
}

/// Modan2 moves only one of the files with a specimen.
#[test]
fn files_left_in_the_folder_of_another_dataset_are_found() {
    let (copy, database) = changed("");
    let data = copy.path().join("data");
    let original = data.join("1/originals/1.PNG");
    let size = fs::metadata(&original).unwrap().len();
    let db = rusqlite::Connection::open(&database).unwrap();
    let import = |sql: &str| {
        db.execute_batch(sql).unwrap();
        let (_folder, mut library) = library();
        let report = library.import_modan2(&database, None, go_on).unwrap();
        let first = specimen(&library, dataset(&library, "삼엽충"), "표본 1");
        let kinds: Vec<_> = library
            .attachments(first)
            .unwrap()
            .iter()
            .map(|a| a.kind)
            .collect();
        (kinds, words(&report))
    };
    fs::create_dir_all(data.join("2/originals")).unwrap();
    fs::rename(&original, data.join("2/originals/1.PNG")).unwrap();
    let both = [AttachmentKind::Image, AttachmentKind::ImageOriginal];
    let (kinds, warnings) = import(&format!("UPDATE mdimage SET size = {size}"));
    assert_eq!(kinds, both, "{warnings}");
    // Another size: it belonged to a specimen that is gone.
    let (kinds, warnings) = import(&format!("UPDATE mdimage SET size = {size} + 1"));
    assert_eq!(kinds, both[..1]);
    assert!(warnings.contains("only a reduced copy"), "{warnings}");
}

#[test]
fn what_modan2_would_have_shown_otherwise_is_reported() {
    let names = r#"[{"name":"a"},{"name":"b"},{"name":"c"},{"name":"d"},{"name":"e"}]"#;
    let (_copy, database) = changed(&format!(
        "UPDATE mddataset SET landmark_name_json = '{names}',
             curve_config_json = replace(curve_config_json, '\"n\": 5', '\"n\": 4611686018427387904') WHERE id = 1;
         UPDATE mdobject SET property_str = 'M ,x' WHERE id = 1;
         UPDATE mdobject SET property_str = 'M,x ' WHERE id = 2;
         UPDATE mdobject SET property_str = 'M,x ' WHERE id = 3;
         UPDATE mdobject SET curve_anchor_json = '[' WHERE id = 1;"
    ));
    let (_folder, mut library) = library();
    let report = library.import_modan2(&database, None, go_on).unwrap();
    let warnings = words(&report);
    for expected in [
        "5 landmarks have a name, but no specimen has more than 4",
        "now has 10000",
        "variable Sex: ",
        "clicked points",
    ] {
        assert!(warnings.contains(expected), "{expected}\n{warnings}");
    }
    let flat = dataset(&library, "삼엽충");
    assert_eq!(library.landmark_defs(flat).unwrap().len(), 5);
    let first = specimen(&library, flat, "표본 1");
    let traces = library.traces(first).unwrap();
    assert_eq!(traces.len(), 2);
    assert_eq!(traces[0].1.anchors, None);
}

/// Modan2 falls back to the time of the file, which says nothing about the picture.
#[test]
fn only_a_date_from_the_picture_is_the_date_of_the_picture() {
    let (copy, database) = changed("UPDATE mdimage SET exifdatetime = '2012-05-01 12:00:00'");
    let date_of = |library: &Library| {
        let flat = dataset(library, "삼엽충");
        let first = specimen(library, flat, "표본 1");
        library.attachments(first).unwrap()[0].captured_at.clone()
    };
    for path in ["data/1/1.PNG", "data/1/originals/1.PNG"] {
        fs::write(copy.path().join(path), b"no date").unwrap();
    }
    let (_folder, mut without) = library();
    without.import_modan2(&database, None, go_on).unwrap();
    assert_eq!(date_of(&without), None);

    // Across the border of the parts in which a file is read.
    let mut picture = vec![0; (1 << 16) - 7];
    picture.extend(b"2012:05:01 12:00:00");
    fs::write(copy.path().join("data/1/originals/1.PNG"), picture).unwrap();
    let (_folder, mut with) = library();
    with.import_modan2(&database, None, go_on).unwrap();
    assert_eq!(date_of(&with).as_deref(), Some("2012-05-01T12:00:00"));

    // Modan2 has the date of the last edit.
    let edited = b"2012:05:01 12:00:00 2008:08:08 08:08:08";
    fs::write(copy.path().join("data/1/originals/1.PNG"), edited).unwrap();
    let (_folder, mut with) = library();
    with.import_modan2(&database, None, go_on).unwrap();
    assert_eq!(date_of(&with).as_deref(), Some("2008-08-08T08:08:08"));
}

#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_does_not_stop_the_import() {
    use std::os::unix::fs::symlink;
    let (copy, database) = changed("");
    let model = copy.path().join("data/2/7.obj");
    fs::remove_file(&model).unwrap();
    // Opens like a file, but reading it fails.
    symlink("/proc/self/mem", &model).unwrap();
    if !model.is_file() {
        return; // not on macOS
    }
    let (_folder, mut library) = library();
    let report = library.import_modan2(&database, None, go_on).unwrap();
    assert_eq!((report.specimens, report.attachments), (7, 2));
    assert!(words(&report).contains("cannot be read"));
}

#[test]
fn other_databases_are_refused() {
    let (folder, mut library) = library();
    let own = folder.path().join("Modan3.db");
    for path in [
        own,
        folder.path().join("absent.db"),
        fixture("phacops_flat.tps"),
    ] {
        assert!(
            library.import_modan2(&path, None, go_on).is_err(),
            "{}",
            path.display()
        );
    }
    assert!(!folder.path().join("absent.db").exists());
}
