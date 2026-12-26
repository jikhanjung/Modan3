//! What the page gives is saved, and it gets it back.

use modan3_study::{ELSEWHERE, ELSEWHERE_SHORT, UNSAVED};

use super::*;

/// Removes the folder of a window that is not needed any more. What it still has to do there may
/// take a moment.
fn clear(api: Api, folder: &Path) {
    drop(api);
    until("an empty folder", || {
        let _ = std::fs::remove_dir_all(folder);
        !folder.exists()
    });
}

fn first(api: &Api) -> Arc<Set> {
    api.state().imported[0].clone()
}

/// A specimen as the page sends it.
fn sent(set: &Set, specimen: usize, entry: &Entry) -> Vec<u8> {
    let mut all = vec![set.id as f64, specimen as f64];
    all.extend([entry.landmarks.len(), entry.traces.len()].map(|n| n as f64));
    all.extend(entry.traces.iter().map(|t| t.len() as f64));
    for mark in &entry.landmarks {
        let at = match mark {
            Mark::At(at) => *at,
            Mark::Open => [f64::NAN; 3],
            Mark::Absent => [f64::INFINITY; 3],
        };
        all.extend(&at[..set.dimension]);
    }
    all.extend(entry.traces.iter().flatten().flatten());
    all.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// All that the page is told of the landmarks and curves: for each specimen as it is now, and as
/// it was analysed if that differs.
fn told(api: &Api, id: u64) -> Vec<(Entry, Option<Entry>)> {
    let set = api.set(id).unwrap();
    let details = json!(api.details(id).unwrap());
    let all = numbers(&api.coordinates(id).unwrap());
    let mut all = all.into_iter();
    let count = |v: &serde_json::Value| v.as_u64().unwrap() as usize;
    let specimens = details["specimens"].as_array().unwrap();
    let mut read = |which: Vec<usize>, landmarks: &str| {
        let mut entries: Vec<Entry> = which.iter().map(|i| set.entries[*i].clone()).collect();
        for (i, entry) in which.iter().zip(&mut entries) {
            entry.landmarks = (0..count(&specimens[*i][landmarks]))
                .map(|_| {
                    let mut at = [0.0; 3];
                    for v in &mut at[..set.dimension] {
                        *v = all.next().unwrap();
                    }
                    match at[0] {
                        x if x.is_nan() => Mark::Open,
                        x if x.is_infinite() => Mark::Absent,
                        _ => Mark::At(at),
                    }
                })
                .collect();
        }
        for (i, entry) in which.iter().zip(&mut entries) {
            for (c, trace) in entry.traces.iter_mut().enumerate() {
                *trace = (0..count(&specimens[*i]["traces"][c]))
                    .map(|_| [all.next().unwrap(), all.next().unwrap()])
                    .collect();
            }
        }
        entries
    };
    let now = read((0..specimens.len()).collect(), "landmarks");
    let changed = |i: &usize| !specimens[*i]["before"].is_null();
    let changed: Vec<usize> = (0..specimens.len()).filter(changed).collect();
    let mut before = read(changed.clone(), "before").into_iter();
    assert!(all.next().is_none(), "there is more than was told");
    now.into_iter()
        .enumerate()
        .map(|(i, now)| (now, changed.contains(&i).then(|| before.next().unwrap())))
        .collect()
}

/// A new page, or the same library at the next start.
#[test]
fn landmarks_and_curves_come_back_as_they_were_given() {
    let (api, folder) = with_library("marks");
    let set = first(&api);
    let same = |a: &Entry, b: &Entry| (&a.landmarks, &a.traces) == (&b.landmarks, &b.traces);
    assert!(
        told(&api, set.id)
            .iter()
            .all(|(_, before)| before.is_none())
    );
    let i = set
        .entries
        .iter()
        .position(|e| e.traces.iter().all(|t| t.len() > 1));
    let i = i.unwrap();
    let mut entry = set.entries[i].clone();
    // JSON would change the last digit of some.
    entry.landmarks[0] = Mark::At([0.1 + 0.2, -1.0 / 3.0, 0.0]);
    entry.landmarks[1] = Mark::Absent;
    entry.landmarks[2] = Mark::Open;
    entry.traces[0][1] = [f64::MIN_POSITIVE, 1e300];
    api.keep_marks(&sent(&set, i, &entry)).unwrap();
    api.keep_counts(set.id, vec![9, 4]).unwrap();

    let all = told(&api, set.id);
    assert!(same(&all[i].0, &entry) && same(all[i].1.as_ref().unwrap(), &set.entries[i]));
    assert_eq!(all.iter().filter(|(_, before)| before.is_some()).count(), 1);
    let details = json!(api.details(set.id).unwrap());
    assert_eq!(details["counts"], json!([9, 4]));
    assert_eq!(details["curves"][0]["count"], 5);
    // Without all landmarks there is no size.
    assert_eq!(details["specimens"][i]["size"], json!(null));
    // What was analysed stays.
    assert!(same(&first(&api).entries[i], &set.entries[i]));

    // Whoever has a set still shows its copy.
    drop(set);
    api.reopen().unwrap();
    wait(&api);
    let set = first(&api);
    assert!(same(&set.entries[i], &entry));
    assert_eq!(
        set.curves.iter().map(|c| c.count).collect::<Vec<_>>(),
        [9, 4]
    );
    assert!(
        told(&api, set.id)
            .iter()
            .all(|(_, before)| before.is_none())
    );

    // Whatever is as it was analysed again is not remembered.
    let mut other = entry.clone();
    other.landmarks[2] = Mark::At([1.0, 2.0, 0.0]);
    api.keep_marks(&sent(&set, i, &other)).unwrap();
    assert!(told(&api, set.id)[i].1.is_some());
    api.keep_marks(&sent(&set, i, &entry)).unwrap();
    assert!(told(&api, set.id)[i].1.is_none());
    clear(api, &folder);
}

/// Then each specimen has as many as were placed.
#[test]
fn specimens_have_their_own_landmarks_if_the_set_has_no_list() {
    let api = Api::open(None, None);
    let mut set = photos(&api).as_ref().clone();
    set.id = u64::from(u32::MAX);
    set.landmarks.clear();
    for (i, entry) in set.entries.iter_mut().enumerate() {
        entry.landmarks.truncate(i % 4);
    }
    api.state().own.push(Arc::new(set.clone()));
    let mut entry = set.entries[2].clone();
    entry.landmarks.push(Mark::At([5.0, 6.0, 0.0]));
    api.keep_marks(&sent(&set, 2, &entry)).unwrap();
    let all = told(&api, set.id);
    for (i, (now, before)) in all.iter().enumerate() {
        let should = if i == 2 { &entry } else { &set.entries[i] };
        assert!(now.landmarks == should.landmarks && now.traces == should.traces);
        assert_eq!(before.is_some(), i == 2);
    }
    assert_eq!(
        all[2].1.as_ref().unwrap().landmarks,
        set.entries[2].landmarks
    );
}

#[test]
fn what_does_not_fit_is_no_specimen() {
    let api = Api::open(None, None);
    let set = photos(&api);
    let good = sent(&set, 3, &set.entries[3]);
    api.keep_marks(&good).unwrap();
    for bad in [
        &good[..good.len() - 8],
        &good[..good.len() - 1],
        &good[..24],
        &[],
    ] {
        assert!(api.keep_marks(bad).is_err());
    }
    let with = |place: usize, number: f64| {
        let mut bytes = good.clone();
        bytes[8 * place..8 * (place + 1)].copy_from_slice(&number.to_le_bytes());
        api.keep_marks(&bytes)
    };
    assert!(with(2, 18.0).is_ok());
    // The numbers of the set, the specimen, its landmarks and curves, and of the points of one.
    let first = 4 + set.curves.len();
    for (place, number) in [
        (0, 0.5),
        (0, 1e9),
        (1, 60.0),
        (1, -1.0),
        (2, 17.0),
        (2, 1e18),
    ] {
        assert!(with(place, number).is_err(), "{number} at {place}");
    }
    for (place, number) in [(3, 4e9), (3, f64::NAN), (4, 3.0), (first + 1, f64::NAN)] {
        assert!(with(place, number).is_err(), "{number} at {place}");
    }
    let end = good.len() / 8 - 1;
    assert!(with(end, f64::INFINITY).is_err());
    assert!(api.keep_counts(set.id, vec![5]).is_err());
}

#[test]
fn a_second_window_only_shows_what_the_first_one_changes() {
    let (api, folder) = with_library("second");
    let other = Api::open(Some(Shelf::at(folder.clone())), None);
    wait(&other);
    let [set, there] = [first(&api), first(&other)];
    let mine = json!(api.details(set.id).unwrap());
    assert_eq!(mine["refused"], json!(null));
    assert_eq!(
        mine["sayings"],
        json!(["저장됨", "저장하는 중", "저장하지 못함"])
    );
    let details = json!(other.details(there.id).unwrap());
    assert_eq!(details["refused"], json!([ELSEWHERE, ELSEWHERE_SHORT]));
    assert_eq!(details["sayings"], json!([]));
    let status = other.status(there.id);
    assert_eq!(status.refused, Some([ELSEWHERE, ELSEWHERE_SHORT]));
    assert_eq!(status.words, None);
    assert_ne!(api.overview().explanation, other.overview().explanation);

    let fill = || edit(json!({ "fill": { "text": "x", "entries": [0], "fields": ["name"] } }));
    let mut moved = there.entries[0].clone();
    moved.landmarks[0] = Mark::At([1.0, 1.0, 0.0]);
    let marks = sent(&there, 0, &moved);
    assert_eq!(
        other.change(there.id, fill(), &[]).err().unwrap(),
        ELSEWHERE
    );
    assert_eq!(other.keep_marks(&marks).unwrap_err(), ELSEWHERE);
    assert_eq!(
        other.keep_counts(there.id, vec![9, 9]).unwrap_err(),
        ELSEWHERE
    );
    assert!(
        told(&other, there.id)
            .iter()
            .all(|(_, before)| before.is_none())
    );

    // The example is its own.
    let example = photos(&other);
    let details = json!(other.details(example.id).unwrap());
    assert_eq!(details["sayings"], json!(["저장하지 않는 자료"]));
    other.change(example.id, fill(), &[]).unwrap();
    other
        .keep_marks(&sent(&example, 0, &example.entries[1]))
        .unwrap();
    assert!(other.leave().is_none());
    clear(api, &folder);
}

#[test]
fn the_window_closes_when_all_is_saved_and_asks_otherwise() {
    let (api, folder) = with_library("leaving");
    let set = first(&api);
    let write = |text: &str| {
        let fill = json!({ "fill": { "text": text, "entries": [0], "fields": ["note"] } });
        api.change(set.id, edit(fill), &[]).unwrap();
    };
    write("eins");
    let begun = Instant::now();
    assert!(api.leave().is_none());
    // Not after the whole time that it may take.
    assert!(begun.elapsed() < Duration::from_millis(900));
    assert_eq!(api.status(set.id).words, Some("저장됨"));

    // The disk is away.
    let [copy, away] = ["copy-1", "away"].map(|name| folder.join(name));
    std::fs::rename(&copy, &away).unwrap();
    write("zwei");
    let question = api.leave().unwrap();
    assert_eq!(question.what, UNSAVED);
    assert_eq!(question.why, "자료가 있는 폴더를 찾을 수 없습니다.");
    let status = api.status(set.id);
    assert_eq!(
        (status.words, status.unsaved),
        (Some("저장하지 못함"), Some(question.why))
    );
    assert!(status.trouble.is_some() && status.again.is_some());
    // The user stays, and with him an import.
    api.import(fixture());
    assert!(api.leave().is_some());
    wait(&api);
    assert_eq!(api.overview().report.unwrap().sentences.len(), 3);

    std::fs::rename(&away, &copy).unwrap();
    api.retry();
    until("the last change", || api.status(set.id).unsaved.is_none());
    assert!(api.leave().is_none());
    drop(set);
    until("the list", || api.status(0).aside.copies.len() == 1);
    clear(api, &folder);
}

#[test]
fn nothing_is_awaited_after_the_user_has_given_up() {
    let (api, folder) = with_library("giving up");
    let set = first(&api);
    std::fs::rename(folder.join("copy-1"), folder.join("away")).unwrap();
    api.keep_counts(set.id, vec![11, 12]).unwrap();
    assert!(api.leave().is_some());
    api.give_up();
    assert!(api.leave().is_none());
    assert!(api.keep_counts(set.id, vec![5, 3]).is_err());
    clear(api, &folder);
}

/// The page asks as long as something can change by itself.
#[test]
fn nobody_asks_while_nothing_happens() {
    let (api, folder) = with_library("quiet");
    let set = first(&api);
    until("the end of all news", || api.status(set.id).again.is_none());
    assert_eq!(api.status(set.id).words, None);
    api.keep_counts(set.id, vec![11, 12]).unwrap();
    assert!(api.status(set.id).again.is_some());
    until("the end of all news", || api.status(set.id).again.is_none());
    assert_eq!(api.status(set.id).words, Some("저장됨"));
    clear(api, &folder);
    // Without a shelf there is nothing to ask for.
    let api = Api::open(None, None);
    let status = api.status(photos(&api).id);
    assert_eq!(
        (status.words, status.again),
        (Some("저장하지 않는 자료"), None)
    );
}

/// What is being written has to go in first.
#[test]
fn sets_are_not_replaced_before_the_page_wants_it() {
    let (api, folder) = with_library("taking over");
    let old = first(&api);
    let fill = json!({ "fill": { "text": "zuletzt", "entries": [0], "fields": ["note"] } });
    let ends = |database, brings: bool| {
        api.import(database);
        until("the end", || json!(api.overview().opening)["ended"] == true);
        assert_eq!(json!(api.overview().opening)["brings"], brings);
        assert_eq!(first(&api).id, old.id);
    };
    // Then they stay, and whoever writes in one can go on.
    ends(folder.join("missing.db"), false);
    api.take_over();
    assert!(api.overview().failure.is_some() && first(&api).id == old.id);
    ends(fixture(), true);
    api.change(old.id, edit(fill), &[]).unwrap();
    api.keep_counts(old.id, vec![7, 7]).unwrap();
    api.take_over();
    let overview = api.overview();
    assert!(overview.opening.is_none() && overview.asked);
    assert_ne!(first(&api).id, old.id);
    let report = overview.report.unwrap();
    assert_eq!(
        report.sentences[2],
        "고친 것이 있는 지난 자료는 따로 두었습니다."
    );
    assert!(api.state().now.is_empty());
    drop(old);

    // It takes its place again, without a word.
    let set = first(&api).id;
    until("the list", || !api.status(set).aside.copies.is_empty());
    let aside = api.status(set).aside;
    assert_eq!(aside.copies[0].title, "삼엽충");
    let number = aside.copies[0].number;
    api.again(number);
    // Only one at a time.
    api.again(number);
    wait(&api);
    let overview = api.overview();
    assert!(overview.report.is_none() && overview.failure.is_none() && overview.asked);
    let set = first(&api);
    assert_eq!((&*set.entries[0].note, set.curves[1].count), ("zuletzt", 7));
    until("the list", || api.status(set.id).aside.copies.is_empty());
    clear(api, &folder);
}

/// Nobody but the shelf hears of that, and the page asks once more when its window is in front.
#[test]
fn a_copy_is_in_the_list_when_the_other_window_has_closed() {
    let (api, folder) = with_library("other window");
    api.keep_counts(first(&api).id, vec![7, 7]).unwrap();
    let other = Api::open(Some(Shelf::at(folder.clone())), None);
    wait(&other);
    other.import(fixture());
    wait(&other);
    assert_eq!(other.overview().report.unwrap().sentences.len(), 3);
    assert!(other.status(0).aside.copies.is_empty());
    assert!(api.leave().is_none());
    drop(api);
    until("the list", || other.status(0).aside.copies.len() == 1);
    until("the news", || other.status(0).again.is_some());
    clear(other, &folder);
}

/// The window has to close even if the page does not answer.
#[test]
fn a_silent_page_does_not_keep_the_window() {
    let closing = Closing::default();
    let short = Duration::from_millis(60);
    let long = Duration::from_secs(60);
    // Nothing is heard.
    assert!(closing.silent(closing.begin(), [short, long]));
    // It was heard, but there is no answer.
    let times = closing.begin();
    closing.heard(false);
    assert!(closing.silent(times, [long, short]));
    // The user is being asked, now or already.
    let times = closing.begin();
    closing.heard(true);
    assert!(!closing.silent(times, [short, short]));
    let times = closing.begin();
    closing.heard(false);
    closing.answered();
    assert!(!closing.silent(times, [short, short]));
    // The next try has its own time.
    let times = closing.begin();
    std::thread::scope(|scope| {
        let first = scope.spawn(|| closing.silent(times, [long, long]));
        std::thread::sleep(short);
        let next = closing.begin();
        assert!(!first.join().unwrap());
        assert!(closing.silent(next, [short, long]));
    });
}
