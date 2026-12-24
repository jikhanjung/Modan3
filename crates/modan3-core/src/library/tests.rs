use std::fs;
use std::ops::ControlFlow;
use std::time::Duration;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::pca::Pca;
use crate::procrustes::gpa;
use crate::shape::Points;
use crate::testing::Random;

fn library() -> (TempDir, Library) {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::create(&folder.path().join("lib")).unwrap();
    (folder, library)
}

fn count(library: &Library, table: &str) -> i64 {
    library
        .db
        .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
        .unwrap()
}

const TABLES: [&str; 14] = [
    "dataset",
    "landmark_def",
    "edge",
    "polygon",
    "polygon_vertex",
    "curve_def",
    "variable",
    "specimen",
    "landmark",
    "curve_trace",
    "variable_value",
    "attachment",
    "analysis",
    "analysis_data",
];

fn image<'a>(file: &'a Path, name: &'a str) -> NewImage<'a> {
    NewImage {
        file,
        original: None,
        name,
        captured_at: None,
    }
}

/// A 2D dataset with something in every table.
fn filled(library: &mut Library, folder: &Path) -> (DatasetId, Vec<LandmarkId>, SpecimenId) {
    let dataset = library.add_dataset(None, "삼엽충", 2).unwrap();
    let landmarks: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|n| library.add_landmark_def(dataset, n, "").unwrap())
        .collect();
    library
        .set_edges(
            dataset,
            &[[landmarks[1], landmarks[0]], [landmarks[2], landmarks[3]]],
        )
        .unwrap();
    library
        .set_polygons(dataset, &[landmarks[..3].to_vec(), landmarks.clone()])
        .unwrap();
    library.set_baseline(dataset, &landmarks[..2]).unwrap();
    let curve = library.add_curve_def(dataset, "edge", true, 10).unwrap();
    let variable = library.add_variable(dataset, "산지").unwrap();
    let specimen = library.add_specimen(dataset, "표본 1").unwrap();
    let placed: Vec<_> = landmarks
        .iter()
        .enumerate()
        .map(|(i, id)| (*id, Some(LandmarkValue::At(vec![i as f64, 0.1]))))
        .collect();
    library.set_landmarks(specimen, &placed).unwrap();
    let points = Points::new(2, vec![0.0, 0.0, 1.0, 0.0, 1.0, 1.0]).unwrap();
    let trace = Trace {
        anchors: Some(points.clone()),
        points,
    };
    library.set_trace(specimen, curve, Some(&trace)).unwrap();
    library.set_value(specimen, variable, " 태백 ").unwrap();
    let picture = folder.join("사진.JPG");
    fs::write(&picture, b"picture").unwrap();
    library
        .attach_image(specimen, &image(&picture, "사진.JPG"))
        .unwrap();
    let new = NewAnalysis {
        name: "PCA",
        description: "",
        source: Source::Landmarks,
        parameters: &json!({}),
        input: &json!([1]),
        results: &json!({"x": 0.1}),
    };
    library.add_analysis(dataset, &new).unwrap();
    (dataset, landmarks, specimen)
}

#[test]
fn a_library_is_neither_overwritten_nor_made_by_accident() {
    let (folder, mut library) = library();
    library.add_dataset(None, "kept", 2).unwrap();
    let root = library.root().to_path_buf();
    drop(library);
    assert!(Library::create(&root).is_err());
    assert_eq!(Library::open(&root).unwrap().datasets().unwrap().len(), 1);

    let absent = folder.path().join("not connected");
    assert!(Library::open(&absent).is_err());
    assert!(!absent.exists());
}

#[test]
fn other_files_are_refused_and_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("Modan3.db");
    for content in [&b"not a database at all, but long enough to have a header............................................."[..], b""] {
        fs::write(&path, content).unwrap();
        assert!(Library::open(folder.path()).is_err());
        assert_eq!(fs::read(&path).unwrap(), content);
    }
    fs::remove_file(&path).unwrap();
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE t (x)")
        .unwrap();
    assert!(Library::open(folder.path()).is_err());
}

#[test]
fn a_newer_format_is_refused() {
    let (_folder, library) = library();
    let root = library.root().to_path_buf();
    library.db.pragma_update(None, "user_version", 99).unwrap();
    drop(library);
    let message = Library::open(&root).err().unwrap().to_string();
    assert!(message.contains("newer"), "{message}");
}

#[test]
fn an_upgrade_backs_up_first_and_fails_as_a_whole() {
    let (folder, mut library) = library();
    filled(&mut library, folder.path());
    let backups = folder.path().join("backups");
    let good = [MIGRATIONS[0], "ALTER TABLE dataset ADD COLUMN extra TEXT"];

    // The third step fails, so the second must not stay either.
    let bad = [good[0], good[1], "CREATE TABLE nonsense ("];
    assert!(upgrade(&mut library.db, &bad, &backups).is_err());
    assert_eq!(pragma(&library.db, "user_version").unwrap(), 1);
    assert!(library.db.prepare("SELECT extra FROM dataset").is_err());

    // Rebuilding a table does not empty those that refer to it.
    let rebuild = [
        good[0],
        "CREATE TABLE copy AS SELECT * FROM dataset; DELETE FROM dataset;
         INSERT INTO dataset SELECT * FROM copy; DROP TABLE copy",
    ];
    upgrade(&mut library.db, &rebuild, &backups).unwrap();
    assert_eq!(pragma(&library.db, "user_version").unwrap(), 2);
    assert_eq!(pragma(&library.db, "foreign_keys").unwrap(), 1);
    for table in TABLES {
        assert!(count(&library, table) > 0, "{table}");
    }

    // The upgrade that failed changed nothing, so it needs no copy.
    let copies: Vec<_> = fs::read_dir(&backups)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);
    let copy = Connection::open(&copies[0]).unwrap();
    assert_eq!(pragma(&copy, "user_version").unwrap(), 1);
    assert_eq!(
        pragma(&copy, "application_id").unwrap(),
        i64::from(APPLICATION_ID)
    );

    // References that a migration breaks are noticed, but not those broken before.
    let breaks = [rebuild[0], rebuild[1], "DELETE FROM dataset"];
    assert!(upgrade(&mut library.db, &breaks, &backups).is_err());
    assert_eq!(count(&library, "dataset"), 1);
    library
        .db
        .execute_batch("PRAGMA foreign_keys = OFF; DELETE FROM dataset; PRAGMA foreign_keys = ON")
        .unwrap();
    let harmless = [rebuild[0], rebuild[1], "SELECT 1"];
    upgrade(&mut library.db, &harmless, &backups).unwrap();
    assert_eq!(pragma(&library.db, "user_version").unwrap(), 3);
}

#[test]
fn everything_is_read_back_as_written() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    let root = library.root().to_path_buf();
    drop(library);
    let library = Library::open(&root).unwrap();

    let read = library.dataset(dataset).unwrap();
    assert_eq!((read.name.as_str(), read.dimension), ("삼엽충", 2));
    assert_eq!(read.uuid.len(), 36);
    assert_eq!(read.uuid.as_bytes()[14], b'4');
    assert!(read.created_at.ends_with('Z') && read.created_at.len() == 24);
    let edges = library.edges(dataset).unwrap();
    assert_eq!(
        edges,
        [[landmarks[0], landmarks[1]], [landmarks[2], landmarks[3]]]
    );
    assert_eq!(
        library.polygons(dataset).unwrap(),
        [landmarks[..3].to_vec(), landmarks.clone()]
    );
    assert_eq!(library.baseline(dataset).unwrap(), landmarks[..2]);
    let read = library.landmarks(specimen).unwrap();
    assert_eq!(read.len(), 4);
    assert_eq!(read[3], (landmarks[3], LandmarkValue::At(vec![3.0, 0.1])));
    let traces = library.traces(specimen).unwrap();
    assert_eq!(traces[0].1.points.len(), 3);
    assert_eq!(traces[0].1.anchors.as_ref(), Some(&traces[0].1.points));
    assert_eq!(library.values(dataset).unwrap()[0].2, "태백");
    let analysis = library.analyses(dataset).unwrap()[0].clone();
    assert_eq!(analysis.app_version, crate::VERSION);
    assert_eq!(analysis.source, StoredSource::Landmarks);
    let analysis = library.analysis(analysis.id).unwrap();
    assert_eq!(analysis.results, json!({"x": 0.1}));
    assert_eq!(analysis.view, None);
}

#[test]
fn coordinates_keep_every_digit() {
    let (_folder, mut library) = library();
    let dataset = library.add_dataset(None, "x", 3).unwrap();
    let landmark = library.add_landmark_def(dataset, "", "").unwrap();
    let curve = library.add_curve_def(dataset, "", false, 5).unwrap();
    let specimen = library.add_specimen(dataset, "x").unwrap();
    let mut random = Random(7);
    for scale in [1e-300, 1e-9, 1.0, 1e9, 1e300] {
        let coords: Vec<f64> = random.vec(600).iter().map(|v| v * scale).collect();
        let points = Points::new(3, coords).unwrap();
        let trace = Trace {
            points,
            anchors: None,
        };
        library.set_trace(specimen, curve, Some(&trace)).unwrap();
        assert_eq!(library.traces(specimen).unwrap()[0].1, trace);
        let at = LandmarkValue::At(trace.points.coords()[..3].to_vec());
        library
            .set_landmarks(specimen, &[(landmark, Some(at.clone()))])
            .unwrap();
        assert_eq!(library.landmarks(specimen).unwrap(), [(landmark, at)]);
    }
}

#[test]
fn a_landmark_is_placed_missing_or_not_placed_yet() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    library
        .set_landmarks(
            specimen,
            &[
                (
                    landmarks[0],
                    Some(LandmarkValue::Missing(vec![None, Some(8.5)])),
                ),
                (landmarks[1], None),
            ],
        )
        .unwrap();
    let read = library.landmarks(specimen).unwrap();
    assert_eq!(read.len(), 3);
    let partly = LandmarkValue::Missing(vec![None, Some(8.5)]);
    assert_eq!(read[0], (landmarks[0], partly.clone()));
    // What is known survives being read and saved again.
    library
        .set_landmarks(specimen, &[(landmarks[0], Some(partly))])
        .unwrap();
    assert_eq!(library.landmarks(specimen).unwrap(), read);
    let message = library
        .configurations(dataset, Source::Landmarks)
        .unwrap_err()
        .to_string();
    assert!(message.contains("표본 1"), "{message}");
}

#[test]
fn a_failing_change_changes_nothing() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    let other = library.add_dataset(None, "other", 2).unwrap();
    let foreign = library.add_landmark_def(other, "", "").unwrap();
    let before = library.landmarks(specimen).unwrap();
    let at = |v: Vec<f64>| Some(LandmarkValue::At(v));
    for bad in [
        (foreign, at(vec![1.0, 1.0])),
        (landmarks[1], at(vec![1.0, 1.0, 1.0])),
        (landmarks[1], at(vec![1.0, f64::NAN])),
        (landmarks[1], Some(LandmarkValue::Missing(vec![None]))),
        (LandmarkId(9999), at(vec![1.0, 1.0])),
    ] {
        let values = [(landmarks[0], at(vec![5.0, 5.0])), bad];
        assert!(library.set_landmarks(specimen, &values).is_err());
    }
    assert_eq!(library.landmarks(specimen).unwrap(), before);

    let edges = library.edges(dataset).unwrap();
    for bad in [
        [landmarks[0], foreign],
        [landmarks[0], landmarks[0]],
        [landmarks[0], LandmarkId(9999)],
    ] {
        let edges = [[landmarks[0], landmarks[3]], bad];
        assert!(library.set_edges(dataset, &edges).is_err());
    }
    assert_eq!(library.edges(dataset).unwrap(), edges);
    assert!(
        library
            .set_polygons(dataset, &[landmarks[..2].to_vec()])
            .is_err()
    );
    assert!(
        library
            .set_baseline(dataset, &[landmarks[2], foreign])
            .is_err()
    );
    assert_eq!(library.polygons(dataset).unwrap().len(), 2);
    assert_eq!(library.baseline(dataset).unwrap(), landmarks[..2]);
    assert!(library.add_variable(dataset, "산지").is_err());
    assert!(library.add_dataset(Some(DatasetId(9999)), "x", 2).is_err());
    assert!(library.add_dataset(None, "  ", 2).is_err());
    assert!(
        library
            .update_specimen(specimen, "x", "", Some(0.0))
            .is_err()
    );
    assert!(
        library
            .update_specimen(SpecimenId(9999), "x", "", None)
            .is_err()
    );
}

#[test]
fn removing_a_landmark_repairs_what_used_it() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    library.remove_landmark_def(landmarks[1]).unwrap();
    assert_eq!(library.landmarks(specimen).unwrap().len(), 3);
    assert_eq!(library.edges(dataset).unwrap().len(), 1);
    assert_eq!(
        library.polygons(dataset).unwrap(),
        [vec![landmarks[0], landmarks[2], landmarks[3]]]
    );
    assert!(library.baseline(dataset).unwrap().is_empty());
    assert_eq!(count(&library, "polygon"), 1);
}

#[test]
fn order_is_changed_only_by_a_complete_list() {
    let (_folder, mut library) = library();
    let dataset = library.add_dataset(None, "x", 2).unwrap();
    let ids: Vec<_> = ["a", "b", "c"]
        .iter()
        .map(|n| library.add_specimen(dataset, n).unwrap())
        .collect();
    let new = [ids[2], ids[0], ids[1]];
    library.reorder_specimens(dataset, &new).unwrap();
    let read: Vec<_> = library
        .specimens(dataset)
        .unwrap()
        .iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(read, new);
    for bad in [&new[..2], &[ids[0], ids[0], ids[1]], &[]] {
        assert!(library.reorder_specimens(dataset, bad).is_err());
    }
    let next = library.add_specimen(dataset, "d").unwrap();
    assert_eq!(library.specimens(dataset).unwrap()[3].id, next);
}

#[test]
fn a_dataset_cannot_be_moved_below_itself() {
    let (_folder, mut library) = library();
    let a = library.add_dataset(None, "a", 2).unwrap();
    let b = library.add_dataset(Some(a), "b", 2).unwrap();
    let c = library.add_dataset(Some(b), "c", 3).unwrap();
    for below in [a, b, c] {
        assert!(library.move_dataset(a, Some(below)).is_err());
    }
    library.move_dataset(c, Some(a)).unwrap();
    assert_eq!(library.dataset(c).unwrap().parent, Some(a));
    library.move_dataset(c, None).unwrap();
    let order: Vec<_> = library
        .datasets()
        .unwrap()
        .into_iter()
        .filter(|d| d.parent.is_none())
        .map(|d| d.id)
        .collect();
    assert_eq!(order, [a, c]);
}

#[test]
fn removing_a_dataset_leaves_nothing_behind() {
    let (folder, mut library) = library();
    let top = library.add_dataset(None, "top", 2).unwrap();
    let (dataset, _, _) = filled(&mut library, folder.path());
    library.move_dataset(dataset, Some(top)).unwrap();
    let files = library.root().join("files");
    assert_eq!(fs::read_dir(&files).unwrap().count(), 1);
    library.remove_dataset(top).unwrap();
    assert!(library.dropped.is_empty());
    for table in TABLES {
        assert_eq!(count(&library, table), 0, "{table}");
    }
    assert_eq!(fs::read_dir(&files).unwrap().count(), 0);
    assert!(library.remove_dataset(top).is_err());
}

#[test]
fn an_attachment_is_copied_replaced_and_removed() {
    let (folder, mut library) = library();
    let (_, _, specimen) = filled(&mut library, folder.path());
    let first = library.attachments(specimen).unwrap().remove(0);
    assert_eq!(first.original_name, "사진.JPG");
    assert_eq!(first.path.extension().unwrap(), "jpg");
    assert_eq!(fs::read(&first.path).unwrap(), b"picture");
    assert_eq!(first.size, 7);

    // A picture that is reduced for work keeps its original, its name and its date.
    let (small, large) = (
        folder.path().join("tmp1.png"),
        folder.path().join("big.tif"),
    );
    fs::write(&small, b"small").unwrap();
    fs::write(&large, b"large").unwrap();
    let new = NewImage {
        file: &small,
        original: Some(&large),
        name: "IMG_1.tif",
        captured_at: Some("2012-05-01T12:00:00"),
    };
    library.attach_image(specimen, &new).unwrap();
    assert!(!first.path.exists());
    let second = library.attachments(specimen).unwrap();
    assert_eq!(second.len(), 2);
    for (file, content) in second.iter().zip([b"small", b"large"]) {
        assert_eq!(fs::read(&file.path).unwrap(), content);
        assert_eq!(file.original_name, "IMG_1.tif");
        assert_eq!(file.captured_at.as_deref(), new.captured_at);
    }

    // A source that cannot be read leaves the old ones in place.
    let absent = folder.path().join("absent.jpg");
    for bad in [&absent, folder.path()] {
        assert!(library.attach_image(specimen, &image(bad, "x")).is_err());
    }
    let new = NewImage {
        original: Some(&absent),
        ..new
    };
    assert!(library.attach_image(specimen, &new).is_err());
    assert_eq!(library.attachments(specimen).unwrap(), second);
    let own = second[0].path.parent().unwrap();
    assert_eq!(fs::read_dir(own).unwrap().count(), 2);

    // The original belongs to the picture, so it goes with it.
    library.attach_model(specimen, &small).unwrap();
    library
        .attach_image(specimen, &image(&small, "next.png"))
        .unwrap();
    let kinds: Vec<_> = library
        .attachments(specimen)
        .unwrap()
        .iter()
        .map(|a| a.kind)
        .collect();
    assert_eq!(kinds, [AttachmentKind::Image, AttachmentKind::Model]);
    library.detach_image(specimen).unwrap();
    library.detach_model(specimen).unwrap();
    assert!(library.attachments(specimen).unwrap().is_empty());
    assert_eq!(fs::read_dir(own).unwrap().count(), 0);
}

#[test]
fn a_change_of_several_steps_happens_completely_or_not_at_all() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    let before = library.attachments(specimen).unwrap();
    let own = before[0].path.parent().unwrap().to_path_buf();
    let next = folder.path().join("next.png");
    fs::write(&next, b"next").unwrap();
    let steps = |library: &mut Library| {
        library.attach_image(specimen, &image(&next, "next.png"))?;
        let other = library.add_specimen(dataset, "other")?;
        library.attach_model(other, &next)?;
        library.set_landmarks(specimen, &[(landmarks[0], None)])?;
        // A step that fails does not spoil the others if the caller goes on.
        assert!(library.add_variable(dataset, "산지").is_err());
        assert_eq!(library.specimens(dataset)?.len(), 2);
        library.remove_specimens(&[specimen])?;
        Ok(other)
    };

    let failed: Result<()> = library.change(|library| {
        steps(library)?;
        Err(Error::Cancelled)
    });
    assert_eq!(failed, Err(Error::Cancelled));
    assert_eq!(library.attachments(specimen).unwrap(), before);
    assert_eq!(library.landmarks(specimen).unwrap().len(), 4);
    assert_eq!(library.specimens(dataset).unwrap().len(), 1);
    assert_eq!(fs::read(&before[0].path).unwrap(), b"picture");
    assert_eq!(fs::read_dir(&own).unwrap().count(), 1);

    let other = library.change(steps).unwrap();
    assert_eq!(library.specimens(dataset).unwrap()[0].id, other);
    assert_eq!(library.attachments(other).unwrap().len(), 1);
    assert!(!own.exists());
    assert!(library.made.is_empty() && library.dropped.is_empty());
}

/// Two programs may have the library open.
#[test]
fn an_old_id_never_means_something_new() {
    let (folder, mut library) = library();
    let (dataset, landmarks, specimen) = filled(&mut library, folder.path());
    let mut other = Library::open(library.root()).unwrap();
    other.remove_specimens(&[specimen]).unwrap();
    other.remove_landmark_def(landmarks[3]).unwrap();
    let new = other.add_specimen(dataset, "new").unwrap();
    other.add_landmark_def(dataset, "new", "").unwrap();

    let at = Some(LandmarkValue::At(vec![1.0, 1.0]));
    assert!(
        library
            .set_landmarks(specimen, &[(landmarks[0], at.clone())])
            .is_err()
    );
    assert!(library.set_landmarks(new, &[(landmarks[3], at)]).is_err());
    assert!(library.update_specimen(specimen, "x", "", None).is_err());
    assert!(library.remove_specimens(&[specimen]).is_err());
    assert_eq!(library.specimens(dataset).unwrap()[0].name, "new");
}

#[test]
fn an_open_library_is_not_written_in_an_old_format() {
    let (_folder, mut library) = library();
    let dataset = library.add_dataset(None, "x", 2).unwrap();
    let other = Library::open(library.root()).unwrap();
    other.db.pragma_update(None, "user_version", 2).unwrap();
    let message = library
        .update_dataset(dataset, "y", "")
        .unwrap_err()
        .to_string();
    assert!(message.contains("newer"), "{message}");
    assert!(library.add_dataset(None, "z", 2).is_err());
    assert_eq!(library.dataset(dataset).unwrap().name, "x");
}

#[test]
fn a_library_in_use_is_reported_as_such() {
    let (_folder, mut library) = library();
    let other = Library::open(library.root()).unwrap();
    other.db.execute_batch("BEGIN IMMEDIATE").unwrap();
    library.db.busy_timeout(Duration::from_millis(10)).unwrap();
    assert_eq!(library.add_dataset(None, "x", 2), Err(Error::Busy));
}

/// Others can read while a change is larger than the cache of the database.
#[test]
fn a_large_change_does_not_stop_readers() {
    let (_folder, mut library) = library();
    let other = Library::open(library.root()).unwrap();
    other.db.busy_timeout(Duration::from_millis(10)).unwrap();
    let text = "x".repeat(10_000);
    library
        .change(|library| {
            for _ in 0..1000 {
                let id = library.add_dataset(None, "x", 2)?;
                library.db.execute(
                    "UPDATE dataset SET description = ?2 WHERE id = ?1",
                    (id, &text),
                )?;
            }
            assert!(other.datasets()?.is_empty());
            Ok(())
        })
        .unwrap();
    assert_eq!(other.datasets().unwrap().len(), 1000);
}

/// The copied files are kept until the other program has finished.
#[test]
fn an_import_waits_for_a_busy_library() {
    let (_folder, mut library) = library();
    let database =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/modan2_library/Modan2.db");
    let other = Library::open(library.root()).unwrap();
    library.db.busy_timeout(Duration::from_millis(10)).unwrap();
    let mut waited = 0;
    let report = library.import_modan2(&database, None, |done, total| {
        if total > 0 && done == total {
            waited += 1;
            let sql = match waited {
                1 => "BEGIN IMMEDIATE",
                4 => "ROLLBACK",
                _ => "",
            };
            other.db.execute_batch(sql).unwrap();
        }
        ControlFlow::Continue(())
    });
    // Then it goes on, and asks before each dataset and at the end.
    assert_eq!((report.unwrap().attachments, waited), (3, 4 + 3));
    for file in library
        .db
        .prepare("SELECT id FROM specimen")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .flat_map(|id| library.attachments(id.unwrap()).unwrap())
    {
        assert!(file.path.is_file());
    }
}

#[test]
fn two_programs_can_attach_to_the_same_specimen() {
    let (folder, mut library) = library();
    let (_, _, specimen) = filled(&mut library, folder.path());
    let root = library.root().to_path_buf();
    std::thread::scope(|scope| {
        for name in ["a", "b"] {
            let (root, file) = (&root, folder.path().join(format!("{name}.png")));
            scope.spawn(move || {
                fs::write(&file, name.repeat(300_000)).unwrap();
                let mut library = Library::open(root).unwrap();
                for _ in 0..10 {
                    let new = NewImage {
                        name: "same.png",
                        ..image(&file, "")
                    };
                    library.attach_image(specimen, &new).unwrap();
                }
            });
        }
    });
    let files = library.attachments(specimen).unwrap();
    assert_eq!(files.len(), 1);
    let content = fs::read(&files[0].path).unwrap();
    assert_eq!(content.len() as u64, files[0].size);
    assert!(content.iter().all(|c| *c == content[0]));
    let own = files[0].path.parent().unwrap();
    assert_eq!(fs::read_dir(own).unwrap().count(), 1);
}

#[test]
fn an_interrupted_creation_can_be_repeated() {
    let folder = tempfile::tempdir().unwrap();
    let path = database_path(folder.path());
    // As after a crash: pages have been written, and the journal that undoes them is there.
    let running = folder.path().join("running.db");
    let db = Connection::open(&running).unwrap();
    db.execute_batch(
        "PRAGMA cache_size = 1; BEGIN; CREATE TABLE t (x);
         WITH RECURSIVE n(i) AS (SELECT 1 UNION SELECT i + 1 FROM n WHERE i < 100)
         INSERT INTO t SELECT randomblob(4000) FROM n",
    )
    .unwrap();
    fs::copy(&running, &path).unwrap();
    let journal = |path: &Path| PathBuf::from(format!("{}-journal", path.display()));
    fs::copy(journal(&running), journal(&path)).unwrap();
    assert!(fs::metadata(&path).unwrap().len() > 0);
    Library::create(folder.path()).unwrap();
    assert!(Library::create(folder.path()).is_err());
}

#[test]
fn a_loop_of_datasets_ends() {
    let (_folder, mut library) = library();
    let [x, y, z] = ["x", "y", "z"].map(|n| library.add_dataset(None, n, 2).unwrap());
    library.move_dataset(y, Some(x)).unwrap();
    library
        .db
        .execute("UPDATE dataset SET parent_id = ?2 WHERE id = ?1", (x, y))
        .unwrap();
    library.move_dataset(z, Some(x)).unwrap();
    // Which also repairs it.
    library.move_dataset(x, None).unwrap();
    assert_eq!(library.dataset(y).unwrap().parent, Some(x));
}

#[test]
fn an_outline_analysis_tells_which_curve_it_was() {
    let (folder, mut library) = library();
    let (dataset, _, _) = filled(&mut library, folder.path());
    let closed = library.curve_defs(dataset).unwrap()[0].id;
    let open = library.add_curve_def(dataset, "open", false, 5).unwrap();
    let analyse = |library: &mut Library, curve| {
        let new = NewAnalysis {
            name: "EFA",
            description: "",
            source: Source::Outline(curve),
            parameters: &json!({}),
            input: &json!([]),
            results: &json!([]),
        };
        library.add_analysis(dataset, &new)
    };
    assert!(analyse(&mut library, open).is_err());
    assert!(analyse(&mut library, CurveId(9999)).is_err());
    let id = analyse(&mut library, closed).unwrap();
    library.remove_curve_def(closed).unwrap();
    library
        .set_analysis_view(id, Some(&json!({"x": 1})))
        .unwrap();
    library.update_analysis(id, "윤곽", "").unwrap();
    let read = library.analysis(id).unwrap();
    assert_eq!(read.summary.name, "윤곽");
    assert_eq!(read.view, Some(json!({"x": 1})));
    let source = StoredSource::Outline {
        curve: closed,
        name: "edge".into(),
    };
    assert_eq!(read.summary.source, source);
    library.remove_analysis(id).unwrap();
    assert_eq!(count(&library, "analysis_data"), 1);
}

#[test]
fn the_overview_counts_what_is_recorded() {
    let (folder, mut library) = library();
    let (dataset, landmarks, first) = filled(&mut library, folder.path());
    let second = library.add_specimen(dataset, "2").unwrap();
    let third = library.add_specimen(dataset, "3").unwrap();
    let missing = Some(LandmarkValue::Missing(vec![None, None]));
    library
        .set_landmarks(second, &[(landmarks[0], missing)])
        .unwrap();
    let overview = library.overview(dataset).unwrap();
    // The landmarks are 0, 1, 2, 3 on a line, so 1.5² + 0.5² + 0.5² + 1.5² = 5.
    let size = overview[&first].centroid_size.unwrap();
    assert!((size - 5f64.sqrt()).abs() < 1e-12);
    let expected = Overview {
        placed: 4,
        centroid_size: Some(size),
        traced: 1,
        has_image: true,
        ..Overview::default()
    };
    assert_eq!(overview[&first], expected);
    let expected = Overview {
        missing: 1,
        ..Overview::default()
    };
    assert_eq!(overview[&second], expected);
    assert_eq!(overview[&third], Overview::default());
}

#[test]
fn the_two_ways_to_make_a_uuid_agree() {
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let schema = words(MIGRATIONS[0]);
    assert_eq!(schema.matches(NEW_UUID).count(), 3);
}

/// A library may come from someone else.
#[test]
fn names_in_the_database_cannot_lead_out_of_the_library() {
    let (folder, mut library) = library();
    let (_, _, specimen) = filled(&mut library, folder.path());
    let outside = folder.path().join("outside");
    fs::create_dir(&outside).unwrap();
    for uuid in [
        "../../outside",
        "",
        ".",
        "..",
        "-----------------------------------.",
    ] {
        library
            .db
            .execute("UPDATE specimen SET uuid = ?1", [uuid])
            .unwrap();
        assert!(library.attachments(specimen).is_err(), "{uuid}");
    }
    library
        .db
        .execute("UPDATE specimen SET uuid = '../../outside'", [])
        .unwrap();
    library.remove_specimens(&[specimen]).unwrap();
    assert!(outside.is_dir());
    assert!(library.root().join("files").is_dir());
}

#[test]
fn triggers_in_a_library_do_not_run() {
    let (folder, mut library) = library();
    let (dataset, _, _) = filled(&mut library, folder.path());
    let root = library.root().to_path_buf();
    library
        .db
        .execute_batch("CREATE TRIGGER t AFTER INSERT ON specimen BEGIN DELETE FROM specimen; END")
        .unwrap();
    drop(library);
    let mut library = Library::open(&root).unwrap();
    library.add_specimen(dataset, "kept").unwrap();
    assert_eq!(library.specimens(dataset).unwrap().len(), 2);
    library.remove_dataset(dataset).unwrap();
    assert_eq!(count(&library, "specimen"), 0);
}

#[test]
fn specimens_go_from_the_library_through_the_analysis() {
    let (_folder, mut library) = library();
    let dataset = library.add_dataset(None, "x", 2).unwrap();
    let landmarks: Vec<_> = (0..3)
        .map(|_| library.add_landmark_def(dataset, "", "").unwrap())
        .collect();
    let curve = library.add_curve_def(dataset, "", true, 8).unwrap();
    let mut random = Random(3);
    for i in 0..6 {
        let specimen = library.add_specimen(dataset, &i.to_string()).unwrap();
        let values: Vec<_> = [[0.0, 0.0], [9.0, 0.0], [4.0, 7.0]]
            .iter()
            .zip(&landmarks)
            .map(|(p, id)| {
                let at = p.iter().map(|v| v + random.next()).collect();
                (*id, Some(LandmarkValue::At(at)))
            })
            .collect();
        library.set_landmarks(specimen, &values).unwrap();
        let points = Points::new(2, random.vec(24)).unwrap();
        let trace = Trace {
            points,
            anchors: None,
        };
        library.set_trace(specimen, curve, Some(&trace)).unwrap();
    }
    // Numbers follow the order of the definitions, not of their making.
    let new = [landmarks[2], landmarks[0], landmarks[1]];
    library.reorder_landmark_defs(dataset, &new).unwrap();
    let first = &library.configurations(dataset, Source::Landmarks).unwrap()[0].1;
    assert_eq!(first.len(), 3);
    assert!(first.coords()[1] > 5.0);

    let all = library
        .configurations(dataset, Source::LandmarksAndCurves)
        .unwrap();
    let shapes: Vec<_> = all.into_iter().map(|(_, points)| points).collect();
    assert!(shapes.iter().all(|s| s.len() == 11));
    Pca::fit(&gpa(&shapes).unwrap().shape_matrix().unwrap()).unwrap();
    let outlines = library
        .configurations(dataset, Source::Outline(curve))
        .unwrap();
    assert_eq!(outlines[0].1.len(), 12);
}
