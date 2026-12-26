//! Whatever the user changes in a copy on the shelf is written into its database at once, in the order
//! in which it was done and by a thread of its own. The windows only say what is different now:
//! for tables [`crate::Ledger`] does it, for the rest there are [`Set::keep_marks`] and
//! [`Set::keep_counts`]. All that the user reads about saving is here as well.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use modan3_core::Error;
use modan3_core::curve::MAX_SEMI_LANDMARKS;
use modan3_core::identity::APP_NAME;
use modan3_core::library::{
    CurveDef, LandmarkId, LandmarkValue, Library, SpecimenId, Trace, Variable,
};
use modan3_core::shape::Points;

use crate::read::{Rows, Shape, mark};
use crate::shelf::{Locks, Shelf};
use crate::table::Edit;
use crate::{Field, Mark, Set, changed};

/// A landmark that is dragged is written when it has rested for so long,
const REST: Duration = Duration::from_millis(200);
/// and at the latest so long after it was written last.
const LONGEST: Duration = Duration::from_secs(1);
/// Between a failure and the next try. The last one counts for all that follow.
const PAUSES: [Duration; 5] = [
    Duration::from_millis(200),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(5),
];
/// Nobody needs to know about writing that is faster,
const SLOW: Duration = Duration::from_millis(500);
/// or about a failure that has passed by then.
const LASTING: Duration = Duration::from_secs(1);

/// Where the user wants to change something in a copy that another window changes.
pub const ELSEWHERE: &str = "다른 창에서 고치고 있는 자료입니다.";
/// The same where there is little room.
pub const ELSEWHERE_SHORT: &str = "다른 창에서 고치는 중";
/// The question when the window closes, above what [`Shelf::unsaved`] says.
pub const UNSAVED: &str = "아직 저장하지 못한 것이 있습니다.";
const GIVEN_UP: &str = "프로그램을 닫는 중입니다.";
const UNFIT: &str = "자료와 맞지 않는 점이라 저장할 수 없습니다.";

pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

/// How the changes of a set are doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saving {
    /// Nothing of this set is kept: it is invented, or a model that was opened by itself.
    NotKept,
    /// Another window changes the copy, and this one only shows it.
    Elsewhere,
    /// Nothing was changed since it was opened.
    Untouched,
    Saved,
    /// For so long already.
    Writing(Duration),
    /// It is tried again and again.
    Failed,
}

impl Saving {
    /// For the bar at the top. Nothing if there is nothing to say.
    pub fn words(self) -> Option<&'static str> {
        match self {
            Self::NotKept => Some("저장하지 않는 자료"),
            Self::Elsewhere | Self::Untouched => None,
            Self::Writing(time) if time >= SLOW => Some("저장하는 중"),
            Self::Saved | Self::Writing(_) => Some("저장됨"),
            Self::Failed => Some("저장하지 못함"),
        }
    }
}

/// What to say under the button that opens libraries. `shown` is any set of the copy that is on
/// the screen, if there is one.
pub fn explanation(shown: Option<&Set>) -> &'static str {
    match shown.map(Set::saving) {
        Some(Saving::Elsewhere) => {
            "다른 창에서 고치고 있는 자료입니다. 그 창을 닫고 이 창을 다시 열면 여기서 고칠 수 \
             있습니다."
        }
        _ => "Modan2의 원본은 바꾸지 않습니다. 고친 것은 여기의 복사본에 바로 저장합니다.",
    }
}

/// For the thread of the window. None of these waits for the disk.
impl Set {
    /// Whether anything in this set may be changed, or why not, for the user. Ask before you let
    /// a change begin: everything that changes a set refuses with the same words.
    pub fn writable(&self) -> Result<(), &'static str> {
        match self.kept.as_ref().map(|place| &place.copy.desk) {
            Some(None) => Err(ELSEWHERE),
            Some(Some(desk)) if desk.lock().given_up => Err(GIVEN_UP),
            _ => Ok(()),
        }
    }

    /// Cheap enough for every frame. What it says also changes with time, see
    /// [`Shelf::look_again`].
    pub fn saving(&self) -> Saving {
        match (&self.kept, self.desk()) {
            (None, _) => Saving::NotKept,
            (_, None) => Saving::Elsewhere,
            (_, Some((desk, set))) => desk.saving(set),
        }
    }

    /// Call it after every change of the landmarks or curves of a specimen, also when it is taken
    /// back and in every frame of a drag, with all of them as they are now. It does not matter
    /// what [`Set::entries`] holds. Nothing happens if that is what is kept already, or in a set
    /// that is not kept.
    ///
    /// An error is for the user, and then nothing of this call is kept: the set cannot be
    /// changed here, or there are not as many landmarks, curves or points as there have to be.
    pub fn keep_marks(
        &self,
        entry: usize,
        landmarks: &[Mark],
        traces: &[Vec<[f64; 2]>],
    ) -> Result<(), String> {
        self.writable()?;
        let Some((desk, set)) = self.desk() else {
            return Ok(());
        };
        let mut state = desk.lock();
        let given = &mut state.sets[set];
        let Some(shape) = given.shape(entry, landmarks, traces) else {
            return Err(desk.refused(state, set, Some(entry)));
        };
        if *given.shapes[entry] != shape {
            let shape = Arc::new(shape);
            given.shapes[entry] = shape.clone();
            desk.hand_in(state, set, What::Shape(entry, shape));
        }
        Ok(())
    }

    /// The same for the numbers of semi-landmarks, one for each of [`Set::curves`]. Those of
    /// closed curves do not count.
    pub fn keep_counts(&self, counts: &[usize]) -> Result<(), String> {
        self.writable()?;
        let Some((desk, set)) = self.desk() else {
            return Ok(());
        };
        let mut state = desk.lock();
        let given = &mut state.sets[set];
        let as_many = counts.len() == given.counts.len();
        let open = given.counts.iter().zip(counts);
        let counts: Vec<Option<usize>> = open.map(|(old, new)| old.map(|_| *new)).collect();
        let possible = |n: &usize| (2..=MAX_SEMI_LANDMARKS).contains(n);
        if !as_many || !counts.iter().flatten().all(possible) {
            return Err(desk.refused(state, set, None));
        }
        if given.counts != counts {
            given.counts.clone_from(&counts);
            desk.hand_in(state, set, What::Counts(counts));
        }
        Ok(())
    }

    /// For the ledger, after a change of the table.
    pub(crate) fn keep_table(&self, edit: impl FnOnce(&Self) -> Edit) {
        if let Some((desk, set)) = self.desk() {
            desk.hand_in(desk.lock(), set, What::Table(edit(self)));
        }
    }

    fn desk(&self) -> Option<(&Desk, usize)> {
        let place = self.kept.as_ref()?;
        Some((place.copy.desk.as_ref()?, place.index))
    }
}

/// For all copies in which this program has changed something, also those that it does not show any
/// more. For the thread of the window, and only [`Shelf::wait`] takes its time.
impl Shelf {
    /// The notice that something could not be written for a while. It goes when this is `None`
    /// again.
    pub fn trouble(&self) -> Option<String> {
        let why = self.desks().iter().find_map(|desk| desk.trouble())?;
        Some(format!(
            "고친 것을 저장하지 못했습니다. {why} 다시 해 보고 있습니다."
        ))
    }

    /// The notice that something can never be written, since what it belongs to is gone from the
    /// database. It stays until [`Shelf::forget_left_out`].
    pub fn left_out(&self) -> Option<String> {
        let count = self.office.left_out.load(Ordering::Relaxed);
        (count > 0).then(|| format!("고친 것 {count}건은 저장할 수 없어 뺐습니다."))
    }

    /// The user has closed that notice.
    pub fn forget_left_out(&self) {
        self.office.left_out.store(0, Ordering::Relaxed);
    }

    /// When to ask for [`Set::saving`] and [`Shelf::trouble`] again even if nothing calls
    /// `wake` before: writing takes long only after a while, and a failure is told only then.
    pub fn look_again(&self) -> Option<Duration> {
        self.desks().iter().filter_map(|d| d.look_again()).min()
    }

    /// Tries at once to write what is waiting: Ctrl+S, and "다시 해 보기".
    pub fn retry(&self) {
        self.desks().iter().for_each(|desk| desk.hurry());
    }

    /// Why something is still not written, for the question when the window closes. `None` if
    /// everything is.
    pub fn unsaved(&self) -> Option<String> {
        let mut why = None;
        for desk in self.desks() {
            let state = desk.lock();
            if let Some(reason) = &state.failure {
                return Some(reason.words());
            }
            if !state.waiting.is_empty() {
                why = Some("저장하는 데 시간이 걸리고 있습니다.".to_owned());
            }
        }
        why
    }

    /// Writes everything at once and waits for that, but not longer than `most`. An error is what
    /// [`Shelf::unsaved`] says. Call it when the window is about to close and the text in hand has
    /// gone in.
    pub fn wait(&self, most: Duration) -> Result<(), String> {
        let end = Instant::now() + most;
        self.retry();
        for desk in self.desks() {
            let left = end.saturating_duration_since(Instant::now());
            let state = desk.lock();
            let waiting = |state: &mut State| !state.waiting.is_empty();
            drop(desk.bell.wait_timeout_while(state, left, waiting));
        }
        self.unsaved().map_or(Ok(()), Err)
    }

    /// "저장하지 않고 닫기": what is not written yet is lost, and nothing can be changed any more.
    /// The program has to end now.
    pub fn give_up(&self) {
        for desk in self.desks() {
            let mut state = desk.lock();
            state.given_up = true;
            state.waiting.clear();
            state.failure = None;
            state.since = None;
            drop(state);
            desk.bell.notify_all();
        }
    }

    fn desks(&self) -> Vec<Arc<Desk>> {
        lock(&self.office.desks).clone()
    }
}

/// What the copies of a shelf have in common, as far as this program shows them.
#[derive(Default)]
pub(crate) struct Office {
    /// One for each copy that may be changed here, until everything is written and no window shows
    /// it any more.
    desks: Mutex<Vec<Arc<Desk>>>,
    left_out: Arc<AtomicUsize>,
}

impl Office {
    /// Whether this program changes a copy, or still writes what was changed. With `closed` only
    /// if no window shows it any more.
    pub fn writes(&self, number: u32, closed: bool) -> bool {
        let is = |d: &Arc<Desk>| d.number == number && (!closed || d.lock().closed);
        lock(&self.desks).iter().any(is)
    }

    /// Why this program cannot write into a copy, if that has lasted for a while.
    pub fn trouble(&self, number: u32) -> Option<String> {
        let desks = lock(&self.desks);
        desks.iter().find(|d| d.number == number)?.trouble()
    }

    /// Whether this program shows a copy in which something was changed, now or earlier.
    pub fn shows_changes(&self) -> bool {
        let is = |state: &State| !state.closed && (state.changed || !state.waiting.is_empty());
        lock(&self.desks).iter().any(|d| is(&d.lock()))
    }
}

/// Where a set lies: the copy, which all sets of it share, and which of its sets it is.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    copy: Arc<InUse>,
    index: usize,
}

/// A copy that this program shows, from the first set of it to the last.
struct InUse {
    /// `None` if another window changes the copy. Otherwise the keeper has the locks.
    desk: Option<Arc<Desk>>,
    locks: Option<Locks>,
}

impl fmt::Debug for InUse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InUse").finish_non_exhaustive()
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        if let Some(desk) = &self.desk {
            desk.lock().closed = true;
            desk.hurry();
        }
        if let Some(locks) = self.locks.take() {
            // There may be thousands of files to remove, and this may be the thread of the window.
            let _ = std::thread::Builder::new().spawn(move || locks.let_go());
        }
    }
}

/// Gives the sets of a copy their places, and the copy a keeper if it may be changed here.
/// `folder` is where the copy is from now on.
pub(crate) fn start(
    sets: &mut [Set],
    rows: Vec<Rows>,
    folder: PathBuf,
    locks: Locks,
    wake: &Wake,
) -> std::io::Result<()> {
    let copy = if locks.may_write() {
        let office = locks.shelf().office.clone();
        let left_out = office.left_out.clone();
        let desk = Arc::new(Desk::new(locks.number(), &rows, left_out, wake.clone()));
        desk.lock().changed = changed::is_changed(&folder);
        let keeper = Keeper {
            desk: desk.clone(),
            folder,
            sets: rows,
            library: None,
            marked: false,
            unsure: locks.unsure(),
            doubtful: HashSet::new(),
            locks,
        };
        lock(&office.desks).push(desk.clone());
        let started = std::thread::Builder::new().spawn(move || keeper.run());
        if let Err(e) = started {
            lock(&office.desks).retain(|d| !Arc::ptr_eq(d, &desk));
            return Err(e);
        }
        InUse {
            desk: Some(desk),
            locks: None,
        }
    } else {
        InUse {
            desk: None,
            locks: Some(locks),
        }
    };
    let copy = Arc::new(copy);
    for (index, set) in sets.iter_mut().enumerate() {
        let copy = copy.clone();
        set.kept = Some(Place { copy, index });
    }
    Ok(())
}

/// Between the window, which puts there what has changed, and the keeper, which writes it.
struct Desk {
    number: u32,
    /// Never locked while anything is read or written.
    state: Mutex<State>,
    /// Rings whenever something in `state` changes.
    bell: Condvar,
    left_out: Arc<AtomicUsize>,
    wake: Wake,
    #[cfg(test)]
    faults: Mutex<VecDeque<(tests::When, Error)>>,
}

#[derive(Default)]
struct State {
    sets: Vec<Given>,
    /// In the order in which it was done. What is being written stays the first until it is.
    waiting: VecDeque<Job>,
    /// The first one is being written at this moment.
    busy: bool,
    /// Since when something is being written that should be there already.
    since: Option<Instant>,
    /// Why the first one could not be written.
    failure: Option<Reason>,
    failures: usize,
    next_try: Option<Instant>,
    /// Somebody wants another try, whatever comes of the present one.
    hurried: bool,
    /// The copy has its mark, see [`changed::mark`].
    changed: bool,
    /// No window shows the copy any more.
    closed: bool,
    given_up: bool,
}

struct Job {
    set: usize,
    what: Arc<What>,
    first: Instant,
    due: Instant,
}

enum What {
    Table(Edit),
    /// Everything that is recorded of the shape of a specimen.
    Shape(usize, Arc<Shape>),
    Counts(Vec<Option<usize>>),
}

/// A set as the window has given it last. The keeper has its own, since not all of that is in the
/// database yet.
struct Given {
    dimension: usize,
    /// How many landmarks every specimen has. `None` if everyone may have more.
    landmarks: Option<usize>,
    /// As they were when the copy was opened.
    read: Vec<Arc<Shape>>,
    shapes: Vec<Arc<Shape>>,
    counts: Vec<Option<usize>>,
    touched: bool,
    /// Specimens for which something was given that does not fit, or `None` for the counts.
    refused: HashSet<Option<usize>>,
}

/// Why nothing can be written at the moment.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reason {
    Full,
    Busy,
    Gone,
    Other(String),
}

impl Reason {
    fn words(&self) -> String {
        match self {
            Self::Full => "디스크에 빈 자리가 없습니다.".to_owned(),
            Self::Busy => "다른 프로그램이 자료 파일을 쓰고 있습니다.".to_owned(),
            Self::Gone => "자료가 있는 폴더를 찾을 수 없습니다.".to_owned(),
            Self::Other(why) => format!("자료 폴더에 쓰지 못했습니다. ({why})"),
        }
    }

    /// `copy` is the folder in which it happened.
    fn of(error: &Error, copy: &Path) -> Self {
        match error {
            Error::Busy => Self::Busy,
            // The core library has no other sign of it, and SQLite never translates this.
            Error::Database(why) if why.contains("disk is full") => Self::Full,
            _ if is_away(copy) => Self::Gone,
            Error::Database(why) => Self::Other(why.clone()),
            other => Self::Other(other.to_string()),
        }
    }

    fn of_file(error: &std::io::Error, copy: &Path) -> Self {
        match error.kind() {
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::Full,
            _ if is_away(copy) => Self::Gone,
            _ => Self::Other(error.to_string()),
        }
    }
}

/// Whether a copy cannot be found. One that may not be looked at is there.
fn is_away(copy: &Path) -> bool {
    match database(copy).metadata() {
        Ok(there) => !there.is_file(),
        Err(e) => e.kind() != ErrorKind::PermissionDenied,
    }
}

fn database(copy: &Path) -> PathBuf {
    copy.join(format!("{APP_NAME}.db"))
}

impl State {
    fn lasting(&self) -> bool {
        self.since.is_some_and(|since| since.elapsed() >= LASTING)
    }
}

impl Given {
    fn of(rows: &Rows) -> Self {
        Self {
            dimension: rows.dimension,
            landmarks: (!rows.free).then_some(rows.landmarks.len()),
            read: rows.shapes.clone(),
            shapes: rows.shapes.clone(),
            counts: rows.counts.clone(),
            touched: false,
            refused: HashSet::new(),
        }
    }

    /// What a window shows of a specimen, as it is recorded. What was not changed, or was changed
    /// back, is what was read, with all that the window does not know. `None` if it does not fit.
    fn shape(&self, entry: usize, marks: &[Mark], traces: &[Vec<[f64; 2]>]) -> Option<Shape> {
        let read = self.read.get(entry)?;
        if self.landmarks.is_some_and(|n| n != marks.len()) || traces.len() != read.traces.len() {
            return None;
        }
        let landmark = |(i, shown): (usize, &Mark)| {
            Some(match shown {
                Mark::Open => None,
                Mark::At(at) if at.iter().all(|c| c.is_finite()) => {
                    Some(LandmarkValue::At(at[..self.dimension].to_vec()))
                }
                Mark::At(_) => return None,
                // One of its coordinates may be known.
                Mark::Absent => {
                    let known = read.landmarks.get(i).cloned().flatten();
                    let known = known.filter(|k| mark(k) == Mark::Absent);
                    Some(known.unwrap_or(LandmarkValue::Missing(vec![None; self.dimension])))
                }
            })
        };
        let trace = |(points, read): (&Vec<[f64; 2]>, &Option<Trace>)| {
            if points.len() != read.as_ref().map_or(0, |t| t.points.len()) {
                return None;
            }
            let Some(read) = read else {
                return Some(None);
            };
            let points = points.concat();
            if points == read.points.coords() {
                return Some(Some(read.clone()));
            }
            // The clicks of the user led to the points as they were.
            Some(Some(Trace {
                points: Points::new(2, points).ok()?,
                anchors: None,
            }))
        };
        let landmarks = marks.iter().enumerate().map(landmark);
        let traces = traces.iter().zip(&read.traces).map(trace);
        let mut shape = Shape {
            landmarks: landmarks.collect::<Option<_>>()?,
            traces: traces.collect::<Option<_>>()?,
        };
        if self.landmarks.is_none() {
            shape.trim();
        }
        Some(shape)
    }
}

/// For the window.
impl Desk {
    fn new(number: u32, rows: &[Rows], left_out: Arc<AtomicUsize>, wake: Wake) -> Self {
        Self {
            number,
            state: Mutex::new(State {
                sets: rows.iter().map(Given::of).collect(),
                ..State::default()
            }),
            bell: Condvar::new(),
            left_out,
            wake,
            #[cfg(test)]
            faults: Mutex::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    fn hand_in(&self, mut state: MutexGuard<'_, State>, set: usize, what: What) {
        let now = Instant::now();
        state.sets[set].touched = true;
        let what = Arc::new(what);
        let own = usize::from(state.busy);
        let last = state.waiting.iter_mut().skip(own).last();
        let same = |job: &&mut Job| match (&*job.what, &*what) {
            (What::Shape(a, _), What::Shape(b, _)) => job.set == set && a == b,
            (What::Counts(_), What::Counts(_)) => job.set == set,
            _ => false,
        };
        if let Some(job) = last.filter(same) {
            job.what = what;
            job.due = (now + REST).min(job.first + LONGEST);
        } else {
            // Nothing overtakes what was done before.
            if let Some(job) = state.waiting.back_mut() {
                job.due = now;
            }
            let rest = match *what {
                What::Table(_) => Duration::ZERO,
                What::Shape(..) | What::Counts(_) => REST,
            };
            state.waiting.push_back(Job {
                set,
                what,
                first: now,
                due: now + rest,
            });
        }
        drop(state);
        self.bell.notify_all();
    }

    /// Something that does not fit is a fault of the window. It is told as left out as well, once,
    /// in case nobody looks at the error.
    fn refused(
        &self,
        mut state: MutexGuard<'_, State>,
        set: usize,
        entry: Option<usize>,
    ) -> String {
        if state.sets[set].refused.insert(entry) {
            self.left_out.fetch_add(1, Ordering::Relaxed);
        }
        UNFIT.to_owned()
    }

    fn saving(&self, set: usize) -> Saving {
        let state = self.lock();
        if !state.sets[set].touched {
            Saving::Untouched
        } else if !state.waiting.iter().any(|job| job.set == set) {
            Saving::Saved
        } else if state.failure.is_some() && state.lasting() {
            Saving::Failed
        } else {
            let time = state.since.map(|since| since.elapsed());
            Saving::Writing(time.unwrap_or_default())
        }
    }

    fn trouble(&self) -> Option<String> {
        let state = self.lock();
        let why = state.failure.as_ref().filter(|_| state.lasting());
        why.map(Reason::words)
    }

    /// See [`Shelf::look_again`].
    fn look_again(&self) -> Option<Duration> {
        let state = self.lock();
        let now = Instant::now();
        // Nothing calls `wake` when writing begins, and what was dragged rests a little before.
        let begins = || state.waiting.front().map(|job| job.due.max(now));
        let since = state.since.or_else(begins)?;
        let left = [SLOW, LASTING].map(|end| (since + end).checked_duration_since(now));
        left.into_iter().flatten().min()
    }

    /// Whatever is waiting is due now.
    fn hurry(&self) {
        let mut state = self.lock();
        let now = Instant::now();
        state.hurried = true;
        state.next_try = Some(now);
        if let Some(job) = state.waiting.back_mut() {
            job.due = now;
        }
        drop(state);
        self.bell.notify_all();
    }
}

/// For the keeper.
impl Desk {
    /// Waits for something to write. `None` if there will be nothing any more.
    fn next(&self) -> Option<(usize, Arc<What>)> {
        let mut state = self.lock();
        loop {
            if state.given_up {
                return None;
            }
            let now = Instant::now();
            let due = match (state.waiting.front(), &state.failure) {
                (None, _) if state.closed => return None,
                (None, _) => None,
                (Some(job), None) => Some(job.due),
                (Some(_), Some(_)) => Some(state.next_try.unwrap_or(now)),
            };
            let left = due.map(|due| due.saturating_duration_since(now));
            state = match (left, state.waiting.front()) {
                (Some(Duration::ZERO), Some(job)) => {
                    let job = (job.set, job.what.clone());
                    state.busy = true;
                    state.hurried = false;
                    state.since.get_or_insert(now);
                    return Some(job);
                }
                (Some(left), _) => {
                    let waited = self.bell.wait_timeout(state, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                (None, _) => (self.bell.wait(state)).unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    /// How the last one went, with the number of things in it that can never be written.
    fn done(&self, result: Result<usize, Reason>) {
        let mut state = self.lock();
        let now = Instant::now();
        state.busy = false;
        match result {
            _ if state.given_up => {}
            Ok(left_out) => {
                self.left_out.fetch_add(left_out, Ordering::Relaxed);
                state.waiting.pop_front();
                state.failure = None;
                state.failures = 0;
                if state.waiting.front().is_none_or(|job| job.due > now) {
                    state.since = None;
                }
            }
            Err(reason) => {
                let pause = PAUSES[state.failures.min(PAUSES.len() - 1)];
                state.failures += 1;
                state.failure = Some(reason);
                let pause = if state.hurried { Duration::ZERO } else { pause };
                state.next_try = Some(now + pause);
            }
        }
        drop(state);
        self.bell.notify_all();
        (self.wake)();
    }
}

/// Writes into one copy.
struct Keeper {
    desk: Arc<Desk>,
    /// The copy.
    folder: PathBuf,
    /// As they are in the database, going by what was read and what was written since. A window
    /// may be ahead of it, and what another program has written meanwhile stays as it is.
    sets: Vec<Rows>,
    /// Open from the first change on.
    library: Option<Library>,
    /// The copy has its mark, see [`changed::mark`].
    marked: bool,
    /// The database was closed since the connection may have been lost, and with it the locks. Or
    /// nobody knows yet whether another program has the lock.
    unsure: bool,
    /// Shapes of specimens and counts (`None`) that were being written when something failed. They
    /// may be in the database or not.
    doubtful: HashSet<(usize, Option<usize>)>,
    /// Given back after the database is closed.
    locks: Locks,
}

impl Keeper {
    fn run(mut self) {
        while let Some((set, what)) = self.desk.next() {
            let result = self.write(set, &what);
            self.desk.done(result);
        }
        let Self {
            desk,
            library,
            locks,
            ..
        } = self;
        drop(library);
        let (shelf, number) = (locks.shelf().clone(), locks.number());
        drop(locks);
        lock(&shelf.office.desks).retain(|d| !Arc::ptr_eq(d, &desk));
        shelf.look_after(number);
        (desk.wake)();
    }

    fn write(&mut self, set: usize, what: &What) -> Result<usize, Reason> {
        let part = match what {
            What::Table(_) => None,
            What::Shape(entry, _) => Some((set, Some(*entry))),
            What::Counts(_) => Some((set, None)),
        };
        let doubtful = part.is_some_and(|part| self.doubtful.contains(&part));
        // A drag may have come back to where it began.
        let same = match what {
            What::Table(_) => false,
            What::Shape(entry, shape) => self.sets[set].shapes[*entry] == *shape,
            What::Counts(counts) => self.sets[set].counts == *counts,
        };
        if same && !doubtful {
            return Ok(0);
        }
        let result = self.attempt(set, what, doubtful);
        match (&result, part) {
            (Ok(_), Some(part)) => drop(self.doubtful.remove(&part)),
            // Even a failure to commit can have taken effect.
            (Err(_), Some(part)) => drop(self.doubtful.insert(part)),
            (_, None) => {}
        }
        if let Err(Reason::Gone | Reason::Other(_)) = result {
            // A connection never recovers after its folder went away.
            self.library = None;
            self.unsure = true;
        }
        result
    }

    fn attempt(&mut self, set: usize, what: &What, doubtful: bool) -> Result<usize, Reason> {
        let folder = &self.folder;
        let failed = |e: Error| Reason::of(&e, folder);
        let library = match &mut self.library {
            Some(library) => library,
            None => {
                if self.unsure {
                    self.marked = false;
                    // While only the copy is away its locks are where they were.
                    let there = database(folder).metadata();
                    let own = there.and_then(|_| self.locks.renew());
                    if !own.map_err(|e| Reason::of_file(&e, folder))? {
                        return Err(Reason::Busy);
                    }
                }
                let library = Library::open(folder).map_err(failed)?;
                let there = library.datasets().map_err(failed)?;
                let is = |s: &Rows| there.iter().any(|d| d.id == s.dataset && d.uuid == s.uuid);
                // Somebody has put another library there, in which the numbers mean something else.
                if !self.sets.iter().any(is) {
                    return Err(Reason::Gone);
                }
                self.unsure = false;
                self.library.insert(library)
            }
        };
        if !self.marked {
            let free = self.sets.iter().filter(|s| s.free).map(|s| &*s.uuid);
            changed::mark(folder, free).map_err(|e| Reason::of_file(&e, folder))?;
            self.marked = true;
            self.desk.lock().changed = true;
        }
        #[cfg(test)]
        self.desk.fault(tests::When::Before).map_err(failed)?;
        let rows = &mut self.sets[set];
        let written = library.change(|library| rows.write(library, what, doubtful));
        let written = written.map_err(failed)?;
        #[cfg(test)]
        self.desk.fault(tests::When::After).map_err(failed)?;
        // Not before: a number that was given inside means nothing if the change fails.
        rows.variables = written.variables;
        rows.landmarks = written.landmarks;
        match what {
            What::Table(_) => {}
            What::Shape(entry, shape) => rows.shapes[*entry] = shape.clone(),
            What::Counts(counts) => rows.counts.clone_from(counts),
        }
        Ok(written.left_out)
    }
}

/// What came of writing into a set.
struct Written {
    variables: HashMap<u64, Variable>,
    landmarks: Vec<LandmarkId>,
    left_out: usize,
}

impl Written {
    /// A step for a specimen that is gone is left out, and the others go on. Any other error may
    /// pass.
    fn step(
        &mut self,
        library: &Library,
        specimen: SpecimenId,
        result: Result<(), Error>,
    ) -> Result<(), Error> {
        match result {
            Err(Error::Invalid(_)) if is_gone(&library.specimen(specimen)) => self.left_out += 1,
            other => other?,
        }
        Ok(())
    }
}

/// Whether there is no such row. The library has no other reason to call a number invalid.
fn is_gone<T>(row: &Result<T, Error>) -> bool {
    matches!(row, Err(Error::Invalid(_)))
}

/// Everything here happens inside of [`Library::change`]. It may happen again after an error, also
/// one after which it had taken effect, so it goes by what is in the database.
impl Rows {
    fn write(&self, library: &mut Library, what: &What, all: bool) -> Result<Written, Error> {
        let mut written = Written {
            variables: self.variables.clone(),
            landmarks: self.landmarks.clone(),
            left_out: 0,
        };
        if is_gone(&library.dataset(self.dataset)) {
            written.left_out = match what {
                What::Table(edit) => {
                    let variables = usize::from(edit.variables.is_some());
                    variables + edit.values.len() + edit.words.len()
                }
                What::Shape(..) | What::Counts(_) => 1,
            };
            return Ok(written);
        }
        match what {
            What::Table(edit) => self.write_table(library, edit, &mut written)?,
            What::Shape(entry, shape) => {
                self.write_shape(library, *entry, shape, all, &mut written)?;
            }
            What::Counts(counts) => self.write_counts(library, counts, all, &mut written)?,
        }
        Ok(written)
    }

    fn write_table(
        &self,
        library: &mut Library,
        edit: &Edit,
        written: &mut Written,
    ) -> Result<(), Error> {
        let mut there = library.variables(self.dataset)?;
        if let Some(wanted) = &edit.variables {
            self.write_variables(library, wanted, &mut there, written)?;
        }
        for (entry, key, text) in &edit.values {
            let own = written.variables.get(key).map(|v| v.id);
            let Some(own) = own.filter(|id| there.iter().any(|v| v.id == *id)) else {
                written.left_out += 1;
                continue;
            };
            let specimen = self.specimens[*entry];
            let result = library.set_value(specimen, own, text);
            written.step(library, specimen, result)?;
        }
        for word in &edit.words {
            let specimen = self.specimens[word.entry];
            let old = library.specimen(specimen);
            if is_gone(&old) {
                written.left_out += 1;
                continue;
            }
            // Only the field that was written, whatever another program has made of the others.
            let old = old?;
            let (name, note) = match word.field {
                Field::Name => (&word.text, &old.description),
                _ => (&old.name, &word.text),
            };
            library.update_specimen(specimen, name, note, old.pixels_per_mm)?;
        }
        Ok(())
    }

    /// Brings the variables into the state that is `wanted`: keys and names in their order.
    /// `there` are those in the database, before and after.
    fn write_variables(
        &self,
        library: &mut Library,
        wanted: &[(u64, String)],
        there: &mut Vec<Variable>,
        written: &mut Written,
    ) -> Result<(), Error> {
        for (key, old) in &self.variables {
            if !wanted.iter().any(|(k, _)| k == key) {
                written.variables.remove(key);
                if let Some(i) = there.iter().position(|v| v.id == old.id) {
                    library.remove_variable(old.id)?;
                    there.remove(i);
                }
            }
        }
        for (key, name) in wanted {
            let named = there.iter().find(|v| v.name == *name).map(|v| v.id);
            let known = written.variables.get(key).cloned();
            let id = match (known, named) {
                (Some(old), _) if old.name == *name => continue,
                (Some(old), named) => {
                    let own = there.iter_mut().find(|v| v.id == old.id);
                    match own {
                        // Its name was changed, but it is gone or another one has got that name.
                        None => written.left_out += 1,
                        Some(_) if named.is_some_and(|id| id != old.id) => written.left_out += 1,
                        Some(own) => {
                            library.rename_variable(old.id, name)?;
                            own.name.clone_from(name);
                        }
                    }
                    old.id
                }
                // Its values are in the change as well. One of that name that nobody knows is this
                // one: it was added before an error was reported.
                (None, Some(id)) if written.variables.values().all(|v| v.id != id) => id,
                (None, Some(_)) => {
                    written.left_out += 1;
                    continue;
                }
                (None, None) => {
                    let id = library.add_variable(self.dataset, name)?;
                    let name = name.clone();
                    there.push(Variable { id, name });
                    id
                }
            };
            let name = name.clone();
            written.variables.insert(*key, Variable { id, name });
        }
        let ids = |all: &[Variable]| all.iter().map(|v| v.id).collect::<Vec<_>>();
        let before = ids(there);
        let place = |v: &Variable| {
            let known = |(key, _): &(u64, String)| {
                (written.variables.get(key)).is_some_and(|known| known.id == v.id)
            };
            // Those that nobody knows come last.
            wanted.iter().position(known).unwrap_or(usize::MAX)
        };
        there.sort_by_key(place);
        let after = ids(there);
        if before != after {
            library.reorder_variables(self.dataset, &after)?;
        }
        Ok(())
    }

    /// Writes what is different from what was read or written last, or `all` of it.
    fn write_shape(
        &self,
        library: &mut Library,
        entry: usize,
        shape: &Shape,
        all: bool,
        written: &mut Written,
    ) -> Result<(), Error> {
        let specimen = self.specimens[entry];
        if is_gone(&library.specimen(specimen)) {
            written.left_out += 1;
            return Ok(());
        }
        let old = &self.shapes[entry];
        let defs = library.landmark_defs(self.dataset)?;
        let mut there: Vec<LandmarkId> = defs.iter().map(|d| d.id).collect();
        let ids = &mut written.landmarks;
        if self.free {
            // Some may have been added before an error was reported.
            let more = there.iter().filter(|id| !self.landmarks.contains(id));
            ids.extend(more);
            while ids.len() < shape.landmarks.len() {
                let id = library.add_landmark_def(self.dataset, "", "")?;
                ids.push(id);
                there.push(id);
            }
        }
        let mut values = Vec::new();
        for (i, id) in ids.iter().enumerate() {
            let [old, new] = [&**old, shape].map(|s| s.landmarks.get(i).cloned().flatten());
            match (old != new, there.contains(id)) {
                (false, _) if !all => {}
                (_, true) => values.push((*id, new)),
                (changed, false) => written.left_out += usize::from(changed),
            }
        }
        if !values.is_empty() {
            library.set_landmarks(specimen, &values)?;
        }
        if !all && old.traces == shape.traces {
            return Ok(());
        }
        let there = library.curve_defs(self.dataset)?;
        for ((id, old), new) in self.curves.iter().zip(&old.traces).zip(&shape.traces) {
            match (old != new, there.iter().any(|c| c.id == *id)) {
                (false, _) if !all => {}
                (_, true) => library.set_trace(specimen, *id, new.as_ref())?,
                (changed, false) => written.left_out += usize::from(changed),
            }
        }
        Ok(())
    }

    fn write_counts(
        &self,
        library: &mut Library,
        counts: &[Option<usize>],
        all: bool,
        written: &mut Written,
    ) -> Result<(), Error> {
        let there = library.curve_defs(self.dataset)?;
        for ((id, old), new) in self.curves.iter().zip(&self.counts).zip(counts) {
            let Some(count) = new.filter(|_| all || old != new) else {
                continue;
            };
            match there.iter().find(|c| c.id == *id) {
                None => written.left_out += 1,
                Some(def) if def.semi_landmarks == count => {}
                Some(def) => library.update_curve_def(&CurveDef {
                    semi_landmarks: count,
                    ..def.clone()
                })?,
            }
        }
        Ok(())
    }
}

/// A thread that has ended in the middle leaves nothing half done here.
pub(crate) fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
