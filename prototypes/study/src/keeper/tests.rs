use std::fs;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use modan3_core::library::{DatasetId, NewImage};

use super::*;
use crate::set::tests::random;
use crate::shelf::tests::{end, fixture, folder, library, opened, until};
use crate::{Cell, Change, Ledger, Opening, Outcome, read};

/// When something goes wrong: before anything is written, or after all of it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Before,
    After,
}

impl Desk {
    /// Goes wrong if a test has asked for it.
    pub fn fault(&self, when: When) -> Result<(), Error> {
        let fault = lock(&self.faults).pop_front_if(|f| f.0 == when);
        fault.map_or(Ok(()), |(_, e)| Err(e))
    }
}

/// Long enough for any computer.
const LONG: Duration = Duration::from_secs(120);

fn saved(shelf: &Shelf) {
    shelf.wait(LONG).unwrap();
}

/// On Windows something else may still have a file open that has just been written.
fn rename(old: &Path, new: &Path) {
    until("another name", || fs::rename(old, new).is_ok());
}

fn copy(shelf: &Shelf) -> PathBuf {
    shelf.folder().join("copy-1")
}

fn at(x: f64, y: f64) -> Option<LandmarkValue> {
    Some(LandmarkValue::At(vec![x, y]))
}

fn trace(points: &[[f64; 2]], anchors: bool) -> Trace {
    let some = |points: &[[f64; 2]]| Points::new(2, points.concat()).unwrap();
    Trace {
        points: some(points),
        anchors: anchors.then(|| some(&points[..2])),
    }
}

/// A shelf with an invented library that has what the small one of the core library lacks:
///
/// 0. nobody has said which landmarks there are, but five specimens have a curve
/// 1. of three curves the first is traced nowhere and the third is closed; clicks that led to the
///    curves; a note with several lines; a missing landmark with one known coordinate
/// 2. nothing at all, inside of 1
/// 3. in space, with such a landmark, and with a curve, which nobody sees
fn invented(name: &str) -> Shelf {
    let shelf = Shelf::at(folder(name));
    let mut all = Library::create(&copy(&shelf)).unwrap();
    all.change(|l| {
        let free = l.add_dataset(None, "자유", 2)?;
        let rim = l.add_curve_def(free, "테두리", false, 5)?;
        let place = l.add_variable(free, "산지")?;
        for i in 0..5 {
            let s = l.add_specimen(free, &format!("자유 {i}"))?;
            let k = f64::from(i);
            let points = [
                [0.0, 0.0],
                [10.0, 5.0 + k],
                [20.0, 7.0 + 0.3 * k * k],
                [30.0, 1.0 + k],
            ];
            l.set_trace(s, rim, Some(&trace(&points, i % 2 == 0)))?;
            l.set_value(s, place, ["영월", "태백"][i as usize % 2])?;
        }

        let set = l.add_dataset(None, "곡선", 2)?;
        let marks: Vec<LandmarkId> = ["A", "B", "C", "D"]
            .iter()
            .map(|name| l.add_landmark_def(set, name, "이름"))
            .collect::<Result<_, _>>()?;
        l.set_edges(set, &[[marks[0], marks[1]], [marks[2], marks[3]]])?;
        l.set_polygons(set, &[marks[..3].to_vec()])?;
        l.set_baseline(set, &marks[..2])?;
        l.add_curve_def(set, "아무도", false, 7)?;
        let front = l.add_curve_def(set, "앞", false, 4)?;
        let around = l.add_curve_def(set, "둘레", true, 9)?;
        let variables: Vec<_> = ["산지", "성별", "비고"]
            .iter()
            .map(|name| l.add_variable(set, name))
            .collect::<Result<_, _>>()?;
        for i in 0..6 {
            let s = l.add_specimen(set, &format!("곡선 {i}"))?;
            let k = f64::from(i);
            let note = if i == 0 {
                "첫 줄\r\n둘째 줄\r\n\r\n  끝"
            } else {
                ""
            };
            let scale = (i % 2 == 0).then_some(10.1 + k);
            l.update_specimen(s, &format!("곡선 {i}"), note, scale)?;
            let mut values = vec![
                (marks[0], at(0.1 + 0.2, k / 3.0)),
                (marks[1], at(100.0 + k, 1e-300)),
                (marks[2], at(50.0 - k * k, 77.7)),
            ];
            values.push(match i {
                0 => (marks[3], None),
                1 => (
                    marks[3],
                    Some(LandmarkValue::Missing(vec![Some(0.7 - 0.1), None])),
                ),
                _ => (marks[3], at(-1.0 / 3.0, 20.0 + k)),
            });
            l.set_landmarks(s, &values)?;
            if i < 4 {
                let points = [[k, 0.1], [k + 1.0, 0.7], [k + 5.0, 1.0 / 3.0]];
                l.set_trace(s, front, Some(&trace(&points, i != 2)))?;
                l.set_trace(s, around, Some(&trace(&points, true)))?;
            }
            l.set_value(s, variables[0], ["영월", "태백", "영월 읍"][i as usize % 3])?;
        }
        let first = l.specimens(set)?[0].id;
        l.set_value(first, variables[1], "암컷")?;

        let space = l.add_dataset(None, "공간", 3)?;
        let marks: Vec<LandmarkId> = (0..3)
            .map(|_| l.add_landmark_def(space, "", ""))
            .collect::<Result<_, _>>()?;
        let edge = l.add_curve_def(space, "모서리", false, 3)?;
        for i in 0..3 {
            let s = l.add_specimen(space, &format!("공간 {i}"))?;
            let missing = LandmarkValue::Missing(vec![None, Some(0.1), Some(9.0)]);
            let there = LandmarkValue::At(vec![0.1, 0.2, 0.1 + 0.2]);
            l.set_landmarks(s, &[(marks[0], Some(there)), (marks[1], Some(missing))])?;
            let points = Points::new(3, vec![0.1, 0.2, 0.3, 4.0, 5.0, 6.0])?;
            let anchors = Some(points.clone());
            l.set_trace(s, edge, Some(&Trace { points, anchors }))?;
        }
        l.add_dataset(Some(set), "빈 자료", 2)?;
        Ok(())
    })
    .unwrap();
    let first = specimens(&all, 1)[0];
    let picture = NewImage {
        file: &fixture("modan2_library/data/1/1.PNG"),
        original: None,
        name: "사진.png",
        captured_at: None,
    };
    all.attach_image(first, &picture).unwrap();
    shelf
}

/// The sets in the order of the tree, as the windows have them.
fn datasets(l: &Library) -> Vec<DatasetId> {
    let all = l.datasets().unwrap();
    let tops = all.iter().filter(|d| d.parent.is_none());
    let with_inner = tops.flat_map(|top| {
        let inner = all.iter().filter(|d| d.parent == Some(top.id));
        [top].into_iter().chain(inner).map(|d| d.id)
    });
    with_inner.collect()
}

fn specimens(l: &Library, set: usize) -> Vec<SpecimenId> {
    let all = l.specimens(datasets(l)[set]).unwrap();
    all.iter().map(|s| s.id).collect()
}

/// Every row of the database with all that is in it, coordinates to the last digit. What belongs
/// to a specimen begins with its name.
fn rows(folder: &Path) -> Vec<String> {
    let l = Library::open(folder).unwrap();
    let mut out = Vec::new();
    for d in l.datasets().unwrap() {
        out.push(format!("{d:?}"));
        for def in l.landmark_defs(d.id).unwrap() {
            out.push(format!("{}: {def:?}", d.name));
        }
        out.push(format!("{}: {:?}", d.name, l.baseline(d.id).unwrap()));
        out.push(format!("{}: {:?}", d.name, l.edges(d.id).unwrap()));
        out.push(format!("{}: {:?}", d.name, l.polygons(d.id).unwrap()));
        for def in l.curve_defs(d.id).unwrap() {
            out.push(format!("{}: {def:?}", d.name));
        }
        for (i, variable) in l.variables(d.id).unwrap().iter().enumerate() {
            out.push(format!("{}: {i} {variable:?}", d.name));
        }
        let values = l.values(d.id).unwrap();
        for s in l.specimens(d.id).unwrap() {
            out.push(format!("{}: {s:?}", s.name));
            for row in l.landmarks(s.id).unwrap() {
                out.push(format!("{}: {row:?}", s.name));
            }
            for row in l.traces(s.id).unwrap() {
                out.push(format!("{}: {row:?}", s.name));
            }
            for row in values.iter().filter(|v| v.0 == s.id) {
                out.push(format!("{}: {row:?}", s.name));
            }
            for row in l.attachments(s.id).unwrap() {
                out.push(format!("{}: {row:?}", s.name));
            }
        }
    }
    out
}

/// The rows that are only in one of two.
fn difference(before: &[String], after: &[String]) -> Vec<String> {
    let only = |a: &[String], b: &[String], sign: &str| {
        let only = a.iter().filter(|row| !b.contains(row));
        only.map(|row| format!("{sign}{row}")).collect::<Vec<_>>()
    };
    [only(before, after, "-"), only(after, before, "+")].concat()
}

/// All that the table of a set shows.
fn table(set: &Set) -> (Vec<String>, Vec<Vec<String>>) {
    let values = (0..set.variables.len()).map(Field::Value);
    let fields: Vec<Field> = [Field::Name, Field::Note]
        .into_iter()
        .chain(values)
        .collect();
    let row = |e| fields.iter().map(move |f| set.text(e, *f).to_owned());
    let names = set.variables.iter().map(|v| v.name.clone());
    let rows = (0..set.entries.len()).map(|e| row(e).collect());
    (names.collect(), rows.collect())
}

/// What is in the database is what the window shows.
fn same(shelf: &Shelf, sets: &[Set]) {
    let (there, _) = read::copy(&copy(shelf)).unwrap();
    assert_eq!(there.len(), sets.len());
    for (there, set) in there.iter().zip(sets) {
        assert_eq!(table(there), table(set));
    }
}

fn write(ledger: &mut Ledger, set: &mut Set, entry: usize, field: Field, text: &str) {
    let change = Change::fill(text, &[entry], &[field]);
    ledger.change(set, change).unwrap().unwrap();
}

/// A specimen as the window has it, which may be ahead of [`Set::entries`].
struct Hand {
    entry: usize,
    landmarks: Vec<Mark>,
    traces: Vec<Vec<[f64; 2]>>,
}

fn hand(set: &Set, entry: usize) -> Hand {
    let e = &set.entries[entry];
    Hand {
        entry,
        landmarks: e.landmarks.clone(),
        traces: e.traces.clone(),
    }
}

fn keep(set: &Set, hand: &Hand) {
    set.keep_marks(hand.entry, &hand.landmarks, &hand.traces)
        .unwrap();
}

/// Errors that the keeper gets at the next steps instead of success.
fn fail(shelf: &Shelf, faults: impl IntoIterator<Item = (When, Error)>) {
    lock(&shelf.desks()[0].faults).extend(faults);
}

/// Why the last try has failed.
fn failure(shelf: &Shelf) -> Option<Reason> {
    shelf.desks()[0].lock().failure.clone()
}

fn broken() -> Error {
    Error::Database("disk I/O error".to_owned())
}

#[test]
fn thousands_of_changes_arrive_as_they_were_made() {
    let small = Shelf::at(folder("thousands"));
    let imported = opened(&small, Some(library()));
    let own = invented("thousands more");
    let created = opened(&own, None);
    for (shelf, mut sets) in [(small, imported), (own, created)] {
        let mut ledger = Ledger::default();
        let mut random = random(11);
        let words = ["f", "m", "x", "영월", "", " f", "two lines", "a\nb"];
        let count = sets.len();
        let mut made = 0;
        for step in 1..=1200 {
            let set = random(count);
            let (n, v) = (sets[set].entries.len(), sets[set].variables.len());
            let done = match random(20) {
                what @ 0..=9 => {
                    let again = what > 5;
                    let id = ledger.next(again);
                    let set = sets.iter_mut().find(|s| Some(s.id) == id);
                    set.and_then(|set| ledger.back(set, again).unwrap())
                }
                what => {
                    let change = match what {
                        10 | 11 => Change::Add(format!("v{}", random(5))),
                        12 if v > 0 => Change::Remove(random(v)),
                        13 if v > 0 => Change::Move {
                            variable: random(v),
                            to: random(v),
                        },
                        14 | 15 if v > 0 => Change::Rename {
                            variable: random(v),
                            name: format!("v{}", random(5)),
                        },
                        _ if n > 0 => Change::Write(
                            (0..1 + random(5))
                                .map(|_| Cell {
                                    entry: random(n),
                                    field: match random(v + 2) {
                                        0 => Field::Name,
                                        1 => Field::Note,
                                        k => Field::Value(k - 2),
                                    },
                                    text: words[random(words.len())].to_owned(),
                                })
                                .collect(),
                        ),
                        _ => continue,
                    };
                    ledger.change(&mut sets[set], change).unwrap_or(None)
                }
            };
            made += usize::from(done.is_some());
            if step % 60 == 0 {
                saved(&shelf);
                same(&shelf, &sets);
            }
        }
        assert!(made > 600, "{made}");
        assert_eq!(shelf.left_out(), None);
        // Where the picture and the scale were, they are still.
        let (there, _) = read::copy(&copy(&shelf)).unwrap();
        for (there, set) in there.iter().zip(&sets) {
            for (a, b) in there.entries.iter().zip(&set.entries) {
                assert_eq!(a.pixels_per_mm, b.pixels_per_mm);
                assert_eq!(a.picture.is_some(), b.picture.is_some());
                assert!(a.landmarks == b.landmarks && a.traces == b.traces);
            }
        }
    }
}

/// One value takes the index of another that nobody has any more.
#[test]
fn a_value_that_only_one_has_can_be_overwritten() {
    let shelf = invented("only one");
    let mut sets = opened(&shelf, None);
    let set = &mut sets[1];
    assert_eq!(set.text(0, Field::Value(1)), "암컷");
    let before = set.entries[0].values.clone();
    let mut ledger = Ledger::default();
    write(&mut ledger, set, 0, Field::Value(1), "수컷");
    assert_eq!(set.entries[0].values, before);
    saved(&shelf);
    same(&shelf, &sets);
    let (there, _) = read::copy(&copy(&shelf)).unwrap();
    assert_eq!(there[1].text(0, Field::Value(1)), "수컷");
}

#[test]
fn a_note_is_written_with_its_lines() {
    let shelf = invented("lines");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let note = || {
        let l = Library::open(&copy(&shelf)).unwrap();
        l.specimen(specimens(&l, 1)[0]).unwrap().description
    };
    let old = note();
    write(
        &mut ledger,
        &mut sets[1],
        0,
        Field::Note,
        "첫 줄 둘째 줄이다 끝",
    );
    saved(&shelf);
    assert_eq!(note(), "첫 줄\r\n둘째 줄이다\r\n\r\n  끝");
    ledger.back(&mut sets[1], false).unwrap().unwrap();
    saved(&shelf);
    assert_eq!(note(), old);
}

/// The windows keep these themselves: [`Set::entries`] stays as it was read.
#[test]
fn landmarks_and_counts_go_there_and_back() {
    let shelf = invented("marks");
    let before = rows(&copy(&shelf));
    let sets = opened(&shelf, None);
    let set = &sets[1];
    assert_eq!(set.saving(), Saving::Untouched);
    assert_eq!(set.saving().words(), None);
    let counts: Vec<usize> = set.curves.iter().map(|c| c.count).collect();
    assert_eq!(counts, [4, 0]);
    // What is there already is no change.
    for entry in 0..6 {
        keep(set, &hand(set, entry));
    }
    set.keep_counts(&[4, 12]).unwrap();
    assert_eq!(set.saving(), Saving::Untouched);
    assert!(!changed::is_changed(&copy(&shelf)));

    let mut own = hand(set, 2);
    own.landmarks[1] = Mark::At([f64::from_bits(0x3FD3_3333_3333_3334), 5e-324, 0.0]);
    own.landmarks[2] = Mark::Open;
    own.traces[0][1] = [0.1 + 0.7, 123_456.789_012_345_67];
    keep(set, &own);
    set.keep_counts(&[6, 0]).unwrap();
    assert!(matches!(set.saving(), Saving::Writing(_)));
    saved(&shelf);
    assert_eq!(set.saving(), Saving::Saved);
    assert_eq!(set.saving().words(), Some("저장됨"));
    assert_eq!(sets[0].saving(), Saving::Untouched);
    let after = rows(&copy(&shelf));
    let changed = difference(&before, &after);
    // Two landmarks, a trace, the count, and the times of the specimen and the set.
    let gone = changed.iter().filter(|row| row.starts_with('-')).count();
    assert_eq!((gone, changed.len()), (6, 11), "{changed:#?}");
    let (there, _) = read::copy(&copy(&shelf)).unwrap();
    let (landmarks, traces) = (&there[1].entries[2].landmarks, &there[1].entries[2].traces);
    let bits = |m: Mark| m.at().unwrap().map(f64::to_bits);
    assert_eq!(bits(landmarks[1]), bits(own.landmarks[1]));
    assert_eq!(landmarks[2], Mark::Open);
    let bits = |all: &[Vec<[f64; 2]>]| -> Vec<u64> {
        all.concat()
            .concat()
            .into_iter()
            .map(f64::to_bits)
            .collect()
    };
    assert_eq!(bits(traces), bits(&own.traces));
    assert_eq!(there[1].curves[0].count, 6);

    keep(set, &hand(set, 2));
    set.keep_counts(&counts).unwrap();
    saved(&shelf);
    let times = |rows: Vec<String>| -> Vec<String> {
        let cut = |row: String| match row.split_once("modified_at") {
            Some((row, _)) => row.to_owned(),
            None => row,
        };
        rows.into_iter().map(cut).collect()
    };
    assert_eq!(times(rows(&copy(&shelf))), times(before));
}

/// What the windows do not know: a coordinate of a missing landmark, the clicks behind a curve.
#[test]
fn what_nobody_sees_survives() {
    let shelf = invented("unseen");
    let sets = opened(&shelf, None);
    let there = |set: usize, entry: usize| {
        let l = Library::open(&copy(&shelf)).unwrap();
        let s = specimens(&l, set)[entry];
        (l.landmarks(s).unwrap(), l.traces(s).unwrap())
    };
    let (marks, traces) = there(1, 1);
    let known = LandmarkValue::Missing(vec![Some(0.7 - 0.1), None]);
    assert!(marks[3].1 == known && traces[0].1.anchors.is_some());

    // Something else on the same specimen.
    let set = &sets[1];
    let mut own = hand(set, 1);
    own.landmarks[0] = Mark::At([1.0, 2.0, 0.0]);
    own.traces[1][0] = [9.0, 9.0];
    keep(set, &own);
    saved(&shelf);
    let now = there(1, 1);
    assert!(now.0[3] == marks[3] && now.1[0] == traces[0]);
    assert_eq!(
        (now.1[1].1.anchors.as_ref(), now.1[1].1.points.len()),
        (None, 3)
    );

    // The same landmark, there and back, and the curve back as well.
    own.landmarks[3] = Mark::At([3.0, 4.0, 0.0]);
    keep(set, &own);
    saved(&shelf);
    assert_eq!(there(1, 1).0[3].1, LandmarkValue::At(vec![3.0, 4.0]));
    keep(set, &hand(set, 1));
    saved(&shelf);
    assert_eq!(there(1, 1), (marks, traces));

    // One that was placed has nothing to come back to.
    let mut own = hand(set, 2);
    own.landmarks[3] = Mark::Absent;
    keep(set, &own);
    saved(&shelf);
    assert_eq!(there(1, 2).0[3].1, LandmarkValue::Missing(vec![None, None]));

    // In space, where a curve is not even shown.
    let (marks, traces) = there(3, 0);
    let set = &sets[3];
    assert!(set.curves.is_empty() && traces.len() == 1);
    let mut own = hand(set, 0);
    own.landmarks[2] = Mark::At([0.1, 0.2, 0.1 + 0.2]);
    keep(set, &own);
    saved(&shelf);
    let now = there(3, 0);
    assert_eq!((&now.0[..2], &now.1), (&marks[..], &traces));
    assert_eq!(now.0[2].1, LandmarkValue::At(vec![0.1, 0.2, 0.1 + 0.2]));
}

#[test]
fn what_nobody_has_touched_stays_the_same() {
    let shelf = invented("untouched");
    let before = rows(&copy(&shelf));
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let mut own = hand(&sets[1], 3);
    own.landmarks[0] = Mark::Absent;
    own.traces[0][0] = [7.0, 7.0];
    keep(&sets[1], &own);
    write(&mut ledger, &mut sets[1], 3, Field::Note, "새 메모");
    write(&mut ledger, &mut sets[1], 3, Field::Value(2), "값");
    saved(&shelf);
    let changed = difference(&before, &rows(&copy(&shelf)));
    // The specimen, a landmark, a trace and a new value, and nothing of any other.
    let own = |row: &String| row[1..].starts_with("곡선 3: ");
    assert!(changed.iter().all(own), "{changed:#?}");
    assert_eq!(changed.len(), 2 + 2 + 2 + 1, "{changed:#?}");
}

/// Nobody has said which landmarks there are, and it stays like that.
#[test]
fn a_set_without_a_list_can_have_more_landmarks_after_the_next_start() {
    let shelf = invented("free");
    let sets = opened(&shelf, None);
    let set = &sets[0];
    let mean = set.study.as_ref().unwrap().mean.clone();
    assert!(set.landmarks.is_empty() && set.entries[1].landmarks.is_empty());
    let place = |n: usize| Mark::At([n as f64, 0.1 * n as f64, 0.0]);
    let mut own = hand(set, 1);
    own.landmarks = vec![place(1), Mark::Absent, place(3), Mark::Open];
    keep(set, &own);
    let mut other = hand(set, 4);
    other.landmarks = vec![place(7)];
    keep(set, &other);
    saved(&shelf);
    drop(sets);

    let sets = opened(&shelf, None);
    let set = &sets[0];
    assert!(set.landmarks.is_empty());
    let marks =
        |set: &Set| -> Vec<Vec<Mark>> { set.entries.iter().map(|e| e.landmarks.clone()).collect() };
    let three = vec![place(1), Mark::Absent, place(3)];
    let expected = [vec![], three, vec![], vec![], vec![place(7)]];
    assert_eq!(marks(set), expected);
    // The analysis is still that of the curves.
    assert_eq!(set.study.as_ref().unwrap().mean, mean);
    assert_eq!(set.strokes(), [[0, 1, 2, 3, 4]]);
    assert_eq!(sets[1].landmarks.len(), 4);

    // One goes, and the later ones move up. Then there are more than ever.
    let mut own = hand(set, 1);
    own.landmarks.remove(0);
    keep(set, &own);
    saved(&shelf);
    own.landmarks.extend([place(4), place(5), place(6)]);
    keep(set, &own);
    let mut none = hand(set, 4);
    none.landmarks.clear();
    keep(set, &none);
    saved(&shelf);
    drop(sets);
    let sets = opened(&shelf, None);
    let five = vec![Mark::Absent, place(3), place(4), place(5), place(6)];
    assert_eq!(marks(&sets[0]), [vec![], five, vec![], vec![], vec![]]);
    let l = Library::open(&copy(&shelf)).unwrap();
    assert_eq!(l.landmark_defs(datasets(&l)[0]).unwrap().len(), 5);
}

#[test]
fn what_does_not_fit_is_refused_and_told() {
    let shelf = invented("unfit");
    let sets = opened(&shelf, None);
    let set = &sets[1];
    let refused = |change: &dyn Fn(&mut Hand)| {
        let mut own = hand(set, 0);
        change(&mut own);
        let kept = set.keep_marks(own.entry, &own.landmarks, &own.traces);
        assert_eq!(kept.unwrap_err(), UNFIT);
    };
    refused(&|own| own.landmarks.truncate(3));
    refused(&|own| own.landmarks.push(Mark::Open));
    refused(&|own| own.landmarks[0] = Mark::At([f64::NAN, 0.0, 0.0]));
    refused(&|own| drop(own.traces.pop()));
    refused(&|own| own.traces[0].truncate(2));
    refused(&|own| own.traces[0].clear());
    refused(&|own| own.traces[0][0][1] = f64::INFINITY);
    assert_eq!(
        shelf.left_out().unwrap(),
        "고친 것 1건은 저장할 수 없어 뺐습니다."
    );
    refused(&|own| own.entry = 6);
    for counts in [&[5][..], &[5, 0, 0], &[1, 0], &[99_999, 0]] {
        assert_eq!(set.keep_counts(counts).unwrap_err(), UNFIT);
    }
    assert_eq!(
        shelf.left_out().unwrap(),
        "고친 것 3건은 저장할 수 없어 뺐습니다."
    );
    shelf.forget_left_out();
    assert_eq!(shelf.left_out(), None);
    assert_eq!(set.saving(), Saving::Untouched);
    assert!(!changed::is_changed(&copy(&shelf)));
}

/// Sets that are not on the shelf: everything goes, and nothing is kept.
#[test]
fn invented_sets_are_not_kept() {
    let mut sets = crate::demo();
    let set = &mut sets[1];
    assert_eq!(set.saving().words(), Some("저장하지 않는 자료"));
    assert_eq!(set.writable(), Ok(()));
    let mut ledger = Ledger::default();
    write(&mut ledger, set, 0, Field::Name, "x");
    set.keep_marks(0, &[], &[]).unwrap();
    set.keep_counts(&[]).unwrap();
    assert!(ledger.back(set, false).unwrap().is_some());
}

/// Many changes of all kinds, while nothing can be written.
fn many(ledger: &mut Ledger, sets: &mut [Set]) -> Vec<Hand> {
    let set = &mut sets[1];
    let mut change = |set: &mut Set, change| ledger.change(set, change).unwrap().unwrap();
    change(set, Change::Add("새 변수".into()));
    let all: Vec<usize> = (0..6).collect();
    change(set, Change::fill("값", &all, &[Field::Value(3)]));
    change(set, Change::Move { variable: 3, to: 0 });
    let mut own = hand(set, 2);
    own.landmarks[0] = Mark::At([1.0, 2.0, 0.0]);
    keep(set, &own);
    change(set, Change::Remove(1));
    change(set, Change::Add("산지".into()));
    let name = "성별 2".to_owned();
    change(set, Change::Rename { variable: 1, name });
    change(set, Change::fill("a", &[2], &[Field::Name, Field::Note]));
    own.landmarks[0] = Mark::Open;
    own.traces[0][2] = [5.0, 5.0];
    keep(set, &own);
    ledger.back(set, false).unwrap().unwrap();
    ledger.back(set, false).unwrap().unwrap();
    ledger.back(set, true).unwrap().unwrap();
    let mut free = hand(&sets[0], 3);
    free.landmarks = vec![Mark::At([0.1, 0.2, 0.0]); 2];
    keep(&sets[0], &free);
    sets[1].keep_counts(&[8, 0]).unwrap();
    vec![own, free]
}

fn arrived(shelf: &Shelf, sets: &[Set], hands: &[Hand]) {
    same(shelf, sets);
    let (there, _) = read::copy(&copy(shelf)).unwrap();
    for (set, hand) in [1, 0].into_iter().zip(hands) {
        let e = &there[set].entries[hand.entry];
        assert_eq!((&e.landmarks, &e.traces), (&hand.landmarks, &hand.traces));
    }
    assert_eq!(there[1].curves[0].count, 8);
    assert!(there[0].landmarks.is_empty());
    let l = Library::open(&copy(shelf)).unwrap();
    assert_eq!(l.landmark_defs(datasets(&l)[0]).unwrap().len(), 2);
    assert_eq!(shelf.left_out(), None);
}

/// The notice comes after a while, and only then.
fn told(shelf: &Shelf, set: &Set, why: &str) {
    until("a notice", || {
        let trouble = shelf.trouble();
        let failed = set.saving() == Saving::Failed;
        if let Some(trouble) = &trouble {
            let expected = format!("고친 것을 저장하지 못했습니다. {why} 다시 해 보고 있습니다.");
            assert_eq!(*trouble, expected);
        }
        trouble.is_some() && failed
    });
    assert_eq!(set.saving().words(), Some("저장하지 못함"));
    assert_eq!(shelf.unsaved().as_deref(), Some(why));
    assert_eq!(shelf.look_again(), None);
}

#[test]
fn a_folder_that_was_away_gets_everything_when_it_is_back() {
    let shelf = invented("away");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    // The connection is open before the folder goes. Windows does not let it go then.
    if cfg!(unix) {
        write(&mut ledger, &mut sets[1], 4, Field::Name, "vorher");
        saved(&shelf);
    }
    let away = shelf.folder().join("elsewhere");
    rename(&copy(&shelf), &away);
    let before = rows(&away);
    let hands = many(&mut ledger, &mut sets);
    let why = "자료가 있는 폴더를 찾을 수 없습니다.";
    assert_eq!(shelf.wait(Duration::from_millis(300)).unwrap_err(), why);
    told(&shelf, &sets[1], why);
    assert!(!copy(&shelf).exists() && rows(&away) == before);

    // Another library in its place is none of our business.
    let other = invented("other library");
    rename(&copy(&other), &copy(&shelf));
    let foreign = rows(&copy(&shelf));
    assert_eq!(shelf.wait(Duration::from_millis(300)).unwrap_err(), why);
    assert_eq!(rows(&copy(&shelf)), foreign);
    until("no folder", || {
        let _ = fs::remove_dir_all(copy(&shelf));
        !copy(&shelf).exists()
    });

    rename(&away, &copy(&shelf));
    saved(&shelf);
    arrived(&shelf, &sets, &hands);
    assert_eq!((shelf.trouble(), shelf.unsaved()), (None, None));
    assert_eq!(sets[1].saving(), Saving::Saved);
}

#[cfg(unix)]
#[test]
fn a_folder_that_can_only_be_read_is_tried_again() {
    use std::os::unix::fs::PermissionsExt;

    let shelf = invented("read-only");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    for first in [true, false] {
        let mode = |mode| fs::set_permissions(copy(&shelf), PermissionsExt::from_mode(mode));
        mode(0o555).unwrap();
        // Nobody can keep root from writing.
        if fs::write(copy(&shelf).join("try"), "").is_ok() {
            return;
        }
        let hands = first.then(|| many(&mut ledger, &mut sets));
        if !first {
            // Now the copy has its mark and the database is open.
            write(&mut ledger, &mut sets[1], 4, Field::Name, "nachher");
        }
        let why = shelf.wait(Duration::from_millis(300)).unwrap_err();
        assert!(why.starts_with("자료 폴더에 쓰지 못했습니다. ("), "{why}");
        assert_eq!(changed::is_changed(&copy(&shelf)), !first);
        mode(0o755).unwrap();
        saved(&shelf);
        same(&shelf, &sets);
        if let Some(hands) = hands {
            arrived(&shelf, &sets, &hands);
        }
    }
}

/// /dev/full takes nothing, like a disk without room.
#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_loses_nothing() {
    use std::os::unix::fs::symlink;

    let shelf = invented("full");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let full = "디스크에 빈 자리가 없습니다.";
    // Without room for its mark the copy is not touched.
    let part = copy(&shelf).join("changed.part");
    symlink("/dev/full", &part).unwrap();
    let before = rows(&copy(&shelf));
    let hands = many(&mut ledger, &mut sets);
    assert_eq!(shelf.wait(Duration::from_millis(300)).unwrap_err(), full);
    assert_eq!(rows(&copy(&shelf)), before);
    assert!(!changed::is_changed(&copy(&shelf)));
    fs::remove_file(&part).unwrap();
    saved(&shelf);
    arrived(&shelf, &sets, &hands);

    // This is how SQLite says it.
    let error = Error::Database("database or disk is full".to_owned());
    fail(&shelf, vec![(When::Before, error); 100]);
    write(&mut ledger, &mut sets[1], 0, Field::Name, "voll");
    told(&shelf, &sets[1], full);
    lock(&shelf.desks()[0].faults).clear();
    saved(&shelf);
    same(&shelf, &sets);

    // SQLite cannot begin its journal.
    let journal = copy(&shelf).join("Modan3.db-journal");
    symlink("/dev/full", &journal).unwrap();
    write(&mut ledger, &mut sets[1], 0, Field::Name, "wieder");
    let why = shelf.wait(Duration::from_millis(300)).unwrap_err();
    assert!(why.starts_with("자료 폴더에 쓰지 못했습니다. ("), "{why}");
    fs::remove_file(&journal).unwrap();
    saved(&shelf);
    same(&shelf, &sets);
}

#[test]
fn another_program_may_be_writing() {
    let shelf = invented("busy");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let mut other = Library::open(&copy(&shelf)).unwrap();
    let hands = other
        .change(|_| {
            let hands = many(&mut ledger, &mut sets);
            let why = shelf.wait(Duration::from_millis(100)).unwrap_err();
            assert_eq!(why, "저장하는 데 시간이 걸리고 있습니다.");
            until("slow writing", || {
                sets[1].saving().words() == Some("저장하는 중")
            });
            assert_eq!(shelf.trouble(), None);
            Ok(hands)
        })
        .unwrap();
    saved(&shelf);
    arrived(&shelf, &sets, &hands);

    // After some seconds the database itself says so.
    fail(&shelf, vec![(When::Before, Error::Busy); 100]);
    write(&mut ledger, &mut sets[1], 0, Field::Name, "x");
    told(
        &shelf,
        &sets[1],
        "다른 프로그램이 자료 파일을 쓰고 있습니다.",
    );
    lock(&shelf.desks()[0].faults).clear();
    saved(&shelf);
    same(&shelf, &sets);
}

/// The commit reports an error, for example on a network drive, and has taken effect.
#[test]
fn what_arrived_in_spite_of_an_error_arrives_only_once() {
    let shelf = invented("in spite");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    // Every single one of them.
    fail(&shelf, vec![(When::After, broken()); 200]);
    let hands = many(&mut ledger, &mut sets);
    // The first one again and again, and then each of them once.
    until("many failures", || {
        shelf.retry();
        lock(&shelf.desks()[0].faults).len() <= 150
    });
    lock(&shelf.desks()[0].faults).clear();
    let waiting = |n: usize| shelf.desks()[0].lock().waiting.len() <= n;
    let many = shelf.desks()[0].lock().waiting.len();
    for left in (0..many).rev() {
        fail(&shelf, [(When::After, broken())]);
        until("the next one", || {
            shelf.retry();
            waiting(left)
        });
    }
    lock(&shelf.desks()[0].faults).clear();
    arrived(&shelf, &sets, &hands);

    // Variables with values that come back, and names that go in circles.
    for change in [
        Change::Remove(0),
        Change::Rename {
            variable: 0,
            name: "z".into(),
        },
        Change::Add("성별".into()),
        Change::Move { variable: 0, to: 2 },
    ] {
        ledger.change(&mut sets[1], change).unwrap().unwrap();
        for again in [false, true, false, true] {
            fail(&shelf, [(When::After, broken())]);
            ledger.back(&mut sets[1], again).unwrap().unwrap();
            until("the end", || {
                shelf.retry();
                waiting(0)
            });
            assert!(lock(&shelf.desks()[0].faults).is_empty());
            same(&shelf, &sets);
        }
    }
    assert_eq!(shelf.left_out(), None);
}

/// What failed may be there nonetheless, so coming back from it is not nothing.
#[test]
fn a_change_that_is_taken_back_after_an_error_does_not_stay() {
    let shelf = invented("doubtful");
    let sets = opened(&shelf, None);
    for (set, entry) in [(1, 1), (0, 2)] {
        let set = &sets[set];
        let old = hand(set, entry);
        let mut own = hand(set, entry);
        let place = Mark::At([1.5, 2.5, 0.0]);
        match own.landmarks.last_mut() {
            Some(last) => *last = place,
            None => own.landmarks = vec![place; 3],
        }
        own.traces[0][1] = [1.5, 2.5];
        fail(&shelf, vec![(When::After, broken()); 100]);
        keep(set, &own);
        until("a failure", || failure(&shelf).is_some());
        keep(set, &old);
        lock(&shelf.desks()[0].faults).clear();
        saved(&shelf);
        let (there, _) = read::copy(&copy(&shelf)).unwrap();
        let there = there.iter().find(|s| s.name == set.name).unwrap();
        assert_eq!(there.entries[entry].landmarks, old.landmarks);
        assert_eq!(there.entries[entry].traces, old.traces);
    }
    fail(&shelf, vec![(When::After, broken()); 100]);
    sets[1].keep_counts(&[9, 0]).unwrap();
    until("a failure", || failure(&shelf).is_some());
    sets[1].keep_counts(&[4, 0]).unwrap();
    lock(&shelf.desks()[0].faults).clear();
    saved(&shelf);
    let (there, _) = read::copy(&copy(&shelf)).unwrap();
    assert_eq!(there[1].curves[0].count, 4);
    // The clicks and the known coordinate are there as well.
    let l = Library::open(&copy(&shelf)).unwrap();
    let s = specimens(&l, 1)[1];
    let known = LandmarkValue::Missing(vec![Some(0.7 - 0.1), None]);
    assert_eq!(l.landmarks(s).unwrap()[3].1, known);
    assert!(l.traces(s).unwrap()[0].1.anchors.is_some());
}

/// On a disk without locks two programs may write, and other tools can always.
#[test]
fn what_another_program_has_done_stays_and_what_it_removed_is_left_out() {
    let shelf = invented("others");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let mut other = Library::open(&copy(&shelf)).unwrap();
    let all = specimens(&other, 1);
    let variables = other.variables(datasets(&other)[1]).unwrap();
    other
        .update_specimen(all[0], "der andere", "anders", Some(3.5))
        .unwrap();
    other
        .set_value(all[0], variables[0].id, "anderswo")
        .unwrap();
    let marks = other.landmarks(all[2]).unwrap();
    other
        .set_landmarks(all[2], &[(marks[1].0, at(8.0, 8.0))])
        .unwrap();
    let strange = other.add_variable(datasets(&other)[1], "fremd").unwrap();

    write(&mut ledger, &mut sets[1], 0, Field::Note, "von hier");
    let mut own = hand(&sets[1], 2);
    own.landmarks[0] = Mark::At([9.0, 9.0, 0.0]);
    keep(&sets[1], &own);
    let change = Change::Move { variable: 2, to: 0 };
    ledger.change(&mut sets[1], change).unwrap().unwrap();
    saved(&shelf);
    let s = other.specimen(all[0]).unwrap();
    let words = (&*s.name, &*s.description, s.pixels_per_mm);
    assert_eq!(words, ("der andere", "von hier", Some(3.5)));
    let marks = other.landmarks(all[2]).unwrap();
    assert_eq!(
        (Some(&marks[0].1), Some(&marks[1].1)),
        (at(9.0, 9.0).as_ref(), at(8.0, 8.0).as_ref())
    );
    let names = |l: &Library| -> Vec<String> {
        let all = l.variables(datasets(l)[1]).unwrap();
        all.into_iter().map(|v| v.name).collect()
    };
    assert_eq!(names(&other), ["비고", "산지", "성별", "fremd"]);
    assert_eq!(shelf.left_out(), None);

    // The others of one change arrive although a row is gone.
    other.remove_specimens(&all[3..4]).unwrap();
    other.remove_variable(variables[1].id).unwrap();
    let fields = [Field::Name, Field::Value(1), Field::Value(2)];
    let change = Change::fill("neu", &[3, 4], &fields);
    ledger.change(&mut sets[1], change).unwrap().unwrap();
    let mut own = hand(&sets[1], 3);
    own.landmarks[0] = Mark::Open;
    keep(&sets[1], &own);
    saved(&shelf);
    // Of the third specimen three cells and the landmark, of the fourth the variable.
    assert_eq!(
        shelf.left_out().unwrap(),
        "고친 것 5건은 저장할 수 없어 뺐습니다."
    );
    assert_eq!(other.specimen(all[4]).unwrap().name, "neu");
    let values = other.values(datasets(&other)[1]).unwrap();
    assert!(values.contains(&(all[4], variables[0].id, "neu".to_owned())));

    // A name that is taken in the meantime, and a set that is gone.
    shelf.forget_left_out();
    let name = "fremd".to_owned();
    ledger
        .change(&mut sets[1], Change::Rename { variable: 0, name })
        .unwrap()
        .unwrap();
    write(&mut ledger, &mut sets[1], 5, Field::Name, "danach");
    saved(&shelf);
    assert_eq!(
        shelf.left_out().unwrap(),
        "고친 것 1건은 저장할 수 없어 뺐습니다."
    );
    assert_eq!(other.specimen(all[5]).unwrap().name, "danach");
    assert_eq!(names(&other), ["비고", "산지", "fremd"]);
    assert!(
        other
            .variables(datasets(&other)[1])
            .unwrap()
            .iter()
            .any(|v| v.id == strange)
    );
    other.remove_dataset(datasets(&other)[3]).unwrap();
    write(&mut ledger, &mut sets[3], 0, Field::Name, "weg");
    write(&mut ledger, &mut sets[0], 0, Field::Name, "noch da");
    saved(&shelf);
    assert_eq!(
        shelf.left_out().unwrap(),
        "고친 것 2건은 저장할 수 없어 뺐습니다."
    );
    assert_eq!(
        other.specimen(specimens(&other, 0)[0]).unwrap().name,
        "noch da"
    );
}

/// A desk whose keeper does only what the test does.
fn desk(shelf: &Shelf) -> (Vec<Set>, Arc<Desk>) {
    let (mut sets, rows) = read::copy(&copy(shelf)).unwrap();
    let desk = Arc::new(Desk::new(1, &rows, Arc::default(), Arc::new(|| {})));
    let copy = Arc::new(InUse {
        desk: Some(desk.clone()),
        locks: None,
    });
    for (index, set) in sets.iter_mut().enumerate() {
        let copy = copy.clone();
        set.kept = Some(Place { copy, index });
    }
    (sets, desk)
}

/// Every frame of a drag tells, and only some of them are written.
#[test]
fn calls_for_one_specimen_replace_each_other_while_they_wait() {
    let shelf = invented("drag");
    let (mut sets, desk) = desk(&shelf);
    let mut ledger = Ledger::default();
    let drag = |sets: &[Set], entry: usize, x: f64| {
        let mut own = hand(&sets[1], entry);
        own.landmarks[0] = Mark::At([x, 0.0, 0.0]);
        keep(&sets[1], &own);
    };
    let waiting = || -> Vec<String> {
        let state = desk.lock();
        let what = state.waiting.iter().map(|job| match &*job.what {
            What::Table(edit) => format!("table {}", edit.words.len()),
            What::Counts(counts) => format!("counts {:?}", counts[0].unwrap()),
            What::Shape(entry, shape) => {
                let Some(LandmarkValue::At(at)) = &shape.landmarks[0] else {
                    panic!("not placed");
                };
                format!("{entry} at {}", at[0])
            }
        });
        what.collect()
    };
    let start = Instant::now();
    for i in 1..=100 {
        drag(&sets, 2, f64::from(i));
    }
    assert_eq!(waiting(), ["2 at 100"]);
    {
        let state = desk.lock();
        let job = &state.waiting[0];
        assert!(job.first >= start && job.due >= start + REST && job.due <= job.first + LONGEST);
    }
    // A drag that never rests.
    desk.lock().waiting[0].first -= LONGEST;
    drag(&sets, 2, 101.0);
    assert!(desk.lock().waiting[0].due <= Instant::now());

    // The numbers and another specimen, and the first one again: the order stays.
    sets[1].keep_counts(&[5, 0]).unwrap();
    sets[1].keep_counts(&[6, 0]).unwrap();
    drag(&sets, 3, 1.0);
    drag(&sets, 2, 102.0);
    write(&mut ledger, &mut sets[1], 0, Field::Name, "x");
    drag(&sets, 2, 103.0);
    // Both are told in every frame, but only one is different.
    sets[1].keep_counts(&[6, 0]).unwrap();
    drag(&sets, 2, 104.0);
    let expected = [
        "2 at 101", "counts 6", "3 at 1", "2 at 102", "table 1", "2 at 104",
    ];
    assert_eq!(waiting(), expected);
    // All but the last have something behind them.
    let now = Instant::now();
    let due = desk
        .lock()
        .waiting
        .iter()
        .filter(|job| job.due <= now)
        .count();
    assert!(due >= 5, "{due}");

    // What is being written is not replaced.
    for _ in 0..5 {
        assert!(desk.next().is_some());
        desk.done(Ok(0));
    }
    desk.hurry();
    assert!(desk.next().is_some());
    drag(&sets, 2, 105.0);
    drag(&sets, 2, 106.0);
    assert_eq!(waiting(), ["2 at 104", "2 at 106"]);
    // After a failure the first one is free again, but nothing goes past it.
    desk.done(Err(Reason::Busy));
    assert_eq!(waiting(), ["2 at 104", "2 at 106"]);
    desk.hurry();
    assert!(desk.next().is_some());
    desk.done(Ok(0));
    assert_eq!(waiting(), ["2 at 106"]);
}

#[test]
fn the_next_try_comes_later_and_later_unless_somebody_asks() {
    let shelf = invented("pauses");
    let (mut sets, desk) = desk(&shelf);
    write(&mut Ledger::default(), &mut sets[1], 0, Field::Name, "x");
    let failed = |desk: &Desk| {
        assert!(desk.next().is_some());
        let now = Instant::now();
        desk.done(Err(Reason::Busy));
        let next = desk.lock().next_try.unwrap();
        let pause = next.saturating_duration_since(now);
        desk.lock().next_try = Some(now);
        pause
    };
    for expected in [200, 500, 1000, 2000, 5000, 5000, 5000] {
        let pause = failed(&desk);
        let expected = Duration::from_millis(expected);
        assert!(pause >= expected && pause < expected + LONG, "{pause:?}");
    }
    // While it is being tried.
    assert!(desk.next().is_some());
    desk.hurry();
    let now = Instant::now();
    desk.done(Err(Reason::Busy));
    let next = desk.lock().next_try.unwrap();
    assert!(next.saturating_duration_since(now) < Duration::from_secs(5));
    assert!(desk.next().is_some());
    desk.done(Ok(2));
    assert_eq!(desk.left_out.load(Ordering::Relaxed), 2);
    assert_eq!(sets[1].saving(), Saving::Saved);
}

#[test]
fn the_state_is_told_in_words_that_do_not_flicker() {
    let words = |saving: Saving| saving.words();
    assert_eq!(
        words(Saving::Writing(Duration::from_millis(499))),
        Some("저장됨")
    );
    assert_eq!(words(Saving::Writing(SLOW)), Some("저장하는 중"));
    assert_eq!(words(Saving::Elsewhere), None);
    let folder = folder("reasons");
    let of = |e: &Error| Reason::of(e, &folder);
    assert_eq!(
        of(&Error::Database("database or disk is full".into())),
        Reason::Full
    );
    assert_eq!(of(&Error::Busy), Reason::Busy);
    assert_eq!(of(&broken()), Reason::Gone);
    fs::write(folder.join("Modan3.db"), "").unwrap();
    assert_eq!(
        of(&broken()).words(),
        "자료 폴더에 쓰지 못했습니다. (disk I/O error)"
    );
    let full = std::io::Error::from(ErrorKind::StorageFull);
    assert_eq!(Reason::of_file(&full, &folder), Reason::Full);
    let gone = std::io::Error::from(ErrorKind::NotFound);
    assert_eq!(Reason::of_file(&gone, &folder.join("x")), Reason::Gone);
}

/// Nothing else tells the window that writing has begun and goes on.
#[test]
fn the_window_looks_again_when_writing_can_have_become_slow() {
    let shelf = invented("slow");
    let (sets, desk) = desk(&shelf);
    assert_eq!(desk.look_again(), None);
    let mut own = hand(&sets[1], 0);
    own.landmarks[0] = Mark::At([1.0, 2.0, 0.0]);
    keep(&sets[1], &own);
    let left = desk.look_again().unwrap();
    assert!(left > SLOW && left <= REST + SLOW, "{left:?}");
    assert!(desk.next().is_some());
    assert!(desk.look_again().unwrap() <= SLOW);
    std::thread::sleep(SLOW + Duration::from_millis(1));
    assert_eq!(sets[1].saving().words(), Some("저장하는 중"));
    assert!(desk.look_again().is_none_or(|left| left < LASTING - SLOW));
    desk.done(Ok(0));
    assert_eq!(desk.look_again(), None);
}

#[test]
fn what_waits_is_written_after_the_last_set_has_gone() {
    let shelf = invented("dropped");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    let hands = many(&mut ledger, &mut sets);
    let shown = sets.clone();
    drop(sets);
    assert!(shown[1].writable().is_ok());
    let tables: Vec<_> = shown.iter().map(table).collect();
    drop(shown);
    // Opening it again waits for that.
    let sets = opened(&shelf, None);
    assert_eq!(sets.iter().map(table).collect::<Vec<_>>(), tables);
    assert!(sets[0].writable().is_ok());
    arrived(&shelf, &sets, &hands);

    // Also what cannot be written yet, and the notice does not need the sets.
    let mut sets = sets;
    let away = shelf.folder().join("elsewhere");
    rename(&copy(&shelf), &away);
    write(&mut ledger, &mut sets[1], 5, Field::Name, "zuletzt");
    drop(sets);
    until("a notice", || shelf.trouble().is_some());
    assert!(shelf.unsaved().is_some());
    rename(&away, &copy(&shelf));
    saved(&shelf);
    assert_eq!(shelf.trouble(), None);
    until("an end", || shelf.desks().is_empty());
    assert_eq!(opened(&shelf, None)[1].entries[5].name, "zuletzt");
}

/// Nothing else keeps it from being opened, so it must not sound as if another program did.
#[test]
fn whoever_opens_a_copy_hears_why_it_cannot_be_written() {
    let shelf = invented("still failing");
    let mut sets = opened(&shelf, None);
    let error = Error::Database("database or disk is full".to_owned());
    fail(&shelf, vec![(When::Before, error); 1000]);
    write(&mut Ledger::default(), &mut sets[1], 0, Field::Name, "x");
    drop(sets);
    let failed = end(&Opening::start(shelf.clone(), None, || {}));
    let full = "디스크에 빈 자리가 없습니다.";
    assert!(matches!(failed, Outcome::Failed(why) if why == full));
    lock(&shelf.desks()[0].faults).clear();
    saved(&shelf);
    assert_eq!(opened(&shelf, None)[1].entries[0].name, "x");
}

#[test]
fn giving_up_ends_at_once() {
    let shelf = invented("given up");
    let mut sets = opened(&shelf, None);
    let mut ledger = Ledger::default();
    fail(&shelf, vec![(When::Before, broken()); 1000]);
    write(&mut ledger, &mut sets[1], 0, Field::Name, "verloren");
    assert!(shelf.wait(Duration::from_millis(50)).is_err());
    shelf.give_up();
    assert_eq!((shelf.unsaved(), shelf.trouble()), (None, None));
    until("an end", || shelf.desks().is_empty());
    // Nothing gets lost without a word afterwards.
    assert_eq!(sets[1].writable(), Err(GIVEN_UP));
    let change = Change::fill("x", &[1], &[Field::Name]);
    assert_eq!(ledger.change(&mut sets[1], change).unwrap_err(), GIVEN_UP);
    let own = hand(&sets[1], 0);
    assert!(sets[1].keep_marks(0, &own.landmarks, &own.traces).is_err());
    drop(sets);
    let sets = opened(&shelf, None);
    assert_eq!(sets[1].entries[0].name, "곡선 0");
    assert!(sets[1].writable().is_ok());
}

/// The program of the next test. It changes a name and a note together until it is killed.
#[test]
fn a_program_that_is_going_to_be_killed() {
    let Some(folder) = std::env::var_os("MODAN3_STUDY_KILLED") else {
        return;
    };
    let shelf = Shelf::at(folder.into());
    let mut sets = opened(&shelf, None);
    assert!(sets[1].writable().is_ok());
    let mut ledger = Ledger::default();
    for i in 0..1_000_000 {
        let change = Change::fill(&format!("k{i}"), &[0, 1, 2], &[Field::Name, Field::Note]);
        ledger.change(&mut sets[1], change).unwrap();
        if i % 3 == 0 {
            ledger.change(&mut sets[1], Change::Remove(0)).unwrap();
            ledger.back(&mut sets[1], false).unwrap();
        }
        if i % 10 == 0 {
            saved(&shelf);
            println!("saved {i}");
        }
    }
}

#[test]
fn a_program_that_is_killed_loses_only_what_was_not_written() {
    let shelf = invented("killed");
    let places = |sets: &[Set]| {
        (0..6)
            .map(|e| sets[1].text(e, Field::Value(0)).to_owned())
            .collect()
    };
    let before: Vec<String> = places(&read::copy(&copy(&shelf)).unwrap().0);
    for lines in [1, 2, 7] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("keeper::tests::a_program_that_is_going_to_be_killed")
            .env("MODAN3_STUDY_KILLED", shelf.folder())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let saved = out.lines().map_while(Result::ok).filter_map(|line| {
            let (_, number) = line.split_once("saved ")?;
            number.trim().parse::<usize>().ok()
        });
        let last = saved.take(lines).last().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        // The locks went with it, though Windows does not promise when.
        let mut sets = Vec::new();
        until("a free copy", || {
            sets = opened(&shelf, None);
            sets[1].writable().is_ok()
        });
        let name = &sets[1].entries[0].name;
        assert!(
            name[1..].parse::<usize>().unwrap() >= last,
            "{name} after {last}"
        );
        for entry in &sets[1].entries[..3] {
            assert!(entry.name == *name && entry.note == *name);
        }
        // It may have been killed while the variable was away.
        if sets[1].variables.len() == 3 {
            assert_eq!(places(&sets), before);
        }
    }
}

/// What the windows do at the end of an import, and what is written meanwhile.
#[test]
fn a_change_during_an_import_goes_into_the_old_copy() {
    let shelf = invented("meanwhile");
    let mut sets = opened(&shelf, None);
    let opening = Opening::start(shelf.clone(), Some(library()), || {});
    write(
        &mut Ledger::default(),
        &mut sets[1],
        0,
        Field::Name,
        "währenddessen",
    );
    let Outcome::Opened(new, Some(_)) = end(&opening) else {
        panic!("not imported");
    };
    drop(sets);
    until("a kept copy", || shelf.kept().len() == 1);
    assert_eq!(shelf.kept()[0].title(), "자유");
    assert_eq!(shelf.kept()[0].size(), "등 자료 4개, 표본 14개");
    let again = end(&Opening::again(shelf.clone(), 1, || {}));
    let Outcome::Opened(sets, None) = again else {
        panic!("not opened again");
    };
    assert_eq!(sets[1].entries[0].name, "währenddessen");
    assert_eq!(new[0].saving(), Saving::Untouched);
}

/// The mark is written before the first definition, so whoever sees that has to see the mark.
#[test]
fn a_window_that_is_just_opening_takes_placed_landmarks_for_no_list() {
    let shelf = invented("just opening");
    let folder = copy(&shelf);
    let mut other = Library::open(&folder).unwrap();
    let there = std::thread::scope(|scope| {
        let mut opening = None;
        let placed = other.change(|l| {
            opening = Some(scope.spawn(|| read::copy(&folder).unwrap().0));
            // By now it waits until this is done.
            std::thread::sleep(Duration::from_millis(300));
            let set = l.datasets()?.remove(0);
            changed::mark(&folder, [&*set.uuid].into_iter()).unwrap();
            l.add_landmark_def(set.id, "", "").map(|_| set.name)
        });
        assert_eq!(placed.unwrap(), "자유");
        opening.unwrap().join().unwrap()
    });
    assert_eq!((&*there[0].name, there[0].landmarks.len()), ("자유", 0));
    assert_eq!(there[0].study.as_ref().unwrap().analysed.len(), 5);
}

#[cfg(unix)]
#[test]
fn a_folder_without_rights_is_not_called_missing() {
    use std::os::unix::fs::PermissionsExt;

    let shelf = invented("no rights");
    let mut sets = opened(&shelf, None);
    let rights = |mode| {
        fs::set_permissions(copy(&shelf), fs::Permissions::from_mode(mode)).unwrap();
    };
    let mut ledger = Ledger::default();
    // Without and with an open connection.
    for name in ["a", "b"] {
        rights(0);
        if fs::read_dir(copy(&shelf)).is_ok() {
            // Nothing keeps an administrator from reading.
            rights(0o755);
            return;
        }
        write(&mut ledger, &mut sets[1], 0, Field::Name, name);
        until("a notice", || shelf.trouble().is_some());
        let why = shelf.trouble().unwrap();
        rights(0o755);
        assert!(why.contains("자료 폴더에 쓰지 못했습니다. ("), "{why}");
        saved(&shelf);
        same(&shelf, &sets);
    }
}
