//! Writing into cells: the one in hand, the keys and the pointer that move the hand, and the field
//! that takes what is typed. What a change does is written in `modan3_study`.

use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::text::{CCursor, CCursorRange};
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Align2, Area, Color32, Context, Direction, Event, EventFilter, FocusDirection, FontId,
    Frame, Galley, Id, ImeEvent, Key, LayerId, Layout as Laying, Margin, Modifiers, Order,
    PointerButton, Pos2, Rect, Role, Sense, SurrenderFocusOn, Ui, UiBuilder, Vec2, ViewportCommand,
    pos2, vec2,
};
use modan3_study::{Cell, Change, Done, Field, Set};

use super::table::{Columns, ROW};
use super::{Layout, Way, amount, letters};
use crate::App;
use crate::state::{Place, Screen};
use crate::theme::{self, BODY, italic, regular};
use crate::widgets;

/// Where a cell stands: in the table, or among the facts of the chosen specimen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Table,
    Facts,
}

/// A cell in hand. It is a text field that has the keyboard, so that a word can be composed in it
/// from its first letter on.
pub struct Hand {
    pub entry: usize,
    pub field: Field,
    pub place: Part,
    /// The corner across of all cells that are chosen.
    pub to: (usize, Field),
    /// What stands in the field.
    draft: String,
    /// While something is written. A cell that is only held has all of its text selected.
    writing: Option<Writing>,
}

impl Hand {
    /// Whether this cell is in hand.
    pub fn is(&self, entry: usize, field: Field, place: Part) -> bool {
        (self.entry, self.field, self.place) == (entry, field, place)
    }
}

struct Writing {
    /// What the user has written. A suggestion that was picked stands in the draft in its place.
    typed: String,
    /// Other values of the variable with the number of specimens that have them.
    offered: Vec<(String, usize)>,
    pick: Option<usize>,
    /// Whether anything was typed or picked. Else the cell is only open.
    touched: bool,
}

/// More suggestions than this are not shown.
const OFFERED: usize = 7;

/// What the table and the facts remember about their cells.
#[derive(Default)]
pub struct Cells {
    hand: Option<Hand>,
    /// The text to select before the field is drawn next.
    start: Option<Start>,
    /// Why something could not be done, or not all of it.
    problem: Option<String>,
    drag: Option<Drag>,
    /// Where a cell or a row was pressed last, and when that was or when it was let go.
    pressed: Option<(Pos2, f64)>,
    cut: Option<Cut>,
    /// The first variable that has a column, if not all fit.
    pub(super) first: usize,
    /// A variable whose column is wanted in view.
    pub(super) show: Option<usize>,
    /// The user went to other columns than that of the cell in hand.
    away: bool,
    /// A specimen whose row is wanted in view.
    reveal: Option<usize>,
    /// How far the rows are scrolled, and how far they should be.
    pub(super) offset: f32,
    pub(super) pull: Option<f32>,
    /// The specimen in hand and where its row was. If other rows come before it, it stays there.
    anchor: Option<(usize, f32)>,
    /// How far the columns were turned, in parts of one.
    pub(super) turned: f32,
    /// A cell among the facts that must not be left out.
    pub(super) kept: Option<(usize, Field)>,
    /// Of the last frame: the rows and columns, the facts, the cell in hand and its text.
    pub(super) shown: Option<Shown>,
    pub(super) facts: Vec<(Field, Rect)>,
    pub(super) spot: Option<Rect>,
    text: Option<(Arc<Galley>, Pos2)>,
}

/// A selection for the field of the cell in hand.
struct Start {
    /// Nothing of the text before can be undone any more, and nothing is being composed.
    fresh: bool,
    range: CCursorRange,
}

/// The pointer went down on a cell and has not come up yet.
struct Drag {
    /// Whether it was in hand before: letting it go there begins the writing.
    again: bool,
    /// Where on the screen that was, and whether the pointer was ever far from there. Until then
    /// it chooses no other cells: the rows may have moved below it.
    from: Pos2,
    far: bool,
}

/// From this distance on the pointer drags.
const FAR: f32 = 4.0;

/// Cells of the table were cut. Their rows stay where they are as long as the hand is on one of
/// them, so that the same can be pasted there again.
struct Cut {
    rows: Vec<usize>,
    /// [`State::words`] before that.
    words: u64,
    groups: Groups,
}

/// To which group each specimen belongs: the place of its value and the value.
type Groups = Vec<(Option<usize>, String)>;

/// Where the table was drawn.
pub(super) struct Shown {
    /// What is seen of the rows.
    pub rows: Rect,
    pub columns: Rc<Columns>,
}

/// Rows and columns of all cells that are chosen, first and last.
pub(super) struct Range {
    rows: [usize; 2],
    fields: [usize; 2],
    /// Of the note.
    last: usize,
}

impl Range {
    pub fn contains(&self, row: usize, field: Field) -> bool {
        let within = |[a, b]: [usize; 2], i: usize| a <= i && i <= b;
        within(self.rows, row) && within(self.fields, place_of(field, self.last))
    }

    pub fn count(&self) -> usize {
        let long = |[a, b]: [usize; 2]| b - a + 1;
        long(self.rows) * long(self.fields)
    }
}

/// Of a column among all that are cells. That of the note is the `last`.
fn place_of(field: Field, last: usize) -> usize {
    match field {
        Field::Name => 0,
        Field::Value(v) => (v + 1).min(last),
        Field::Note => last,
    }
}

/// What the pointer went down on.
enum Target {
    Cell(usize, Field),
    Fact(Field),
    /// Beside the cells of a specimen.
    Row(usize),
    /// An arrow that turns the columns.
    Arrow,
    /// Something that moves the table only.
    Bar,
    Nothing,
}

/// What stands between the keyboard and the fields.
#[derive(Default)]
pub struct Keyboard {
    /// What the input method is composing. It stands in the field already.
    composing: String,
    /// What was composed when its field was left. Some input methods send it once more after
    /// that, and it would end up in the next field.
    late: Option<String>,
    /// The input method has to begin anew.
    interrupt: bool,
    /// The field that had the keyboard in the last frame.
    focus: Option<Id>,
    /// Keys that wait for the next frame, since what was typed before them has to be taken in
    /// first.
    later: Vec<Event>,
    /// Whether something is written into the cell in hand in this frame.
    given: bool,
    /// Other sets have come while the user had the keys in use, or he has done something just after
    /// that and was not heard. He may not have seen it yet, so until he presses something they move
    /// nothing and change nothing.
    pub astray: bool,
}

impl Keyboard {
    /// Follows what is being composed. `false` if the event must not be heard any more.
    fn hear(&mut self, event: &Event) -> bool {
        match event {
            Event::Ime(ImeEvent::Preedit { text, .. }) => {
                if !text.is_empty() {
                    self.late = None;
                }
                self.composing.clone_from(text);
            }
            Event::Ime(ImeEvent::Commit(text)) if !text.is_empty() => {
                self.composing.clear();
                return self.late.take().is_none_or(|late| late != *text);
            }
            Event::Text(_) | Event::Key { pressed: true, .. } => self.late = None,
            _ => {}
        }
        true
    }

    /// Whether something that was typed still has to be taken in.
    pub fn is_behind(&self) -> bool {
        !self.later.is_empty()
    }

    /// Whether anything had the keyboard in the last frame. Escape takes that away first.
    pub fn was_somewhere(&self) -> bool {
        self.focus.is_some()
    }

    /// The field is left, or its text is another now. What was composed so far stays in it.
    pub fn part(&mut self) {
        if !self.composing.is_empty() {
            self.late = Some(std::mem::take(&mut self.composing));
            self.interrupt = true;
        }
    }
}

/// The same for every cell, or else the input method would begin anew with each.
fn field_id() -> Id {
    Id::unique("cell in hand")
}

fn suggestions_id() -> Id {
    Id::unique("suggestions")
}

fn by_keyboard(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { .. }
            | Event::Text(_)
            | Event::Ime(_)
            | Event::Copy
            | Event::Cut
            | Event::Paste(_)
    )
}

/// Something typed, also if it is still being composed.
fn is_text(event: &Event) -> bool {
    match event {
        Event::Text(text) | Event::Ime(ImeEvent::Commit(text) | ImeEvent::Preedit { text, .. }) => {
            !text.is_empty()
        }
        _ => false,
    }
}

/// Something new that the user does.
pub(super) fn is_anew(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { pressed: true, .. } | Event::PointerButton { pressed: true, .. }
    )
}

/// This key with Ctrl, or with Cmd on macOS. With a Hangul keyboard it is the one at the same
/// place.
fn is_command(event: &Event, wanted: Key) -> bool {
    match event {
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => *key == wanted && modifiers.command && !modifiers.alt && !modifiers.shift,
        _ => false,
    }
}

/// The keys that take a cell in hand if there is none.
const ENTRANCES: [Key; 6] = [
    Key::ArrowLeft,
    Key::ArrowRight,
    Key::ArrowUp,
    Key::ArrowDown,
    Key::Enter,
    Key::F2,
];

fn takes_in_hand(event: &Event) -> bool {
    matches!(event, Event::Key { key, pressed: true, .. } if ENTRANCES.contains(key))
}

/// The left button going down.
fn is_press(event: &Event) -> bool {
    matches!(
        event,
        Event::PointerButton {
            button: PointerButton::Primary,
            pressed: true,
            ..
        }
    )
}

/// All text of a cell, seen from its beginning.
fn all_of(text: &str) -> CCursorRange {
    CCursorRange::two(CCursor::end_of_str(text), CCursor::default())
}

impl Cells {
    pub fn hand(&self) -> Option<&Hand> {
        self.hand.as_ref()
    }

    pub(super) fn in_table(&self) -> Option<&Hand> {
        self.hand.as_ref().filter(|h| h.place == Part::Table)
    }

    /// Whether something is being written, and not only a cell held.
    pub fn writing(&self) -> bool {
        self.hand.as_ref().is_some_and(|h| h.writing.is_some())
    }

    /// What is being written.
    pub(super) fn draft(&self) -> Option<&str> {
        let hand = self.hand.as_ref().filter(|h| h.writing.is_some());
        hand.map(|h| h.draft.as_str())
    }

    /// The variable that has to have a column.
    pub(super) fn wanted(&mut self) -> Option<usize> {
        let own = self.in_table().filter(|_| !self.away).map(|h| h.field);
        let own = match own {
            Some(Field::Value(v)) => Some(v),
            _ => None,
        };
        self.show.take().or(own)
    }

    /// To other columns, by so many. The cell in hand can go out of sight.
    pub(super) fn turn(&mut self, by: isize) {
        self.first = self.first.saturating_add_signed(by);
        self.away = true;
    }

    /// Which state of the tables the rows are to show, if this is what it is `now`.
    pub(super) fn state_of_rows(&self, now: u64) -> u64 {
        self.cut.as_ref().map_or(now, |cut| cut.words)
    }

    /// Whether cells were cut, and the hand is still on one of their rows.
    pub(super) fn cut_out(&self) -> bool {
        self.cut.is_some()
    }

    /// Brings the cell in hand into view.
    fn bring_hand(&mut self) {
        if let Some((entry, field)) = self.hand.as_ref().map(|h| (h.entry, h.field)) {
            self.bring(entry, field);
        }
    }

    /// Brings a cell into view.
    fn bring(&mut self, entry: usize, field: Field) {
        self.reveal = Some(entry);
        if let Field::Value(v) = field {
            self.show = Some(v);
        }
        self.away = self.hand.as_ref().is_some_and(|h| h.field != field);
    }

    /// The variables of the set have other places now.
    pub(super) fn moved(&mut self, done: &Done) {
        self.cut = None;
        let place = |v: usize| done.places.get(v).copied().flatten();
        let now = |field: Field| match field {
            Field::Value(v) => place(v).map(Field::Value),
            other => Some(other),
        };
        self.hand = self.hand.take().and_then(|hand| {
            let field = now(hand.field)?;
            let to = now(hand.to.1).map_or((hand.entry, field), |f| (hand.to.0, f));
            Some(Hand { field, to, ..hand })
        });
        self.first = place(self.first).unwrap_or(self.first);
        self.kept = self.kept.and_then(|(e, f)| Some((e, now(f)?)));
    }
}

/// Other values of the variable of a cell: the most frequent first, or once something was `typed`,
/// those that begin with it and then those that have it in them. None if that would not help.
fn offered(set: &Set, hand: &Hand, typed: Option<&str>) -> Vec<(String, usize)> {
    let Field::Value(variable) = hand.field else {
        return Vec::new();
    };
    // Several cells can be given the value of the one in hand.
    let only = hand.to == (hand.entry, hand.field);
    let own = set.text(hand.entry, hand.field);
    let mut all = set.counted(variable);
    all.retain(|(value, _)| !only || *value != own);
    if let Some(typed) = typed.map(str::trim) {
        let start = letters(typed);
        let rank = |value: &str| match letters(value).find(&start) {
            Some(0) => Some(0),
            Some(_) => Some(1),
            None => None,
        };
        let mut ranked: Vec<_> = (all.into_iter())
            .filter_map(|v| Some((rank(v.0)?, v)))
            .collect();
        ranked.sort_by_key(|v| v.0);
        all = ranked.into_iter().map(|v| v.1).collect();
        if matches!(all[..], [(value, _)] if value == typed) {
            return Vec::new();
        }
    }
    let all = all.into_iter().take(OFFERED);
    all.map(|(value, count)| (value.to_owned(), count))
        .collect()
}

/// Taking the hand to a cell and away from it, and what is changed with it.
impl App {
    /// The set to which the hand belongs. Another one may have been chosen just now.
    fn own_set(&self) -> Option<&Set> {
        self.state.sets.iter().find(|s| s.id == self.showing)
    }

    /// Why a cell cannot be changed, or was not.
    pub(super) fn cell_problem(&self) -> Option<&str> {
        let refused = self.state.refused_at(Place::Cells);
        refused.or(self.library.cells.problem.as_deref())
    }

    /// What a cell shows, and what its field opens with.
    fn own_text(&self, entry: usize, field: Field) -> String {
        let line = self.own_set().map(|s| s.line(entry, field));
        line.unwrap_or_default().into_owned()
    }

    /// The rows of the table as they were shown last.
    fn rows(&self) -> Option<Rc<Layout>> {
        let layout = self.library.layout.as_ref()?;
        layout.0.table.then(|| layout.1.clone())
    }

    /// Takes a cell in hand. Among the facts it can be written in at once.
    fn hold(&mut self, entry: usize, field: Field, place: Part, write: bool) {
        self.keyboard.part();
        let rows = self.rows();
        let draft = self.own_text(entry, field);
        let cells = &mut self.library.cells;
        cells.anchor = rows.and_then(|r| Some((entry, r.tops[r.row(entry)?])));
        // The rows that were cut go to their new places when the hand is on none of them.
        let cut = cells.cut.take();
        cells.cut = cut.filter(|c| place == Part::Table && c.rows.contains(&entry));
        cells.start = Some(Start {
            fresh: true,
            range: all_of(&draft),
        });
        cells.hand = Some(Hand {
            entry,
            field,
            place,
            to: (entry, field),
            draft,
            writing: None,
        });
        cells.bring(entry, field);
        self.state.choose(entry);
        if write {
            self.begin(None);
        }
    }

    /// The cell in hand is only held again, with the text that the set has.
    pub(super) fn hold_again(&mut self) {
        self.keyboard.part();
        let Some(hand) = &self.library.cells.hand else {
            return;
        };
        let draft = self.own_text(hand.entry, hand.field);
        let cells = &mut self.library.cells;
        cells.start = Some(Start {
            fresh: true,
            range: all_of(&draft),
        });
        if let Some(hand) = &mut cells.hand {
            hand.draft = draft;
            hand.writing = None;
        }
    }

    /// Begins to change the text of the cell in hand, with the cursor before this letter if one is
    /// given.
    fn begin(&mut self, letter: Option<usize>) {
        if self.library.cells.hand.is_none() || !self.state.allows(Place::Cells) {
            return;
        }
        let Some(set) = self.state.sets.iter().find(|s| s.id == self.showing) else {
            return;
        };
        let cells = &mut self.library.cells;
        let Some(hand) = &mut cells.hand else { return };
        hand.writing = Some(Writing {
            typed: hand.draft.clone(),
            offered: offered(set, hand, None),
            pick: None,
            touched: false,
        });
        if let Some(letter) = letter {
            let letter = letter.min(hand.draft.chars().count());
            cells.start = Some(Start {
                fresh: cells.start.as_ref().is_some_and(|s| s.fresh),
                range: CCursorRange::one(CCursor::new(letter)),
            });
        }
        cells.bring_hand();
    }

    /// The groups of the specimens, if a variable sorts them.
    fn group_of_each(&self) -> Groups {
        let (Some(set), Some(by)) = (self.own_set(), self.library.by) else {
            return Groups::new();
        };
        let text = |e: usize| set.text(e, Field::Value(by)).to_owned();
        let entries = set.entries.iter().enumerate();
        entries.map(|(i, e)| (e.values[by], text(i))).collect()
    }

    /// Makes a change in the table. Says whether specimens are to go to other groups by it, or
    /// nothing if it could not be made. The reason is then written below the table.
    fn put(&mut self, change: Change) -> Option<bool> {
        // Those that were cut stand where they were before that.
        let cut = self.library.cells.cut.as_ref();
        let before = cut.map_or_else(|| self.group_of_each(), |cut| cut.groups.clone());
        match self.change(self.showing, change) {
            Ok(_) => {
                let now = self.group_of_each();
                // A group with another name stays where it is, and so does one that got its value
                // back.
                let other = |(a, b): (&(_, _), &(_, _))| a.0 != b.0 && a.1 != b.1;
                Some(before.iter().zip(&now).any(other))
            }
            Err(why) => {
                self.library.cells.problem = Some(why);
                None
            }
        }
    }

    /// Puts what is written into its cell, which is then only held. Answers as [`App::put`] does,
    /// and the writing goes on if that could not be done.
    fn put_in(&mut self) -> Option<bool> {
        let hand = self.library.cells.hand.as_ref();
        let Some(hand) = hand.filter(|h| h.writing.is_some()) else {
            return Some(false);
        };
        let moved = self.put(Change::Write(vec![Cell {
            entry: hand.entry,
            field: hand.field,
            text: hand.draft.clone(),
        }]))?;
        self.hold_again();
        Some(moved)
    }

    /// Puts what is written into its cell. The cell stays in hand.
    pub fn settle_cell(&mut self) {
        self.put_in();
    }

    /// Whether something was written that is no change yet. Undo counts it as the last one.
    pub fn unfinished(&self) -> bool {
        let hand = self.library.cells.hand.as_ref();
        let hand = hand.filter(|h| h.writing.is_some());
        let cell = hand.is_some_and(|h| h.draft != self.own_text(h.entry, h.field));
        cell || (self.own_set()).is_some_and(|set| self.library.variables.unfinished(set))
    }

    /// Lets go of the cell in hand. What was written goes into it first, unless it cannot.
    pub fn put_down(&mut self) {
        if let Some(hand) = &self.library.cells.hand {
            let touched = hand.writing.as_ref().is_some_and(|w| w.touched);
            let before = self.state.words;
            self.put_in();
            if touched {
                self.ended(before);
            }
            self.keyboard.part();
            self.library.cells.hand = None;
        }
        self.library.cells.cut = None;
        self.library.cells.drag = None;
    }

    /// Something that was being written has ended. `before` is [`State::words`] from before that.
    pub(super) fn ended(&mut self, before: u64) {
        *self.library.gone_in.get_or_insert(false) |= self.state.words != before;
    }

    /// Writes into the cells that are chosen, or below them. If the variable that sorts the
    /// specimens is among them they go elsewhere, and the hand goes to the cell below them.
    fn write(&mut self, change: Change) -> bool {
        let (Change::Write(cells) | Change::Paste(cells)) = &change else {
            return false;
        };
        if !self.state.allows(Place::Cells) {
            return false;
        }
        let next = self.beyond(cells.iter().map(|c| c.entry), true);
        if self.out_of_sight() {
            self.library.cells.bring_hand();
        }
        let Some(moved) = self.put(change) else {
            return false;
        };
        self.hold_again();
        if moved {
            self.hand_to(next);
        }
        true
    }

    /// Empties the cells that are chosen, which have been copied.
    fn cut(&mut self, rows: &[usize], fields: &[Field]) {
        let known = self.library.cells.cut.take();
        let mut cut = known.unwrap_or_else(|| Cut {
            rows: Vec::new(),
            words: self.state.words,
            groups: self.group_of_each(),
        });
        cut.rows.extend(rows);
        if self.out_of_sight() {
            self.library.cells.bring_hand();
        }
        self.put(Change::clear(rows, fields));
        self.hold_again();
        // Among the facts the hand stays with the specimen anyway.
        if self.library.cells.in_table().is_some() {
            self.library.cells.cut = Some(cut);
        }
    }

    /// Whether no cell of those that are chosen in the table was seen in the last frame.
    fn out_of_sight(&self) -> bool {
        let cells = &self.library.cells;
        let (Some(layout), Some(shown)) = (self.rows(), &cells.shown) else {
            return false;
        };
        let Some(range) = self.range(&layout) else {
            return false;
        };
        let view = cells.offset..=cells.offset + shown.rows.height();
        let whole = |top: &f32| view.contains(top) && view.contains(&(top + ROW));
        let [first, last] = range.rows;
        let rows = layout.tops[first..=last].iter().any(whole);
        !rows || !shown.columns.fields().any(|f| range.contains(first, f))
    }

    /// Takes the hand to another row, if it is in the table.
    fn hand_to(&mut self, entry: Option<usize>) {
        let field = self.library.cells.in_table().map(|h| h.field);
        if let (Some(entry), Some(field)) = (entry, field) {
            self.hold(entry, field, Part::Table, false);
        }
    }

    /// The specimen in the row below all of these, or above them if there is none or if that is
    /// asked for.
    fn beyond(&self, entries: impl Iterator<Item = usize>, below: bool) -> Option<usize> {
        let layout = self.rows()?;
        let rows: Vec<usize> = entries.filter_map(|e| layout.row(e)).collect();
        let (first, last) = (*rows.iter().min()?, *rows.iter().max()?);
        let above = first.checked_sub(1).and_then(|r| layout.order.get(r));
        let under = layout.order.get(last + 1);
        let next = if below {
            under.or(above)
        } else {
            above.or(under)
        };
        next.copied()
    }

    /// Changes a table and tells all who remember one of its variables.
    pub fn change(&mut self, set: u64, change: Change) -> Result<Option<Done>, String> {
        let done = self.state.change(set, change)?;
        if let Some(done) = &done {
            self.follow_variables(done, Way::Anew);
        }
        Ok(done)
    }

    fn follow_variables(&mut self, done: &Done, way: Way) {
        let Some(set) = self.state.sets.iter().find(|s| s.id == done.set) else {
            return;
        };
        let looks = if done.set == self.showing {
            Some((&mut self.library, &mut self.space))
        } else {
            (self.looks.get_mut(&done.set)).map(|(library, space)| (library, space))
        };
        if let Some((library, space)) = looks {
            library.moved(done, set, way);
            space.moved(done, set, way);
        }
    }

    /// Takes the last change of a table back, or does it `again`, and shows where that was.
    pub fn take_back(&mut self, again: bool) {
        // As a new change what is being written would leave nothing to do again. The button is not
        // ready then either.
        if again && self.unfinished() {
            return;
        }
        // This counts as the last change if something was being written.
        self.put_down();
        self.settle_new(false);
        if self.library.gone_in.take() == Some(false) && !again {
            return;
        }
        let done = self.state.take_back(again);
        self.follow_set();
        let done = match done {
            Ok(Some(done)) => done,
            Ok(None) => return,
            Err(why) => {
                // Beside the sheet nothing else could say it.
                if self.library.table {
                    self.library.cells.problem = Some(why);
                } else {
                    self.notice = Some(why);
                }
                return;
            }
        };
        self.follow_variables(&done, if again { Way::Again } else { Way::Back });
        let look = &mut self.library;
        look.cells.problem = None;
        match (done.entry, done.field) {
            (Some(entry), Some(field)) => {
                if look.table {
                    if look.variables.open {
                        // The keys are for the cell now, and it may lie behind the list.
                        self.hide_variables();
                    }
                    self.hold(entry, field, Part::Table, false);
                } else {
                    look.cells.kept = Some((entry, field));
                    self.state.choose(entry);
                }
            }
            (None, Some(Field::Value(v))) => look.cells.show = Some(v),
            _ => {}
        }
    }

    /// Goes to the table and takes the value of the chosen specimen in hand there.
    pub(super) fn show_in_table(&mut self, variable: usize) {
        self.library.table = true;
        let entry = self.state.selected();
        self.hold(entry, Field::Value(variable), Part::Table, false);
    }

    /// The rows that are chosen, which stay in the table even if the search does not find them.
    pub(super) fn in_hand(&self) -> Vec<usize> {
        let Some(hand) = &self.library.cells.hand else {
            return Vec::new();
        };
        let range = self.rows().and_then(|l| Some((self.range(&l)?, l)));
        match range {
            Some((range, layout)) => layout.order[range.rows[0]..=range.rows[1]].to_vec(),
            None => vec![hand.entry],
        }
    }

    pub(super) fn range(&self, layout: &Layout) -> Option<Range> {
        let hand = self.library.cells.in_table()?;
        let row = layout.row(hand.entry)?;
        let other = layout.row(hand.to.0).unwrap_or(row);
        let last = self.state.set().variables.len() + 1;
        let [field, across] = [hand.field, hand.to.1].map(|f| place_of(f, last));
        Some(Range {
            rows: [row.min(other), row.max(other)],
            fields: [field.min(across), field.max(across)],
            last,
        })
    }

    /// The columns of the table that are cells.
    fn fields(&self) -> Vec<Field> {
        let values = (0..self.state.set().variables.len()).map(Field::Value);
        let all = [Field::Name].into_iter().chain(values);
        all.chain([Field::Note]).collect()
    }

    /// The specimens and columns that are chosen, and all from the first of them on.
    fn chosen(&self) -> [(Vec<usize>, Vec<Field>); 2] {
        let Some(hand) = &self.library.cells.hand else {
            return Default::default();
        };
        let range = self.rows().and_then(|l| Some((self.range(&l)?, l)));
        let Some((range, layout)) = range else {
            let one = (vec![hand.entry], vec![hand.field]);
            return [one.clone(), one];
        };
        let ([top, bottom], [left, right]) = (range.rows, range.fields);
        let (rows, fields) = (&layout.order, self.fields());
        [
            (
                rows[top..=bottom].to_vec(),
                fields[left..=right.min(fields.len() - 1)].to_vec(),
            ),
            (rows[top..].to_vec(), fields[left..].to_vec()),
        ]
    }

    /// The cell beside another one, or the last one in that direction.
    fn beside_cell(&self, from: (usize, Field), key: Key, far: bool) -> (usize, Field) {
        let hand = self.library.cells.hand.as_ref();
        if hand.is_some_and(|h| h.place == Part::Facts) {
            let facts = &self.library.cells.facts;
            let at = facts.iter().position(|f| f.0 == from.1);
            let to = match key {
                Key::ArrowDown => at.map(|i| i + 1),
                Key::ArrowUp => at.and_then(|i| i.checked_sub(1)),
                _ => None,
            };
            let to = to.and_then(|i| facts.get(i));
            return (from.0, to.map_or(from.1, |f| f.0));
        }
        let Some(layout) = self.rows() else {
            return from;
        };
        let Some(row) = layout.row(from.0) else {
            return from;
        };
        let fields = self.fields();
        let at = fields.iter().position(|f| *f == from.1).unwrap_or(0);
        let (rows, columns) = (layout.order.len() - 1, fields.len() - 1);
        let view = self.library.cells.shown.as_ref();
        let view = view.map_or(0.0, |s| s.rows.height() / ROW) as usize;
        // One of the rows that were seen stays.
        let page = view.saturating_sub(1).max(1);
        let (row, at) = match (key, far) {
            (Key::ArrowUp, false) => (row.saturating_sub(1), at),
            (Key::ArrowUp, true) => (0, at),
            (Key::ArrowDown, false) => ((row + 1).min(rows), at),
            (Key::ArrowDown, true) => (rows, at),
            (Key::ArrowLeft, false) => (row, at.saturating_sub(1)),
            (Key::ArrowLeft, true) => (row, 0),
            (Key::ArrowRight, false) => (row, (at + 1).min(columns)),
            (Key::ArrowRight, true) => (row, columns),
            (Key::Home, _) => (row, 0),
            (Key::End, _) => (row, columns),
            (Key::PageUp, _) => (row.saturating_sub(page), at),
            (Key::PageDown, _) => ((row + page).min(rows), at),
            _ => (row, at),
        };
        (layout.order[row], fields[at])
    }

    /// The next cell, or the one before: after the end of a row comes the next row.
    fn next_cell(&self, from: (usize, Field), back: bool) -> (usize, Field) {
        let (across, along, end) = if back {
            (Key::ArrowLeft, Key::ArrowUp, Key::ArrowRight)
        } else {
            (Key::ArrowRight, Key::ArrowDown, Key::ArrowLeft)
        };
        let hand = self.library.cells.hand.as_ref();
        if hand.is_some_and(|h| h.place == Part::Facts) {
            return self.beside_cell(from, along, false);
        }
        let to = self.beside_cell(from, across, false);
        if to != from {
            return to;
        }
        let row = self.beside_cell(from, along, false);
        if row == from {
            return from;
        }
        self.beside_cell(row, end, true)
    }
}

/// Keys.
impl App {
    /// The first key in a table that nothing is in hand of takes a cell in hand.
    pub(super) fn enter(&mut self, ui: &Ui, layout: &Layout) {
        if !self.keys_are_free(ui) {
            return;
        }
        let pressed = |k: &Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, *k));
        if !ENTRANCES.iter().any(pressed) {
            return;
        }
        let selected = self.state.selected();
        let entry = layout.row(selected).map(|_| selected);
        if let Some(entry) = entry.or(layout.order.first().copied()) {
            self.hold(entry, Field::Name, Part::Table, false);
            ui.ctx().request_repaint();
        }
    }

    /// Looks through the keys before anything else does. Those that move the hand are done here,
    /// in their order; the field of the cell gets what is written.
    pub fn listen(&mut self, ctx: &Context) {
        let here = self.state.screen == Screen::Library;
        if here && self.library.cells.hand.is_some() {
            let id = field_id();
            if !ctx.memory(|m| m.has_focus(id)) {
                self.keyboard.part();
            }
            ctx.memory_mut(|m| {
                // Tab and the arrows would go on to another control.
                m.move_focus(FocusDirection::None);
                m.request_focus(id);
            });
        }
        self.keyboard.given = false;
        // A row may be chosen, but nothing is in hand and nothing else has the keyboard.
        let mut alone = here
            && self.library.table
            && self.library.cells.hand.is_none()
            && !self.library.variables.open
            && ctx.memory(|m| m.focused().is_none());
        let mut events = std::mem::take(&mut self.keyboard.later);
        events.extend(ctx.input_mut(|i| std::mem::take(&mut i.events)));
        let mut rest = Vec::with_capacity(events.len());
        // Whether what follows has to wait, and whether the field has something to take in.
        let (mut waits, mut fed) = (false, false);
        for event in events {
            if waits && by_keyboard(&event) {
                self.keyboard.later.push(event);
                continue;
            }
            if is_anew(&event) {
                self.state.refused = None;
            }
            if is_command(&event, Key::S) {
                // What was typed before it has to be taken in first, and goes in with this frame.
                self.saving = true;
                waits = true;
                continue;
            }
            if cfg!(target_os = "macos") && is_command(&event, Key::Q) {
                // As the button of the window: it asks if something is not saved.
                ctx.send_viewport_cmd(ViewportCommand::Close);
                continue;
            }
            let hand = here && self.library.cells.hand.is_some();
            let own = hand && self.is_for_cells(&event);
            if own && fed {
                waits = true;
                self.keyboard.later.push(event);
                continue;
            }
            if !self.keyboard.hear(&event) {
                continue;
            }
            if own {
                self.cell_event(ctx, &event);
                continue;
            }
            // A cell that must not be changed does not take in a letter.
            let begins = hand && is_text(&event) && !self.library.cells.writing();
            if begins && !self.state.allows(Place::Cells) {
                continue;
            }
            // Nobody takes these. If they came to the field of the cell that the next key takes in
            // hand, they would be written over its text.
            if alone && by_keyboard(&event) && !matches!(event, Event::Key { .. }) {
                continue;
            }
            // What is typed after it belongs to what was pressed, or to the cell that is taken in
            // hand.
            waits |= here && is_press(&event) || alone && takes_in_hand(&event);
            alone &= !waits;
            if hand && by_keyboard(&event) && !matches!(event, Event::Key { pressed: false, .. }) {
                fed = true;
                self.keyboard.given |= is_text(&event);
            }
            rest.push(event);
        }
        ctx.input_mut(|i| i.events = rest);
        if !self.keyboard.later.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Call when all is drawn: keeps the keyboard and the input method with the same field.
    pub fn end_listening(&mut self, ctx: &Context) {
        let id = field_id();
        let mut focus = ctx.memory(|m| m.focused());
        if self.library.cells.hand.is_none() && focus == Some(id) {
            ctx.memory_mut(|m| m.surrender_focus(id));
            focus = None;
        }
        if focus != self.keyboard.focus {
            self.keyboard.part();
            self.keyboard.focus = focus;
        }
        if std::mem::take(&mut self.keyboard.interrupt) {
            ctx.memory_mut(|m| m.interrupt_ime());
        }
        if !ctx.input(|i| i.pointer.primary_down()) {
            self.library.gone_in = None;
        }
    }

    /// Whether a key does something with the cell in hand, and not with the text in it.
    fn is_for_cells(&self, event: &Event) -> bool {
        let writing = self.library.cells.writing();
        match event {
            Event::Copy | Event::Cut | Event::Paste(_) => !writing,
            Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => match key {
                Key::Enter | Key::F2 | Key::Tab | Key::Escape | Key::ArrowUp | Key::ArrowDown => {
                    true
                }
                Key::ArrowLeft
                | Key::ArrowRight
                | Key::Delete
                | Key::Backspace
                | Key::Home
                | Key::End
                | Key::PageUp
                | Key::PageDown => !writing,
                // Some of the others take words out of a text, and all of it is selected.
                _ => !writing && (modifiers.command || modifiers.ctrl),
            },
            _ => false,
        }
    }

    fn cell_event(&mut self, ctx: &Context, event: &Event) {
        self.library.cells.problem = None;
        match event {
            Event::Cut if !self.state.allows(Place::Cells) => {}
            Event::Copy | Event::Cut => {
                let [(rows, fields), _] = self.chosen();
                ctx.copy_text(self.state.set().copied(&rows, &fields));
                if *event == Event::Cut {
                    self.cut(&rows, &fields);
                }
            }
            Event::Paste(text) => {
                let [(rows, fields), (all_rows, all_fields)] = self.chosen();
                let chosen = [rows.len(), fields.len()];
                let (change, lost) = Change::paste(text, &all_rows, &all_fields, chosen);
                if self.write(change) && lost > 0 {
                    let lost = amount(lost);
                    let words = format!("표에 자리가 없어 칸 {lost}개는 붙이지 않았습니다.");
                    self.library.cells.problem = Some(words);
                }
            }
            Event::Key { key, modifiers, .. } => {
                if self.library.cells.writing() {
                    self.key_while_writing(*key, *modifiers);
                } else {
                    self.key_while_holding(*key, *modifiers);
                }
            }
            _ => {}
        }
    }

    fn key_while_holding(&mut self, key: Key, modifiers: Modifiers) {
        let Some(hand) = &self.library.cells.hand else {
            return;
        };
        let (own, to, place) = ((hand.entry, hand.field), hand.to, hand.place);
        match key {
            Key::ArrowUp
            | Key::ArrowDown
            | Key::ArrowLeft
            | Key::ArrowRight
            | Key::Home
            | Key::End
            | Key::PageUp
            | Key::PageDown => {
                if modifiers.shift && place == Part::Table {
                    let to = self.beside_cell(to, key, modifiers.command);
                    self.reach(to);
                } else {
                    let (entry, field) = self.beside_cell(own, key, modifiers.command);
                    self.hold(entry, field, place, false);
                }
            }
            Key::Enter | Key::F2 if !modifiers.command => self.begin(Some(usize::MAX)),
            Key::Tab => {
                let (entry, field) = self.next_cell(own, modifiers.shift);
                self.hold(entry, field, place, false);
            }
            Key::Delete | Key::Backspace => {
                let [(rows, fields), _] = self.chosen();
                self.write(Change::clear(&rows, &fields));
            }
            Key::Escape if to != own => self.reach(own),
            Key::Escape => self.put_down(),
            Key::Z if modifiers.command => self.take_back(modifiers.shift),
            Key::Y if modifiers.command => self.take_back(true),
            _ => {}
        }
    }

    fn key_while_writing(&mut self, key: Key, modifiers: Modifiers) {
        let hand = self.library.cells.hand.as_mut();
        let Some((hand, writing)) = hand.and_then(|h| {
            let writing = h.writing.as_mut()?;
            Some(((h.entry, h.field, h.place), (writing, &mut h.draft)))
        }) else {
            return;
        };
        let (entry, field, place) = hand;
        match key {
            Key::ArrowUp | Key::ArrowDown if !writing.0.offered.is_empty() => {
                let (writing, draft) = writing;
                let last = writing.offered.len() - 1;
                writing.pick = match (writing.pick, key == Key::ArrowDown) {
                    (None, true) => Some(0),
                    (None, false) => Some(last),
                    (Some(i), true) => Some(i + 1).filter(|i| *i <= last),
                    (Some(i), false) => i.checked_sub(1),
                };
                writing.touched = true;
                let picked = writing.pick.map(|i| &writing.offered[i].0);
                draft.clone_from(picked.unwrap_or(&writing.typed));
                let end = CCursorRange::one(CCursor::new(draft.chars().count()));
                let fresh = !self.keyboard.composing.is_empty();
                self.keyboard.part();
                self.library.cells.start = Some(Start { fresh, range: end });
                self.library.cells.bring_hand();
            }
            Key::Enter if modifiers.command => {
                let text = writing.1.clone();
                let [(rows, fields), _] = self.chosen();
                self.write(Change::fill(&text, &rows, &fields));
            }
            Key::Escape => self.hold_again(),
            Key::Enter | Key::ArrowUp | Key::ArrowDown | Key::Tab => {
                let back = key == Key::ArrowUp || (key != Key::ArrowDown && modifiers.shift);
                let along = if back { Key::ArrowUp } else { Key::ArrowDown };
                let from = (entry, field);
                let mut to = if key == Key::Tab {
                    self.next_cell(from, back)
                } else {
                    self.beside_cell(from, along, false)
                };
                let next = self.beyond([entry].into_iter(), !back);
                let Some(moved) = self.put_in() else { return };
                match place {
                    // After the last one there is nothing more to fill in.
                    Part::Facts if to == from => self.put_down(),
                    Part::Facts => self.hold(to.0, to.1, place, true),
                    Part::Table => {
                        // The hand stays where it was, not with the specimen that went to another
                        // group; only along its row it stays with it.
                        if moved && key != Key::Tab {
                            to.0 = next.unwrap_or(entry);
                        }
                        self.hold(to.0, to.1, place, false);
                    }
                }
            }
            _ => {}
        }
    }

    /// Chooses all cells from the one in hand to this one.
    fn reach(&mut self, to: (usize, Field)) {
        if let Some(hand) = &mut self.library.cells.hand
            && hand.to != to
        {
            hand.to = to;
            self.library.cells.bring(to.0, to.1);
        }
    }
}

/// The pointer.
impl App {
    /// What was pressed in this frame. Call when all is drawn: the field has taken in what was
    /// typed before.
    pub(super) fn presses(&mut self, ui: &Ui) {
        let (events, down) = ui.input(|i| {
            let own =
                |e: &&Event| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. });
            let events: Vec<Event> = i.events.iter().filter(own).cloned().collect();
            (events, i.pointer.primary_down())
        });
        for event in events {
            match event {
                Event::PointerMoved(at) => self.drag_to(at),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers,
                } => {
                    if pressed {
                        self.press(ui, pos, modifiers.shift);
                    } else {
                        self.release(ui, pos);
                    }
                    ui.ctx().request_repaint();
                }
                _ => {}
            }
        }
        if !down {
            self.library.cells.drag = None;
        }
        // Beyond the first or last row that is seen the others come into view.
        let at = ui.input(|i| i.pointer.latest_pos());
        let cells = &mut self.library.cells;
        let drag = cells.drag.as_ref().filter(|d| d.far);
        if let (Some(_), Some(shown), Some(at)) = (drag, &cells.shown, at) {
            let past = (at.y - shown.rows.bottom()).max(0.0) + (at.y - shown.rows.top()).min(0.0);
            if past != 0.0 {
                let step = past.signum() * (0.4 * past.abs()).clamp(4.0, 24.0);
                cells.pull = Some(cells.offset + step);
                self.drag_to(at);
                ui.ctx().request_repaint();
            }
        }
    }

    fn target(&self, at: Pos2) -> Target {
        let cells = &self.library.cells;
        if let Some((field, _)) = cells.facts.iter().find(|f| f.1.contains(at)) {
            return Target::Fact(*field);
        }
        let Some(shown) = &cells.shown else {
            return Target::Nothing;
        };
        // What is being written may lie over the cells beside it.
        let own = cells.in_table().filter(|_| cells.writing());
        if let Some(hand) = own.filter(|_| cells.spot.is_some_and(|s| s.contains(at))) {
            return Target::Cell(hand.entry, hand.field);
        }
        let columns = &shown.columns;
        if columns.arrows().iter().any(|a| a.contains(at)) {
            return Target::Arrow;
        }
        let Some(layout) = self.rows().filter(|_| shown.rows.contains(at)) else {
            return Target::Nothing;
        };
        if at.x > shown.rows.right() - 14.0 && layout.height > shown.rows.height() {
            return Target::Bar;
        }
        let y = at.y - shown.rows.top() + cells.offset;
        let row = layout.row_near(y);
        let Some(entry) = row.filter(|r| (0.0..ROW).contains(&(y - layout.tops[*r]))) else {
            return Target::Nothing;
        };
        let entry = layout.order[entry];
        match columns.cell_at(at.x) {
            Some(field) => Target::Cell(entry, field),
            None => Target::Row(entry),
        }
    }

    fn press(&mut self, ui: &Ui, at: Pos2, more: bool) {
        let above = ui.ctx().layer_id_at(at).filter(|l| *l != ui.layer_id());
        if above == Some(LayerId::new(Order::Foreground, suggestions_id())) {
            return;
        }
        let now = ui.input(|i| i.time);
        let twice = |(from, time): (Pos2, f64)| {
            let options = ui.ctx().options(|o| o.input_options);
            now - time < options.max_double_click_delay
                && from.distance(at) < options.max_click_dist
        };
        let cells = &mut self.library.cells;
        cells.problem = None;
        let twice = cells.pressed.take().is_some_and(twice) && !more;
        // The second press of a double click is for what the first one took, wherever that is now.
        let target = match &cells.hand {
            Some(hand) if twice => match hand.place {
                Part::Table => Target::Cell(hand.entry, hand.field),
                Part::Facts => Target::Fact(hand.field),
            },
            None if twice => return,
            _ if above.is_some() => Target::Nothing,
            _ => self.target(at),
        };
        if let Target::Cell(..) | Target::Fact(_) | Target::Row(_) = target {
            self.library.cells.pressed = (!more).then_some((at, now));
        }
        if self.library.variables.on_way_back(ui.ctx()) {
            self.hold_again();
        }
        let hand = self.library.cells.hand.as_ref();
        let held = |field, place, entry| hand.is_some_and(|h| h.is(entry, field, place));
        let drag = |again| Drag {
            again,
            from: at,
            far: false,
        };
        match target {
            Target::Cell(entry, field) if held(field, Part::Table, entry) => {
                if !self.library.cells.writing() {
                    let again = hand.is_some_and(|h| h.to == (entry, field));
                    self.library.cells.drag = Some(drag(again));
                    self.reach((entry, field));
                }
            }
            Target::Cell(entry, field) => {
                self.put_in();
                if more && self.library.cells.in_table().is_some() {
                    self.reach((entry, field));
                } else {
                    self.hold(entry, field, Part::Table, false);
                }
                self.library.cells.drag = Some(drag(false));
            }
            Target::Fact(field) => {
                let entry = self.state.selected();
                if !held(field, Part::Facts, entry) {
                    self.put_in();
                    self.hold(entry, field, Part::Facts, true);
                } else if !self.library.cells.writing() {
                    self.begin(Some(self.letter_at(at)));
                }
            }
            Target::Arrow => drop(self.put_in()),
            Target::Bar => {}
            Target::Row(entry) => {
                self.put_down();
                self.state.choose(entry);
            }
            Target::Nothing => self.put_down(),
        }
    }

    fn drag_to(&mut self, at: Pos2) {
        let Some(drag) = &mut self.library.cells.drag else {
            return;
        };
        drag.far |= drag.from.distance(at) >= FAR;
        if !drag.far {
            return;
        }
        let cells = &self.library.cells;
        let (Some(shown), Some(layout)) = (&cells.shown, self.rows()) else {
            return;
        };
        let y = shown.rows.y_range().clamp(at.y) - shown.rows.top() + cells.offset;
        let (Some(row), Some(field)) = (layout.row_near(y), shown.columns.nearest(at.x)) else {
            return;
        };
        let to = (layout.order[row], field);
        if let Some(hand) = &mut self.library.cells.hand {
            hand.to = to;
        }
    }

    fn release(&mut self, ui: &Ui, at: Pos2) {
        if let Some((_, time)) = &mut self.library.cells.pressed {
            *time = ui.input(|i| i.time);
        }
        let Some(drag) = self.library.cells.drag.take() else {
            return;
        };
        let hand = self.library.cells.hand.as_ref();
        if drag.again && hand.is_some_and(|h| h.to == (h.entry, h.field)) {
            self.begin(Some(self.letter_at(at)));
        }
    }

    /// Before which letter of the cell in hand the pointer is.
    fn letter_at(&self, at: Pos2) -> usize {
        let cells = &self.library.cells;
        // Nothing of it was drawn yet if it was pressed twice within one frame.
        let text = cells.text.as_ref().filter(|_| cells.start.is_none());
        text.map_or(usize::MAX, |(galley, from)| {
            // The cell may have moved up or down since it was pressed first.
            let at = vec2(at.x - from.x, 0.5 * galley.size().y);
            galley.cursor_from_pos(at).index.0
        })
    }
}

/// How the letters in a cell look.
#[derive(Clone)]
pub(super) struct Letters {
    pub font: FontId,
    pub align: Align,
    pub hint: &'static str,
}

/// The field.
impl App {
    /// The field of the cell in hand. It has the same identity wherever it is, and it is drawn in
    /// every frame: otherwise the input method would begin anew.
    pub(super) fn cell_field(&mut self, ui: &mut Ui, inner: Rect, letters: &Letters) {
        let id = field_id();
        let ctx = ui.ctx().clone();
        let given = std::mem::take(&mut self.keyboard.given);
        let set = self.state.sets.iter().find(|s| s.id == self.showing);
        let cells = &mut self.library.cells;
        let (Some(set), Some(hand)) = (set, &mut cells.hand) else {
            return;
        };
        if let Some(start) = cells.start.take() {
            let known = TextEditState::load(&ctx, id).filter(|_| !start.fresh);
            let mut state = known.unwrap_or_default();
            state.cursor.set_char_range(Some(start.range));
            state.store(&ctx, id);
        }
        // If another field was pressed in this frame that has the keyboard already, but what was
        // typed before belongs here. Neither must a click elsewhere take it away.
        let other = ctx.memory(|m| m.focused()).filter(|f| *f != id);
        ctx.memory_mut(|m| m.request_focus(id));
        let never = SurrenderFocusOn::Never;
        let usual =
            ctx.options_mut(|o| std::mem::replace(&mut o.input_options.surrender_focus_on, never));
        let held = hand.writing.is_none();
        let before = hand.draft.clone();
        // A word must not jump when it is taken in hand.
        let shift = widgets::field_shift(ui, inner, &letters.font);
        let builder = UiBuilder::new()
            .max_rect(inner.translate(vec2(0.0, shift)))
            .layout(Laying::centered_and_justified(Direction::TopDown));
        let out = ui.scope_builder(builder, |ui| {
            if held {
                ui.visuals_mut().text_cursor.stroke.color = Color32::TRANSPARENT;
                ui.visuals_mut().text_cursor.blink = false;
            }
            let ink = theme::of(ui.ctx()).text;
            widgets::bare_edit(&mut hand.draft, id)
                .font(letters.font.clone())
                .align(Align2([letters.align, Align::Center]))
                .text_color(ink)
                .return_key(None)
                .event_filter(EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                })
                .show(ui)
        });
        ctx.options_mut(|o| o.input_options.surrender_focus_on = usual);
        if let Some(other) = other {
            ctx.memory_mut(|m| m.request_focus(other));
        }
        let out = out.inner;
        if hand.draft.is_empty() {
            let ink = theme::of(&ctx).quiet;
            let (at, font) = (inner.left_center(), letters.font.clone());
            widgets::text(ui.painter(), at, Align::Min, letters.hint, font, ink);
        }
        cells.text = Some((out.galley, out.galley_pos));
        if held && hand.draft != before && set.writable().is_err() {
            // Whatever it was that came this far.
            hand.draft = before;
            return;
        }
        let changed = hand.draft != before;
        if changed || (held && given) {
            cells.problem = None;
            hand.writing = Some(Writing {
                typed: hand.draft.clone(),
                offered: offered(set, hand, Some(&hand.draft)),
                pick: None,
                touched: true,
            });
            cells.bring_hand();
            ctx.request_repaint();
        } else if given && let Some(writing) = &mut hand.writing {
            writing.touched = true;
        }
    }

    /// Where the cell in hand cannot be seen it still listens.
    pub(super) fn hidden_field(&mut self, ui: &mut Ui, corner: Pos2) {
        let letters = Letters {
            font: regular(BODY),
            align: Align::Min,
            hint: "",
        };
        ui.scope(|ui| {
            ui.set_opacity(0.0);
            let place = Rect::from_min_size(corner, vec2(8.0, 20.0));
            self.cell_field(ui, place, &letters);
        });
    }

    /// The other values of the variable, below the cell that is written in.
    pub(super) fn suggestions(&mut self, ui: &Ui) {
        const LINE: f32 = 28.0;
        let t = theme::of(ui.ctx());
        let Some(spot) = self.library.cells.spot else {
            return;
        };
        let Some(hand) = &self.library.cells.hand else {
            return;
        };
        let Some(writing) = hand.writing.as_ref().filter(|w| !w.offered.is_empty()) else {
            return;
        };
        let Field::Value(variable) = hand.field else {
            return;
        };
        let taxon = self.state.set().variables[variable].taxon;
        let font = if taxon { italic(BODY) } else { regular(BODY) };
        let p = ui.painter();
        let wide = |(value, count): &(String, usize)| {
            let count = widgets::width(p, &amount(*count), regular(BODY));
            widgets::width(p, value, font.clone()) + count + 44.0
        };
        let widest = writing
            .offered
            .iter()
            .map(wide)
            .fold(spot.width(), f32::max);
        let size = vec2(
            widest.clamp(160.0, 320.0),
            LINE * writing.offered.len() as f32 + 12.0,
        );
        let window = ui.ctx().content_rect().shrink(8.0);
        let below = spot.bottom() + 4.0 + size.y <= window.bottom();
        let y = if below {
            spot.bottom() + 4.0
        } else {
            spot.top() - 4.0 - size.y
        };
        let at = pos2(spot.left().min(window.right() - size.x), y);
        let mut taken = None;
        let area = Area::new(suggestions_id())
            .order(Order::Foreground)
            .fixed_pos(at)
            .constrain(false)
            .fade_in(false);
        area.show(ui.ctx(), |ui| {
            let frame = Frame::popup(ui.style()).inner_margin(Margin::ZERO);
            frame.show(ui, |ui| {
                let (all, _) = ui.allocate_exact_size(size, Sense::hover());
                for (k, (value, count)) in writing.offered.iter().enumerate() {
                    let min = all.min + vec2(4.0, 6.0 + LINE * k as f32);
                    let row = Rect::from_min_size(min, vec2(size.x - 8.0, LINE));
                    let r = ui.interact(row, ui.scope_id().with(k), Sense::click());
                    if writing.pick == Some(k) || r.hovered() {
                        ui.painter().rect_filled(row, 6.0, t.hover);
                    }
                    let end = row.right_center() - vec2(10.0, 0.0);
                    let quiet = regular(BODY);
                    let count = amount(*count);
                    let count = widgets::text(ui.painter(), end, Align::Max, count, quiet, t.quiet);
                    let at = row.left_center() + vec2(10.0, 0.0);
                    let room = count.left() - 14.0 - at.x;
                    let font = font.clone();
                    widgets::name(ui, at, Align::Min, room, 1, value, font, t.text);
                    let picked = Some(writing.pick == Some(k));
                    widgets::describe(&r, Role::ListBoxOption, value, picked);
                    self.seen.insert(format!("suggestion {k}"), row);
                    // The second press of a double click is still for the cell.
                    if r.clicked() && !r.double_clicked() && !r.triple_clicked() {
                        taken = Some(value.clone());
                    }
                }
            });
        });
        if let Some(value) = taken {
            let entry = hand.entry;
            if let Some(hand) = &mut self.library.cells.hand {
                hand.draft = value;
            }
            let next = self.beyond([entry].into_iter(), true);
            if self.put_in() == Some(true) {
                self.hand_to(next);
            }
            ui.ctx().request_repaint();
        }
    }

    /// Where the rows have to be scrolled to, if they have to: the row in hand stays where it is
    /// when others go before it, and is in view when the hand comes to it.
    pub(super) fn follow_hand(&mut self, layout: &Layout, view: f32) -> Option<f32> {
        let cells = &mut self.library.cells;
        let mut to = cells.pull.take().unwrap_or(cells.offset);
        let hand = cells.hand.as_ref().filter(|h| h.place == Part::Table);
        let row = hand.and_then(|h| Some((h.entry, layout.tops[layout.row(h.entry)?])));
        if let (Some((entry, before)), Some((now, y))) = (cells.anchor, row)
            && entry == now
        {
            to += y - before;
        }
        cells.anchor = row;
        let wanted = cells.reveal.take().filter(|_| row.is_some());
        if let Some(row) = wanted.and_then(|e| layout.row(e)) {
            let y = layout.tops[row];
            let heads = row == 0 || y - layout.tops[row - 1] > ROW;
            // With the title of its group, or some of the rows beside it.
            let above = if heads { 48.0 } else { 28.0 };
            to = to.max(y + ROW + 28.0 - view).min(y - above);
        }
        let to = to.clamp(0.0, (layout.height - view).max(0.0));
        (row.is_some() && to != cells.offset).then_some(to)
    }
}

/// Left and right of the text in a cell. Fields are never lower than a cell is.
pub(super) const INSET: Vec2 = vec2(8.0, 0.0);
