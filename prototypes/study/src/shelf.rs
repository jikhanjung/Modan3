//! The copies of Modan2 libraries that the prototypes keep, shared by both.

use std::fmt;
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use modan3_core::Error;
use modan3_core::identity::{APP_NAME, VENDOR};
use modan3_core::library::{Dangling, ImportProblem, ImportReport, ImportWarning, Library};

use crate::keeper::{Office, Wake, lock};
use crate::read::Rows;
use crate::{Set, changed, keeper, read};

/// A folder with `copy-1`, `copy-2` and so on. The last one counts. An import makes the next one,
/// and an older one stays as long as a program shows it, since its pictures are read when they are
/// needed, and for good if the user has changed something in it (see [`Kept`]).
///
/// `copy-1.lock` is locked by all that show the copy, and also while an import fills `copy-1.part`.
/// `copy-1.writer` is locked by the one that may change it. Both lie beside it, since Windows does
/// not rename a folder with an open file. As long as there is no `copy-1`, the number belongs to
/// whoever has made `copy-1.part`, and nobody else may remove the locks.
///
/// The earliest versions called them `library-1`, and as they remove all but the last of those,
/// whatever is in them, nothing that is worth keeping may have such a name.
///
/// All clones of a shelf are the same one. The program should have only one for a folder: what
/// [`Shelf::unsaved`] and the like say is about the copies that were opened with it.
#[derive(Clone)]
pub struct Shelf {
    folder: PathBuf,
    pub(crate) office: Arc<Office>,
    aside: Arc<Aside>,
}

impl fmt::Debug for Shelf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Shelf").field(&self.folder).finish()
    }
}

/// The copies that are kept only because of what the user has changed in them.
#[derive(Default)]
struct Aside {
    /// The last one changed first.
    all: Mutex<Vec<Kept>>,
    /// Whether one of them was changed after the copy that was opened at the start.
    newer: Mutex<bool>,
    /// Held while they are looked through or one of them is opened.
    looking: Mutex<()>,
    elsewhere: Mutex<Elsewhere>,
    /// What the window was opened with last.
    wake: Mutex<Option<Wake>>,
}

/// Earlier copies that other programs show. They may be put aside as soon as nobody does.
#[derive(Default)]
struct Elsewhere {
    numbers: Vec<u32>,
    /// Whether a thread waits for that.
    watched: bool,
}

/// A file in a copy that does not count, although it could not be removed: see [`Shelf::remove`].
const UNWANTED: &str = "unwanted";

/// How often it looks.
const LOOKING: Duration = Duration::from_secs(2);

/// A copy in which something was changed and that another one has replaced. It can be opened again
/// with [`Opening::again`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub number: u32,
    /// Empty if it could not be read.
    pub names: Vec<String>,
    pub specimens: usize,
    /// `None` if nobody can tell.
    pub changed: Option<SystemTime>,
}

/// That a copy with changes was put aside, or lies there and is newer.
const PUT_ASIDE: &str = "고친 것이 있는 지난 자료는 따로 두었습니다.";

impl Kept {
    fn read(number: u32, folder: &Path) -> Self {
        // The database may be missing.
        let changed = written(folder).or_else(|| changed::since(folder));
        let look = || {
            let library = Library::open(folder)?;
            let sets = library.datasets()?;
            let mut specimens = 0;
            for set in &sets {
                specimens += library.specimens(set.id)?.len();
            }
            // In the order of the tree, which begins with one that lies in no other.
            let (tops, inner): (Vec<_>, Vec<_>) =
                sets.into_iter().partition(|s| s.parent.is_none());
            let names = tops.into_iter().chain(inner).map(|s| s.name).collect();
            Ok::<_, Error>((names, specimens))
        };
        let (names, specimens) = look().unwrap_or_default();
        Self {
            number,
            names,
            specimens,
            changed,
        }
    }

    /// The name of the first set.
    pub fn title(&self) -> &str {
        self.names
            .first()
            .map_or("읽을 수 없는 자료", String::as_str)
    }

    /// What comes after the title, in the same line.
    pub fn size(&self) -> String {
        let [sets, specimens] = [self.names.len(), self.specimens].map(thousands);
        match self.names.len() {
            0 => String::new(),
            1 => format!("표본 {specimens}개"),
            _ => format!("등 자료 {sets}개, 표본 {specimens}개"),
        }
    }

    /// When it was changed last, in the line below. Empty if nobody can tell.
    pub fn age(&self) -> String {
        let Some(changed) = self.changed else {
            return String::new();
        };
        let hours = changed.elapsed().unwrap_or_default().as_secs() / 3600;
        match hours {
            0 => "조금 전에 고침".to_owned(),
            1..24 => format!("{hours}시간 전에 고침"),
            _ => format!("{}일 전에 고침", thousands(hours as usize / 24)),
        }
    }

    /// The words that open the list of `count` of them.
    pub fn all(count: usize) -> String {
        format!("따로 둔 자료 {}개", thousands(count))
    }
}

/// When something was written into the database of a copy.
fn written(copy: &Path) -> Option<SystemTime> {
    let database = copy.join(format!("{APP_NAME}.db"));
    database.metadata().and_then(|m| m.modified()).ok()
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
    /// Whether the copy that was replaced had changes and is among [`Shelf::kept`] now.
    pub put_aside: bool,
}

impl Report {
    fn new(r: ImportReport, folder: bool, put_aside: bool) -> Self {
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
            put_aside,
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
        if self.put_aside {
            out.push(PUT_ASIDE.to_owned());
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
    shelf: Shelf,
    wake: Wake,
    progress: Arc<Mutex<Progress>>,
    /// Whoever ends the opening does it while he holds this.
    stop: Arc<Mutex<bool>>,
    end: Mutex<Receiver<End>>,
}

/// How an opening ended, and the number of the copy that an import has made.
struct End {
    outcome: Outcome,
    made: Option<u32>,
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
        Self {
            folder,
            office: Arc::default(),
            aside: Arc::default(),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The copies that were put aside, the last one changed first. Cheap: they were looked
    /// through beside the window, which calls `wake` whenever that may have brought something new.
    pub fn kept(&self) -> Vec<Kept> {
        lock(&self.aside.all).clone()
    }

    /// What there is to say when the last copy was opened at the start: that one which was put
    /// aside has later changes.
    pub fn newer(&self) -> Option<&'static str> {
        lock(&self.aside.newer).then_some(PUT_ASIDE)
    }

    /// The numbers behind a word in the names of the folder, the highest first. None if there is no
    /// folder yet, but an error if it cannot be read: there may be a lot in it.
    fn numbered(&self, read: impl Fn(&str) -> Option<u32>) -> Result<Vec<u32>, Problem> {
        let entries = match fs::read_dir(&self.folder) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries.and_then(Iterator::collect::<io::Result<Vec<_>>>),
        };
        let entries = entries.map_err(|e| {
            let folder = self.folder.display();
            Problem::Other(format!("{folder} 폴더를 읽을 수 없습니다. ({e})"))
        })?;
        let number = |e: fs::DirEntry| read(e.file_name().to_str()?);
        let mut all: Vec<u32> = entries.into_iter().filter_map(number).collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        Ok(all)
    }

    /// The numbers of the finished copies, the last one first, also of those that do not count.
    fn copies(&self) -> Result<Vec<u32>, Problem> {
        self.numbered(|name| name.strip_prefix("copy-")?.parse().ok())
    }

    /// The numbers of those that count.
    fn counting(&self) -> Result<Vec<u32>, Problem> {
        let mut all = self.copies()?;
        all.retain(|number| !self.is_unwanted(*number));
        Ok(all)
    }

    /// The same where nothing is lost if the folder cannot be read.
    fn numbers(&self) -> Vec<u32> {
        self.counting().unwrap_or_default()
    }

    fn is_unwanted(&self, number: u32) -> bool {
        self.path(number).join(UNWANTED).exists()
    }

    /// Whether a copy still counts. Lock it before, or that may change at any moment.
    fn is_there(&self, number: u32) -> bool {
        self.path(number).is_dir() && !self.is_unwanted(number)
    }

    fn path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("copy-{number}"))
    }

    /// What it is called until it is finished, and while it is being removed.
    fn part_path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("copy-{number}.part"))
    }

    fn lock_path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("copy-{number}.lock"))
    }

    fn writer_path(&self, number: u32) -> PathBuf {
        self.folder.join(format!("copy-{number}.writer"))
    }

    /// Removes the locks of a copy that is gone. If somebody holds them the copy is only away, and
    /// he goes on with it when it is back.
    fn unlock(&self, number: u32) {
        let gone = || matches!(self.path(number).try_exists(), Ok(false));
        // Nobody else takes the number meanwhile, and with it locks that are about to go. Whoever
        // has it already does this himself when he gives it back.
        let part = self.part_path(number);
        if !gone() || fs::create_dir(&part).is_err() {
            return;
        }
        for _ in 0..5 {
            // An import may have been finished just before the folder was made.
            if !gone() {
                break;
            }
            let Ok(file) = lock_file(&self.lock_path(number)) else {
                break;
            };
            match file.try_lock() {
                Ok(()) => {
                    let _ = fs::remove_file(self.writer_path(number));
                    let _ = fs::remove_file(self.lock_path(number));
                    break;
                }
                Err(TryLockError::Error(_)) => break,
                // As in `alone`. What stays is tidied up another day.
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(40)),
            }
        }
        let _ = fs::remove_dir(part);
    }

    /// Keeps a copy as long as the result lives. `None` while it is being removed or renamed.
    fn keep(&self, number: u32) -> io::Result<Option<Locks>> {
        let shared = self.share(number)?;
        Ok(shared.map(|shared| Locks {
            shelf: self.clone(),
            number,
            shared,
            writer: Writer::Other,
        }))
    }

    /// The lock of all who show a copy. Without it where nobody can remove anything: on a disk
    /// without locks, and in a folder in which nothing may be written.
    fn share(&self, number: u32) -> io::Result<Option<Option<File>>> {
        let file = match lock_file(&self.lock_path(number)) {
            Ok(file) => file,
            Err(e) if no_writing(&e) => return Ok(Some(None)),
            Err(e) => return Err(e),
        };
        Ok(match file.try_lock_shared() {
            Ok(()) => Some(Some(file)),
            Err(TryLockError::WouldBlock) => None,
            Err(TryLockError::Error(_)) => Some(None),
        })
    }

    /// The lock of a copy that nobody shows, or `None`. Without it as in [`Shelf::share`].
    fn alone(&self, number: u32) -> Option<Option<File>> {
        for _ in 0..5 {
            if self.office.writes(number, false) {
                return None;
            }
            let file = match lock_file(&self.lock_path(number)) {
                Ok(file) => file,
                Err(e) => return no_writing(&e).then_some(None),
            };
            match file.try_lock() {
                Ok(()) => return Some(Some(file)),
                Err(TryLockError::Error(_)) => return Some(None),
                // Another program may only be looking whether it can be removed, or what is in it.
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(40)),
            }
        }
        None
    }

    /// Takes over what an earlier version has left, if there is nothing newer. As long as such a
    /// version shows it, it is as if there were nothing. An error if it has to stay where it is.
    fn adopt(&self) -> Result<(), Problem> {
        for _ in 0..25 {
            if !self.counting()?.is_empty() {
                return Ok(());
            }
            let old = self.numbered(|name| name.strip_prefix("library-")?.parse().ok())?;
            let Some(old) = old.first() else {
                return Ok(());
            };
            let locked = self.folder.join(format!("library-{old}.lock"));
            let old = self.folder.join(format!("library-{old}"));
            let file = lock_file(&locked).map_err(|e| self.not_written(&e))?;
            // Another program may be doing the same, or have done it just now.
            let used = matches!(file.try_lock(), Err(TryLockError::WouldBlock));
            if !used && self.counting()?.is_empty() && old.is_dir() {
                let new = self.reserve()?;
                self.rename(&old, &self.path(new.locks.number), &mut [])?;
                drop(file);
                let _ = fs::remove_file(locked);
                return Ok(());
            }
            drop(file);
            std::thread::sleep(Duration::from_millis(40));
        }
        Ok(())
    }

    fn open(&self, wake: &Wake) -> Result<Option<Vec<Set>>, Problem> {
        self.adopt()?;
        self.tidy();
        // Also if the last one cannot be opened: then these are all that the user can reach.
        self.look_through();
        let mut problem = Error::Busy.into();
        let mut tries = 0;
        while tries < 50 {
            let Some(number) = self.counting()?.first().copied() else {
                return Ok(None);
            };
            let folder = self.path(number);
            match self.keep(number) {
                // Another program may just have replaced and removed it.
                Ok(Some(mut locks)) if self.is_there(number) => {
                    // Before the sets are read, so that nobody changes them any more.
                    locks.write_alone();
                    // Whoever has just let go of it is still writing the last change. Of another
                    // program nobody knows whether it is ending.
                    let ending = if self.office.writes(number, false) {
                        self.office.writes(number, true)
                    } else {
                        tries < 10
                    };
                    if locks.may_write() || !ending {
                        return self.read(folder, locks, wake).map(Some);
                    }
                }
                Ok(_) => {}
                Err(e) => problem = self.not_written(&e),
            }
            // This program itself takes as long as the disk needs, unless that fails.
            if let Some(why) = self.office.trouble(number) {
                return Err(Problem::Other(why));
            }
            if !self.office.writes(number, true) {
                tries += 1;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(problem)
    }

    /// The sets of the last copy.
    fn read(&self, folder: PathBuf, locks: Locks, wake: &Wake) -> Result<Vec<Set>, Problem> {
        let all = read::copy(&folder);
        let newest = self.kept().first().and_then(|k| k.changed);
        // Whatever is put aside is of more use than one that cannot be read.
        let own = written(&folder).filter(|_| all.is_ok());
        *lock(&self.aside.newer) = newest > own;
        let (sets, rows) = all?;
        self.shown(sets, rows, folder, locks, wake)
    }

    /// The sets as the windows get them.
    fn shown(
        &self,
        mut sets: Vec<Set>,
        rows: Vec<Rows>,
        folder: PathBuf,
        locks: Locks,
        wake: &Wake,
    ) -> Result<Vec<Set>, Problem> {
        let started = keeper::start(&mut sets, rows, folder, locks, wake);
        started.map_err(|e| Problem::Other(format!("자료를 열지 못했습니다. ({e})")))?;
        Ok(sets)
    }

    /// A number above all others, with its locks and the folder that is to be filled.
    fn reserve(&self) -> Result<Reserved, Problem> {
        fs::create_dir_all(&self.folder).map_err(|e| self.not_written(&e))?;
        let used = |name: &str| {
            let number = name.strip_prefix("copy-")?;
            number.split('.').next()?.parse().ok()
        };
        let mut number = self.numbered(used)?.first().map_or(1, |n| n + 1);
        loop {
            // The user may have removed by hand what this program still shows.
            if self.office.writes(number, false) {
                number += 1;
                continue;
            }
            match fs::create_dir(self.part_path(number)) {
                Ok(()) => {
                    let part = Unfinished {
                        shelf: self.clone(),
                        number,
                    };
                    // Another program may have finished this one since the numbers were read.
                    let locks = self.keep(number).map_err(|e| self.not_written(&e))?;
                    if let Some(mut locks) = locks.filter(|_| !self.path(number).exists()) {
                        locks.write_alone();
                        // Or it still has the lock of a copy that somebody has removed by hand.
                        if locks.may_write() {
                            return Ok(Reserved { locks, _part: part });
                        }
                    }
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                Err(e) => return Err(self.not_written(&e)),
            }
            number += 1;
        }
    }

    fn not_written(&self, e: &io::Error) -> Problem {
        let folder = self.folder.display();
        Problem::Other(format!("{folder}에 쓸 수 없습니다. ({e})"))
    }

    /// Gives a folder the name under which it counts, and tells its sets.
    fn rename(&self, old: &Path, new: &Path, sets: &mut [Set]) -> Result<(), Problem> {
        let mut tries = 0;
        // On Windows a virus scanner may still be looking at the new files.
        while let Err(e) = fs::rename(old, new) {
            tries += 1;
            if tries > 20 {
                return Err(self.not_written(&e));
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        for entry in sets.iter_mut().flat_map(|s| &mut s.entries) {
            if let Some(picture) = &mut entry.picture {
                picture.follow(old, new);
            }
            if let Some(model) = &mut entry.model {
                model.follow(old, new);
            }
        }
        Ok(())
    }

    /// Copies a Modan2 library, which is only read, in place of an earlier copy. Also returns the
    /// number of the new one. The earlier ones are still there: see [`Shelf::tidy`].
    fn import(
        &self,
        database: &Path,
        wake: &Wake,
        mut progress: impl FnMut(usize, usize) -> ControlFlow<()>,
    ) -> Result<(Vec<Set>, Report, u32), Problem> {
        if database.is_dir() {
            let why = "폴더입니다. 그 안에 있는 Modan2.db 파일을 고르세요.";
            return Err(Problem::Other(why.to_owned()));
        }
        // If that cannot be done, the import tells why, or it makes the old one needless.
        let _ = self.adopt();
        // Unfinished until it has its name: the program may be stopped while it copies.
        let new = self.reserve()?;
        let part = self.part_path(new.locks.number);
        let mut library = Library::create(&part)?;
        let report = library.import_modan2(database, None, &mut progress)?;
        drop(library);
        let (mut sets, rows) = read::copy(&part)?;
        // Once it has its name, other programs show it.
        if progress(0, 0).is_break() {
            return Err(Problem::Stopped);
        }
        let before = self.counting()?.first().copied();
        let put_aside = before.is_some_and(|n| changed::is_changed(&self.path(n)));
        // The one that ends last counts, even if another import has begun later.
        let above = if before > Some(new.locks.number) {
            Some(self.reserve()?)
        } else {
            None
        };
        let number = above.as_ref().unwrap_or(&new).locks.number;
        let folder = self.path(number);
        self.rename(&part, &folder, &mut sets)?;
        *lock(&self.aside.newer) = false;
        let Reserved { locks, .. } = above.unwrap_or(new);
        let sets = self.shown(sets, rows, folder, locks, wake)?;
        let data = database.with_file_name("data").is_dir();
        Ok((sets, Report::new(report, data, put_aside), number))
    }

    /// Opens a copy that was put aside, under a new number, so that it counts from now on. If
    /// that fails, or `stopped` says so before it has its new name, nothing has changed.
    fn open_again(
        &self,
        number: u32,
        wake: &Wake,
        stopped: impl Fn() -> bool,
    ) -> Result<Vec<Set>, Problem> {
        let _looking = lock(&self.aside.looking);
        let old = self.path(number);
        let Some(alone) = self.alone(number) else {
            let why = "다른 창에서 보고 있는 자료입니다. 그 창을 닫고 다시 여세요.";
            return Err(Problem::Other(why.to_owned()));
        };
        if !old.is_dir() {
            return Err(Problem::Other("이 자료는 이제 없습니다.".to_owned()));
        }
        let new = self.reserve()?;
        let (mut sets, rows) = read::copy(&old)?;
        if stopped() {
            return Err(Problem::Stopped);
        }
        let folder = self.path(new.locks.number);
        self.rename(&old, &folder, &mut sets)?;
        *lock(&self.aside.newer) = false;
        let Reserved { locks, .. } = new;
        drop(alone);
        self.unlock(number);
        self.shown(sets, rows, folder, locks, wake)
    }

    /// Removes a copy that an import has made and nobody has seen. Waits for its keeper, which has
    /// nothing to do.
    fn withdraw(&self, number: u32) {
        for _ in 0..5000 {
            if !self.office.writes(number, false) {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.remove(number, &self.path(number), true);
    }

    /// Removes earlier copies, unless a program still shows them or the user has changed something
    /// in them, and what an import left that was stopped from outside.
    fn tidy(&self) {
        let unwanted = self.copies().unwrap_or_default().into_iter();
        for number in unwanted.filter(|number| self.is_unwanted(*number)) {
            self.remove(number, &self.path(number), false);
        }
        let numbers = self.numbers();
        // Another program may be about to take the last one away, after a stop that came late.
        let last = numbers.first().and_then(|n| self.keep(*n).ok()?);
        if let Some(_locked) = last.filter(|last| self.is_there(last.number)) {
            for number in numbers.into_iter().skip(1) {
                self.remove(number, &self.path(number), false);
            }
        }
        let number = |name: &str| {
            let (number, _) = name.strip_prefix("copy-")?.split_once('.')?;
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
            let path = entry.path();
            if path == self.part_path(number) && old() {
                self.remove(number, &path, false);
            }
            let locks = [self.lock_path(number), self.writer_path(number)];
            if locks.contains(&path) && old() {
                self.unlock(number);
            }
        }
    }

    /// Removes a folder with its locks, unless a program uses it or something was changed in it.
    /// The last copy only goes if it is `meant`.
    fn remove(&self, number: u32, folder: &Path, meant: bool) {
        let Some(Some(file)) = self.alone(number) else {
            return;
        };
        // Not before it is locked: until then somebody could change it, or remove the later ones.
        let Ok(numbers) = self.counting() else {
            return;
        };
        let last = numbers.first() == Some(&number) && folder == self.path(number);
        if changed::is_changed(folder) || (last && !meant) {
            return;
        }
        if meant {
            // From now on it does not count, even if it stays.
            let _ = File::create(folder.join(UNWANTED));
        }
        // It is gone at once, even if the program ends before all its files are. On Windows it stays
        // while another program has one of them open, such as one that makes backups, and then as a
        // whole: `tidy` tries it again.
        let part = self.part_path(number);
        if folder == part || fs::rename(folder, &part).is_ok() {
            let _ = fs::remove_dir_all(part);
        }
        drop(file);
        self.unlock(number);
    }

    /// Finds out which copies were put aside. Reads their databases.
    fn look_through(&self) {
        let _looking = lock(&self.aside.looking);
        let (mut all, mut elsewhere) = (Vec::new(), Vec::new());
        for number in self.numbers().into_iter().skip(1) {
            let folder = self.path(number);
            let alone = self.alone(number);
            if alone.is_some() && changed::is_changed(&folder) {
                all.push(Kept::read(number, &folder));
            }
            // Its own keeper calls for another look when it ends.
            if alone.is_none() && !self.office.writes(number, false) {
                elsewhere.push(number);
            }
            // If it has just been removed, this was a new lock.
            drop(alone);
            self.unlock(number);
        }
        all.sort_by_key(|k| std::cmp::Reverse(k.changed));
        *lock(&self.aside.all) = all;
        self.watch(elsewhere);
    }

    /// Looks through the copies again when another program has let go of one of these. Nobody
    /// tells, so a thread tries their locks now and then, as long as there are any.
    fn watch(&self, numbers: Vec<u32>) {
        let mut elsewhere = lock(&self.aside.elsewhere);
        elsewhere.numbers = numbers;
        if elsewhere.numbers.is_empty() || elsewhere.watched {
            return;
        }
        elsewhere.watched = true;
        let folder = self.folder.clone();
        let (office, aside) = (Arc::downgrade(&self.office), Arc::downgrade(&self.aside));
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(LOOKING);
                let (Some(office), Some(aside)) = (office.upgrade(), aside.upgrade()) else {
                    return;
                };
                let shelf = Self {
                    folder: folder.clone(),
                    office,
                    aside,
                };
                let numbers = {
                    let mut elsewhere = lock(&shelf.aside.elsewhere);
                    elsewhere.watched = !elsewhere.numbers.is_empty();
                    elsewhere.numbers.clone()
                };
                if numbers.is_empty() {
                    return;
                }
                if !numbers.into_iter().all(|number| shelf.is_shown(number)) {
                    shelf.look_through();
                    let wake = lock(&shelf.aside.wake).clone();
                    if let Some(wake) = wake {
                        wake();
                    }
                }
            }
        });
    }

    /// Whether some program shows a copy, at the first look.
    fn is_shown(&self, number: u32) -> bool {
        let locked = |file: File| matches!(file.try_lock(), Err(TryLockError::WouldBlock));
        self.path(number).is_dir() && lock_file(&self.lock_path(number)).is_ok_and(locked)
    }

    /// After this program has let go of a copy. If it was replaced, whoever did it had to leave it.
    pub(crate) fn look_after(&self, number: u32) {
        if self.numbers().first().is_some_and(|n| *n > number) {
            self.tidy();
            self.look_through();
        }
    }
}

fn lock_file(path: &Path) -> io::Result<File> {
    let mut how = File::options();
    // On NFS only a file open for reading can be locked by several, and only one open for writing
    // by one alone.
    how.create(true).truncate(false).read(true).write(true);
    // Elsewhere one that can only be read can be locked as well, and somebody may have done it.
    how.open(path).or_else(|e| File::open(path).map_err(|_| e))
}

fn no_writing(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
    )
}

/// A number for a new copy.
struct Reserved {
    /// Dropped before the folder: until that is gone nobody else can have the number.
    locks: Locks,
    _part: Unfinished,
}

/// Keeps a copy from being removed, and others from changing it.
pub(crate) struct Locks {
    shelf: Shelf,
    number: u32,
    shared: Option<File>,
    writer: Writer,
}

/// Who may change a copy.
enum Writer {
    /// This program, for which others can see the lock.
    Own(#[expect(dead_code, reason = "it is locked as long as it is open")] File),
    /// Everybody, on a disk without locks.
    All,
    /// Nobody can tell, since the lock cannot be opened. Take it with [`Locks::renew`] before
    /// anything is written.
    Unsure,
    Other,
}

impl Locks {
    pub fn shelf(&self) -> &Shelf {
        &self.shelf
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    pub fn may_write(&self) -> bool {
        !matches!(self.writer, Writer::Other)
    }

    pub fn unsure(&self) -> bool {
        matches!(self.writer, Writer::Unsure)
    }

    /// Takes the lock of the one who changes the copy, if nobody has it. The first one who shows
    /// the copy keeps it as long as he does.
    fn write_alone(&mut self) {
        // An error comes again in `renew`.
        if self.take_writer().is_err() {
            self.writer = Writer::Unsure;
        }
    }

    fn take_writer(&mut self) -> io::Result<()> {
        // Opened before the old one is closed, so that hardly anybody can come in between.
        let file = lock_file(&self.shelf.writer_path(self.number))?;
        self.writer = Writer::Other;
        self.writer = match file.try_lock() {
            Ok(()) => Writer::Own(file),
            Err(TryLockError::WouldBlock) => Writer::Other,
            Err(TryLockError::Error(_)) => Writer::All,
        };
        Ok(())
    }

    /// Takes both locks again after the disk may have been away, and with it the locks. False if
    /// somebody else has one of them now.
    pub fn renew(&mut self) -> io::Result<bool> {
        // The new one before the old one is closed, so that nobody can remove the copy in between.
        let Some(shared) = self.shelf.share(self.number)? else {
            return Ok(false);
        };
        self.shared = shared;
        self.take_writer()?;
        Ok(self.may_write())
    }

    /// Gives them back, and removes the copy if nobody needs it any more.
    pub fn let_go(self) {
        let (shelf, number) = (self.shelf.clone(), self.number);
        drop(self);
        shelf.look_after(number);
    }
}

impl Drop for Locks {
    fn drop(&mut self) {
        self.writer = Writer::Other;
        drop(self.shared.take());
        self.shelf.unlock(self.number);
    }
}

/// The folder of a number that is not finished. It is deleted unless it has been renamed.
struct Unfinished {
    shelf: Shelf,
    number: u32,
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.shelf.part_path(self.number));
        self.shelf.unlock(self.number);
    }
}

impl Opening {
    /// Imports `database`, or opens what was imported last if there is none. `wake` is called
    /// whenever there is something new to show, from other threads. That goes on after the opening
    /// has ended, as long as the shelf has anything to do with these sets: it is called when a
    /// change was written or could not be, and when [`Shelf::kept`] may be different.
    pub fn start(
        shelf: Shelf,
        database: Option<PathBuf>,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self::run(shelf, wake, move |shelf, wake, progress| {
            let Some(database) = database else {
                let sets = shelf.open(wake)?;
                let outcome = sets.map_or(Outcome::Empty, |sets| Outcome::Opened(sets, None));
                return Ok(End {
                    outcome,
                    made: None,
                });
            };
            let (sets, report, number) = shelf.import(&database, wake, progress)?;
            shelf.look_through();
            Ok(End {
                outcome: Outcome::Opened(sets, Some(report)),
                made: Some(number),
            })
        })
    }

    /// Opens a copy that was put aside: `number` is that of a [`Kept`]. It takes the place of the
    /// one that is shown, to which the same happens as after an import. There is no report. It is
    /// a matter of a moment, so nobody needs to stop it.
    pub fn again(shelf: Shelf, number: u32, wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self::run(shelf, wake, move |shelf, wake, progress| {
            let sets = shelf.open_again(number, wake, || progress(0, 0).is_break());
            shelf.look_through();
            Ok(End {
                outcome: Outcome::Opened(sets?, None),
                made: None,
            })
        })
    }

    fn run(
        shelf: Shelf,
        wake: impl Fn() + Send + Sync + 'static,
        work: impl FnOnce(
            &Shelf,
            &Wake,
            &dyn Fn(usize, usize) -> ControlFlow<()>,
        ) -> Result<End, Problem>
        + Send
        + 'static,
    ) -> Self {
        let wake: Wake = Arc::new(wake);
        *lock(&shelf.aside.wake) = Some(wake.clone());
        let progress = Arc::new(Mutex::new(Progress::default()));
        let stop = Arc::new(Mutex::new(false));
        let (sender, end) = channel();
        let opening = Self {
            shelf: shelf.clone(),
            wake: wake.clone(),
            progress: progress.clone(),
            stop: stop.clone(),
            end: Mutex::new(end),
        };
        std::thread::spawn(move || {
            let copied = |done, all| {
                *lock(&progress) = if done < all {
                    Progress::Copying(done, all)
                } else {
                    Progress::Reading
                };
                wake();
                if *lock(&stop) {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(())
                }
            };
            let failed = |outcome| End {
                outcome,
                made: None,
            };
            let end = work(&shelf, &wake, &copied).unwrap_or_else(|problem| match problem {
                Problem::Stopped => failed(Outcome::Stopped),
                Problem::Other(why) => failed(Outcome::Failed(why)),
            });
            let stopped = lock(&stop);
            if *stopped {
                drop(stopped);
                end.withdraw(&shelf, &sender);
            } else {
                // From here on whoever wants to stop it finds it.
                let _ = sender.send(end);
                // The window may be waiting for this in `stop`, with something that `wake` needs.
                drop(stopped);
            }
            wake();
        });
        opening
    }

    pub fn progress(&self) -> Progress {
        *lock(&self.progress)
    }

    /// Asks an import to stop. It does so after the file it is copying. If it has just finished,
    /// the new copy is removed again, unless another program shows it already. In any case what
    /// was there before stays, and is opened at the next start. Wait for
    /// [`Opening::finished`] even if the program ends.
    pub fn stop(&self) {
        let mut stop = lock(&self.stop);
        if std::mem::replace(&mut *stop, true) {
            return;
        }
        let mut end = lock(&self.end);
        if let Ok(late) = end.try_recv() {
            let (sender, later) = channel();
            *end = later;
            let (shelf, wake) = (self.shelf.clone(), self.wake.clone());
            std::thread::spawn(move || {
                late.withdraw(&shelf, &sender);
                wake();
            });
        }
    }

    /// Whether [`Opening::finished`] has something to give.
    pub fn ended(&self) -> bool {
        self.brings_sets().is_some()
    }

    /// Whether [`Opening::finished`] will give sets, which take the place of others: what the user
    /// is writing at that moment has to go in first. `None` as long as it has not ended.
    pub fn brings_sets(&self) -> Option<bool> {
        let mut end = lock(&self.end);
        match end.try_recv() {
            Ok(it) => {
                let sets = matches!(it.outcome, Outcome::Opened(..));
                let (sender, again) = channel();
                let _ = sender.send(it);
                *end = again;
                Some(sets)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(false),
        }
    }

    /// The outcome, once.
    pub fn finished(&self) -> Option<Outcome> {
        match lock(&self.end).try_recv() {
            Ok(End { mut outcome, made }) => {
                if made.is_some() {
                    // Now that it is replaced: it may have been changed until this moment, and
                    // another program may have made the last copy.
                    if let Outcome::Opened(_, Some(report)) = &mut outcome {
                        report.put_aside |= self.shelf.office.shows_changes();
                    }
                    // It cannot be stopped any more, so the ones before are not needed.
                    let (shelf, wake) = (self.shelf.clone(), self.wake.clone());
                    std::thread::spawn(move || {
                        shelf.tidy();
                        shelf.look_through();
                        wake();
                    });
                }
                Some(outcome)
            }
            Err(TryRecvError::Empty) => None,
            // The thread ended without a word.
            Err(TryRecvError::Disconnected) => Some(Outcome::Failed(
                "자료를 여는 중에 문제가 생겼습니다.".to_owned(),
            )),
        }
    }
}

impl End {
    /// After it was stopped too late: the sets do not come any more.
    fn withdraw(self, shelf: &Shelf, sender: &Sender<Self>) {
        let outcome = match self.outcome {
            Outcome::Opened(sets, _) => {
                drop(sets);
                if let Some(number) = self.made {
                    shelf.withdraw(number);
                }
                Outcome::Stopped
            }
            other => other,
        };
        let _ = sender.send(Self {
            outcome,
            made: None,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use modan3_core::library::NewImage;

    use super::*;
    use crate::{Change, Field, Ledger, Mark, Saving, Unit};

    thread_local! {
        /// Every test has a thread of its own, at the end of which its folders go.
        static FOLDERS: RefCell<Vec<Used>> = const { RefCell::new(Vec::new()) };
    }

    struct Used(PathBuf);

    impl Drop for Used {
        fn drop(&mut self) {
            // Threads of the shelf may still be tidying up in there.
            for _ in 0..100 {
                let _ = fs::remove_dir_all(&self.0);
                if !self.0.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// A new empty folder for a test.
    pub fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("modan3-study-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        FOLDERS.with_borrow_mut(|all| all.push(Used(folder.clone())));
        folder
    }

    pub fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../crates/modan3-core/tests/fixtures")
            .join(name)
    }

    /// Waits for something that another thread does.
    pub fn until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..12_000 {
            if done() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("in vain: {what}");
    }

    pub fn end(opening: &Opening) -> Outcome {
        let mut end = None;
        until("an end", || {
            end = opening.finished();
            end.is_some()
        });
        end.unwrap()
    }

    fn run(shelf: &Shelf, database: Option<PathBuf>) -> Outcome {
        end(&Opening::start(shelf.clone(), database, || {}))
    }

    pub fn opened(shelf: &Shelf, database: Option<PathBuf>) -> Vec<Set> {
        match run(shelf, database) {
            Outcome::Opened(sets, _) => sets,
            other => panic!("{other:?}"),
        }
    }

    pub fn library() -> PathBuf {
        fixture("modan2_library/Modan2.db")
    }

    fn quiet() -> Wake {
        Arc::new(|| {})
    }

    /// Whether the picture that every copy of the library has can be read.
    fn picture(sets: &[Set]) -> bool {
        let entry = sets[0].entries.iter().find(|e| e.picture.is_some());
        entry.unwrap().picture.as_ref().unwrap().whole(99).is_ok()
    }

    /// Changes the first name in a set and waits until it is written.
    fn change(shelf: &Shelf, set: &mut Set, name: &str) {
        let change = Change::fill(name, &[0], &[Field::Name]);
        Ledger::default().change(set, change).unwrap().unwrap();
        shelf.wait(Duration::from_secs(60)).unwrap();
    }

    fn numbers(shelf: &Shelf, expected: &[u32]) {
        until(&format!("{expected:?}"), || shelf.numbers() == expected);
    }

    #[test]
    fn a_modan2_library_is_imported_once_and_opened_again() {
        let shelf = Shelf::at(folder("import").join("새 폴더"));
        assert!(matches!(run(&shelf, None), Outcome::Empty));
        let database = library();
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
        let database = library();
        let opened = |database| opened(&shelf, database);
        let first = opened(Some(database.clone()));
        let too = opened(None);
        let second = opened(Some(database.clone()));
        let third = opened(Some(database));
        assert_eq!(shelf.numbers(), [3, 2, 1]);
        assert!(picture(&first) && picture(&second) && picture(&third));

        drop(second);
        numbers(&shelf, &[3, 1]);
        drop(first);
        // Any set of it is enough.
        let last: Vec<Set> = too.into_iter().take(1).collect();
        shelf.tidy();
        assert!(shelf.numbers() == [3, 1] && picture(&last));
        drop(last);
        numbers(&shelf, &[3]);
        // The locks go right after their copy.
        until("only the locks of the last one", || {
            let all = fs::read_dir(shelf.folder()).unwrap().flatten();
            all.filter(|e| e.path().is_file()).count() == 2
        });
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
        let first = shelf.import(&fixture("modan2_first.db"), &quiet(), |_, _| {
            ControlFlow::Continue(())
        });
        assert_eq!(first.unwrap().0.len(), 1);
        let database = library();
        for calls in 0.. {
            let mut left = calls;
            let result = shelf.import(&database, &quiet(), |_, _| {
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
            assert_eq!(left, 3, "after {calls}: the library and its locks");
            assert!(matches!(shelf.open(&quiet()), Ok(Some(sets)) if sets.len() == 1));
        }
        assert_eq!(shelf.numbers(), [2, 1]);
    }

    /// From then on another program may show it, and may have removed the one before.
    #[test]
    fn an_import_cannot_be_stopped_once_it_counts() {
        let shelf = Shelf::at(folder("counts"));
        let database = library();
        for number in [1, 2] {
            let before = shelf.numbers();
            let result = shelf.import(&database, &quiet(), |_, _| {
                if shelf.numbers() == before {
                    ControlFlow::Continue(())
                } else {
                    ControlFlow::Break(())
                }
            });
            assert_eq!(shelf.numbers()[0], number);
            let (sets, _, made) = result.unwrap();
            assert!(made == number && picture(&sets));
            assert!(sets[1].entries[0].model.as_ref().unwrap().mesh().is_ok());
        }
    }

    /// As if nobody had touched it for more than a day. Windows does not open folders like this.
    #[cfg(unix)]
    fn age(path: &Path) {
        let then = SystemTime::now() - Duration::from_secs(25 * 60 * 60);
        File::open(path).unwrap().set_modified(then).unwrap();
    }

    /// It may come before the import has told that it is ready, and after that.
    #[test]
    fn a_stop_that_comes_too_late_takes_the_copy_away_again() {
        let shelf = Shelf::at(folder("late"));
        let before = opened(&shelf, Some(fixture("modan2_first.db")));
        assert_eq!(before.len(), 1);
        for told in [false, true] {
            let calls = Arc::new(Mutex::new(0));
            let called = calls.clone();
            let wake = move || *lock(&called) += 1;
            let opening = Opening::start(shelf.clone(), Some(library()), wake);
            until("a second copy", || shelf.numbers().len() == 2);
            if told {
                // The last call of this thread comes after it has told.
                until("the end", || {
                    let before = *lock(&calls);
                    std::thread::sleep(Duration::from_millis(100));
                    before == *lock(&calls)
                });
            }
            opening.stop();
            assert!(matches!(end(&opening), Outcome::Stopped));
            assert_eq!(shelf.numbers(), [1], "{told}");
            assert_eq!(fs::read_dir(shelf.folder()).unwrap().count(), 3);
        }
        assert!(before[0].writable().is_ok());
        drop(before);
        assert_eq!(opened(&shelf, None).len(), 1);
    }

    /// The window lets the text in hand go in before it takes the new sets.
    #[test]
    fn an_end_can_be_seen_before_it_is_taken() {
        let shelf = Shelf::at(folder("ended"));
        let ended = |database| {
            let opening = Opening::start(shelf.clone(), database, || {});
            until("the end", || opening.ended());
            assert!(opening.ended());
            opening
        };
        let first = ended(Some(library()));
        assert_eq!(first.brings_sets(), Some(true));
        assert!(matches!(end(&first), Outcome::Opened(_, Some(_))));
        let failed = ended(Some(shelf.folder().join("missing.db")));
        assert_eq!(failed.brings_sets(), Some(false));
        assert_eq!(shelf.numbers(), [1]);
        // Until it is taken it can be stopped.
        let second = ended(Some(library()));
        assert_eq!(shelf.numbers(), [2, 1]);
        second.stop();
        assert!(matches!(end(&second), Outcome::Stopped));
        assert_eq!(shelf.numbers(), [1]);
    }

    /// On Windows a folder keeps its name as long as another program has one of its files open.
    #[test]
    fn a_copy_that_cannot_be_removed_does_not_count() {
        let shelf = Shelf::at(folder("held"));
        drop(opened(&shelf, Some(fixture("modan2_first.db"))));
        let opening = Opening::start(shelf.clone(), Some(library()), || {});
        until("the end", || opening.ended());
        // Here it keeps it because there is something under the other one.
        let part = shelf.part_path(2);
        fs::create_dir_all(part.join("a")).unwrap();
        opening.stop();
        assert!(matches!(end(&opening), Outcome::Stopped));
        assert_eq!(shelf.numbers(), [1]);
        assert_eq!(read::copy(&shelf.path(2)).unwrap().0.len(), 2);
        // At the next start neither it nor its number is used.
        let shelf = Shelf::at(shelf.folder().to_path_buf());
        assert_eq!(opened(&shelf, None).len(), 1);
        drop(opened(&shelf, Some(library())));
        numbers(&shelf, &[3]);

        // Another thread may be moving the copy there at the same moment.
        until("nothing in the way", || {
            let _ = fs::remove_dir_all(&part);
            !part.exists()
        });
        assert_eq!(opened(&shelf, None).len(), 2);
        // Another thread may have been faster.
        until("nothing of it", || {
            !shelf.path(2).exists() && locks(&shelf, 2) == [false; 2]
        });
    }

    #[test]
    fn a_stop_does_not_take_a_copy_from_another_window() {
        let folder = folder("late too");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        drop(opened(&shelf, Some(fixture("modan2_first.db"))));
        let (sets, report, number) = shelf
            .import(&library(), &quiet(), |_, _| ControlFlow::Continue(()))
            .unwrap();
        let there = opened(&other, None);
        assert_eq!(there.len(), 2);
        let late = End {
            outcome: Outcome::Opened(sets, Some(report)),
            made: Some(number),
        };
        let (sender, end) = channel();
        late.withdraw(&shelf, &sender);
        assert!(matches!(end.recv().unwrap().outcome, Outcome::Stopped));
        assert_eq!(shelf.numbers()[0], number);
        assert!(picture(&there));
    }

    /// A large library on a slow disk, or a computer that sleeps over the weekend.
    #[cfg(unix)]
    #[test]
    fn an_import_may_take_days() {
        let shelf = Shelf::at(folder("days"));
        let result = shelf.import(&library(), &quiet(), |_, _| {
            age(&shelf.part_path(1));
            age(&shelf.lock_path(1));
            age(&shelf.writer_path(1));
            for _ in 0..2 {
                assert!(matches!(shelf.open(&quiet()), Ok(None)));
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
            "copy-x.lock",
            "film.part/a",
            "library-3.part/a",
            "library-3.lock",
            "copy-4.part/a",
            "copy-4.lock",
            "copy-4.writer",
            "copy-5.lock",
            "copy-5.writer",
            "copy-6.part/a",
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
        for name in left().iter().filter(|name| *name != "copy-6.part") {
            age(&shelf.folder().join(name));
        }
        assert!(matches!(shelf.open(&quiet()), Ok(None)));
        let others = [
            "Cargo.lock",
            "copy-6.part",
            "copy-x.lock",
            "film.part",
            "library-3.lock",
            "library-3.part",
        ];
        assert_eq!(left(), others);
    }

    /// Without the first of them a copy on NFS could not be kept, and without the second it could
    /// not be removed.
    #[test]
    fn a_lock_can_be_read_and_written() {
        use std::io::{Read, Write};

        let shelf = Shelf::at(folder("lock"));
        let mut lock = lock_file(&shelf.lock_path(1)).unwrap();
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
        let whole = fs::read(library()).unwrap();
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
        let sets = opened(&shelf, None);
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

    /// As versions up to alpha.5 have left it, and one of them may still be running.
    #[test]
    fn the_copy_of_an_earlier_version_is_taken_over() {
        let shelf = Shelf::at(folder("earlier"));
        for (number, database) in [(2, "modan2_first.db"), (5, "modan2_library/Modan2.db")] {
            let folder = shelf.folder().join(format!("library-{number}"));
            let mut library = Library::create(&folder).unwrap();
            library
                .import_modan2(&fixture(database), None, |_, _| ControlFlow::Continue(()))
                .unwrap();
        }
        let names = || {
            let all = fs::read_dir(shelf.folder()).unwrap().flatten();
            let mut all: Vec<_> = all.map(|e| e.file_name().into_string().unwrap()).collect();
            all.sort();
            all
        };
        let shown = lock_file(&shelf.folder().join("library-5.lock")).unwrap();
        shown.try_lock_shared().unwrap();
        assert!(matches!(run(&shelf, None), Outcome::Empty));
        assert_eq!(names(), ["library-2", "library-5", "library-5.lock"]);
        drop(shown);

        let sets = opened(&shelf, None);
        assert!(sets.len() == 2 && picture(&sets) && sets[0].writable().is_ok());
        let all = ["copy-1", "copy-1.lock", "copy-1.writer", "library-2"];
        assert_eq!(names(), all);
        drop(sets);
        // From now on the old names mean nothing.
        fs::rename(
            shelf.folder().join("library-2"),
            shelf.folder().join("library-9"),
        )
        .unwrap();
        assert_eq!(opened(&shelf, None).len(), 2);
        drop(opened(&shelf, Some(library())));
        numbers(&shelf, &[2]);
        assert!(names().contains(&"library-9".to_owned()));
    }

    #[test]
    fn what_the_user_has_changed_is_put_aside_and_opened_again() {
        let shelf = Shelf::at(folder("aside"));
        let calls = Arc::new(Mutex::new(0));
        let called = calls.clone();
        let opening = Opening::start(shelf.clone(), Some(library()), move || {
            *lock(&called) += 1;
        });
        let Outcome::Opened(mut first, Some(report)) = end(&opening) else {
            panic!("not imported");
        };
        assert!(!report.put_aside && report.sentences().len() == 2);
        change(&shelf, &mut first[0], "고친 이름");
        assert_eq!(shelf.kept(), []);

        let Outcome::Opened(second, Some(report)) = run(&shelf, Some(library())) else {
            panic!("not imported");
        };
        assert!(report.put_aside);
        assert_eq!(report.sentences()[2], PUT_ASIDE);
        // As long as it is shown, nobody can open it a second time.
        assert_eq!(shelf.kept(), []);
        assert!(first[0].writable().is_ok() && second[0].writable().is_ok());
        let before = *lock(&calls);
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);
        until("a call", || *lock(&calls) > before);
        let kept = shelf.kept().remove(0);
        assert_eq!((kept.number, kept.title()), (1, "삼엽충"));
        assert_eq!(kept.size(), "등 자료 2개, 표본 7개");
        assert_eq!(
            (kept.age(), Kept::all(1)),
            ("조금 전에 고침".into(), "따로 둔 자료 1개".into())
        );

        // One without changes goes, and nothing is put aside for it.
        let Outcome::Opened(third, Some(report)) = run(&shelf, Some(library())) else {
            panic!("not imported");
        };
        assert!(!report.put_aside);
        drop(second);
        numbers(&shelf, &[3, 1]);
        assert_eq!(shelf.kept().len(), 1);

        let again = |number| end(&Opening::again(shelf.clone(), number, || {}));
        let Outcome::Opened(mut sets, None) = again(1) else {
            panic!("not opened again");
        };
        assert_eq!(sets[0].entries[0].name, "고친 이름");
        assert!(picture(&sets) && shelf.kept().is_empty() && shelf.newer().is_none());
        drop(third);
        numbers(&shelf, &[4]);
        change(&shelf, &mut sets[0], "noch einer");
        assert!(matches!(again(1), Outcome::Failed(why) if why == "이 자료는 이제 없습니다."));
        drop(sets);
        assert_eq!(opened(&shelf, None)[0].entries[0].name, "noch einer");
        assert_eq!(shelf.numbers(), [4]);
    }

    #[test]
    fn a_kept_copy_stays_as_it_is_if_it_cannot_be_opened() {
        let folder = folder("not again");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        change(&shelf, &mut first[0], "고친 이름");
        drop(opened(&other, Some(library())));
        let again = |shelf: &Shelf| end(&Opening::again(shelf.clone(), 1, || {}));
        assert!(matches!(again(&other), Outcome::Failed(why) if why.contains("다른 창")));
        // Not even by the program itself.
        assert!(matches!(again(&shelf), Outcome::Failed(why) if why.contains("다른 창")));
        assert!(first[0].writable().is_ok());
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);

        let database = shelf.path(1).join("Modan3.db");
        let whole = fs::read(&database).unwrap();
        fs::write(&database, &whole[..whole.len() / 2]).unwrap();
        assert!(matches!(again(&other), Outcome::Failed(_)));
        assert_eq!(shelf.numbers(), [2, 1]);
        assert!(!shelf.part_path(3).exists() && !shelf.lock_path(3).exists());
        let kept = other.kept().remove(0);
        assert_eq!((kept.title(), &*kept.size()), ("읽을 수 없는 자료", ""));
        fs::write(&database, whole).unwrap();
        let stopped = other.open_again(1, &quiet(), || true);
        assert!(matches!(stopped, Err(Problem::Stopped)));
        assert_eq!(shelf.numbers(), [2, 1]);
        assert!(matches!(again(&other), Outcome::Opened(..)));
        assert_eq!(shelf.numbers()[0], 3);
    }

    /// Two windows: the first goes on with what the second has replaced.
    #[test]
    fn the_start_tells_of_later_changes_elsewhere() {
        let folder = folder("newer");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        change(&shelf, &mut first[0], "a");
        drop(opened(&other, Some(library())));
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);
        drop(opened(&other, None));
        assert_eq!((other.kept().len(), other.newer()), (1, None));

        // The other one is reached only through the list now.
        let Outcome::Opened(mut first, _) = end(&Opening::again(shelf.clone(), 1, || {})) else {
            panic!("not opened again");
        };
        drop(opened(&other, Some(library())));
        // Times of files can be the same if they are only a few milliseconds apart.
        std::thread::sleep(Duration::from_millis(50));
        change(&shelf, &mut first[0], "b");
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);
        drop(opened(&other, None));
        assert_eq!(other.newer(), Some(PUT_ASIDE));
        drop(opened(&other, Some(library())));
        assert_eq!(other.newer(), None);
    }

    #[test]
    fn a_kept_copy_says_how_large_and_how_old_it_is() {
        let hours = |hours: u64| Kept {
            number: 1,
            names: vec!["a".to_owned()],
            specimens: 1290,
            changed: Some(SystemTime::now() - Duration::from_secs(hours * 3600 + 1800)),
        };
        let ages = [0, 1, 23, 24, 47, 48].map(|h| hours(h).age());
        let expected = [
            "조금 전에 고침",
            "1시간 전에 고침",
            "23시간 전에 고침",
            "1일 전에 고침",
            "1일 전에 고침",
            "2일 전에 고침",
        ];
        assert_eq!(ages, expected);
        assert_eq!(hours(0).size(), "표본 1,290개");
        let later = Kept {
            changed: Some(SystemTime::now() + Duration::from_secs(9999)),
            ..hours(0)
        };
        assert_eq!(later.age(), "조금 전에 고침");

        // Without its database only the mark tells when.
        let empty = folder("no database");
        assert_eq!(Kept::read(1, &empty).age(), "");
        changed::mark(&empty, std::iter::empty()).unwrap();
        let kept = Kept::read(1, &empty);
        assert_eq!(kept.title(), "읽을 수 없는 자료");
        assert_eq!(kept.age(), "조금 전에 고침");
    }

    /// Nobody tells one program that another one has let go of a copy.
    #[test]
    fn a_copy_is_listed_as_soon_as_no_other_window_shows_it() {
        let folder = folder("let go");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        change(&shelf, &mut first[0], "a");
        let calls = Arc::new(Mutex::new(0));
        let called = calls.clone();
        let wake = move || *lock(&called) += 1;
        let opening = Opening::start(other.clone(), Some(library()), wake.clone());
        let Outcome::Opened(mut second, Some(report)) = end(&opening) else {
            panic!("not imported");
        };
        assert!(report.put_aside);
        let numbers =
            |shelf: &Shelf| -> Vec<u32> { shelf.kept().iter().map(|k| k.number).collect() };
        std::thread::sleep(Duration::from_millis(500));
        assert!(numbers(&other).is_empty());
        let before = *lock(&calls);
        drop(first);
        until("the first copy", || numbers(&other) == [1]);
        until("a call", || *lock(&calls) > before);

        // It is changed only after this one has looked, and here the first program is the other one.
        let third = end(&Opening::again(shelf.clone(), 1, || {}));
        assert!(matches!(third, Outcome::Opened(..)), "{third:?}");
        assert!(numbers(&shelf).is_empty());
        change(&other, &mut second[0], "b");
        drop(second);
        until("the second copy", || numbers(&shelf) == [2]);
        // Nobody else shows anything, so there is nothing to wait for.
        until("an end of looking", || {
            !lock(&shelf.aside.elsewhere).watched
        });
    }

    /// The first one to open a copy changes it, whatever becomes of the others.
    #[test]
    fn only_one_window_changes_a_copy() {
        let folder = folder("two windows");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        let mut second = opened(&other, None);
        assert_eq!(second[0].writable(), Err(crate::ELSEWHERE));
        assert_eq!(second[0].saving(), Saving::Elsewhere);
        assert!(crate::explanation(second.first()).starts_with(crate::ELSEWHERE));
        assert!(crate::explanation(first.first()).starts_with("Modan2의 원본은"));
        let mut ledger = Ledger::default();
        let name = |name| Change::fill(name, &[0], &[Field::Name]);
        let why = ledger.change(&mut second[0], name("x")).unwrap_err();
        assert_eq!(why, crate::ELSEWHERE);
        assert!(ledger.back(&mut second[0], false).is_err());
        let entry = &second[0].entries[0];
        assert!(entry.name != "x" && ledger.next(false).is_none());
        let kept = second[0].keep_marks(0, &entry.landmarks, &entry.traces);
        assert!(kept.is_err() && second[0].keep_counts(&[5, 5]).is_err());

        change(&shelf, &mut first[0], "a");
        drop(first);
        until("an end", || !shelf.office.writes(1, false));
        // Nobody takes over, but the next one who opens it can change it.
        assert_eq!(second[0].writable(), Err(crate::ELSEWHERE));
        let mut third = opened(&shelf, None);
        assert_eq!(third[0].entries[0].name, "a");
        change(&shelf, &mut third[0], "b");
        assert_eq!(opened(&other, None)[0].entries[0].name, "b");
    }

    /// Another name for a folder. On Windows something else may still look at what is in it.
    fn rename(old: &Path, new: &Path) {
        until("another name", || fs::rename(old, new).is_ok());
    }

    fn locks(shelf: &Shelf, number: u32) -> [bool; 2] {
        [shelf.lock_path(number), shelf.writer_path(number)].map(|path| path.exists())
    }

    /// The locks lie beside the copy, so they are still there.
    #[test]
    fn a_copy_that_was_away_still_belongs_to_the_same_window() {
        let folder = folder("away");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        let [here, away] = [shelf.path(1), folder.join("away")];
        rename(&here, &away);
        let name = Change::fill("a", &[0], &[Field::Name]);
        let mut ledger = Ledger::default();
        ledger.change(&mut first[0], name).unwrap().unwrap();
        until("a notice", || shelf.trouble().is_some());
        assert_eq!(locks(&shelf, 1), [true, true]);

        rename(&away, &here);
        assert_eq!(opened(&other, None)[0].writable(), Err(crate::ELSEWHERE));
        drop(opened(&other, Some(library())));
        shelf.wait(Duration::from_secs(60)).unwrap();
        assert!(picture(&first) && first[0].writable().is_ok());
        assert_eq!(shelf.numbers(), [2, 1]);
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);
    }

    #[test]
    fn nobody_removes_the_locks_of_another_window() {
        let folder = folder("others' locks");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let first = opened(&shelf, Some(library()));
        let shown = other.keep(1);
        let [here, away] = [shelf.path(1), folder.join("away")];
        rename(&here, &away);
        // A window that only showed the copy ends, and another one tidies up.
        drop(shown);
        assert_eq!(locks(&shelf, 1), [true, true]);
        #[cfg(unix)]
        for path in [shelf.lock_path(1), shelf.writer_path(1)] {
            age(&path);
        }
        other.tidy();
        assert_eq!(locks(&shelf, 1), [true, true]);
        rename(&away, &here);
        assert_eq!(opened(&other, None)[0].writable(), Err(crate::ELSEWHERE));
        assert!(first[0].writable().is_ok());
    }

    /// The user has removed everything by hand while the program showed it.
    #[cfg(unix)]
    #[test]
    fn a_number_is_not_used_again_while_its_keeper_lives() {
        let shelf = Shelf::at(folder("by hand"));
        let mut first = opened(&shelf, Some(library()));
        fs::remove_dir_all(shelf.path(1)).unwrap();
        fs::remove_file(shelf.lock_path(1)).unwrap();
        fs::remove_file(shelf.writer_path(1)).unwrap();

        let opening = Opening::start(shelf.clone(), Some(library()), || {});
        until("a copy", || !shelf.numbers().is_empty());
        opening.stop();
        let mut end = None;
        for _ in 0..1000 {
            end = end.or_else(|| opening.finished());
            std::thread::sleep(Duration::from_millis(5));
            if end.is_some() {
                break;
            }
        }
        assert!(matches!(end, Some(Outcome::Stopped)), "{end:?}");
        assert_eq!(shelf.numbers(), [0; 0]);

        let mut second = opened(&shelf, Some(library()));
        let name = |name| Change::fill(name, &[0], &[Field::Name]);
        let mut ledger = Ledger::default();
        ledger.change(&mut second[0], name("b")).unwrap().unwrap();
        until("a name", || second[0].saving() == Saving::Saved);
        ledger.change(&mut first[0], name("a")).unwrap().unwrap();
        until("a notice", || shelf.trouble().is_some());
        // There is no other program.
        let why = shelf.trouble().unwrap();
        assert!(why.contains("폴더를 찾을 수 없습니다"), "{why}");
        shelf.give_up();
    }

    #[test]
    fn what_was_put_aside_can_be_reached_if_the_last_copy_cannot_be_opened() {
        let folder = folder("unreadable");
        let shelf = Shelf::at(folder.clone());
        let mut first = opened(&shelf, Some(library()));
        change(&shelf, &mut first[0], "a");
        drop(opened(&shelf, Some(library())));
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);
        until("an end", || {
            !shelf.office.writes(1, false) && !shelf.office.writes(2, false)
        });
        let database = shelf.path(2).join("Modan3.db");
        let damaged = || fs::write(&database, "no database").unwrap();
        let missing = || fs::remove_file(&database).unwrap();
        for harm in [&damaged as &dyn Fn(), &missing] {
            harm();
            let shelf = Shelf::at(folder.clone());
            assert!(matches!(run(&shelf, None), Outcome::Failed(_)));
            assert_eq!(shelf.kept().len(), 1);
            assert_eq!(shelf.newer(), Some(PUT_ASIDE));
            assert_eq!(shelf.numbers(), [2, 1]);
        }
    }

    /// A shelf with the copy of a version up to alpha.5.
    fn earlier(name: &str) -> Shelf {
        let shelf = Shelf::at(folder(name));
        let mut library = Library::create(&shelf.folder().join("library-1")).unwrap();
        library
            .import_modan2(&fixture("modan2_first.db"), None, |_, _| {
                ControlFlow::Continue(())
            })
            .unwrap();
        shelf
    }

    /// An import that was killed before the old copy was taken over.
    #[test]
    fn an_earlier_copy_is_found_beside_an_unfinished_import() {
        let shelf = earlier("beside");
        fs::create_dir(shelf.part_path(1)).unwrap();
        assert_eq!(opened(&shelf, None).len(), 1);
        assert_eq!(shelf.numbers(), [2]);
        assert!(!shelf.folder().join("library-1").exists());
    }

    #[test]
    fn an_earlier_copy_is_found_while_another_program_takes_it_over() {
        let shelf = earlier("both");
        let other = lock_file(&shelf.folder().join("library-1.lock")).unwrap();
        other.try_lock().unwrap();
        let opening = Opening::start(shelf.clone(), None, || {});
        std::thread::sleep(Duration::from_millis(200));
        drop(other);
        assert!(matches!(end(&opening), Outcome::Opened(sets, None) if sets.len() == 1));
    }

    #[cfg(unix)]
    #[test]
    fn an_earlier_copy_that_cannot_be_taken_over_is_not_nothing() {
        use std::os::unix::fs::PermissionsExt;

        let shelf = earlier("rights");
        let rights = |mode| {
            fs::set_permissions(shelf.folder(), fs::Permissions::from_mode(mode)).unwrap();
        };
        rights(0o555);
        // Nothing keeps an administrator from writing.
        let refused = fs::write(shelf.folder().join("x"), "").is_err();
        let end = run(&shelf, None);
        rights(0o755);
        if refused {
            assert!(matches!(end, Outcome::Failed(why) if why.contains("쓸 수 없습니다")));
            assert_eq!(opened(&shelf, None).len(), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_is_not_nothing() {
        use std::os::unix::fs::PermissionsExt;

        let shelf = Shelf::at(folder("unreadable folder"));
        let mut sets = opened(&shelf, Some(library()));
        change(&shelf, &mut sets[0], "a");
        drop(sets);
        until("an end", || !shelf.office.writes(1, false));
        let rights = |mode| {
            fs::set_permissions(shelf.folder(), fs::Permissions::from_mode(mode)).unwrap();
        };
        // Something new could still be made in it.
        rights(0o300);
        // Nothing keeps an administrator from reading.
        let refused = fs::read_dir(shelf.folder()).is_err();
        let ends = [None, Some(library())].map(|database| run(&shelf, database));
        rights(0o755);
        if refused {
            for end in ends {
                assert!(matches!(end, Outcome::Failed(why) if why.contains("읽을 수 없습니다")));
            }
            assert_eq!(shelf.numbers(), [1]);
            assert_eq!(opened(&shelf, None)[0].entries[0].name, "a");
        }
    }

    #[test]
    fn what_is_on_the_screen_with_changes_counts_as_put_aside() {
        let folder = folder("on the screen");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let put_aside = |shelf: &Shelf| match run(shelf, Some(library())) {
            Outcome::Opened(sets, Some(report)) => (sets, report.put_aside),
            other => panic!("{other:?}"),
        };
        let mut first = opened(&shelf, Some(library()));
        change(&shelf, &mut first[0], "a");
        // The last copy is one that somebody else has made.
        drop(opened(&other, Some(library())));
        let (mut second, told) = put_aside(&shelf);
        assert!(told);
        drop(first);
        until("a kept copy", || shelf.kept().len() == 1);

        // A change that could not be written yet.
        let number = shelf.numbers()[0];
        let no_mark = shelf.path(number).join("changed.part");
        fs::create_dir(&no_mark).unwrap();
        let name = Change::fill("b", &[0], &[Field::Name]);
        Ledger::default().change(&mut second[0], name).unwrap();
        let (third, told) = put_aside(&shelf);
        assert!(told);
        drop(second);
        fs::remove_dir(&no_mark).unwrap();
        shelf.wait(Duration::from_secs(60)).unwrap();
        until("two kept copies", || shelf.kept().len() == 2);
        let (_, told) = put_aside(&shelf);
        assert!(!told);
        drop(third);
    }

    #[test]
    fn of_two_imports_the_one_that_ends_last_counts() {
        let folder = folder("two imports");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut meanwhile = true;
        let (sets, _, number) = shelf
            .import(&library(), &quiet(), |_, _| {
                if std::mem::take(&mut meanwhile) {
                    drop(opened(&other, Some(fixture("modan2_first.db"))));
                }
                ControlFlow::Continue(())
            })
            .unwrap();
        assert!(picture(&sets) && shelf.numbers()[0] == number);
        shelf.tidy();
        drop(sets);
        numbers(&shelf, &[number]);
        assert_eq!(opened(&shelf, None).len(), 2);
        // Nothing is left of the number that it had at first.
        until("only its own locks", || {
            fs::read_dir(shelf.folder()).unwrap().count() == 3
        });
    }

    /// Numbers are taken and given back by several programs at once.
    #[test]
    fn whoever_has_a_number_has_its_locks() {
        let folder = folder("numbers");
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    let shelf = Shelf::at(folder.clone());
                    for _ in 0..500 {
                        let new = shelf.reserve().unwrap();
                        let number = new.locks.number;
                        assert!(new.locks.may_write());
                        std::thread::yield_now();
                        assert_eq!(locks(&shelf, number), [true, true], "{number}");
                        let other = shelf.keep(number).unwrap().map(|mut other| {
                            other.write_alone();
                            other.may_write()
                        });
                        assert_eq!(other, Some(false), "{number}");
                    }
                });
            }
        });
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 0);
    }

    /// Restored from a medium that can only be read, or made by somebody else.
    #[cfg(unix)]
    #[test]
    fn a_lock_that_can_only_be_read_is_one() {
        use std::os::unix::fs::PermissionsExt;

        let folder = folder("read-only locks");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let first = opened(&shelf, Some(library()));
        for path in [shelf.lock_path(1), shelf.writer_path(1)] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o444)).unwrap();
        }
        assert_eq!(opened(&other, None)[0].writable(), Err(crate::ELSEWHERE));
        assert!(other.alone(1).is_none());
        drop(first);
        until("an end", || !shelf.office.writes(1, false));
        assert!(opened(&other, None)[0].writable().is_ok());
    }

    /// Whether somebody else has it cannot be told, so nothing is written until it can.
    #[cfg(unix)]
    #[test]
    fn a_lock_that_cannot_be_opened_is_asked_for_again() {
        let folder = folder("no lock");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        drop(opened(&shelf, Some(library())));
        until("an end", || !shelf.office.writes(1, false));
        let nowhere = folder.join("nowhere/lock");
        let _ = fs::remove_file(shelf.writer_path(1));
        std::os::unix::fs::symlink(&nowhere, shelf.writer_path(1)).unwrap();
        let mut sets = opened(&shelf, None);
        let name = Change::fill("a", &[0], &[Field::Name]);
        Ledger::default().change(&mut sets[0], name).unwrap();
        until("a notice", || shelf.trouble().is_some());
        assert!(!changed::is_changed(&shelf.path(1)));
        fs::create_dir(folder.join("nowhere")).unwrap();
        shelf.wait(Duration::from_secs(60)).unwrap();
        assert_eq!(opened(&other, None)[0].writable(), Err(crate::ELSEWHERE));
    }

    /// Somebody closes the program and starts it again at once.
    #[test]
    fn a_start_waits_for_a_window_that_is_just_ending() {
        let folder = folder("ending");
        let [shelf, other] = [0, 1].map(|_| Shelf::at(folder.clone()));
        let mut first = opened(&shelf, Some(library()));
        // Before the other one begins: it does not wait for long, and a disk can be slow.
        change(&shelf, &mut first[0], "a");
        let opening = Opening::start(other.clone(), None, || {});
        std::thread::sleep(Duration::from_millis(300));
        drop(first);
        let Outcome::Opened(second, None) = end(&opening) else {
            panic!("not opened");
        };
        assert_eq!(second[0].entries[0].name, "a");
        assert!(second[0].writable().is_ok());
    }

    /// A window may have a lock of its own that it needs for `wake` and also holds when it stops.
    #[test]
    fn nothing_is_locked_while_the_window_is_woken() {
        let shelf = Shelf::at(folder("woken"));
        let (inside, woken) = channel();
        let (go_on, waiting) = channel::<()>();
        let window = Mutex::new((inside, waiting));
        let there = shelf.clone();
        let opening = Opening::start(shelf.clone(), Some(library()), move || {
            // The last call, when the copy has its name.
            if !there.numbers().is_empty() {
                let window = lock(&window);
                let _ = window.0.send(());
                let _ = window.1.recv_timeout(Duration::from_secs(10));
            }
        });
        woken.recv().unwrap();
        let start = std::time::Instant::now();
        opening.stop();
        assert!(start.elapsed() < Duration::from_secs(5));
        drop(go_on);
        assert!(matches!(end(&opening), Outcome::Stopped));
    }
}
