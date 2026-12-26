//! What the window asks for: the data sets, their pictures and models, and everything that
//! has to be computed. No GUI here. Landmarks are changed by the page, which tells what they are
//! now, and the tables are changed here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use modan3_core::curve::resample;
use modan3_core::efa::Efa;
use modan3_core::shape::Points;
use modan3_core::warp::Grid;
use modan3_study::{
    Entry, Ledger, Mark, Opening, Outcome, Progress, Region, Report, Set, Shelf, Study, demo,
    explanation, opened, points,
};
use serde::{Deserialize, Serialize};

mod details;
mod drawn;
mod saving;
mod scan;
mod space;
mod table;
pub use details::Details;
use drawn::Now;
use saving::News;
pub use saving::{Closing, Question, Status};
use scan::Scan;
pub use space::{Plot, PlotRequest, Shape, ShapeRequest};
use table::Answered;
pub use table::{Changed, Column, Edit, Kept, Table, Turn};

type Result<T> = std::result::Result<T, String>;

const GONE: &str = "이 자료는 이제 없습니다.";
/// No side of a picture is sent longer than this.
const LARGEST: usize = 4096;
/// Models that are kept, since clicks on them are answered from here.
const MODELS: usize = 3;

pub struct Api {
    /// Never locked while something slow is done.
    state: Mutex<State>,
    /// Set, specimen and model, the last one used first.
    scans: Mutex<Vec<(u64, usize, Arc<Scan>)>>,
    /// See [`Api::once`].
    answered: Mutex<Answered>,
    /// The set of the file given at the start.
    given: Option<u64>,
    /// Why that could not be opened.
    notice: Option<String>,
    news: News,
}

#[derive(Default)]
struct State {
    /// Where the copy of a Modan2 library is kept.
    shelf: Option<Shelf>,
    imported: Vec<Arc<Set>>,
    /// The file given at the start and the invented example.
    own: Vec<Arc<Set>>,
    /// What was changed in the tables.
    ledger: Ledger,
    /// By the number of the set.
    now: HashMap<u64, Now>,
    opening: Option<Opening>,
    /// Whether it copies a library, instead of opening a copy.
    importing: bool,
    /// Whether the user has asked for the sets that were opened last, or is waiting for them.
    asked: bool,
    /// The last copy was opened or replaced, or there is none.
    settled: bool,
    report: Option<Report>,
    failure: Option<String>,
}

/// The tree of the data sets, and how far an import is.
#[derive(Serialize)]
pub struct Overview {
    sets: Vec<Row>,
    opening: Option<Busy>,
    report: Option<Summary>,
    /// Why the last import failed.
    failure: Option<String>,
    given: Option<u64>,
    notice: Option<String>,
    asked: bool,
    /// What there is to say about the copy on the screen, and at the start about another one with
    /// later changes.
    explanation: &'static str,
    newer: Option<&'static str>,
    /// Whether a change of a table can be taken back, and one done again.
    history: [bool; 2],
}

#[derive(Serialize)]
struct Row {
    id: u64,
    name: String,
    depth: usize,
    specimens: usize,
    imported: bool,
}

#[derive(Serialize)]
struct Busy {
    importing: bool,
    /// Whether [`Api::take_over`] has something to do.
    pub(crate) ended: bool,
    /// Whether it replaces the sets then.
    pub(crate) brings: bool,
    /// Files copied of all files, once they are counted.
    copied: Option<[usize; 2]>,
}

#[derive(Serialize)]
struct Summary {
    sentences: Vec<String>,
    warnings: Vec<String>,
}

/// A specimen as it stands after the user's changes.
#[derive(Deserialize)]
pub struct Draft {
    landmarks: Vec<Option<Vec<f64>>>,
    /// For each curve of the set.
    traces: Vec<Vec<[f64; 2]>>,
    /// Semi-landmarks of each open curve and harmonics of each closed one.
    counts: Vec<usize>,
    /// Whether to bend a grid to it.
    grid: bool,
}

/// What follows from a [`Draft`].
#[derive(Serialize)]
pub struct Derived {
    /// The semi-landmarks of each open curve, and each closed one again from its harmonics.
    /// Empty if it is not traced.
    curves: Vec<Vec<[f32; 2]>>,
    /// Where the missing landmarks of a photograph probably lie.
    expected: Vec<Option<[f32; 2]>>,
    size: Option<f64>,
    grid: Option<Lattice>,
    /// Without a model, the rotation that shows it like the mean: the directions of the
    /// screen (right, up, towards the viewer), one after the other.
    view: Option<[[f64; 3]; 3]>,
}

/// A bent grid.
#[derive(Serialize)]
pub struct Lattice {
    cells: [usize; 2],
    nodes: Vec<[f32; 2]>,
    area: Vec<f32>,
}

impl From<Grid> for Lattice {
    fn from(g: Grid) -> Self {
        Self {
            cells: g.cells,
            nodes: short(&g.nodes),
            area: g.area.iter().map(|a| *a as f32).collect(),
        }
    }
}

impl From<Report> for Summary {
    fn from(r: Report) -> Self {
        Self {
            sentences: r.sentences(),
            warnings: r.warnings,
        }
    }
}

impl State {
    fn set(&self, id: u64) -> Option<Arc<Set>> {
        let mut all = self.imported.iter().chain(&self.own);
        all.find(|s| s.id == id).cloned()
    }

    /// Takes over what an opening has brought, if it has ended.
    fn settle(&mut self, news: &News) {
        let Some(outcome) = self.opening.as_ref().and_then(Opening::finished) else {
            return;
        };
        self.opening = None;
        self.settled |= !self.importing;
        match outcome {
            Outcome::Opened(sets, report) => {
                self.imported = sets.into_iter().map(Arc::new).collect();
                self.forget();
                self.report = report;
                self.settled = true;
            }
            Outcome::Empty | Outcome::Stopped => {}
            Outcome::Failed(why) => self.failure = Some(why),
        }
        if !self.settled {
            // Nothing came of the import, but there may be an older one.
            self.open_last(news);
        }
    }

    /// Forgets the changes of sets that are not there any more.
    fn forget(&mut self) {
        let all = self.imported.iter().chain(&self.own);
        let known: Vec<u64> = all.map(|s| s.id).collect();
        self.ledger.retain(|id| known.contains(&id));
        self.now.retain(|id, _| known.contains(id));
    }

    fn open_last(&mut self, news: &News) {
        (self.importing, self.asked) = (false, false);
        let shelf = self.shelf.clone();
        self.opening = shelf.map(|s| Opening::start(s, None, news.wake()));
    }
}

impl Api {
    /// Shows the example and the model in `file`, and begins to open what is on the shelf. A
    /// file that cannot be read gives a notice for the window: on Windows nobody sees what a
    /// program prints.
    pub fn open(shelf: Option<Shelf>, file: Option<&Path>) -> Self {
        let mut own = demo();
        let (mut given, mut notice) = (None, None);
        match file.map(|file| (file, opened(file))) {
            Some((_, Ok(set))) => {
                given = Some(set.id);
                own.insert(0, set);
            }
            Some((file, Err(why))) => {
                let name = file.file_name().unwrap_or(file.as_os_str());
                let name = name.to_string_lossy();
                notice = Some(format!("{name} 파일을 열지 못했습니다. {why}"));
            }
            None => {}
        }
        let mut state = State {
            shelf,
            own: own.into_iter().map(Arc::new).collect(),
            ..State::default()
        };
        let news = News::default();
        state.open_last(&news);
        Self {
            state: Mutex::new(state),
            scans: Mutex::default(),
            answered: Mutex::default(),
            given,
            notice,
            news,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Cheap enough to be asked for several times a second.
    pub fn overview(&self) -> Overview {
        let state = self.state();
        let row = |imported| {
            move |s: &Arc<Set>| Row {
                id: s.id,
                name: s.name.clone(),
                depth: s.depth,
                specimens: s.entries.len(),
                imported,
            }
        };
        let own = state.own.iter().map(row(false));
        Overview {
            sets: state.imported.iter().map(row(true)).chain(own).collect(),
            opening: state.opening.as_ref().map(|o| Busy {
                importing: state.importing,
                ended: o.ended(),
                brings: o.brings_sets() == Some(true),
                copied: match o.progress() {
                    Progress::Reading => None,
                    Progress::Copying(done, all) => Some([done, all]),
                },
            }),
            report: state.report.clone().map(Summary::from),
            failure: state.failure.clone(),
            given: self.given,
            notice: self.notice.clone(),
            asked: state.asked,
            explanation: explanation(state.imported.first().map(|set| &**set)),
            newer: state.shelf.as_ref().and_then(Shelf::newer),
            history: state.history(),
        }
    }

    /// Begins to copy a Modan2 library, if that is not being done already.
    /// [`Api::overview`] tells how it goes.
    pub fn import(&self, database: PathBuf) {
        let mut state = self.state();
        if state.opening.is_some() && state.asked {
            return;
        }
        (state.report, state.failure) = (None, None);
        let Some(shelf) = state.shelf.clone() else {
            state.failure = Some("자료를 복사해 둘 폴더를 찾지 못했습니다.".to_owned());
            return;
        };
        (state.importing, state.asked) = (true, true);
        // What was being opened from the shelf would be replaced. If this brings nothing it is
        // opened after all.
        let wake = self.news.wake();
        state.opening = Some(Opening::start(shelf, Some(database), wake));
    }

    /// Begins to open a copy that was put aside, see [`Status`], if nothing is being opened.
    pub fn again(&self, number: u32) {
        let mut state = self.state();
        let shelf = state.shelf.clone().filter(|_| state.opening.is_none());
        if let Some(shelf) = shelf {
            (state.report, state.failure) = (None, None);
            (state.importing, state.asked) = (false, true);
            state.opening = Some(Opening::again(shelf, number, self.news.wake()));
        }
    }

    /// Replaces the imported sets if an opening has ended. Until the page asks for it they stay,
    /// since what is being written there has to go in first.
    pub fn take_over(&self) {
        self.state().settle(&self.news);
    }

    /// For the self-test: reads the copy again from the disk.
    pub fn reopen(&self) -> Result<()> {
        self.let_go()?;
        self.state().open_last(&self.news);
        Ok(())
    }

    /// For the self-test: gives up the copy once everything is saved.
    pub fn let_go(&self) -> Result<()> {
        let mut state = self.state();
        if let Some(shelf) = &state.shelf {
            shelf.wait(Duration::from_secs(30))?;
        }
        for set in state.imported.drain(..) {
            // A picture may still be made of one of them. Until then it is not let go.
            for _ in 0..3000 {
                if Arc::strong_count(&set) == 1 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        state.forget();
        state.report = None;
        Ok(())
    }

    /// Asks an import to stop after the file that it is copying.
    pub fn stop(&self) {
        if let Some(opening) = &self.state().opening {
            opening.stop();
        }
    }

    fn set(&self, id: u64) -> Result<Arc<Set>> {
        self.state().set(id).ok_or_else(|| GONE.to_owned())
    }

    /// A set, and what the page has changed in it.
    fn set_now(&self, id: u64) -> Result<(Arc<Set>, Option<Now>)> {
        let state = self.state();
        let set = state.set(id).ok_or(GONE)?;
        Ok((set, state.now.get(&id).cloned()))
    }

    pub fn details(&self, set: u64) -> Result<Details> {
        let (set, now) = self.set_now(set)?;
        Ok(Details::new(&set, now.as_ref()))
    }

    /// See [`drawn::coordinates`].
    pub fn coordinates(&self, set: u64) -> Result<Vec<u8>> {
        let (set, now) = self.set_now(set)?;
        Ok(drawn::coordinates(&set, now.as_ref()))
    }

    pub fn derive(&self, set: u64, specimen: usize, draft: Draft) -> Result<Derived> {
        let set = self.set(set)?;
        let old = entry(&set, specimen)?;
        if draft.traces.len() != set.curves.len() || draft.counts.len() != set.curves.len() {
            return Err("no such curves".into());
        }
        let marks = draft.landmarks.iter().map(|p| match p.as_deref() {
            Some([x, y]) => Mark::At([*x, *y, 0.0]),
            Some([x, y, z]) => Mark::At([*x, *y, *z]),
            _ => Mark::Open,
        });
        let entry = Entry {
            landmarks: marks.collect(),
            traces: draft.traces,
            ..old.clone()
        };
        let curves = (set.curves.iter().zip(&entry.traces).zip(&draft.counts))
            .map(|((curve, trace), count)| {
                let drawn = if curve.closed {
                    outline(trace, *count)
                } else {
                    resample(&points(trace), *count, false).map(|p| pairs(&p))
                };
                // One that is not traced, or only a point.
                short(&drawn.unwrap_or_default())
            })
            .collect();
        let study = set.study.as_ref().ok();
        let grid = study.filter(|_| draft.grid).and_then(|study| {
            let own = pairs(&set.configuration(&entry)?);
            study.grid_on(&own, 14)
        });
        Ok(Derived {
            curves,
            expected: expected(&set, &entry),
            size: entry.size(),
            grid: grid.map(Lattice::from),
            view: study
                .filter(|s| !s.flat() && entry.model.is_none())
                .and_then(|s| view(s, &entry)),
        })
    }

    /// The part of a picture between two corners as RGBA. Beyond its edges it is
    /// transparent, and with `cut` also around the specimen if that is known.
    pub fn picture(
        &self,
        set: u64,
        specimen: usize,
        part: Region,
        size: [usize; 2],
        cut: bool,
    ) -> Result<Vec<u8>> {
        let set = self.set(set)?;
        let picture = entry(&set, specimen)?.picture.as_ref();
        let there = |k: usize| (1..=LARGEST).contains(&size[k]) && part[0][k] < part[1][k];
        match picture {
            Some(picture) if there(0) && there(1) => picture.part(part, size, cut),
            _ => Err("no such picture".into()),
        }
    }

    /// See [`Scan::bytes`].
    pub fn mesh(&self, set: u64, specimen: usize) -> Result<Vec<u8>> {
        Ok(self.scan(set, specimen)?.bytes())
    }

    /// See [`Scan::pick`].
    pub fn pick(
        &self,
        set: u64,
        specimen: usize,
        origin: [f64; 3],
        direction: [f64; 3],
    ) -> Result<Option<[f64; 3]>> {
        Ok(self.scan(set, specimen)?.pick(origin, direction))
    }

    fn scan(&self, id: u64, specimen: usize) -> Result<Arc<Scan>> {
        let set = self.set(id)?;
        let kept = || self.scans.lock().unwrap_or_else(PoisonError::into_inner);
        let is = |s: &(u64, usize, Arc<Scan>)| (s.0, s.1) == (id, specimen);
        let known = kept().iter().find(|s| is(s)).map(|s| s.2.clone());
        let scan = match known {
            Some(scan) => scan,
            None => {
                let model = entry(&set, specimen)?.model.as_ref();
                let mesh = model.ok_or("no such model")?.mesh()?;
                Arc::new(Scan::new(mesh)?)
            }
        };
        let mut kept = kept();
        kept.retain(|s| !is(s));
        kept.insert(0, (id, specimen, scan.clone()));
        kept.truncate(MODELS);
        Ok(scan)
    }
}

fn entry(set: &Set, specimen: usize) -> Result<&Entry> {
    Ok(set.entries.get(specimen).ok_or("no such specimen")?)
}

/// A closed curve drawn from its harmonics, which do not hold its position.
fn outline(trace: &[[f64; 2]], harmonics: usize) -> modan3_core::Result<Vec<[f64; 2]>> {
    let trace = points(trace);
    let middle = resample(&trace, 720, true)?.centroid();
    let drawn = Efa::from_outline(&trace, harmonics)?.outline(360)?;
    let moved = drawn.iter().map(|p| [p[0] + middle[0], p[1] + middle[1]]);
    Ok(moved.collect())
}

/// Where the landmarks that are missing on a picture belong.
fn expected(set: &Set, entry: &Entry) -> Vec<Option<[f32; 2]>> {
    let missing = |i: usize| entry.landmarks[i].at().is_none();
    let all = 0..entry.landmarks.len();
    let there = || {
        let study = set.study.as_ref().ok()?;
        if !all.clone().any(missing) {
            return None;
        }
        // If nobody has said which landmarks there are, they are not part of the shapes.
        let mut placed: Vec<Option<[f64; 2]>> = (entry.landmarks.iter().take(set.landmarks.len()))
            .map(|m| m.at().map(|[x, y, _]| [x, y]))
            .collect();
        let open = set.curves.iter().zip(&entry.traces);
        for (curve, trace) in open.filter(|(curve, _)| !curve.closed) {
            match resample(&points(trace), curve.count, false) {
                Ok(semi) => placed.extend(pairs(&semi).into_iter().map(Some)),
                Err(_) => placed.extend(vec![None; curve.count]),
            }
        }
        study.expected(&placed)
    };
    let there = there().unwrap_or_default();
    all.map(|i| {
        let at = there.get(i).filter(|_| missing(i))?;
        Some(at.map(|v| v as f32))
    })
    .collect()
}

/// From where a specimen in space looks like the mean: right, up and to the viewer.
fn view(study: &Study, entry: &Entry) -> Option<[[f64; 3]; 3]> {
    let [right, down, away] = study.turn(&entry.landmarks)?;
    let back = |v: [f64; 3]| v.map(|c| -c);
    Some([right, back(down), back(away)])
}

fn pairs(points: &Points) -> Vec<[f64; 2]> {
    points.iter().map(|p| [p[0], p[1]]).collect()
}

/// Enough for a drawing, and written with fewer digits.
fn short(points: &[[f64; 2]]) -> Vec<[f32; 2]> {
    points.iter().map(|p| p.map(|v| v as f32)).collect()
}

#[cfg(test)]
mod tests;
