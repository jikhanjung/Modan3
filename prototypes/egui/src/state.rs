//! What the window works on, without drawing anything: the data sets, what is chosen, and every
//! change with its undoing. Landmarks and curves have a list of their changes, tables another.

use std::borrow::Cow;
use std::collections::HashMap;

use modan3_core::curve::resample;
use modan3_core::efa::{Efa, Normalization};
use modan3_study::{Change, Done, Entry, Ledger, Mark, Set, points};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Library,
    Landmarks,
    Space,
}

/// Where something can be changed. If it cannot be, the reason stands there too.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place {
    /// In the table, or among the facts of a specimen.
    Cells,
    /// In the list of the variables.
    Variables,
    /// On the screen for landmarks.
    Landmarks,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Select,
    Landmark,
    Curve,
}

/// Everything about a specimen that can be undone.
#[derive(Clone, PartialEq, Debug)]
pub struct Work {
    pub landmarks: Vec<Mark>,
    pub traces: Vec<Vec<[f64; 2]>>,
}

/// What belongs to a set besides what is in it.
struct View {
    selected: usize,
    /// Semi-landmarks on each curve, the same for all specimens: an analysis cannot compare
    /// specimens with different numbers. In the set itself stay those of the last analysis.
    semi: Vec<usize>,
    /// The specimens that were changed, as the analysis found them.
    before: HashMap<usize, Work>,
    /// How often each specimen was changed.
    versions: HashMap<usize, u64>,
}

struct Step {
    set: u64,
    item: usize,
    work: Work,
    semi: Vec<usize>,
    run: Option<Run>,
}

/// Changes of the same kind, one after the other, are undone as one.
#[derive(Clone, Copy, PartialEq)]
enum Run {
    /// Moves of a landmark with the arrow keys.
    Nudge(usize),
    /// The number of semi-landmarks of a curve.
    Semi(usize),
}

pub struct State {
    pub sets: Vec<Set>,
    /// See [`State::imported`].
    imported: usize,
    /// One that can be chosen, see [`State::holds_sets`].
    pub set: usize,
    /// By [`Set::id`].
    views: HashMap<u64, View>,
    pub screen: Screen,
    pub tool: Tool,
    /// The landmark in hand.
    pub mark: Option<usize>,
    /// The curve in hand.
    pub curve: Option<usize>,
    pub harmonics: usize,
    /// How often a table was changed: names, notes, values and variables.
    pub words: u64,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The changes of the tables.
    ledger: Ledger,
    /// Why what was tried last cannot be done, and where. It goes with the next press or key.
    pub refused: Option<(Place, String)>,
}

/// What the screens ask about a specimen.
pub trait Marks {
    /// Whether every landmark has a place.
    fn complete(&self) -> bool;
    /// The landmarks still to be placed.
    fn open(&self) -> Vec<usize>;
    /// The landmarks that were looked for and are not there.
    fn absent(&self) -> Vec<usize>;
    fn next_open(&self) -> Option<usize>;
}

impl Marks for Entry {
    fn complete(&self) -> bool {
        self.placed() == self.landmarks.len()
    }

    fn open(&self) -> Vec<usize> {
        which(&self.landmarks, Mark::Open)
    }

    fn absent(&self) -> Vec<usize> {
        which(&self.landmarks, Mark::Absent)
    }

    fn next_open(&self) -> Option<usize> {
        self.landmarks.iter().position(|m| *m == Mark::Open)
    }
}

fn which(marks: &[Mark], kind: Mark) -> Vec<usize> {
    (0..marks.len()).filter(|i| marks[*i] == kind).collect()
}

impl State {
    /// `opened` is the model given at the start.
    pub fn new(opened: Option<Set>) -> Self {
        let own_file = opened.is_some();
        let sets: Vec<Set> = opened.into_iter().chain(modan3_study::demo()).collect();
        let mut state = Self {
            views: sets.iter().map(|s| (s.id, View::new(s))).collect(),
            sets,
            imported: 0,
            set: 0,
            screen: if own_file {
                Screen::Landmarks
            } else {
                Screen::Library
            },
            tool: Tool::Landmark,
            mark: None,
            curve: None,
            harmonics: 8,
            words: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            ledger: Ledger::default(),
            refused: None,
        };
        state.set = state.first_with_specimens().unwrap_or(0);
        state.mark = state.first();
        state
    }

    /// Puts the sets of a library before the others, in place of those of an earlier one. The
    /// first with specimens is chosen if `choose` says so or if the chosen one is gone.
    pub fn import(&mut self, sets: Vec<Set>, choose: bool) {
        let now = self.set().id;
        let count = sets.len();
        self.views.extend(sets.iter().map(|s| (s.id, View::new(s))));
        for old in self.sets.splice(..self.imported, sets) {
            self.views.remove(&old.id);
        }
        self.imported = count;
        let known = &self.views;
        self.undo.retain(|s| known.contains_key(&s.set));
        self.redo.retain(|s| known.contains_key(&s.set));
        self.ledger.retain(|id| known.contains_key(&id));
        let kept = self.sets.iter().position(|s| s.id == now);
        let first = self.first_with_specimens().unwrap_or(0);
        match kept {
            Some(kept) => {
                self.set = kept;
                if choose && first < count {
                    self.choose_set(first);
                }
            }
            None => {
                self.set = first;
                self.enter();
            }
        }
    }

    /// How many sets, at the beginning, come from a library.
    pub fn imported(&self) -> usize {
        self.imported
    }

    /// Whether this is where another part of the tree begins: a library, a file, the example.
    pub fn starts_part(&self, set: usize) -> bool {
        set > 0 && self.sets[set].depth == 0 && set >= self.imported
    }

    fn first_with_specimens(&self) -> Option<usize> {
        self.sets.iter().position(|s| !s.entries.is_empty())
    }

    /// Whether a set is only there to hold others. It cannot be chosen.
    pub fn holds_sets(&self, set: usize) -> bool {
        let inside = self.sets.get(set + 1);
        self.sets[set].entries.is_empty() && inside.is_some_and(|s| s.depth > self.sets[set].depth)
    }

    pub fn set(&self) -> &Set {
        &self.sets[self.set]
    }

    fn view(&self) -> &View {
        &self.views[&self.set().id]
    }

    /// The chosen specimen, 0 in a set without any.
    pub fn selected(&self) -> usize {
        self.view().selected
    }

    /// The chosen specimen. Not to be asked for in a set without any.
    pub fn item(&self) -> &Entry {
        &self.set().entries[self.selected()]
    }

    /// Changes whenever the landmarks or curves of a specimen do.
    pub fn version(&self, item: usize) -> u64 {
        self.view().versions.get(&item).copied().unwrap_or(0)
    }

    /// Changes whenever anything of the chosen set does.
    pub fn edits(&self) -> u64 {
        self.view().versions.values().sum()
    }

    /// Whether nothing in the chosen set can be changed, for what only looks different then.
    pub fn fixed(&self) -> bool {
        self.set().writable().is_err()
    }

    /// Everything that changes something in the chosen set asks here before it begins. If it must
    /// not, the reason stands at that place.
    pub fn allows(&mut self, place: Place) -> bool {
        self.allows_in(self.set().id, place)
    }

    fn allows_in(&mut self, set: u64, place: Place) -> bool {
        let set = self.sets.iter().find(|s| s.id == set);
        let answer = set.map_or(Ok(()), Set::writable);
        if let Err(why) = answer {
            self.refused = Some((place, why.to_owned()));
        }
        answer.is_ok()
    }

    /// Why something could not be done there, as long as nothing else was pressed.
    pub fn refused_at(&self, place: Place) -> Option<&str> {
        let refused = self.refused.as_ref().filter(|r| r.0 == place);
        refused.map(|r| r.1.as_str())
    }

    /// Lets the chosen specimen be saved as it is now. Call after every change of it.
    fn keep(&mut self) {
        let (item, entry) = (self.selected(), self.item());
        let kept = (self.set()).keep_marks(item, &entry.landmarks, &entry.traces);
        self.tell(kept);
    }

    /// The same for the numbers of semi-landmarks of the chosen set.
    fn keep_semi(&mut self) {
        let kept = self.set().keep_counts(&self.view().semi);
        self.tell(kept);
    }

    fn tell(&mut self, kept: Result<(), String>) {
        if let Err(why) = kept {
            self.refused = Some((Place::Landmarks, why));
        }
    }

    /// The chosen specimen, about to be changed. Ask [`State::allows`] before, and call
    /// [`State::keep`] after it.
    fn work(&mut self) -> &mut Entry {
        let set = &mut self.sets[self.set];
        let view = self.views.entry(set.id).or_insert_with(|| View::new(set));
        *view.versions.entry(view.selected).or_default() += 1;
        &mut set.entries[view.selected]
    }

    pub fn choose_set(&mut self, set: usize) {
        if set != self.set && !self.holds_sets(set) {
            self.set = set;
            self.enter();
        }
    }

    fn enter(&mut self) {
        self.mark = self.first();
        self.curve = None;
        if self.set().curves.is_empty() && self.tool == Tool::Curve {
            self.tool = Tool::Landmark;
        }
    }

    pub fn choose(&mut self, item: usize) {
        if item != self.selected() && item < self.set().entries.len() {
            if let Some(view) = self.views.get_mut(&self.sets[self.set].id) {
                view.selected = item;
            }
            self.mark = self.first();
        }
    }

    /// The landmark that is in hand when a specimen comes up: the next to place, or the first.
    fn first(&self) -> Option<usize> {
        let entry = self.set().entries.get(self.selected())?;
        let any = (!entry.landmarks.is_empty()).then_some(0);
        entry.next_open().or(any)
    }

    /// Whether the set says which landmarks there are. Otherwise there can always be one more.
    pub fn named(&self) -> bool {
        !self.set().landmarks.is_empty()
    }

    /// Short and full name of a landmark. Either can be empty, and they are never the same. Both
    /// are empty if nobody has named it.
    pub fn landmark_name(&self, mark: usize) -> (&str, &str) {
        match self.set().landmarks.get(mark) {
            Some(l) if l.code == l.name => (&l.code, ""),
            // Made up from its number.
            Some(l) if l.code.is_empty() && l.name == numbered(mark) => ("", ""),
            Some(l) => (&l.code, &l.name),
            None => ("", ""),
        }
    }

    /// Where each landmark of the chosen specimen that is not placed should be, going by the mean
    /// shape and all that is placed. Only on photographs.
    pub fn expected(&self) -> Vec<Option<[f64; 2]>> {
        let marks = &self.item().landmarks;
        let there = || {
            let study = self.set().study.as_ref().ok().filter(|s| s.flat())?;
            if marks.iter().all(|m| m.at().is_some()) {
                return None;
            }
            // The curves help as well: the edge of the tail leads to its end.
            study.expected(&self.configuration(self.item()))
        };
        let there = there().unwrap_or_default();
        let open = |m: usize| there.get(m).filter(|_| marks[m].at().is_none()).copied();
        (0..marks.len()).map(open).collect()
    }

    /// Call before a change.
    fn remember(&mut self, run: Option<Run>) {
        let (set, item) = (self.set().id, self.selected());
        self.redo.clear();
        let work = Work::of(self.item());
        if let Some(view) = self.views.get_mut(&set) {
            view.before.entry(item).or_insert_with(|| work.clone());
        }
        let same = |s: &Step| run.is_some() && (s.set, s.item, s.run) == (set, item, run);
        if !self.undo.last().is_some_and(same) {
            self.undo.push(Step {
                set,
                item,
                work,
                semi: self.view().semi.clone(),
                run,
            });
        }
    }

    /// How large a coordinate can be, if a photograph has an edge there. None is below 0 then.
    pub fn limit(&self, axis: usize) -> Option<usize> {
        let picture = self.item().picture.as_ref()?;
        picture.size.get(axis).copied()
    }

    /// Whether a landmark can have this coordinate.
    pub fn accepts(&self, axis: usize, value: f64) -> bool {
        let limit = self.limit(axis);
        limit.is_none_or(|most| (0.0..=most as f64).contains(&value))
    }

    /// Where something goes that is moved from one place to another: not over the edges of the
    /// photograph. What lies beside it already can come nearer, each coordinate by itself.
    fn within(&self, from: [f64; 3], to: [f64; 3]) -> [f64; 3] {
        let mut at = to;
        for k in 0..3 {
            if let Some(most) = self.limit(k) {
                at[k] = to[k].clamp(from[k].min(0.0), from[k].max(most as f64));
            }
        }
        at
    }

    /// Places the landmark in hand if it has no place, or else the next open one, and goes on to
    /// the one after it. Where nobody has said which landmarks there are, there is always one
    /// more.
    pub fn place(&mut self, at: [f64; 3]) {
        if !(0..3).all(|k| self.accepts(k, at[k])) {
            return;
        }
        let marks = &self.item().landmarks;
        let free = |m: &usize| marks.get(*m).is_some_and(|m| m.at().is_none());
        let mut target = self.mark.filter(free).or(self.item().next_open());
        if target.is_none() && !self.named() {
            target = Some(marks.len());
        }
        let Some(target) = target else { return };
        if !self.allows(Place::Landmarks) {
            return;
        }
        self.remember(None);
        let marks = &mut self.work().landmarks;
        if target == marks.len() {
            marks.push(Mark::Open);
        }
        marks[target] = Mark::At(at);
        self.mark = self.item().next_open().or(Some(target));
        self.keep();
    }

    /// Call when the pointer takes hold of a landmark or a point of a curve. `false` if it must
    /// not move them.
    pub fn grab(&mut self) -> bool {
        let free = self.allows(Place::Landmarks);
        if free {
            self.remember(None);
        }
        free
    }

    /// Between [`State::grab`] and letting go.
    pub fn drag_mark(&mut self, mark: usize, to: [f64; 3]) {
        let from = self.item().landmarks.get(mark).and_then(|m| m.at());
        let at = self.within(from.unwrap_or_default(), to);
        if !self.allows(Place::Landmarks) {
            return;
        }
        if let Some(m) = self.work().landmarks.get_mut(mark) {
            *m = Mark::At(at);
        }
        self.keep();
    }

    pub fn drag_curve(&mut self, curve: usize, point: usize, to: [f64; 2]) {
        let line = self.item().traces.get(curve);
        let Some([x, y]) = line.and_then(|l| l.get(point)).copied() else {
            return;
        };
        let [x, y, _] = self.within([x, y, 0.0], [to[0], to[1], 0.0]);
        if self.allows(Place::Landmarks) {
            self.work().traces[curve][point] = [x, y];
            self.keep();
        }
    }

    /// A step with an arrow key.
    pub fn nudge(&mut self, by: [f64; 3]) {
        let Some(mark) = self.mark else { return };
        let Some(at) = self.item().landmarks.get(mark).and_then(|m| m.at()) else {
            return;
        };
        let to = self.within(at, [0, 1, 2].map(|k| at[k] + by[k]));
        if to != at && self.allows(Place::Landmarks) {
            self.remember(Some(Run::Nudge(mark)));
            self.drag_mark(mark, to);
        }
    }

    /// Semi-landmarks on a curve of the chosen set.
    pub fn semi(&self, curve: usize) -> usize {
        self.view().semi.get(curve).copied().unwrap_or(0)
    }

    pub fn set_semi(&mut self, curve: usize, count: usize) {
        if self.semi(curve) != count && self.allows(Place::Landmarks) {
            self.remember(Some(Run::Semi(curve)));
            let view = self.views.get_mut(&self.sets[self.set].id);
            if let Some(semi) = view.and_then(|v| v.semi.get_mut(curve)) {
                *semi = count;
            }
            self.keep_semi();
        }
    }

    pub fn move_mark(&mut self, mark: usize, at: [f64; 3]) {
        if self.grab() {
            self.drag_mark(mark, at);
        }
    }

    /// Takes a landmark away again. Where nobody has said which there are, the later ones move
    /// up.
    pub fn remove_mark(&mut self, mark: usize) {
        if self
            .item()
            .landmarks
            .get(mark)
            .is_none_or(|m| *m == Mark::Open)
            || !self.allows(Place::Landmarks)
        {
            return;
        }
        self.remember(None);
        if self.named() {
            self.work().landmarks[mark] = Mark::Open;
            self.mark = Some(mark);
        } else {
            self.work().landmarks.remove(mark);
            self.mark = None;
        }
        self.keep();
    }

    pub fn set_absent(&mut self, mark: usize, absent: bool) {
        if mark < self.item().landmarks.len() && self.allows(Place::Landmarks) {
            self.remember(None);
            self.work().landmarks[mark] = if absent { Mark::Absent } else { Mark::Open };
            self.mark = if absent {
                self.item().next_open()
            } else {
                Some(mark)
            };
            self.keep();
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        let set = self.undo.last().map(|s| s.set);
        if set.is_some_and(|set| self.allows_in(set, Place::Landmarks))
            && let Some(step) = self.undo.pop()
        {
            let back = self.exchange(step);
            self.redo.push(back);
        }
    }

    pub fn redo(&mut self) {
        let set = self.redo.last().map(|s| s.set);
        if set.is_some_and(|set| self.allows_in(set, Place::Landmarks))
            && let Some(step) = self.redo.pop()
        {
            let back = self.exchange(step);
            self.undo.push(back);
        }
    }

    /// Changes the table of a set. An error is for the user. The caller has to tell all who
    /// remember a variable where it is now.
    pub fn change(&mut self, set: u64, change: Change) -> Result<Option<Done>, String> {
        let Some(set) = self.sets.iter_mut().find(|s| s.id == set) else {
            return Ok(None);
        };
        let done = self.ledger.change(set, change)?;
        self.words += u64::from(done.is_some());
        Ok(done)
    }

    /// Whether there is a change of a table to take back, or one to do `again`.
    pub fn can_take_back(&self, again: bool) -> bool {
        self.ledger.next(again).is_some()
    }

    /// Takes the last change of a table back, or does it `again`, and goes to its set. An error is
    /// for the user. The caller has the same to do as after [`State::change`].
    pub fn take_back(&mut self, again: bool) -> Result<Option<Done>, String> {
        let id = self.ledger.next(again);
        let set = id.and_then(|id| self.sets.iter().position(|s| s.id == id));
        let Some(set) = set else { return Ok(None) };
        self.choose_set(set);
        let done = self.ledger.back(&mut self.sets[set], again)?;
        self.words += u64::from(done.is_some());
        Ok(done)
    }

    /// Goes to the specimen of a step, so that the user sees what changes.
    fn exchange(&mut self, step: Step) -> Step {
        if let Some(set) = self.sets.iter().position(|s| s.id == step.set) {
            self.choose_set(set);
        }
        self.choose(step.item);
        let work = Work::of(self.item());
        let entry = self.work();
        entry.landmarks = step.work.landmarks;
        entry.traces = step.work.traces;
        let mut semi = step.semi;
        if let Some(view) = self.views.get_mut(&step.set) {
            std::mem::swap(&mut view.semi, &mut semi);
        }
        let marks = &self.item().landmarks;
        if *marks != work.landmarks {
            let changed = (0..marks.len()).find(|i| marks.get(*i) != work.landmarks.get(*i));
            self.mark = changed.or(self.item().next_open());
            self.curve = None;
        }
        self.keep();
        self.keep_semi();
        Step { work, semi, ..step }
    }

    /// Whether a specimen of the chosen set is no longer as the analysis found it.
    pub fn changed(&self, item: usize) -> bool {
        let entry = &self.set().entries[item];
        let before = self.view().before.get(&item);
        before.is_some_and(|b| b.landmarks != entry.landmarks || b.traces != entry.traces)
    }

    /// A specimen of the chosen set as the analysis found it.
    pub fn as_analysed(&self, item: usize) -> Cow<'_, Entry> {
        let entry = &self.set().entries[item];
        match self.view().before.get(&item) {
            Some(before) if self.changed(item) => Cow::Owned(Entry {
                landmarks: before.landmarks.clone(),
                traces: before.traces.clone(),
                ..entry.clone()
            }),
            _ => Cow::Borrowed(entry),
        }
    }

    /// How many specimens the analysis left out because of a landmark, because of a curve, and
    /// because all points lie at one place.
    pub fn left_out(&self) -> [usize; 3] {
        let mut out = [0; 3];
        for i in (0..self.set().entries.len()).filter(|i| self.analysed(*i).is_none()) {
            let entry = self.as_analysed(i);
            let why = match (entry.complete(), self.untraced(&entry)) {
                (false, _) => 0,
                (true, true) => 1,
                (true, false) => 2,
            };
            out[why] += 1;
        }
        out
    }

    /// Whether a curve of the shapes is missing on a specimen of the chosen set.
    pub fn untraced(&self, entry: &Entry) -> bool {
        let mut curves = entry.traces.iter().zip(&self.set().curves);
        curves.any(|(trace, c)| !c.closed && trace.len() < 2)
    }

    /// Whether another analysis would come to another result.
    pub fn outdated(&self) -> bool {
        let counts = self.set().curves.iter().map(|c| c.count);
        !counts.eq(self.view().semi.iter().copied())
            || self.view().before.keys().any(|i| self.changed(*i))
    }

    /// Landmarks and semi-landmarks of a specimen of the chosen set on a photograph, as the
    /// analysis takes them.
    pub fn configuration(&self, entry: &Entry) -> Vec<Option<[f64; 2]>> {
        let set = self.set();
        // Without named landmarks those that someone placed are not part of the shape.
        let marks = entry.landmarks.iter().take(set.landmarks.len());
        let marks = marks.map(|m| m.at().map(|a| [a[0], a[1]]));
        let open = entry.traces.iter().zip(&set.curves);
        let semi = open.filter(|(_, c)| !c.closed).flat_map(|(trace, c)| {
            let even = evenly(trace, c.count);
            (0..c.count).map(move |k| even.as_ref().map(|e| e[k]))
        });
        marks.chain(semi).collect()
    }

    /// Position in the analysis of a specimen.
    pub fn analysed(&self, item: usize) -> Option<usize> {
        let study = self.set().study.as_ref().ok()?;
        study.analysed.binary_search(&item).ok()
    }

    /// A closed curve drawn again from its Fourier coefficients.
    pub fn outline_again(&self, curve: usize) -> Option<Vec<[f64; 2]>> {
        let trace = points(self.item().traces.get(curve)?);
        let efa = Efa::from_outline(&trace, self.harmonics)
            .and_then(|e| e.normalized(Normalization::None))
            .ok()?;
        // The coefficients drop the position; put the drawing back on the trace.
        let middle = resample(&trace, 720, true).ok()?.centroid();
        let drawn = efa.outline(360).ok()?;
        let back = drawn.iter().map(|p| [p[0] + middle[0], p[1] + middle[1]]);
        Some(back.collect())
    }

    pub fn semi_landmarks(&self, curve: usize) -> Option<Vec<[f64; 2]>> {
        evenly(self.item().traces.get(curve)?, self.semi(curve))
    }
}

impl View {
    fn new(set: &Set) -> Self {
        // The first on the sheet, so that this begins at its top.
        let groups = set.by_value(set.grouping());
        let first = groups.iter().find_map(|g| g.members.first());
        Self {
            selected: first.copied().unwrap_or(0),
            semi: set.curves.iter().map(|c| c.count).collect(),
            before: HashMap::new(),
            versions: HashMap::new(),
        }
    }
}

impl Work {
    fn of(entry: &Entry) -> Self {
        Self {
            landmarks: entry.landmarks.clone(),
            traces: entry.traces.clone(),
        }
    }
}

/// What a landmark is called that nobody has named.
pub fn numbered(mark: usize) -> String {
    format!("랜드마크 {}", mark + 1)
}

/// Points at equal distances along a trace.
fn evenly(trace: &[[f64; 2]], count: usize) -> Option<Vec<[f64; 2]>> {
    let even = resample(&points(trace), count, false).ok()?;
    Some(even.iter().map(|p| [p[0], p[1]]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the invented sets are if nothing else is open.
    const SCANS: usize = 2;
    /// The closed curve.
    const OUTLINE: usize = 2;

    #[test]
    fn placing_goes_on_to_the_next_open_landmark() {
        let mut s = State::new(None);
        s.choose(13);
        assert_eq!((s.mark, s.item().placed()), (Some(9), 16));
        s.place([1.0, 2.0, 0.0]);
        assert_eq!((s.mark, s.item().placed()), (Some(15), 17));
        assert!(s.item().size().is_none());
        s.place([3.0, 4.0, 0.0]);
        assert!(s.item().complete() && s.item().size().is_some());
        // All are there: another click must not add or move one.
        let before = Work::of(s.item());
        s.place([5.0, 6.0, 0.0]);
        assert_eq!(Work::of(s.item()), before);
    }

    #[test]
    fn an_absent_landmark_is_not_asked_for_again() {
        let mut s = State::new(None);
        s.choose(13);
        s.set_absent(9, true);
        assert_eq!((s.mark, s.item().next_open()), (Some(15), Some(15)));
        assert_eq!((s.item().open(), s.item().absent()), (vec![15], vec![9]));
        s.set_absent(9, false);
        assert_eq!((s.mark, s.item().next_open()), (Some(9), Some(9)));
    }

    #[test]
    fn missing_landmarks_are_expected_close_to_where_they_are() {
        let mut s = State::new(None);
        for item in [4, 11] {
            s.choose(item);
            let at = [3, 17].map(|m| s.item().landmarks[m].at().unwrap());
            s.remove_mark(3);
            s.remove_mark(17);
            let expected = s.expected();
            for (m, at) in [3, 17].into_iter().zip(at) {
                let [x, y] = expected[m].unwrap();
                assert!((x - at[0]).hypot(y - at[1]) < 20.0, "{x} {y} {at:?}");
            }
            assert_eq!(expected.iter().flatten().count(), 2);
        }
    }

    #[test]
    fn undo_and_redo_go_back_to_the_specimen_that_changed() {
        let mut s = State::new(None);
        s.choose(5);
        let start = Work::of(s.item());
        s.move_mark(3, [10.0, 20.0, 0.0]);
        s.remove_mark(4);
        assert!(s.changed(5) && s.outdated() && !s.changed(8));
        s.choose(8);
        s.undo();
        assert_eq!((s.selected(), s.mark), (5, Some(4)));
        assert_eq!(s.item().landmarks[3].at(), Some([10.0, 20.0, 0.0]));
        s.undo();
        assert!(Work::of(s.item()) == start && !s.can_undo() && !s.outdated());
        s.redo();
        s.redo();
        assert_eq!(s.item().placed(), 17);
        assert!(!s.can_redo());
    }

    #[test]
    fn arrow_keys_on_one_landmark_are_one_step() {
        let mut s = State::new(None);
        s.choose(5);
        s.mark = Some(3);
        let start = Work::of(s.item());
        for _ in 0..4 {
            s.nudge([1.0, 0.0, 0.0]);
        }
        let x = |w: &Work| w.landmarks[3].at().unwrap()[0];
        assert!((x(&Work::of(s.item())) - x(&start) - 4.0).abs() < 1e-9);
        s.mark = Some(4);
        s.nudge([0.0, -1.0, 0.0]);
        s.undo();
        s.undo();
        assert!(Work::of(s.item()) == start && !s.can_undo());
    }

    #[test]
    fn semi_landmarks_and_the_outline_follow_a_dragged_point() {
        let mut s = State::new(None);
        let (semi, outline) = (s.semi_landmarks(0), s.outline_again(OUTLINE));
        assert_eq!(semi.as_ref().unwrap().len(), s.set().curves[0].count);
        s.grab();
        s.drag_curve(0, 12, [450.0, 100.0]);
        s.drag_curve(OUTLINE, 0, [450.0, 100.0]);
        assert!(s.semi_landmarks(0) != semi);
        assert!(
            s.outline_again(OUTLINE)
                .is_some_and(|again| Some(again) != outline)
        );
        s.undo();
        assert!(s.semi_landmarks(0) == semi);
    }

    #[test]
    fn the_number_of_semi_landmarks_is_one_for_all_and_can_be_undone() {
        let mut s = State::new(None);
        let count = s.set().curves[0].count;
        s.set_semi(0, count + 1);
        s.set_semi(0, count + 2);
        s.choose(7);
        assert_eq!(s.semi_landmarks(0).unwrap().len(), count + 2);
        assert!(s.outdated());
        s.undo();
        assert_eq!(s.semi(0), count);
        assert!(!s.can_undo() && !s.outdated());
        s.redo();
        assert_eq!(s.semi(0), count + 2);
    }

    #[test]
    fn landmarks_and_curves_stay_within_the_picture() {
        let mut s = State::new(None);
        s.choose(5);
        s.grab();
        s.drag_mark(3, [-20.0, 5000.0, 0.0]);
        assert_eq!(s.item().landmarks[3].at(), Some([0.0, 1100.0, 0.0]));
        s.drag_curve(0, 4, [1e9, -1.0]);
        assert_eq!(s.item().traces[0][4], [900.0, 0.0]);
        assert!(!s.accepts(1, 1100.5) && s.accepts(1, 1100.0) && !s.accepts(0, -0.5));
        s.choose_set(SCANS);
        assert!(s.accepts(0, -20.0) && s.accepts(1, 5000.0) && s.accepts(2, 3.0));
    }

    #[test]
    fn a_landmark_beside_the_picture_moves_in_one_direction_at_a_time() {
        let mut s = State::new(None);
        s.choose(5);
        s.sets[s.set].entries[5].landmarks[3] = Mark::At([-75.0, 600.0, 0.0]);
        s.mark = Some(3);
        let at = |s: &State| s.item().landmarks[3].at().unwrap();
        s.nudge([0.0, -1.0, 0.0]);
        assert_eq!(at(&s), [-75.0, 599.0, 0.0]);
        s.nudge([1.0, 0.0, 0.0]);
        s.nudge([-5.0, 0.0, 0.0]);
        assert_eq!(at(&s), [-74.0, 599.0, 0.0]);
        s.move_mark(3, [-74.0, 650.0, 0.0]);
        assert_eq!(at(&s), [-74.0, 650.0, 0.0]);
        s.move_mark(3, [20.0, 650.0, 0.0]);
        s.move_mark(3, [-74.0, 650.0, 0.0]);
        assert_eq!(at(&s), [0.0, 650.0, 0.0]);
    }

    #[test]
    fn a_landmark_beside_the_end_of_a_curve_does_not_hide_where_the_others_are() {
        let mut s = State::new(None);
        s.choose(5);
        s.remove_mark(9);
        let (set, first) = (s.set, s.set().landmarks.len());
        let before = s.expected()[9].unwrap();
        // In the mean the first curve begins on this landmark, here it does not quite.
        let study = s.sets[set].study.as_mut().unwrap();
        study.mean[first] = study.mean[2];
        let there = s.expected()[9].unwrap();
        assert!((0..2).all(|k| (there[k] - before[k]).abs() < 40.0));
    }

    #[test]
    fn what_the_analysis_left_out_is_counted_by_the_reason() {
        let mut s = State::new(None);
        let unfinished = s.set().entries.iter().filter(|e| !e.complete()).count();
        assert_eq!(s.left_out(), [unfinished, 0, 0]);
        // A change since then does not count.
        s.choose(5);
        s.remove_mark(9);
        assert_eq!(s.left_out(), [unfinished, 0, 0]);
        let set = s.set;
        s.sets[set].entries[7].traces[0].clear();
        assert!(s.untraced(&s.set().entries[7]));
        s.sets[set]
            .study
            .as_mut()
            .unwrap()
            .analysed
            .retain(|i| ![7, 8].contains(i));
        assert_eq!(s.left_out(), [unfinished, 1, 1]);
    }

    #[test]
    fn a_drawing_shows_the_landmarks_as_they_are_now() {
        let mut s = State::new(None);
        s.choose(9);
        s.move_mark(3, [300.0, 200.0, 0.0]);
        let shape = s.configuration(s.item());
        let mean = &s.set().study.as_ref().unwrap().mean;
        assert_eq!((shape.len(), shape[3]), (mean.len(), Some([300.0, 200.0])));
        s.remove_mark(3);
        assert_eq!(s.configuration(s.item())[3], None);
        for item in [5, 9] {
            // The analysis still has it where it was.
            let entry = s.as_analysed(item);
            let own = s.configuration(&entry).into_iter().flatten();
            let there = s.set().configuration(&entry).unwrap();
            assert_eq!(own.collect::<Vec<_>>().concat(), there.coords());
        }
        assert!(s.as_analysed(9).landmarks[3].at().is_some());
    }

    #[test]
    fn where_nobody_has_named_landmarks_there_is_always_one_more() {
        let mut s = State::new(None);
        s.choose_set(SCANS);
        s.sets[SCANS].landmarks.clear();
        s.sets[SCANS].entries[0].landmarks.clear();
        for i in 0..3 {
            s.place([f64::from(i), 0.0, 0.0]);
        }
        s.remove_mark(1);
        assert_eq!(s.item().landmarks.len(), 2);
        s.undo();
        assert_eq!(s.item().landmarks.len(), 3);
    }

    #[test]
    fn a_library_comes_before_the_rest_and_replaces_an_earlier_one() {
        let mut s = State::new(None);
        let example = s.set().id;
        s.choose(5);
        s.remove_mark(1);
        s.import(modan3_study::demo(), false);
        assert_eq!((s.sets.len(), s.imported(), s.set().id), (6, 3, example));
        assert_eq!((s.set, s.selected()), (4, 5));
        assert!(s.starts_part(3) && !s.starts_part(0) && s.holds_sets(3));
        s.import(modan3_study::demo(), true);
        assert_eq!((s.sets.len(), s.set), (6, 1));
        s.choose(8);
        s.remove_mark(2);
        // What belongs to a set that is gone cannot be undone; the rest still can.
        s.import(modan3_study::demo(), true);
        assert_eq!((s.set, s.selected()), (1, 0));
        s.undo();
        assert_eq!(
            (s.set().id, s.selected(), s.can_undo()),
            (example, 5, false)
        );
        // A library without anything in it leaves only the example.
        s.choose_set(1);
        s.import(Vec::new(), true);
        assert_eq!((s.sets.len(), s.set().id), (3, example));
    }
}
