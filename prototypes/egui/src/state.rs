//! What the window works on, without drawing anything: the data sets, what is chosen, and every
//! change to landmarks and curves with its undoing.

use modan3_core::curve::resample;
use modan3_core::efa::{Efa, Normalization};
use modan3_core::warp::Warp;
use modan3_demo::{CURVES, Form, GROUPS, Kind, LANDMARK_NAMES, PICTURE, Study, points};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Screen {
    Library,
    Landmarks,
    Space,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum By {
    Genus,
    Locality,
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Select,
    Landmark,
    Curve,
}

/// A landmark of one specimen. On photographs the third coordinate is 0.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Mark {
    pub at: Option<[f64; 3]>,
    /// Looked for and not there, so it is not asked for again.
    pub absent: bool,
}

/// Everything about a specimen that can be undone.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Work {
    pub marks: Vec<Mark>,
    /// As traced, in the order of [`CURVES`].
    pub traces: Vec<Vec<[f64; 2]>>,
    /// Around the whole body, closed.
    pub outline: Vec<[f64; 2]>,
}

pub struct Item {
    pub name: String,
    pub note: String,
    pub genus: usize,
    pub locality: usize,
    /// Whether there is a photograph.
    pub pictured: bool,
    pub form: Option<Form>,
    pub work: Work,
}

pub struct Set {
    pub title: String,
    /// Models instead of photographs.
    pub solid: bool,
    /// Whether the landmarks are those of [`LANDMARK_NAMES`]; otherwise they are only counted.
    pub named: bool,
    pub items: Vec<Item>,
    pub selected: usize,
}

struct Step {
    set: usize,
    item: usize,
    work: Work,
    semi: [usize; 2],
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
    pub study: Study,
    pub localities: Vec<&'static str>,
    pub sets: Vec<Set>,
    pub set: usize,
    pub screen: Screen,
    pub tool: Tool,
    /// The landmark in hand.
    pub mark: Option<usize>,
    /// The curve in hand; the outline comes after [`CURVES`].
    pub curve: Option<usize>,
    /// Semi-landmarks on each of [`CURVES`], the same for all specimens: an analysis cannot
    /// compare specimens with different numbers.
    pub semi: [usize; 2],
    pub harmonics: usize,
    undo: Vec<Step>,
    redo: Vec<Step>,
}

pub const PHOTOS: usize = 0;
pub const SCANS: usize = 1;
pub const OUTLINE: usize = CURVES.len();
const SCANNED: usize = 6;

impl State {
    /// `opened` is the name of the model given at the start.
    pub fn new(opened: Option<String>) -> Self {
        let study = Study::new();
        let mut localities: Vec<&str> = study.entries.iter().map(|e| e.locality).collect();
        localities.sort_unstable();
        localities.dedup();
        let locality = |name: &str| localities.iter().position(|l| *l == name).unwrap_or(0);
        let photos = study.entries.iter().map(|e| Item {
            name: e.name.clone(),
            note: String::new(),
            genus: e.group,
            locality: locality(e.locality),
            pictured: e.kind == Kind::Photograph,
            form: Some(e.form),
            work: Work {
                marks: e.landmarks.iter().map(|at| flat(*at)).collect(),
                traces: e.traces.clone(),
                outline: e.form.outline(PICTURE),
            },
        });
        let scans = study.entries[..SCANNED].iter().map(|e| Item {
            name: e.name.clone(),
            note: String::new(),
            genus: e.group,
            locality: locality(e.locality),
            pictured: false,
            form: Some(e.form),
            work: Work {
                marks: e.form.landmarks_3d().into_iter().map(placed).collect(),
                ..Work::default()
            },
        });
        let set = |title: &str, solid, named, items| Set {
            title: title.to_owned(),
            solid,
            named,
            items,
            selected: 0,
        };
        let mut sets = vec![
            set("등쪽 사진", false, true, photos.collect()),
            set("3D 스캔", true, true, scans.collect()),
        ];
        if let Some(name) = &opened {
            let item = Item {
                name: name.clone(),
                note: String::new(),
                genus: 0,
                locality: 0,
                pictured: false,
                form: None,
                work: Work::default(),
            };
            sets.push(set(name, true, false, vec![item]));
        }
        let mut state = Self {
            localities,
            set: if opened.is_some() { SCANS + 1 } else { PHOTOS },
            screen: if opened.is_some() {
                Screen::Landmarks
            } else {
                Screen::Library
            },
            sets,
            study,
            tool: Tool::Landmark,
            mark: None,
            curve: None,
            semi: CURVES.map(|c| c.1),
            harmonics: 8,
            undo: Vec::new(),
            redo: Vec::new(),
        };
        state.mark = state.first();
        state
    }

    pub fn set(&self) -> &Set {
        &self.sets[self.set]
    }

    pub fn item(&self) -> &Item {
        let set = self.set();
        &set.items[set.selected]
    }

    fn work(&mut self) -> &mut Work {
        let set = &mut self.sets[self.set];
        &mut set.items[set.selected].work
    }

    /// Whether these are the specimens given at the start and not the user's own file.
    pub fn has_groups(&self) -> bool {
        self.set().named
    }

    pub fn choose_set(&mut self, set: usize) {
        if set != self.set {
            self.set = set;
            self.mark = self.first();
            self.curve = None;
            if self.set().solid && self.tool == Tool::Curve {
                self.tool = Tool::Landmark;
            }
        }
    }

    pub fn choose(&mut self, item: usize) {
        if item != self.set().selected {
            self.sets[self.set].selected = item;
            self.mark = self.first();
        }
    }

    pub fn group_names(&self, by: By) -> Vec<&'static str> {
        match by {
            By::Genus => GROUPS.to_vec(),
            By::Locality => self.localities.clone(),
            By::Nothing => vec![""],
        }
    }

    pub fn group_of(item: &Item, by: By) -> usize {
        match by {
            By::Genus => item.genus,
            By::Locality => item.locality,
            By::Nothing => 0,
        }
    }

    /// Short and full name of a landmark.
    pub fn landmark_name(&self, mark: usize) -> (&'static str, &'static str) {
        let names = self.set().named.then(|| LANDMARK_NAMES.get(mark)).flatten();
        names.copied().unwrap_or(("", ""))
    }

    /// The first landmark that is still to be placed.
    pub fn next_open(&self) -> Option<usize> {
        self.item().work.next_open()
    }

    /// The landmark that is in hand when a specimen comes up: the next to place, or the first.
    fn first(&self) -> Option<usize> {
        let any = (!self.item().work.marks.is_empty()).then_some(0);
        self.next_open().or(any)
    }

    /// Where a landmark that is not placed should be, going by the mean shape and all that is
    /// placed. Only on photographs.
    pub fn expected(&self, mark: usize) -> Option<[f64; 2]> {
        if self.set().solid {
            return None;
        }
        // The curves help as well: the edge of the tail leads to its end.
        let placed = self.configuration(self.set().selected).into_iter();
        let all = placed.zip(&self.study.mean);
        let (here, mean): (Vec<_>, Vec<_>) = all.filter_map(|(a, mean)| Some((a?, *mean))).unzip();
        if here.len() < 3 {
            return None;
        }
        let at = Warp::new(&points(&mean), &points(&here))
            .and_then(|w| w.apply(&points(&[self.study.mean[mark]])))
            .ok()?;
        Some([at.coords()[0], at.coords()[1]])
    }

    /// Call before a change.
    fn remember(&mut self, run: Option<Run>) {
        let (set, item) = (self.set, self.set().selected);
        self.redo.clear();
        let same = |s: &Step| run.is_some() && (s.set, s.item, s.run) == (set, item, run);
        if !self.undo.last().is_some_and(same) {
            let (work, semi) = (self.item().work.clone(), self.semi);
            self.undo.push(Step {
                set,
                item,
                work,
                semi,
                run,
            });
        }
    }

    /// The nearest place where a landmark can be: a photograph has edges.
    fn within(&self, at: [f64; 3]) -> [f64; 3] {
        if self.set().solid {
            return at;
        }
        let [x, y] = [0, 1].map(|k| at[k].clamp(0.0, PICTURE[k] as f64));
        [x, y, 0.0]
    }

    /// Whether a landmark can be there.
    pub fn accepts(&self, at: [f64; 3]) -> bool {
        self.within(at) == at
    }

    /// Places the landmark in hand if it is open, or else the next open one, and goes on to
    /// the one after it. In a file without named landmarks there is always one more.
    pub fn place(&mut self, at: [f64; 3]) {
        if !self.accepts(at) {
            return;
        }
        let open = |m: &usize| {
            let mark = self.item().work.marks.get(*m);
            mark.is_some_and(|m| m.at.is_none())
        };
        let mut target = self.mark.filter(open).or(self.next_open());
        if target.is_none() && !self.set().named {
            target = Some(self.item().work.marks.len());
        }
        let Some(target) = target else { return };
        self.remember(None);
        let marks = &mut self.work().marks;
        if target == marks.len() {
            marks.push(Mark::default());
        }
        marks[target] = placed(at);
        self.mark = self.next_open().or(Some(target));
    }

    /// Call when the pointer takes hold of a landmark or a point of a curve.
    pub fn grab(&mut self) {
        self.remember(None);
    }

    /// Between [`State::grab`] and letting go.
    pub fn drag_mark(&mut self, mark: usize, at: [f64; 3]) {
        let at = self.within(at);
        if let Some(m) = self.work().marks.get_mut(mark) {
            *m = placed(at);
        }
    }

    pub fn drag_curve(&mut self, curve: usize, point: usize, at: [f64; 2]) {
        let [x, y, _] = self.within([at[0], at[1], 0.0]);
        let work = self.work();
        let line = if curve == OUTLINE {
            Some(&mut work.outline)
        } else {
            work.traces.get_mut(curve)
        };
        if let Some(p) = line.and_then(|l| l.get_mut(point)) {
            *p = [x, y];
        }
    }

    /// A step with an arrow key.
    pub fn nudge(&mut self, by: [f64; 3]) {
        let Some(mark) = self.mark else { return };
        let Some(at) = self.item().work.marks.get(mark).and_then(|m| m.at) else {
            return;
        };
        let to = self.within([0, 1, 2].map(|k| at[k] + by[k]));
        if to != at {
            self.remember(Some(Run::Nudge(mark)));
            self.drag_mark(mark, to);
        }
    }

    pub fn set_semi(&mut self, curve: usize, count: usize) {
        if self.semi[curve] != count {
            self.remember(Some(Run::Semi(curve)));
            self.semi[curve] = count;
        }
    }

    pub fn move_mark(&mut self, mark: usize, at: [f64; 3]) {
        self.remember(None);
        self.drag_mark(mark, at);
    }

    /// Takes a landmark away again. In a file without named landmarks the later ones move up.
    pub fn remove_mark(&mut self, mark: usize) {
        let Some(m) = self.item().work.marks.get(mark) else {
            return;
        };
        if *m == Mark::default() {
            return;
        }
        self.remember(None);
        if self.set().named {
            self.work().marks[mark] = Mark::default();
            self.mark = Some(mark);
        } else {
            self.work().marks.remove(mark);
            self.mark = None;
        }
    }

    pub fn set_absent(&mut self, mark: usize, absent: bool) {
        if mark < self.item().work.marks.len() {
            self.remember(None);
            self.work().marks[mark] = Mark { at: None, absent };
            self.mark = if absent { self.next_open() } else { Some(mark) };
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.undo.pop() {
            let back = self.exchange(step);
            self.redo.push(back);
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.redo.pop() {
            let back = self.exchange(step);
            self.undo.push(back);
        }
    }

    /// Goes to the specimen of a step, so that the user sees what changes.
    fn exchange(&mut self, step: Step) -> Step {
        self.choose_set(step.set);
        self.choose(step.item);
        let work = std::mem::replace(self.work(), step.work);
        let semi = std::mem::replace(&mut self.semi, step.semi);
        let marks = &self.item().work.marks;
        if *marks != work.marks {
            let changed = (0..marks.len()).find(|i| marks.get(*i) != work.marks.get(*i));
            self.mark = changed.or(self.next_open());
            self.curve = None;
        }
        Step { work, semi, ..step }
    }

    /// Whether a photographed specimen is no longer as it was when the analysis was made.
    pub fn changed(&self, item: usize) -> bool {
        let (work, entry) = (
            &self.sets[PHOTOS].items[item].work,
            &self.study.entries[item],
        );
        let marks = work.marks.iter().map(|m| m.at.map(|a| [a[0], a[1]]));
        !marks.eq(entry.landmarks.iter().copied()) || work.traces != entry.traces
    }

    /// Whether another analysis would come to another result.
    pub fn outdated(&self) -> bool {
        self.semi != CURVES.map(|c| c.1)
            || (0..self.sets[PHOTOS].items.len()).any(|i| self.changed(i))
    }

    /// Landmarks and semi-landmarks of a photographed specimen, as an analysis takes them.
    pub fn configuration(&self, item: usize) -> Vec<Option<[f64; 2]>> {
        let work = &self.sets[PHOTOS].items[item].work;
        let marks = work.marks.iter().map(|m| m.at.map(|a| [a[0], a[1]]));
        let semi = (work.traces.iter().zip(CURVES)).flat_map(|(trace, (_, count))| {
            let even = evenly(trace, count);
            (0..count).map(move |k| even.as_ref().map(|e| e[k]))
        });
        marks.chain(semi).collect()
    }

    /// Position in the analysis of a photographed specimen.
    pub fn analysed(&self, item: usize) -> Option<usize> {
        self.study.analysed.iter().position(|i| *i == item)
    }

    /// The outline drawn again from its Fourier coefficients.
    pub fn outline_again(&self) -> Option<Vec<[f64; 2]>> {
        let trace = points(&self.item().work.outline);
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
        evenly(self.item().work.traces.get(curve)?, self.semi[curve])
    }
}

impl Work {
    pub fn placed(&self) -> usize {
        self.marks.iter().filter(|m| m.at.is_some()).count()
    }

    pub fn complete(&self) -> bool {
        self.placed() == self.marks.len()
    }

    /// The landmarks still to be placed.
    pub fn open(&self) -> impl Iterator<Item = usize> {
        let open = |m: &Mark| m.at.is_none() && !m.absent;
        (0..self.marks.len()).filter(move |i| open(&self.marks[*i]))
    }

    pub fn next_open(&self) -> Option<usize> {
        self.open().next()
    }

    /// The landmarks that were looked for and are not there.
    pub fn absent(&self) -> impl Iterator<Item = usize> {
        (0..self.marks.len()).filter(|i| self.marks[*i].absent)
    }

    /// In the units of the picture or model. `None` until every landmark is placed, since it
    /// would not be comparable.
    pub fn centroid_size(&self) -> Option<f64> {
        let all: Option<Vec<f64>> = self
            .marks
            .iter()
            .map(|m| m.at)
            .collect::<Option<Vec<_>>>()
            .map(|all| all.concat());
        let all = modan3_core::shape::Points::new(3, all?).ok()?;
        (all.len() > 1).then(|| all.centroid_size())
    }
}

/// Points at equal distances along a trace.
fn evenly(trace: &[[f64; 2]], count: usize) -> Option<Vec<[f64; 2]>> {
    let even = resample(&points(trace), count, false).ok()?;
    Some(even.iter().map(|p| [p[0], p[1]]).collect())
}

fn placed(at: [f64; 3]) -> Mark {
    Mark {
        at: Some(at),
        absent: false,
    }
}

fn flat(at: Option<[f64; 2]>) -> Mark {
    at.map_or(Mark::default(), |[x, y]| placed([x, y, 0.0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placing_goes_on_to_the_next_open_landmark() {
        let mut s = State::new(None);
        s.choose(13);
        assert_eq!((s.mark, s.item().work.placed()), (Some(9), 16));
        s.place([1.0, 2.0, 0.0]);
        assert_eq!((s.mark, s.item().work.placed()), (Some(15), 17));
        assert!(s.item().work.centroid_size().is_none());
        s.place([3.0, 4.0, 0.0]);
        assert!(s.item().work.complete() && s.item().work.centroid_size().is_some());
        // All are there: another click must not add or move one.
        let before = s.item().work.clone();
        s.place([5.0, 6.0, 0.0]);
        assert_eq!(s.item().work, before);
    }

    #[test]
    fn an_absent_landmark_is_not_asked_for_again() {
        let mut s = State::new(None);
        s.choose(13);
        s.set_absent(9, true);
        assert_eq!((s.mark, s.next_open()), (Some(15), Some(15)));
        s.set_absent(9, false);
        assert_eq!((s.mark, s.next_open()), (Some(9), Some(9)));
    }

    #[test]
    fn a_missing_landmark_is_expected_close_to_where_it_is() {
        let mut s = State::new(None);
        for item in [4, 11] {
            s.choose(item);
            s.remove_mark(3);
            let at = s.item().work.marks[17].at.unwrap();
            s.remove_mark(17);
            let [x, y] = s.expected(17).unwrap();
            assert!((x - at[0]).hypot(y - at[1]) < 15.0, "{x} {y} {at:?}");
        }
    }

    #[test]
    fn undo_and_redo_go_back_to_the_specimen_that_changed() {
        let mut s = State::new(None);
        s.choose(5);
        let start = s.item().work.clone();
        s.move_mark(3, [10.0, 20.0, 0.0]);
        s.remove_mark(4);
        assert!(s.changed(5) && s.outdated() && !s.changed(8));
        s.choose(8);
        s.undo();
        assert_eq!((s.set().selected, s.mark), (5, Some(4)));
        assert_eq!(s.item().work.marks[3].at, Some([10.0, 20.0, 0.0]));
        s.undo();
        assert!(s.item().work == start && !s.can_undo() && !s.outdated());
        s.redo();
        s.redo();
        assert_eq!(s.item().work.placed(), 17);
        assert!(!s.can_redo());
    }

    #[test]
    fn arrow_keys_on_one_landmark_are_one_step() {
        let mut s = State::new(None);
        s.choose(5);
        s.mark = Some(3);
        let start = s.item().work.clone();
        for _ in 0..4 {
            s.nudge([1.0, 0.0, 0.0]);
        }
        let moved = s.item().work.marks[3].at.unwrap()[0] - start.marks[3].at.unwrap()[0];
        assert!((moved - 4.0).abs() < 1e-9);
        s.mark = Some(4);
        s.nudge([0.0, -1.0, 0.0]);
        s.undo();
        s.undo();
        assert!(s.item().work == start && !s.can_undo());
    }

    #[test]
    fn semi_landmarks_and_the_outline_follow_a_dragged_point() {
        let mut s = State::new(None);
        let (semi, outline) = (s.semi_landmarks(0).unwrap(), s.outline_again().unwrap());
        assert_eq!(semi.len(), CURVES[0].1);
        s.grab();
        s.drag_curve(0, 12, [450.0, 100.0]);
        s.drag_curve(OUTLINE, 0, [450.0, 100.0]);
        assert!(s.semi_landmarks(0).unwrap() != semi);
        assert!(s.outline_again().unwrap() != outline);
        s.undo();
        assert!(s.semi_landmarks(0).unwrap() == semi);
    }

    #[test]
    fn the_number_of_semi_landmarks_is_one_for_all_and_can_be_undone() {
        let mut s = State::new(None);
        let count = CURVES[0].1;
        s.set_semi(0, count + 1);
        s.set_semi(0, count + 2);
        s.choose(7);
        assert_eq!(s.semi_landmarks(0).unwrap().len(), count + 2);
        assert!(s.outdated());
        s.undo();
        assert_eq!(s.semi, [count, CURVES[1].1]);
        assert!(!s.can_undo() && !s.outdated());
        s.redo();
        assert_eq!(s.semi[0], count + 2);
    }

    #[test]
    fn landmarks_and_curves_stay_within_the_picture() {
        let mut s = State::new(None);
        s.choose(5);
        s.grab();
        s.drag_mark(3, [-20.0, 5000.0, 0.0]);
        assert_eq!(s.item().work.marks[3].at, Some([0.0, 1100.0, 0.0]));
        s.drag_curve(0, 4, [1e9, -1.0]);
        assert_eq!(s.item().work.traces[0][4], [900.0, 0.0]);
        assert!(!s.accepts([10.0, 1100.5, 0.0]) && s.accepts([10.0, 1100.0, 0.0]));
        s.choose_set(SCANS);
        assert!(s.accepts([-20.0, 5000.0, 3.0]));
    }

    #[test]
    fn a_drawing_shows_the_landmarks_as_they_are_now() {
        let mut s = State::new(None);
        s.choose(9);
        s.move_mark(3, [300.0, 200.0, 0.0]);
        let shape = s.configuration(9);
        assert_eq!(
            (shape.len(), shape[3]),
            (s.study.mean.len(), Some([300.0, 200.0]))
        );
        s.remove_mark(3);
        assert_eq!(s.configuration(9)[3], None);
        let own = s.configuration(5).into_iter().flatten().collect::<Vec<_>>();
        let entry = s.study.entries[5].configuration().unwrap();
        assert_eq!(own.concat(), entry.coords());
    }

    #[test]
    fn an_opened_file_takes_as_many_landmarks_as_are_clicked() {
        let mut s = State::new(Some("scan.obj".to_owned()));
        assert!(s.set().solid && s.screen == Screen::Landmarks);
        for i in 0..3 {
            s.place([f64::from(i), 0.0, 0.0]);
        }
        s.remove_mark(1);
        assert_eq!(s.item().work.marks.len(), 2);
        s.undo();
        assert_eq!(s.item().work.marks.len(), 3);
    }
}
