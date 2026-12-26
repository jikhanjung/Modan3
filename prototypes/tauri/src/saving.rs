//! What the page has to know about saving, and what it does when the window closes. The saving
//! itself is in prototypes/study.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use modan3_study::{ELSEWHERE, ELSEWHERE_SHORT, Kept, Opening, Saving, Set, UNSAVED};
use serde::Serialize;

use crate::{Api, State};

/// While something is going on the page asks again after this time.
const OFTEN: Duration = Duration::from_millis(250);
/// And for so long after the last news: an old copy goes a little after the new one has come.
const LASTING: Duration = Duration::from_secs(5);
/// A window that is to close stays no longer than this.
const LEAVING: Duration = Duration::from_secs(1);

/// When something may have become different that the page has not asked for.
#[derive(Default, Clone)]
pub(crate) struct News(Arc<Mutex<Option<Instant>>>);

impl News {
    /// For the threads that open and save.
    pub fn wake(&self) -> impl Fn() + Send + Sync + 'static {
        let last = self.0.clone();
        move || *last.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now())
    }

    fn fresh(&self) -> bool {
        let last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        last.is_some_and(|time| time.elapsed() < LASTING)
    }
}

/// Everything about saving that can change by itself.
#[derive(Debug, Serialize)]
pub struct Status {
    /// How the changes of the shown set are doing, for the bar at the top.
    pub(crate) words: Option<&'static str>,
    failed: bool,
    /// See [`refused`].
    pub(crate) refused: Option<[&'static str; 2]>,
    /// That something could not be written, in this set or in another one.
    pub(crate) trouble: Option<String>,
    /// That something can never be written.
    pub(crate) left_out: Option<String>,
    /// Why something is not written yet.
    pub(crate) unsaved: Option<String>,
    pub(crate) aside: Aside,
    /// Milliseconds after which to ask again. Nothing if all stays as it is until the user does
    /// something.
    pub(crate) again: Option<u64>,
}

/// The copies that were put aside, the last one changed first.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Aside {
    /// What opens the list, if there are any.
    words: Option<String>,
    pub(crate) copies: Vec<Copy>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Copy {
    pub(crate) number: u32,
    pub(crate) title: String,
    size: String,
    age: String,
}

/// What the user is asked when the window closes and something is not saved yet.
#[derive(Debug, Serialize)]
pub struct Question {
    pub(crate) what: &'static str,
    pub(crate) why: String,
}

/// Why a set cannot be changed in this window, at length and for a place with little room.
pub(crate) fn refused(set: &Set) -> Option<[&'static str; 2]> {
    let why = set.writable().err()?;
    let short = match why {
        ELSEWHERE => ELSEWHERE_SHORT,
        other => other,
    };
    Some([why, short])
}

/// Everything that [`Status::words`] can say of a set, so that there is always room for it.
pub(crate) fn sayings(set: &Set) -> Vec<&'static str> {
    let all: &[Saving] = match set.saving() {
        Saving::NotKept => &[Saving::NotKept],
        Saving::Elsewhere => &[],
        _ => &[Saving::Saved, Saving::Writing(LASTING), Saving::Failed],
    };
    all.iter().filter_map(|saving| saving.words()).collect()
}

impl From<Vec<Kept>> for Aside {
    fn from(all: Vec<Kept>) -> Self {
        let copy = |kept: &Kept| Copy {
            number: kept.number,
            title: kept.title().to_owned(),
            size: kept.size(),
            age: kept.age(),
        };
        Self {
            words: (!all.is_empty()).then(|| Kept::all(all.len())),
            copies: all.iter().map(copy).collect(),
        }
    }
}

impl Api {
    /// How saving is doing, and that of the set that is shown. Cheap enough to be asked for
    /// several times a second.
    pub fn status(&self, shown: u64) -> Status {
        let state = self.state();
        let set = state.set(shown);
        let saving = set.as_ref().map(|set| set.saving());
        let shelf = state.shelf.as_ref();
        let unsaved = shelf.and_then(|s| s.unsaved());
        let soon = || {
            let next = shelf.and_then(|s| s.look_again()).unwrap_or(OFTEN);
            next.clamp(Duration::from_millis(20), OFTEN).as_millis() as u64
        };
        Status {
            words: saving.and_then(Saving::words),
            failed: saving == Some(Saving::Failed),
            refused: set.as_deref().and_then(refused),
            trouble: shelf.and_then(|s| s.trouble()),
            left_out: shelf.and_then(|s| s.left_out()),
            aside: shelf.map(|s| s.kept().into()).unwrap_or_default(),
            again: (unsaved.is_some() || self.news.fresh()).then(soon),
            unsaved,
        }
    }

    /// Tries at once to write what could not be written.
    pub fn retry(&self) {
        if let Some(shelf) = &self.state().shelf {
            shelf.retry();
        }
    }

    /// The user has read what could never be written.
    pub fn forget_left_out(&self) {
        if let Some(shelf) = &self.state().shelf {
            shelf.forget_left_out();
        }
    }

    /// Before the window closes, after the page has put in what was being written: waits a moment
    /// until everything is saved. If something is not, the user has to say what to do. Otherwise
    /// the window can close.
    pub fn leave(&self) -> Option<Question> {
        // Changes and openings go on while this waits.
        let shelf = self.state().shelf.clone();
        if let Some(why) = shelf.and_then(|shelf| shelf.wait(LEAVING).err()) {
            return Some(Question { what: UNSAVED, why });
        }
        // Not before: if the user stays an import must not be gone.
        self.stop_opening();
        self.await_opening(Instant::now() + LEAVING);
        None
    }

    /// When the program ends, also where nobody could be asked: a last moment for everything.
    pub fn end(&self) {
        let end = Instant::now() + LEAVING;
        self.stop_opening();
        let shelf = self.state().shelf.clone();
        if let Some(Err(why)) = shelf.map(|shelf| shelf.wait(LEAVING)) {
            eprintln!("closed without saving everything: {why}");
        }
        self.await_opening(end);
    }

    fn stop_opening(&self) {
        let mut state = self.state();
        // Nobody would see the last copy any more.
        state.settled = true;
        state.opening.iter().for_each(Opening::stop);
    }

    /// It cleans up after itself.
    fn await_opening(&self, end: Instant) {
        let open = |state: &State| state.opening.as_ref().is_some_and(|o| !o.ended());
        while Instant::now() < end && open(&self.state()) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The user does without what is not saved yet. After that the window has to close.
    pub fn give_up(&self) {
        if let Some(shelf) = &self.state().shelf {
            shelf.give_up();
        }
    }
}

/// How far the closing of the window is. Only the page knows what is still being written, so it is
/// told first. If it does not answer the window has to close without it.
#[derive(Default)]
pub struct Closing {
    asked: Mutex<Asked>,
    bell: Condvar,
}

#[derive(Default)]
struct Asked {
    /// How often the user has tried to close the window.
    times: u64,
    heard: bool,
    answered: bool,
}

impl Closing {
    /// For the page to hear of it, and for its answer.
    pub const PATIENCE: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(15)];

    fn change<T>(&self, change: impl FnOnce(&mut Asked) -> T) -> T {
        let now = change(&mut self.asked.lock().unwrap_or_else(PoisonError::into_inner));
        self.bell.notify_all();
        now
    }

    /// The user wants to close the window. Returns what [`Closing::silent`] needs.
    pub fn begin(&self) -> u64 {
        self.change(|asked| {
            *asked = Asked {
                times: asked.times + 1,
                ..Asked::default()
            };
            asked.times
        })
    }

    /// The page has heard of it, and puts in what is being written. If it is `asking` the user
    /// already it has nothing more to say.
    pub fn heard(&self, asking: bool) {
        self.change(|asked| {
            asked.heard = true;
            asked.answered |= asking;
        });
    }

    /// The page wants to close the window, or asks the user.
    pub fn answered(&self) {
        self.change(|asked| asked.answered = true);
    }

    /// Waits for the answer to the `times`th try, and says whether none has come. Not if there was
    /// another try meanwhile.
    pub fn silent(&self, times: u64, [hear, answer]: [Duration; 2]) -> bool {
        let begun = Instant::now();
        let mut asked = self.asked.lock().unwrap_or_else(PoisonError::into_inner);
        while asked.times == times && !asked.answered {
            let most = if asked.heard { answer } else { hear };
            let left = most.saturating_sub(begun.elapsed());
            if left.is_zero() {
                return true;
            }
            let rung = self.bell.wait_timeout(asked, left);
            asked = rung.unwrap_or_else(PoisonError::into_inner).0;
        }
        false
    }
}
