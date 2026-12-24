//! The copy of a Modan2 library that the prototypes keep, shared by both.

use std::collections::HashMap;
use std::fs::{self, File, TryLockError};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use modan3_core::Error;
use modan3_core::identity::{APP_NAME, VENDOR};
use modan3_core::library::{
    AttachmentKind, Dangling, Dataset, DatasetId, ImportProblem, ImportReport, ImportWarning,
    LandmarkValue, Library, SpecimenId,
};

use crate::set::variable;
use crate::{Curve, Entry, Landmark, Mark, Model, Picture, Set};

/// A folder with `library-1`, `library-2` and so on. The last one counts. An import makes
/// the next one, and an older one stays as long as a program shows it: its pictures are read
/// when they are needed. `library-1.lock` is locked for so long, and also while an import fills
/// `library-1.part`.
#[derive(Debug, Clone)]
pub struct Shelf {
    folder: PathBuf,
}

/// How far an import is: files copied of all files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Progress {
    /// Also while nothing can be counted yet.
    #[default]
    Reading,
    Copying(usize, usize),
}

/// What an import brought.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub sets: usize,
    pub specimens: usize,
    /// Pictures and models.
    pub files: usize,
    /// Pictures and models that are not where Modan2 keeps them, next to its database.
    pub lost: usize,
    /// Whether there is a folder for them at all.
    pub folder: bool,
    /// What else could not be taken over as it was, for the user.
    pub warnings: Vec<String>,
}

impl Report {
    fn new(r: ImportReport, folder: bool) -> Self {
        // One line for each of hundreds of files would hide the rest.
        let missing = |w: &ImportWarning| matches!(w.problem, ImportProblem::FileMissing { .. });
        let (lost, warnings): (Vec<_>, Vec<_>) = r.warnings.into_iter().partition(missing);
        Self {
            sets: r.datasets,
            specimens: r.specimens,
            files: r.attachments,
            lost: lost.len(),
            folder,
            warnings: warnings.iter().map(told).collect(),
        }
    }

    /// What has come, and what has not, as sentences.
    pub fn sentences(&self) -> Vec<String> {
        let [sets, specimens, lost] = [self.sets, self.specimens, self.lost].map(thousands);
        let mut out = vec![format!("자료 {sets}개, 표본 {specimens}개를 가져왔습니다.")];
        if self.lost > 0 {
            let lost = format!("사진과 모델 파일 {lost}개가");
            out.push(if self.folder {
                format!("{lost} data 폴더에 없습니다.")
            } else {
                format!("{lost} 없습니다. Modan2.db 옆에 data 폴더가 있어야 합니다.")
            });
        }
        out
    }
}

/// With a comma after every three digits from the right.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let first = digits.len() % 3;
    let mut out = digits[..first].to_owned();
    for three in digits.as_bytes()[first..].chunks(3) {
        if !out.is_empty() {
            out.push(',');
        }
        out.extend(three.iter().map(|d| char::from(*d)));
    }
    out
}

/// A warning of the core library in the words of the program.
fn told(warning: &ImportWarning) -> String {
    let what = match &warning.problem {
        ImportProblem::NewerModan2 => {
            "더 새로운 Modan2로 만든 자료입니다. 새로 생긴 항목은 옮기지 않았습니다.".to_owned()
        }
        ImportProblem::SeveralFiles => {
            "파일이 여러 개입니다. Modan2에서 보이던 첫 번째 파일만 옮겼습니다.".to_owned()
        }
        ImportProblem::NoExtension { file } => {
            format!("{file}: 확장자가 없어 옮기지 못했습니다.")
        }
        ImportProblem::FileMissing { file, folder } => {
            format!("{file}: {}에 파일이 없습니다.", folder.display())
        }
        ImportProblem::OriginalMissing { file } => {
            format!("{file}: 원본 크기의 사진이 없어 줄인 사진만 옮겼습니다.")
        }
        ImportProblem::FileUnreadable {
            file,
            original,
            message,
            ..
        } => {
            let what = if *original {
                "원본 크기의 사진을"
            } else {
                "파일을"
            };
            format!("{file}: {what} 읽지 못해 옮기지 않았습니다. ({message})")
        }
        ImportProblem::ParentMissing => {
            "이 자료가 들어 있던 상위 자료가 없어 맨 위로 옮겼습니다.".to_owned()
        }
        ImportProblem::LandmarkNamesUnreadable => "랜드마크 이름을 읽지 못했습니다.".to_owned(),
        ImportProblem::LandmarksUnused { named, used } => format!(
            "이름이 있는 랜드마크는 {named}개인데, 찍은 랜드마크는 표본마다 많아야 {used}개입니다."
        ),
        ImportProblem::Dangling(items) => {
            let items: Vec<String> = (items.iter())
                .map(|item| match item {
                    Dangling::Edge(text) => format!("선 {text}"),
                    Dangling::Polygon(text) => format!("면 {text}"),
                    Dangling::Baseline(text) => format!("기준선 {text}"),
                })
                .collect();
            let items = items.join(", ");
            format!("없는 랜드마크를 잇고 있어 옮기지 않았습니다: {items}")
        }
        ImportProblem::CurvesUnreadable => "곡선 설정을 읽지 못했습니다.".to_owned(),
        ImportProblem::SemiLandmarks { curve, before, now } => {
            format!("곡선 {curve}의 세미랜드마크 수를 {before}개에서 {now}개로 바꿨습니다.")
        }
        ImportProblem::ValuesMerged { variable, values } => {
            let values = values.join(", ");
            format!("변수 {variable}: 앞뒤 빈칸만 다르던 값을 하나로 합쳤습니다: {values}")
        }
        ImportProblem::TooManyCoordinates { dimension } => {
            format!("좌표가 {dimension}개보다 많은 랜드마크가 있어 나머지 좌표는 뺐습니다.")
        }
        ImportProblem::TracesUnreadable => "찍은 곡선을 읽지 못했습니다.".to_owned(),
        ImportProblem::AnchorsUnreadable => "곡선을 그릴 때 누른 점을 읽지 못했습니다.".to_owned(),
        ImportProblem::TraceUnusable { curve } => {
            format!("곡선 {curve}: 쓸 수 없는 모양이라 옮기지 않았습니다.")
        }
        other => other.to_string(),
    };
    match (&warning.dataset, &warning.specimen) {
        (Some(set), Some(specimen)) => format!("{set}, {specimen}: {what}"),
        (Some(set), None) => format!("{set}: {what}"),
        _ => what,
    }
}

/// How [`Opening`] ended.
#[derive(Debug)]
pub enum Outcome {
    /// The report is there after an import.
    Opened(Vec<Set>, Option<Report>),
    /// Nothing has been imported so far.
    Empty,
    Stopped,
    /// Why, for the user.
    Failed(String),
}

/// Imports or opens a library beside the window's own thread.
pub struct Opening {
    progress: Arc<Mutex<Progress>>,
    stop: Arc<AtomicBool>,
    outcome: Mutex<Receiver<Outcome>>,
}

#[derive(Debug)]
enum Problem {
    Stopped,
    Other(String),
}

impl From<Error> for Problem {
    fn from(e: Error) -> Self {
        Self::Other(match e {
            Error::Cancelled => return Self::Stopped,
            Error::Busy => {
                "다른 프로그램이 이 자료를 쓰고 있습니다. 잠시 뒤에 다시 여세요.".to_owned()
            }
            Error::Io { path, message } => {
                format!(
                    "{} 파일을 읽거나 쓰지 못했습니다. ({message})",
                    path.display()
                )
            }
            Error::Invalid(why) if why.contains("is not a Modan2 database") => {
                "Modan2 자료가 아닙니다.".to_owned()
            }
            Error::Invalid(why) if why.contains("there is no file") => {
                "파일이 없습니다.".to_owned()
            }
            Error::Database(why) if why.contains("not a database") => {
                "Modan2 자료가 아닙니다.".to_owned()
            }
            Error::Database(why) if why.contains("malformed") => {
                "파일이 손상되어 읽을 수 없습니다.".to_owned()
            }
            Error::Database(why) if why.contains("disk is full") => {
                "디스크에 빈 자리가 없습니다.".to_owned()
            }
            e => format!("자료를 열지 못했습니다. ({e})"),
        })
    }
}

impl Shelf {
    /// In the user's data folder, or in `MODAN3_PROTOTYPE_DATA` if that is set. Not where
    /// Modan3 itself will keep its library.
    pub fn usual() -> Option<Self> {
        if let Some(folder) = std::env::var_os("MODAN3_PROTOTYPE_DATA") {
            return Some(Self::at(PathBuf::from(folder)));
        }
        let data = directories::BaseDirs::new()?.data_local_dir().to_path_buf();
        Some(Self::at(
            data.join(VENDOR).join(format!("{APP_NAME} prototype")),
        ))
    }

    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The numbers of the finished copies, the last one first.
    fn numbers(&self) -> Vec<u32> {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        let number = |e: fs::DirEntry| {
            e.file_name()
                .to_str()?
                .strip_prefix("library-")?
                .parse()
                .ok()
        };
        let mut all: Vec<u32> = entries.filter_map(number).collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        all
    }

    fn path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("library-{number}"))
    }

    /// What it is called until it is finished.
    fn part_path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("library-{number}.part"))
    }

    fn lock_path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("library-{number}.lock"))
    }

    fn lock_file(&self, number: u32) -> std::io::Result<File> {
        let mut how = File::options();
        // On NFS only a file open for reading can be locked by several, and only one open for
        // writing by one alone.
        how.create(true).truncate(false).read(true).write(true);
        how.open(self.lock_path(number))
    }

    /// Removes the lock of a copy that is gone. A number is never used again before that.
    fn unlock(&self, number: u32) {
        if !self.path(number).exists() && !self.part_path(number).exists() {
            let _ = fs::remove_file(self.lock_path(number));
        }
    }

    /// Keeps a copy as long as the result lives. `None` while it is being removed.
    fn keep(&self, number: u32) -> Option<Arc<InUse>> {
        let lock = match self.lock_file(number) {
            Ok(file) => match file.try_lock_shared() {
                Ok(()) => Some(file),
                Err(TryLockError::WouldBlock) => return None,
                // On a disk without locks nobody can remove anything.
                Err(TryLockError::Error(_)) => None,
            },
            Err(_) => None,
        };
        Some(Arc::new(InUse {
            shelf: self.clone(),
            number,
            lock,
        }))
    }

    fn open(&self) -> Result<Option<Vec<Set>>, Problem> {
        self.tidy();
        for _ in 0..50 {
            let Some(number) = self.numbers().first().copied() else {
                return Ok(None);
            };
            let kept = self.keep(number);
            // Another program may just have replaced and removed it.
            if let Some(kept) = kept.filter(|_| self.path(number).is_dir()) {
                return Ok(Some(sets(&Library::open(&self.path(number))?, &kept)?));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(Error::Busy.into())
    }

    /// Copies a Modan2 library, which is only read, in place of an earlier copy.
    fn import(
        &self,
        database: &Path,
        mut progress: impl FnMut(usize, usize) -> ControlFlow<()>,
    ) -> Result<(Vec<Set>, ImportReport), Problem> {
        if database.is_dir() {
            let why = "폴더입니다. 그 안에 있는 Modan2.db 파일을 고르세요.";
            return Err(Problem::Other(why.to_owned()));
        }
        let failed = |e: std::io::Error| {
            let folder = self.folder.display();
            Problem::Other(format!("{folder}에 쓸 수 없습니다. ({e})"))
        };
        fs::create_dir_all(&self.folder).map_err(failed)?;
        let mut number = self.numbers().first().map_or(1, |n| n + 1);
        // Unfinished until it has its name: the program may be stopped while it copies. The folder
        // is dropped before its lock.
        let (kept, part) = loop {
            let part = self.part_path(number);
            match fs::create_dir(&part) {
                Ok(()) => {
                    let part = Unfinished(part);
                    // Another program may have finished this one since the numbers were read.
                    let kept = self.keep(number).filter(|_| !self.path(number).exists());
                    if let Some(kept) = kept {
                        break (kept, part);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(failed(e)),
            }
            number += 1;
        };
        let mut library = Library::create(&part.0)?;
        let report = library.import_modan2(database, None, &mut progress)?;
        drop(library);
        let mut sets = sets(&Library::open(&part.0)?, &kept)?;
        // Once it has its name, other programs show it and remove the one before: it is too late
        // to stop, and nothing may fail any more.
        if progress(0, 0).is_break() {
            return Err(Problem::Stopped);
        }
        let done = self.path(number);
        let mut tries = 0;
        // On Windows a virus scanner may still be looking at the new files.
        while let Err(e) = fs::rename(&part.0, &done) {
            tries += 1;
            if tries > 20 {
                return Err(failed(e));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        for entry in sets.iter_mut().flat_map(|s| &mut s.entries) {
            if let Some(picture) = &mut entry.picture {
                picture.follow(&part.0, &done);
            }
            if let Some(model) = &mut entry.model {
                model.follow(&part.0, &done);
            }
        }
        self.tidy();
        Ok((sets, report))
    }

    /// Removes earlier copies, unless a program still shows them, and what an import left that
    /// was stopped from outside.
    fn tidy(&self) {
        for number in self.numbers().into_iter().skip(1) {
            self.remove(number, &self.path(number));
        }
        let number = |name: &str| {
            let (number, _) = name.strip_prefix("library-")?.split_once('.')?;
            number.parse::<u32>().ok()
        };
        for entry in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            // The user may have chosen the folder, with other things in it.
            let Some(number) = entry.file_name().to_str().and_then(number) else {
                continue;
            };
            let old = |time: SystemTime| {
                let age = time.elapsed().unwrap_or_default();
                age > Duration::from_secs(24 * 60 * 60)
            };
            let old = || entry.metadata().and_then(|m| m.modified()).is_ok_and(old);
            // An import makes the folder a moment before it locks it.
            if entry.path() == self.part_path(number) && old() {
                self.remove(number, &entry.path());
            }
            if entry.path() == self.lock_path(number) && old() {
                self.unlock(number);
            }
        }
    }

    /// Removes a folder with its lock, unless a program uses it.
    fn remove(&self, number: u32, folder: &Path) {
        let Ok(lock) = self.lock_file(number) else {
            return;
        };
        if lock.try_lock().is_ok() {
            let _ = fs::remove_dir_all(folder);
            drop(lock);
            self.unlock(number);
        }
    }
}

/// A copy that some program shows, from the first set of it to the last.
#[derive(Debug)]
pub(crate) struct InUse {
    shelf: Shelf,
    number: u32,
    lock: Option<File>,
}

impl Drop for InUse {
    fn drop(&mut self) {
        drop(self.lock.take());
        self.shelf.unlock(self.number);
        // Whoever replaced it had to leave it.
        if self
            .shelf
            .numbers()
            .first()
            .is_some_and(|n| *n > self.number)
        {
            let shelf = self.shelf.clone();
            // It may have thousands of files, and this may be the thread of the window.
            let _ = std::thread::Builder::new().spawn(move || shelf.tidy());
        }
    }
}

/// A folder that is deleted unless it has been renamed.
struct Unfinished(PathBuf);

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Opening {
    /// Imports `database`, or opens what was imported last if there is none. `wake` is called
    /// whenever there is something new to show.
    pub fn start(
        shelf: Shelf,
        database: Option<PathBuf>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let progress = Arc::new(Mutex::new(Progress::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (sender, outcome) = channel();
        let (shown, stopped) = (progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let result = match database {
                Some(database) => {
                    let folder = database.with_file_name("data").is_dir();
                    let result = shelf.import(&database, |done, all| {
                        let mut shown = shown.lock().unwrap_or_else(PoisonError::into_inner);
                        *shown = if done < all {
                            Progress::Copying(done, all)
                        } else {
                            Progress::Reading
                        };
                        drop(shown);
                        wake();
                        if stopped.load(Ordering::Relaxed) {
                            ControlFlow::Break(())
                        } else {
                            ControlFlow::Continue(())
                        }
                    });
                    result.map(|(sets, report)| {
                        Outcome::Opened(sets, Some(Report::new(report, folder)))
                    })
                }
                None => (shelf.open())
                    .map(|sets| sets.map_or(Outcome::Empty, |sets| Outcome::Opened(sets, None))),
            };
            let _ = sender.send(match result {
                Ok(outcome) => outcome,
                Err(Problem::Stopped) => Outcome::Stopped,
                Err(Problem::Other(why)) => Outcome::Failed(why),
            });
            wake();
        });
        Self {
            progress,
            stop,
            outcome: Mutex::new(outcome),
        }
    }

    pub fn progress(&self) -> Progress {
        *self.progress.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks an import to stop. It does so after the file it is copying, and what was there
    /// before stays. If it has just finished it counts from the next start on, but its sets do
    /// not come any more.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// The outcome, once.
    pub fn finished(&self) -> Option<Outcome> {
        let outcome = self.outcome.lock().unwrap_or_else(PoisonError::into_inner);
        match outcome.try_recv() {
            Ok(Outcome::Opened(..)) if self.stop.load(Ordering::Relaxed) => Some(Outcome::Stopped),
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            // The thread ended without a word.
            Err(TryRecvError::Disconnected) => Some(Outcome::Failed(
                "자료를 여는 중에 문제가 생겼습니다.".to_owned(),
            )),
        }
    }
}

/// Every data set of a library, those inside another one right after it.
fn sets(library: &Library, kept: &Arc<InUse>) -> Result<Vec<Set>, Error> {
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
        let mut set = set(library, d, depth)?;
        set._kept = Some(kept.clone());
        out.push(set);
        open.extend(below(Some(d.id), depth + 1));
    }
    look_at_pictures(&mut out);
    Ok(out.into_iter().map(Set::finish).collect())
}

fn set(library: &Library, dataset: &Dataset, depth: usize) -> Result<Set, Error> {
    let mut set = Set::new(dataset.name.clone(), depth, dataset.dimension);
    let defs = library.landmark_defs(dataset.id)?;
    set.landmarks = (defs.iter().enumerate())
        .map(|(i, d)| landmark(i, d.name.trim(), d.description.trim()))
        .collect();
    let place: HashMap<_, _> = defs.iter().enumerate().map(|(i, d)| (d.id, i)).collect();
    set.edges = (library.edges(dataset.id)?.into_iter())
        .filter_map(|[a, b]| Some([*place.get(&a)?, *place.get(&b)?]))
        .collect();

    let specimens = library.specimens(dataset.id)?;
    let mut values: HashMap<_, HashMap<SpecimenId, String>> = HashMap::new();
    for (specimen, variable, value) in library.values(dataset.id)? {
        values.entry(variable).or_default().insert(specimen, value);
    }
    let mut own_values = vec![Vec::new(); specimens.len()];
    for v in library.variables(dataset.id)? {
        let known = values.remove(&v.id).unwrap_or_default();
        let column: Vec<Option<&str>> = (specimens.iter())
            .map(|s| known.get(&s.id).map(|v| v.trim()).filter(|v| !v.is_empty()))
            .collect();
        let (variable, column) = variable(&v.name, &column);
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
    let mut traced = vec![false; curves.len()];
    for (s, values) in specimens.into_iter().zip(own_values) {
        let mut entry = Entry::new(s.name);
        entry.note = s.description;
        entry.values = values;
        entry.pixels_per_mm = s.pixels_per_mm;
        entry.landmarks = vec![Mark::Open; defs.len()];
        for (id, value) in library.landmarks(s.id)? {
            if let Some(i) = place.get(&id) {
                entry.landmarks[*i] = mark(&value);
            }
        }
        entry.traces = vec![Vec::new(); curves.len()];
        if !curves.is_empty() {
            for (id, trace) in library.traces(s.id)? {
                if let Some(i) = curves.iter().position(|c| c.id == id) {
                    entry.traces[i] = trace.points.iter().map(|p| [p[0], p[1]]).collect();
                    traced[i] = true;
                }
            }
        }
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
    }
    // A curve that nobody has traced would only keep every specimen out of the analysis.
    for i in (0..curves.len()).rev().filter(|i| !traced[*i]) {
        for entry in &mut set.entries {
            entry.traces.remove(i);
        }
    }
    set.curves = (curves.iter().enumerate())
        .filter(|(i, _)| traced[*i])
        .map(|(i, c)| Curve {
            name: match c.name.trim() {
                "" => format!("곡선 {}", i + 1),
                name => name.to_owned(),
            },
            closed: c.closed,
            count: if c.closed { 0 } else { c.semi_landmarks },
        })
        .collect();
    Ok(set)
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

fn mark(value: &LandmarkValue) -> Mark {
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
pub(crate) mod tests {
    use std::cell::RefCell;

    use modan3_core::library::NewImage;

    use super::*;
    use crate::Unit;

    thread_local! {
        /// Every test has a thread of its own, at the end of which its folders go.
        static FOLDERS: RefCell<Vec<Unfinished>> = const { RefCell::new(Vec::new()) };
    }

    /// A new empty folder for a test.
    pub fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("modan3-study-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        FOLDERS.with_borrow_mut(|all| all.push(Unfinished(folder.clone())));
        folder
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/modan3-core/tests/fixtures")
            .join(name)
    }

    fn run(shelf: &Shelf, database: Option<PathBuf>) -> Outcome {
        let opening = Opening::start(shelf.clone(), database, || {});
        loop {
            if let Some(outcome) = opening.finished() {
                return outcome;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_modan2_library_is_imported_once_and_opened_again() {
        let shelf = Shelf::at(folder("import").join("새 폴더"));
        assert!(matches!(run(&shelf, None), Outcome::Empty));
        let database = fixture("modan2_library/Modan2.db");
        let Outcome::Opened(sets, Some(report)) = run(&shelf, Some(database.clone())) else {
            panic!("not imported");
        };
        assert_eq!((report.sets, report.specimens, report.files), (2, 7, 3));
        assert_eq!(report.lost, 1);
        assert_eq!(
            report.sentences(),
            [
                "자료 2개, 표본 7개를 가져왔습니다.",
                "사진과 모델 파일 1개가 data 폴더에 없습니다."
            ]
        );
        let elsewhere = Report {
            specimens: 1_234_567,
            folder: false,
            ..report.clone()
        };
        let [first, second] = &elsewhere.sentences()[..] else {
            panic!("two sentences");
        };
        assert!(first.contains("표본 1,234,567개") && second.contains("Modan2.db 옆에"));
        assert_eq!(
            [0, 12, 123, 1000].map(thousands),
            ["0", "12", "123", "1,000"]
        );
        assert_eq!(
            report.warnings,
            ["삼엽충: 없는 랜드마크를 잇고 있어 옮기지 않았습니다: 선 4-9"]
        );
        let shape: Vec<_> = (sets.iter())
            .map(|s| (s.name.as_str(), s.depth, s.dimension, s.entries.len()))
            .collect();
        assert_eq!(shape, [("삼엽충", 0, 2, 6), ("solid", 1, 3, 1)]);

        let flat = &sets[0];
        let names: Vec<_> = flat
            .landmarks
            .iter()
            .map(|l| (&*l.code, &*l.name))
            .collect();
        assert_eq!(
            names[..3],
            [("CR1", "앞쪽 끝"), ("", "랜드마크 2"), ("L", "L")]
        );
        assert_eq!(flat.edges.len(), 3);
        let curves: Vec<_> = flat.curves.iter().map(|c| (&*c.name, c.count)).collect();
        assert_eq!(curves, [("가장자리", 5), ("곡선 2", 3)]);
        assert_eq!(flat.unit, Unit::Pixels);
        // In the order that Modan2 shows them.
        let last = flat.entries.iter().find(|e| e.name == "표본 6").unwrap();
        assert_eq!(
            last.landmarks[1..],
            [Mark::Absent, Mark::Absent, Mark::Open]
        );
        assert_eq!(last.note, "부서짐");
        let first = flat.entries.iter().find(|e| e.name == "표본 1").unwrap();
        assert_eq!(first.picture.as_ref().unwrap().size, [8, 6]);
        assert_eq!(
            first.picture.as_ref().unwrap().whole(99).unwrap().1.len(),
            4 * 48
        );
        // Five are complete; the shapes have the landmarks and both curves.
        let study = flat.study.as_ref().unwrap();
        assert_eq!((study.analysed.len(), study.mean.len()), (5, 4 + 5 + 3));
        assert!(sets[1].study.is_err());
        let model = sets[1].entries[0].model.as_ref().unwrap();
        assert_eq!(model.mesh().unwrap().triangles().len(), 4);

        // Once more: the new copy takes the place of the old one.
        assert_eq!(shelf.numbers(), [1]);
        assert!(matches!(
            run(&shelf, Some(database)),
            Outcome::Opened(_, Some(_))
        ));
        let Outcome::Opened(again, None) = run(&shelf, None) else {
            panic!("not opened");
        };
        assert_eq!(again.len(), 2);
        assert_ne!(again[0].id, sets[0].id);
    }

    /// The pictures of the old copy are still on the screen, in this program or in another.
    #[test]
    fn a_library_stays_as_long_as_it_is_shown() {
        let shelf = Shelf::at(folder("shown"));
        let database = fixture("modan2_library/Modan2.db");
        let opened = |database| match run(&shelf, database) {
            Outcome::Opened(sets, _) => sets,
            other => panic!("{other:?}"),
        };
        let picture = |sets: &[Set]| {
            let entry = sets[0].entries.iter().find(|e| e.name == "표본 1").unwrap();
            entry.picture.as_ref().unwrap().whole(99).is_ok()
        };
        let first = opened(Some(database.clone()));
        let too = opened(None);
        let second = opened(Some(database.clone()));
        let third = opened(Some(database));
        assert_eq!(shelf.numbers(), [3, 2, 1]);
        assert!(picture(&first) && picture(&second) && picture(&third));

        let until = |numbers: &[u32]| {
            for _ in 0..500 {
                if shelf.numbers() == numbers {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("{:?} instead of {numbers:?}", shelf.numbers());
        };
        drop(second);
        until(&[3, 1]);
        drop(first);
        // Any set of it is enough.
        let last: Vec<Set> = too.into_iter().take(1).collect();
        shelf.tidy();
        assert!(shelf.numbers() == [3, 1] && picture(&last));
        drop(last);
        until(&[3]);
        // A lock goes right after its copy.
        let locks = || {
            let all = fs::read_dir(shelf.folder()).unwrap().flatten();
            all.filter(|e| e.path().is_file()).count()
        };
        for _ in 0..500 {
            if locks() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(locks(), 1);
        // The one that counts stays without anyone.
        drop(third);
        shelf.tidy();
        assert_eq!(shelf.numbers(), [3]);
        assert_eq!(opened(None).len(), 2);
    }

    /// Whenever it is, and also at the last moment.
    #[test]
    fn after_a_stop_the_library_before_counts() {
        let shelf = Shelf::at(folder("stopped"));
        let first = shelf.import(
            &fixture("modan2_first.db"),
            |_, _| ControlFlow::Continue(()),
        );
        assert_eq!(first.unwrap().0.len(), 1);
        let database = fixture("modan2_library/Modan2.db");
        for calls in 0.. {
            let mut left = calls;
            let result = shelf.import(&database, |_, _| {
                if left == 0 {
                    return ControlFlow::Break(());
                }
                left -= 1;
                ControlFlow::Continue(())
            });
            if result.is_ok() {
                assert!(calls > 8, "{calls}");
                break;
            }
            assert!(matches!(result, Err(Problem::Stopped)));
            assert_eq!(shelf.numbers(), [1], "after {calls}");
            let left = fs::read_dir(shelf.folder()).unwrap().count();
            assert_eq!(left, 2, "after {calls}: the library and its lock");
            assert!(matches!(shelf.open(), Ok(Some(sets)) if sets.len() == 1));
        }
        assert_eq!(shelf.numbers(), [2]);
    }

    /// From then on another program may show it, and may have removed the one before.
    #[test]
    fn an_import_cannot_be_stopped_once_it_counts() {
        let shelf = Shelf::at(folder("counts"));
        let database = fixture("modan2_library/Modan2.db");
        for number in [1, 2] {
            let before = shelf.numbers();
            let result = shelf.import(&database, |_, _| {
                if shelf.numbers() == before {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            });
            assert_eq!(shelf.numbers(), [number]);
            let (sets, _) = result.unwrap();
            let entry = sets[0].entries.iter().find(|e| e.name == "표본 1").unwrap();
            assert!(entry.picture.as_ref().unwrap().whole(99).is_ok());
            assert!(sets[1].entries[0].model.as_ref().unwrap().mesh().is_ok());
        }
    }

    /// As if nobody had touched it for more than a day. Windows does not open folders like this.
    #[cfg(unix)]
    fn age(path: &Path) {
        let then = SystemTime::now() - Duration::from_secs(25 * 60 * 60);
        File::open(path).unwrap().set_modified(then).unwrap();
    }

    #[test]
    fn a_stop_that_comes_too_late_brings_no_sets() {
        let shelf = Shelf::at(folder("late"));
        let database = fixture("modan2_library/Modan2.db");
        let opening = Opening::start(shelf.clone(), Some(database), || {});
        while shelf.numbers().is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        opening.stop();
        let outcome = loop {
            if let Some(outcome) = opening.finished() {
                break outcome;
            }
            std::thread::sleep(Duration::from_millis(1));
        };
        assert!(matches!(outcome, Outcome::Stopped));
        assert!(matches!(run(&shelf, None), Outcome::Opened(sets, None) if sets.len() == 2));
    }

    /// A large library on a slow disk, or a computer that sleeps over the weekend.
    #[cfg(unix)]
    #[test]
    fn an_import_may_take_days() {
        let shelf = Shelf::at(folder("days"));
        let result = shelf.import(&fixture("modan2_library/Modan2.db"), |_, _| {
            age(&shelf.part_path(1));
            age(&shelf.lock_path(1));
            for _ in 0..2 {
                assert!(matches!(shelf.open(), Ok(None)));
            }
            ControlFlow::Continue(())
        });
        assert_eq!(result.unwrap().0.len(), 2);
        assert_eq!(shelf.numbers(), [1]);
    }

    #[cfg(unix)]
    #[test]
    fn only_what_an_import_left_is_cleaned_up() {
        let shelf = Shelf::at(folder("left"));
        let all = [
            "Cargo.lock",
            "library-x.lock",
            "film.part/a",
            "library-4.part/a",
            "library-4.lock",
            "library-5.lock",
            "library-6.part/a",
        ];
        for name in all {
            let path = shelf.folder().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, "").unwrap();
        }
        let left = || {
            let all = fs::read_dir(shelf.folder()).unwrap().flatten();
            let mut all: Vec<_> = all.map(|e| e.file_name().into_string().unwrap()).collect();
            all.sort();
            all
        };
        // Another program may be about to fill the last one.
        for name in left().iter().filter(|name| *name != "library-6.part") {
            age(&shelf.folder().join(name));
        }
        assert!(matches!(shelf.open(), Ok(None)));
        let others = [
            "Cargo.lock",
            "film.part",
            "library-6.part",
            "library-x.lock",
        ];
        assert_eq!(left(), others);
    }

    /// Without the first of them a copy on NFS could not be kept, and without the second it could
    /// not be removed.
    #[test]
    fn a_lock_can_be_read_and_written() {
        use std::io::{Read, Write};

        let shelf = Shelf::at(folder("lock"));
        let mut lock = shelf.lock_file(1).unwrap();
        assert!(lock.read(&mut [0]).is_ok() && lock.write(&[0]).is_ok());
    }

    #[test]
    fn a_failed_import_leaves_the_last_one_as_it_was() {
        let shelf = Shelf::at(folder("failed"));
        assert!(matches!(
            run(&shelf, Some(fixture("modan2_first.db"))),
            Outcome::Opened(..)
        ));
        let no_database = shelf.folder().join("other.db");
        fs::write(
            &no_database,
            "not a database, but long enough to be looked at",
        )
        .unwrap();
        let cut = shelf.folder().join("cut.db");
        let whole = fs::read(fixture("modan2_library/Modan2.db")).unwrap();
        fs::write(&cut, &whole[..whole.len() / 2]).unwrap();
        for (wrong, words) in [
            (no_database, "Modan2 자료가 아닙니다"),
            (cut, "손상"),
            (shelf.folder().join("missing.db"), "없습니다"),
            (shelf.folder().to_path_buf(), "폴더입니다"),
        ] {
            let Outcome::Failed(why) = run(&shelf, Some(wrong)) else {
                panic!("imported");
            };
            assert!(why.contains(words), "{why}");
        }
        let left = fs::read_dir(shelf.folder()).unwrap().flatten();
        let left = left.filter(|e| e.path().is_dir()).count();
        assert_eq!(left, 1);
        assert!(matches!(run(&shelf, None), Outcome::Opened(sets, None) if sets.len() == 1));
    }

    /// Modan2 allows it, but its landmarks would be drawn on it.
    #[test]
    fn a_picture_of_a_specimen_in_space_is_left_out() {
        let shelf = Shelf::at(folder("solid"));
        fs::create_dir_all(shelf.path(1)).unwrap();
        let mut library = Library::create(&shelf.path(1)).unwrap();
        let picture = fixture("modan2_library/data/1/1.PNG");
        for dimension in [2, 3] {
            let set = library.add_dataset(None, "s", dimension).unwrap();
            let specimen = library.add_specimen(set, "a").unwrap();
            let picture = NewImage {
                file: &picture,
                original: None,
                name: "a.png",
                captured_at: None,
            };
            library.attach_image(specimen, &picture).unwrap();
        }
        drop(library);
        let Ok(Some(sets)) = shelf.open() else {
            panic!("not opened");
        };
        let there = [0, 1].map(|i: usize| sets[i].entries[0].picture.is_some());
        assert_eq!(there, [true, false]);
    }

    #[test]
    fn warnings_are_in_korean() {
        let warning = |specimen: Option<&str>, problem| {
            told(&ImportWarning {
                dataset: Some("삼엽충".to_owned()),
                specimen: specimen.map(str::to_owned),
                problem,
            })
        };
        let file = || "a.jpg".to_owned();
        assert_eq!(
            warning(
                Some("표본 1"),
                ImportProblem::OriginalMissing { file: file() }
            ),
            "삼엽충, 표본 1: a.jpg: 원본 크기의 사진이 없어 줄인 사진만 옮겼습니다."
        );
        let of_a_curve = ImportProblem::SemiLandmarks {
            curve: 2,
            before: 1,
            now: 2,
        };
        assert_eq!(
            warning(None, of_a_curve),
            "삼엽충: 곡선 2의 세미랜드마크 수를 1개에서 2개로 바꿨습니다."
        );
    }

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
