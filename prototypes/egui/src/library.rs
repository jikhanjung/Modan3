//! The specimens of a data set: contact sheet, table, and the one that is chosen.

mod cells;
mod table;
mod variables;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use eframe::egui::{
    Align, Color32, CursorIcon, Id, Key, LayerId, Modifiers, Order, Painter, Pos2, Rect, Response,
    Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use glam::Vec3;
use modan3_study::{Done, Entry, Field, Group, Mark, Set, Unit};

use crate::draw::{self, Map};
use crate::models::{Look as Turned, Place, want};
use crate::pictures::{Loaded, framed};
use crate::scene::Camera;
use crate::state::{Marks, Screen, State};
use crate::theme::{
    self, BODY, HEAD, LANDMARK_ON_MOUNT, TITLE, Theme, italic, regular, strong, strong_italic,
};
use crate::widgets::{self, CONTROL, Kind, text};
use crate::{App, PAD, note, note_height, side_panel, sides};
use cells::Part;
pub use cells::{Cells, Keyboard};
use table::{ROW, Widths, letters_of};
use variables::Panel;
pub use variables::new_name_id;

pub struct Look {
    /// The variable that sorts the specimens into groups.
    by: Option<usize>,
    /// The one whose marks are shown if none does. It stays the same however the values change.
    marked: Option<usize>,
    /// For each variable that was taken away: what these two were before that, and after it.
    gone: Gone<[[Option<usize>; 2]; 2]>,
    pub table: bool,
    query: String,
    /// The cell in hand, in the table or among the facts.
    pub cells: Cells,
    variables: Panel,
    /// Whether anything that was being written has gone in with the press that is not over yet, if
    /// that has ended any. If not, and the press is on undo, there is nothing else to take back.
    gone_in: Option<bool>,
    /// The column that the up and down keys keep to, with the specimen they came to last.
    column: Option<(usize, usize)>,
    /// Where the chosen specimen was last seen: table or not, grouping and specimen. If any of
    /// it changes the list scrolls to it, unless it was clicked there.
    shown: Option<(bool, Option<usize>, usize)>,
    layout: Option<(Asked, Rc<Layout>)>,
    /// How wide words are. To measure thousands of them takes longer than a frame.
    measured: RefCell<Measured>,
}

#[derive(Default)]
struct Measured {
    pixels_per_point: f32,
    /// For names, values and taxa.
    words: [HashMap<String, f32>; 3],
}

/// Everything that decides where the specimens stand.
#[derive(PartialEq, Clone)]
struct Asked {
    table: bool,
    by: Option<usize>,
    query: String,
    /// Of the middle part, and pixels per point.
    width: [u32; 2],
    /// Changes of the table and of landmarks.
    changes: [u64; 2],
}

impl Asked {
    /// Whether it is the same but for the width.
    fn asks_for_the_rows_of(&self, other: &Self) -> bool {
        let width = other.width;
        *other
            == Self {
                width,
                ..self.clone()
            }
    }
}

/// Where the specimens stand below each other.
struct Layout {
    groups: Vec<Group>,
    /// From the top: where, how high and what.
    blocks: Vec<(f32, f32, Block)>,
    height: f32,
    /// Size of a picture on the sheet.
    photo: Vec2,
    /// The specimens in their order, and the place of each in it.
    order: Vec<usize>,
    places: Vec<Option<usize>>,
    /// The table: where each row begins.
    tops: Vec<f32>,
    widths: Widths,
    /// Those that the search does not find. They stay as long as the hand is on them.
    strays: Vec<usize>,
}

impl Layout {
    /// The place of a specimen in the order.
    fn row(&self, entry: usize) -> Option<usize> {
        self.places.get(entry).copied().flatten()
    }

    /// The last row that begins above this height, or the first one.
    fn row_near(&self, y: f32) -> Option<usize> {
        let above = self.tops.partition_point(|top| *top <= y);
        (!self.tops.is_empty()).then(|| above.saturating_sub(1))
    }
}

enum Block {
    /// An index into the groups.
    Heading(usize),
    Cells(Vec<usize>),
}

const MARGIN: f32 = 24.0;
/// Between the pictures of the sheet.
const GAP: f32 = 12.0;

impl Look {
    pub fn new(set: &Set) -> Self {
        Self {
            by: set.grouping(),
            marked: set.grouping(),
            gone: Gone::default(),
            table: false,
            query: String::new(),
            cells: Cells::default(),
            variables: Panel::default(),
            gone_in: None,
            column: None,
            shown: None,
            layout: None,
            measured: RefCell::default(),
        }
    }

    /// Whether a new variable is being named.
    pub fn names_one(&self) -> bool {
        self.variables.names_one()
    }

    /// The variables of the set have other places now.
    pub fn moved(&mut self, done: &Done, set: &Set, way: Way) {
        let now = |v: usize| done.places.get(v).copied().flatten();
        let before = [self.by, self.marked];
        // Also if its values sort nothing any more. Only if it is gone another one does.
        self.by = before[0].and_then(|v| now(v).or_else(|| set.grouping()));
        self.marked = before[1].and_then(now).or_else(|| set.grouping());
        let state = [before, [self.by, self.marked]];
        if let Some([was, then]) = self.gone.follow(done, set, way, state) {
            // Unless the user has chosen another one since then.
            if before[0] == then[0] {
                self.by = was[0];
            }
            if before[1] == then[1] {
                self.marked = was[1];
            }
        }
        if let Some(shown) = self.shown.as_mut().filter(|s| s.1 == before[0]) {
            if before[0].and_then(now) == self.by {
                shown.1 = self.by;
            } else {
                // They stand elsewhere now, even if the other one has the same place.
                self.shown = None;
            }
        }
        self.cells.moved(done);
        self.variables.moved(done);
    }
}

/// How a table came to be as it is.
#[derive(Clone, Copy, PartialEq)]
pub enum Way {
    /// By a new change.
    Anew,
    /// The last change was taken back.
    Back,
    /// One that was taken back was done again.
    Again,
}

/// What was chosen when a variable went, for when it comes back. One that was taken away comes back
/// when that is undone, one that was new when it is done again: a stack for each.
pub struct Gone<T>([Vec<T>; 2]);

impl<T> Default for Gone<T> {
    fn default() -> Self {
        Self([Vec::new(), Vec::new()])
    }
}

impl<T> Gone<T> {
    /// Keeps the `state` if a variable has gone. Returns the one that was kept then if it has come
    /// back.
    pub fn follow(&mut self, done: &Done, set: &Set, way: Way, state: T) -> Option<T> {
        let [removed, undone] = &mut self.0;
        if done.places.contains(&None) {
            let kept = if way == Way::Back { undone } else { removed };
            kept.push(state);
            return None;
        }
        let come = done.places.len() < set.variables.len();
        match way {
            Way::Back if come => removed.pop(),
            Way::Again if come => undone.pop(),
            _ => None,
        }
    }
}

/// The variables that sort the specimens into groups, and the one that was chosen for that: its
/// values may have changed since.
pub fn groupings(set: &Set, chosen: Option<usize>) -> Vec<usize> {
    let mut all = set.groupings();
    if let Some(v) = chosen
        && let Err(place) = all.binary_search(&v)
    {
        all.insert(place, v);
    }
    all
}

/// How a specimen belongs to a group.
pub struct Sign<'a> {
    pub sign: Option<usize>,
    pub name: &'a str,
    pub taxon: bool,
}

impl App {
    pub fn library(&mut self, ui: &mut Ui, all: Rect) {
        let (left, right) = sides(all, 0.25, 440.0);
        let (tree, rest) = all.split_left_right_at_x(all.left() + left);
        let (middle, detail) = rest.split_left_right_at_x(rest.right() - right);
        let cells = &mut self.library.cells;
        cells.spot = None;
        cells.shown = None;
        cells.facts.clear();
        let hand = cells.hand();
        if !self.library.table && hand.is_some_and(|h| h.place == Part::Table) {
            self.put_down();
        }
        self.seen.insert("specimens".to_owned(), middle);
        let chosen = widgets::pane(ui, tree, "tree", |ui| self.tree(ui, tree));
        // Before the sheet: its picture is the first that anyone wants to see.
        let wanted = widgets::pane(ui, detail, "detail", |ui| self.detail(ui, detail));
        widgets::pane(ui, middle, "specimens", |ui| self.specimens(ui, middle));
        let cells = &self.library.cells;
        if cells.hand().is_some() && cells.spot.is_none() {
            self.hidden_field(ui, middle.min + vec2(4.0, 4.0));
        }
        self.suggestions(ui);
        self.fact_problem(ui);
        self.variables(ui, middle);
        self.presses(ui);
        if let Some(variable) = wanted {
            // After the press, which puts down what was in hand.
            self.show_in_table(variable);
            ui.ctx().request_repaint();
        }
        if let Some(set) = chosen {
            // Only now: what is being written belongs to the set before.
            self.state.choose_set(set);
            self.follow_set();
            ui.ctx().request_repaint();
        }
    }

    /// Returns the set that was chosen.
    fn tree(&mut self, ui: &mut Ui, all: Rect) -> Option<usize> {
        side_panel(ui, all, true);
        let all = all.with_max_x(all.right() - 1.0);
        let height = self.opening_height(ui, all.width() - 2.0 * PAD);
        let (sets, opening) = all.split_top_bottom_at_y(all.bottom() - height);
        let mut child = ui.new_child(UiBuilder::new().max_rect(sets));
        let mut chosen = None;
        ScrollArea::vertical()
            .id_salt("sets")
            .auto_shrink(false)
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add_space(12.0);
                for i in 0..self.state.sets.len() {
                    if self.state.starts_part(i) {
                        ui.add_space(16.0);
                    }
                    if self.set_row(ui, i) {
                        chosen = Some(i);
                    }
                }
                ui.add_space(12.0);
            });
        widgets::pane(ui, opening, "opening", |ui| self.opening(ui, opening));
        chosen
    }

    /// A line of the tree. `true` if it was chosen.
    fn set_row(&mut self, ui: &mut Ui, i: usize) -> bool {
        let t = theme::of(ui.ctx());
        let set = &self.state.sets[i];
        let holds = self.state.holds_sets(i);
        let on = self.state.set == i;
        let size = vec2(ui.available_width(), CONTROL);
        let (row, _) = ui.allocate_exact_size(size, Sense::hover());
        let row = row.shrink2(vec2(8.0, 0.0));
        let sense = if holds {
            Sense::hover()
        } else {
            Sense::click()
        };
        let r = ui.interact(row, ui.scope_id().with(("set", set.id)), sense);
        if on || (r.hovered() && !holds) {
            ui.painter().rect_filled(row, 6.0, t.hover);
        }
        let mut end = row.right() - 12.0;
        if !holds {
            let at = pos2(end, row.center().y);
            let count = amount(set.entries.len());
            let count = text(ui.painter(), at, Align::Max, count, regular(BODY), t.quiet);
            end = count.left() - 8.0;
        }
        // Deep in a tree the names need the room more than the steps do.
        let at = row.left_center() + vec2(8.0 + 16.0 * set.depth.min(4) as f32, 0.0);
        let (font, ink) = match (on, holds) {
            (true, _) => (strong(BODY), t.text),
            (false, true) => (regular(BODY), t.quiet),
            (false, false) => (regular(BODY), t.text),
        };
        widgets::name(ui, at, Align::Min, end - at.x, 1, &set.name, font, ink);
        self.seen.insert(format!("set {i}"), row);
        if holds {
            return false;
        }
        widgets::focus_ring(ui, &r, row.shrink(1.0), 6.0);
        widgets::describe(&r, Role::ListBoxOption, &set.name, Some(on));
        r.clicked()
    }

    fn specimens(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.sheet);
        let inner = all.shrink2(vec2(MARGIN, 0.0));

        let mut y = all.top() + 16.0 + 16.0;
        let views = ["도판", "표"];
        let mut table = usize::from(self.library.table);
        let width = widgets::segmented_width(ui, &views);
        let at = pos2(inner.right() - width, y);
        let choice = widgets::segmented(ui, at, None, &views, &mut table);
        self.library.table = table == 1;
        let set = self.state.set();
        let width = choice.left() - inner.left() - 24.0;
        let at = pos2(inner.left(), y);
        let font = strong(TITLE);
        let title = widgets::name(ui, at, Align::Min, width, 2, &set.name, font, t.text);
        y = title.bottom().max(y + 16.0) + 10.0;
        let counted = self.counted();
        let words: Vec<&str> = counted.iter().map(String::as_str).collect();
        let count = self.state.set().entries.len();
        let mut room = inner.width();
        if self.library.table && count > 0 {
            room -= self.variables_link(ui, pos2(inner.right(), y)) + 16.0;
        }
        let words = widgets::fitting(ui.painter(), room, &regular(BODY), &words);
        let at = pos2(inner.left(), y);
        text(ui.painter(), at, Align::Min, words, regular(BODY), t.quiet);

        let mut top = y + 10.0 + 8.0;
        if count == 0 {
            let words = "표본이 없습니다.";
            let at = pos2(inner.left(), top + 32.0);
            text(ui.painter(), at, Align::Min, words, regular(BODY), t.quiet);
            return;
        }
        if count > 1 {
            y += 10.0 + 12.0 + 16.0;
            self.search_row(ui, inner, y);
            top = y + 16.0 + 8.0;
        }
        let body = Rect::from_min_max(pos2(all.left(), top), all.max);
        let layout = self.layout(ui, body);
        if layout.blocks.is_empty() {
            let words = "찾는 말에 맞는 표본이 없습니다.";
            let at = pos2(inner.left(), top + 32.0);
            text(ui.painter(), at, Align::Min, words, regular(BODY), t.quiet);
        } else if self.library.table {
            self.table(ui, body, &layout);
        } else {
            self.walk(ui, &layout);
            self.scrolled(ui, body, &layout, None, |app, ui, row, rect| {
                for (k, &i) in row.iter().enumerate() {
                    let left = rect.left() + MARGIN + k as f32 * (layout.photo.x + GAP);
                    let size = vec2(layout.photo.x, rect.height());
                    let cell = Rect::from_min_size(pos2(left, rect.top()), size);
                    app.cell(ui, cell, layout.photo, i);
                }
            });
        }
    }

    /// How many specimens there are, and what the numbers on the sheet are, in several wordings.
    fn counted(&self) -> Vec<String> {
        let set = self.state.set();
        let mut count = format!("표본 {}개", amount(set.entries.len()));
        let mut all = count.clone();
        let unfinished = |e: &&Entry| !e.complete();
        let untraced = |e: &&Entry| e.complete() && self.state.untraced(e);
        for (what, number) in [
            (
                "덜 찍은 표본",
                set.entries.iter().filter(unfinished).count(),
            ),
            (
                "곡선을 찍지 않은 표본",
                set.entries.iter().filter(untraced).count(),
            ),
        ] {
            if number > 0 {
                count = all.clone();
                all += &format!(", {what} {}개", amount(number));
            }
        }
        let any = |f: fn(&Entry) -> bool| set.entries.iter().any(f);
        if self.library.table || !any(|e| e.size().is_some()) {
            return vec![all, count];
        }
        let what = if any(|e| e.picture.is_some()) {
            "사진"
        } else if any(|e| e.model.is_some()) {
            "모델"
        } else {
            "그림"
        };
        let unit = set.unit.label();
        vec![
            format!("{all}. {what} 아래 숫자는 중심 크기({unit})"),
            all,
            count,
        ]
    }

    /// The field to search with, and what the specimens are grouped by.
    fn search_row(&mut self, ui: &mut Ui, inner: Rect, y: f32) {
        let t = theme::of(ui.ctx());
        let set = self.state.set();
        let groupings = groupings(set, self.library.by);
        let mut end = inner.right() + 24.0;
        if !groupings.is_empty() {
            let choices: Vec<Option<usize>> =
                groupings.iter().copied().map(Some).chain([None]).collect();
            let name = |c: &Option<usize>| c.map_or("없음", |v| set.variables[v].name.as_str());
            let labels: Vec<&str> = choices.iter().map(name).collect();
            let now = choices.iter().position(|c| *c == self.library.by);
            let mut by = now.unwrap_or(0);
            let at = pos2(inner.right(), y);
            let choice = widgets::choice(ui, at, inner.width() - 210.0, &labels, &mut by);
            self.library.by = choices[by];
            self.seen.insert("grouping".to_owned(), choice);
            let at = pos2(choice.left() - 10.0, y);
            let label = text(ui.painter(), at, Align::Max, "묶기", regular(BODY), t.quiet);
            end = label.left();
        }
        let field = Rect::from_min_size(
            pos2(inner.left(), y - 16.0),
            vec2((end - 24.0 - inner.left()).min(280.0), CONTROL),
        );
        let mut all = vec!["이름"];
        all.extend(set.variables.iter().map(|v| v.name.as_str()));
        all.push("메모");
        let all = all.join(", ");
        let hints = [all.as_str(), "이름, 변수, 메모", "찾기"];
        widgets::search(ui, field, &mut self.library.query, &hints);
        self.seen.insert("search".to_owned(), field);
    }

    /// The specimens that match the search, by group, and those that only the hand keeps there.
    fn listed(&self) -> (Vec<Group>, Vec<usize>) {
        let query = letters(self.library.query.trim());
        let set = self.state.set();
        let matches = |i: &usize| {
            if query.is_empty() {
                return true;
            }
            let entry = &set.entries[*i];
            let values = entry.values.iter().zip(&set.variables);
            let values = values.filter_map(|(v, of)| Some(of.values[(*v)?].as_str()));
            let note = set.line(*i, Field::Note);
            let mut words = values.chain([entry.name.as_str(), &note]);
            words.any(|w| letters(w).contains(&query))
        };
        let mut strays = self.in_hand();
        strays.retain(|i| !matches(i));
        let mut groups = set.by_value(self.library.by);
        for group in &mut groups {
            group.members.retain(|i| matches(i) || strays.contains(i));
        }
        groups.retain(|g| !g.members.is_empty());
        (groups, strays)
    }

    /// Found again only after a change.
    fn layout(&mut self, ui: &Ui, body: Rect) -> Rc<Layout> {
        let key = Asked {
            table: self.library.table,
            by: self.library.by,
            query: self.library.query.clone(),
            width: [body.width(), ui.pixels_per_point()].map(f32::to_bits),
            changes: [
                self.library.cells.state_of_rows(self.state.words),
                self.state.edits(),
            ],
        };
        // A cell can also be taken in hand from elsewhere, in a row that is not there.
        let own = self.library.cells.in_table().map(|h| h.entry);
        let cut = self.library.cells.cut_out();
        if let Some((known, layout)) = &self.library.layout
            && *known == key
            && own.is_none_or(|i| layout.row(i).is_some())
            && (cut || layout.strays.is_empty() || {
                let hand = self.in_hand();
                layout.strays.iter().all(|i| hand.contains(i))
            })
        {
            return layout.clone();
        }
        // Rows that were cut stay where they are, however wide the window is now.
        let listed = match &self.library.layout {
            Some((known, layout)) if cut && known.asks_for_the_rows_of(&key) => {
                (layout.groups.clone(), layout.strays.clone())
            }
            _ => self.listed(),
        };
        let layout = Rc::new(self.laid_out(ui.painter(), body, listed));
        self.library.layout = Some((key, layout.clone()));
        layout
    }

    fn laid_out(
        &self,
        p: &Painter,
        body: Rect,
        (groups, strays): (Vec<Group>, Vec<usize>),
    ) -> Layout {
        let table = self.library.table;
        let set = self.state.set();
        let width = body.width() - 2.0 * MARGIN;
        let wanted = (width / 6.5).clamp(118.0, 190.0);
        let across = ((width + GAP) / (wanted + GAP)).floor().max(1.0) as usize;
        let cell = ((width + GAP) / across as f32 - GAP).floor();
        let photo = vec2(cell, (cell * crate::pictures::THUMB_TALL as f32).round());
        let across = if table { 1 } else { across };

        // Under the names: a size, or how many landmarks there are, or a value.
        let told = |e: &Entry| e.size().is_some() || !e.complete();
        let more = set.entries.iter().any(told) || self.beside().is_some();
        let height = |members: &[usize]| {
            if table {
                return ROW;
            }
            let rows =
                |i: &usize| widgets::name_rows(p, cell, 2, &set.entries[*i].name, &strong(BODY));
            let rows = members.iter().map(rows).max().unwrap_or(1);
            photo.y + 8.0 + 20.0 * rows as f32 + if more { 18.0 } else { 0.0 }
        };
        let gap = if table { 0.0 } else { 20.0 };
        let order: Vec<usize> = groups.iter().flat_map(|g| &g.members).copied().collect();
        let mut places = vec![None; set.entries.len()];
        for (place, entry) in order.iter().enumerate() {
            places[*entry] = Some(place);
        }
        let mut tops = Vec::new();
        let mut blocks = Vec::new();
        let mut y = 12.0;
        for (g, group) in groups.iter().enumerate() {
            if self.library.by.is_some() {
                blocks.push((y, 24.0, Block::Heading(g)));
                y += 24.0 + 8.0;
            }
            for part in group.members.chunks(across) {
                let height = height(part);
                blocks.push((y, height, Block::Cells(part.to_vec())));
                tops.push(y);
                y += height + gap;
            }
            y += 32.0 - gap;
        }
        Layout {
            groups,
            blocks,
            height: y - 24.0,
            photo,
            order,
            places,
            tops,
            widths: if table {
                self.widths(p)
            } else {
                Widths::default()
            },
            strays,
        }
    }

    /// The variable whose marks are on this screen: the one that sorts the specimens, or else the
    /// first that could.
    pub fn sorting(&self) -> Option<usize> {
        self.library.by.or(self.library.marked)
    }

    /// The group of a specimen, if it has one.
    pub fn sign_of(&self, item: usize, variable: Option<usize>) -> Option<Sign<'_>> {
        let set = self.state.set();
        let variable = variable?;
        let value = (*set.entries.get(item)?.values.get(variable)?)?;
        let variable = &set.variables[variable];
        Some(Sign {
            sign: (value < modan3_study::GROUPS).then_some(value),
            name: &variable.values[value],
            taxon: variable.taxon,
        })
    }

    /// The variable that stands under the names on the sheet.
    fn beside(&self) -> Option<usize> {
        let variables = self.state.set().variables.len();
        (0..variables).find(|v| Some(*v) != self.library.by)
    }

    /// Whether the keys belong to no field, control or list.
    fn keys_are_free(&self, ui: &Ui) -> bool {
        // The list of the variables lies over the specimens.
        let covered = self.library.variables.open;
        let taken = self.typing || self.keyboard.astray || covered;
        !taken && ui.memory(|m| m.focused().is_none())
    }

    /// Arrow keys go through the sheet, Enter opens the specimen that is chosen.
    fn walk(&mut self, ui: &Ui, layout: &Layout) {
        if !self.keys_are_free(ui) {
            return;
        }
        let rows = layout.blocks.iter().filter_map(|b| match &b.2 {
            Block::Cells(cells) => Some(cells.as_slice()),
            Block::Heading(_) => None,
        });
        let rows: Vec<&[usize]> = rows.collect();
        let selected = self.state.selected();
        let place = |r: &&[usize]| r.iter().position(|i| *i == selected);
        let Some((row, at)) = (rows.iter().enumerate()).find_map(|(k, r)| Some((k, place(r)?)))
        else {
            return;
        };
        let pressed = |k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, k));
        // Rows can be shorter than others: after them the keys come back to the same column.
        let kept = self.library.column.filter(|c| c.1 == selected);
        let column = kept.map_or(at, |c| c.0);
        let upright = |to: usize| rows.get(to).map(|r| r[column.min(r.len() - 1)]);
        let beside = |to: usize| rows.iter().copied().flatten().nth(to).copied();
        let order: usize = rows[..row].iter().map(|r| r.len()).sum::<usize>() + at;
        let (to, kept) = if pressed(Key::ArrowRight) {
            (beside(order + 1), None)
        } else if pressed(Key::ArrowLeft) {
            (order.checked_sub(1).and_then(beside), None)
        } else if pressed(Key::ArrowDown) {
            (upright(row + 1), Some(column))
        } else if pressed(Key::ArrowUp) {
            (row.checked_sub(1).and_then(upright), Some(column))
        } else {
            if pressed(Key::Enter) {
                self.state.screen = Screen::Landmarks;
            }
            return;
        };
        let Some(to) = to else { return };
        self.state.choose(to);
        self.library.column = kept.map(|c| (c, to));
    }

    /// Groups of rows below each other, scrolled to `offset` if one is given. Only what is
    /// visible is drawn. Returns how far it is scrolled.
    fn scrolled(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        layout: &Layout,
        offset: Option<f32>,
        mut row: impl FnMut(&mut Self, &mut Ui, &[usize], Rect),
    ) -> f32 {
        let now = |app: &Self| {
            let look = &app.library;
            Some((look.table, look.by, app.state.selected()))
        };
        // The table goes to the cell in hand by itself.
        let hand = self.library.cells.hand();
        let hand = hand.is_some_and(|h| h.place == Part::Table);
        let reveal = self.library.shown != now(self) && !hand;
        let selected = self.state.selected();
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        let mut area = ScrollArea::vertical()
            .id_salt((self.state.set().id, self.library.table))
            .auto_shrink(false);
        if let Some(offset) = offset {
            area = area.vertical_scroll_offset(offset);
        }
        let area = area.show_viewport(&mut child, |ui, viewport| {
            ui.set_height(layout.height);
            let start = ui.min_rect().top();
            let place = |y: f32, height: f32| {
                let min = pos2(body.left(), start + y);
                Rect::from_min_size(min, vec2(body.width(), height))
            };
            if reveal {
                let own = layout
                    .blocks
                    .iter()
                    .find(|b| matches!(&b.2, Block::Cells(cells) if cells.contains(&selected)));
                if let Some((y, height, _)) = own {
                    let rect = place(*y, *height).expand2(vec2(0.0, 28.0));
                    ui.scroll_to_rect(rect, None);
                }
            }
            let above = |b: &(f32, f32, Block)| b.0 + b.1 < viewport.top() - 8.0;
            let first = layout.blocks.partition_point(above);
            for (y, height, block) in &layout.blocks[first..] {
                if *y > viewport.bottom() {
                    break;
                }
                let rect = place(*y, *height);
                match block {
                    Block::Heading(group) => self.heading(ui, rect, &layout.groups[*group]),
                    Block::Cells(cells) => row(self, ui, cells, rect),
                }
            }
        });
        self.library.shown = now(self);
        area.state.clamped_offset().y
    }

    fn heading(&self, ui: &Ui, rect: Rect, group: &Group) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let at = rect.left_center() + vec2(MARGIN, 0.0);
        draw::marker(p, group.sign, at + vec2(6.0, 0.0), 6.0, t, t.sheet);
        let at = at + vec2(20.0, 0.0);
        let taxon = (self.library.by).is_some_and(|v| self.state.set().variables[v].taxon);
        // "값 없음" is not the name of a taxon.
        let taxon = taxon && group.name != "값 없음";
        let font = if taxon {
            strong_italic(HEAD)
        } else {
            strong(HEAD)
        };
        let count = amount(group.members.len());
        let width = rect.right() - MARGIN - 48.0 - at.x;
        let r = widgets::name(ui, at, Align::Min, width, 1, &group.name, font, t.text);
        let at = pos2(r.right() + 8.0, at.y);
        text(p, at, Align::Min, count, regular(BODY), t.quiet);
    }

    fn cell(&mut self, ui: &mut Ui, rect: Rect, photo: Vec2, i: usize) {
        let t = theme::of(ui.ctx());
        let r = ui.interact(rect, ui.scope_id().with(("cell", i)), Sense::click());
        if r.clicked() {
            self.state.choose(i);
        }
        if r.double_clicked() {
            self.state.screen = Screen::Landmarks;
        }
        let picture = Rect::from_min_size(rect.min, photo);
        self.miniature(ui, picture, ("sheet", i), 4.0);
        self.seen.insert(format!("cell {i}"), picture);
        let selected = self.state.selected() == i;
        let p = ui.painter();
        if selected {
            let frame = picture.expand(2.0);
            p.rect_stroke(frame, 6.0, Stroke::new(3.0, t.hand), StrokeKind::Outside);
        } else if r.hovered() || r.has_focus() {
            p.rect_stroke(picture, 4.0, Stroke::new(1.0, t.quiet), StrokeKind::Outside);
        }
        let set = self.state.set();
        let entry = &set.entries[i];
        widgets::describe(&r, Role::ListBoxOption, &entry.name, Some(selected));
        let y = picture.bottom() + 8.0 + 10.0;
        let at = pos2(rect.left(), y);
        let font = strong(BODY);
        let width = rect.width();
        let name = widgets::name(ui, at, Align::Min, width, 2, &entry.name, font, t.text);
        self.seen.insert(format!("name of {i}"), name);
        let first = y;
        let y = name.bottom().max(y + 10.0) + 9.0;
        let mut end = rect.right();
        if let Some(size) = entry.size() {
            let words = thousands(size, set.decimals);
            end = text(p, pos2(end, y), Align::Max, words, regular(BODY), t.quiet).left();
        } else if !entry.complete() {
            // Beside a short name, or else where the size would be.
            let wide = missing_width(p, entry);
            let short = name.height() < 30.0 && name.right() + wide <= end;
            missing(p, pos2(end, if short { first } else { y }), entry, t);
            end -= if short { 0.0 } else { wide };
        }
        let beside = self.beside();
        if let Some(value) = self.sign_of(i, beside) {
            let mut at = pos2(rect.left(), y);
            if beside == self.sorting() {
                draw::marker(p, value.sign, at + vec2(5.0, 0.0), 4.5, t, t.sheet);
                at.x += 15.0;
            }
            let font = if value.taxon {
                italic(BODY)
            } else {
                regular(BODY)
            };
            let width = end - at.x - 4.0;
            widgets::name(ui, at, Align::Min, width, 1, value.name, font, t.quiet);
        }
    }

    /// Why something of a specimen cannot be shown.
    pub fn problem(&self, i: usize) -> Option<String> {
        let set = self.state.set();
        let known = set.entries[i].problem.clone();
        known.or_else(|| self.pictures.problem(set, i))
    }

    /// A specimen as small as a stamp: its photograph, its model, or its landmarks. Every place
    /// where it is shown has a name.
    pub fn miniature(
        &mut self,
        ui: &Ui,
        rect: Rect,
        (place, i): (&'static str, usize),
        radius: f32,
    ) {
        let set = self.state.set();
        let entry = &set.entries[i];
        let pixels = rect.width() * ui.pixels_per_point();
        let mut shown = None;
        let mut failed = entry.picture.is_none() && entry.model.is_none();
        if entry.picture.is_some() {
            match self.pictures.thumb(set, i, pixels) {
                Loaded::Ready(picture) => shown = Some(picture.texture),
                Loaded::Waiting => {}
                Loaded::Nothing => failed = true,
            }
        } else if entry.model.is_some() {
            // As small as this its landmarks would only hide it.
            let look = Turned {
                model: want(set.id, i),
                camera: Camera::default(),
                size: rect.size(),
                pixels_per_point: ui.pixels_per_point(),
                landmarks: Vec::new(),
                dot: 1.0,
            };
            let place = (place, set.id, i);
            let known = self.models.as_mut().and_then(|m| m.stamp(place, &look));
            shown = known.map(|k| k.0);
            if known.is_none_or(|k| !k.1) {
                match self.pictures.solid(set, i) {
                    Loaded::Ready(solid) => {
                        shown = (self.models.as_mut()).map(|m| m.draw(place, look, &solid));
                    }
                    Loaded::Waiting => {}
                    Loaded::Nothing => failed = true,
                }
            }
        }
        let p = ui.painter();
        // Also behind a picture: it may not be as high as the rest.
        draw::mount(p, rect, radius);
        if let Some(texture) = shown {
            let tall = if entry.picture.is_some() {
                crate::pictures::THUMB_TALL as f32
            } else {
                rect.height() / rect.width()
            };
            draw::image_part(p, rect, radius, texture, tall);
        } else if failed {
            self.sketches.draw(p, &self.state, i, rect);
        }
    }

    /// Draws the model of a specimen with landmarks. `false` while it is still being made, or if
    /// it cannot be.
    #[allow(clippy::too_many_arguments)]
    pub fn model(
        &mut self,
        ui: &Ui,
        rect: Rect,
        place: Place,
        item: usize,
        camera: Camera,
        marks: &[Mark],
        dot: f32,
    ) -> bool {
        let set = self.state.set();
        let Some(solid) = self.pictures.solid(set, item).ready() else {
            return false;
        };
        let placed = marks.iter().filter_map(|m| m.at());
        let landmarks: Vec<(Vec3, _)> = placed
            .map(|at| (solid.ball.to_unit(at), LANDMARK_ON_MOUNT))
            .collect();
        if let Some(models) = &mut self.models {
            let look = Turned {
                model: want(set.id, item),
                camera,
                size: rect.size(),
                pixels_per_point: ui.pixels_per_point(),
                landmarks,
                dot,
            };
            let id = models.draw(place, look, &solid);
            draw::image(ui.painter(), rect, 0.0, id);
        }
        true
    }

    /// Returns the variable that is to be shown in the table, if that was asked for.
    fn detail(&mut self, ui: &mut Ui, all: Rect) -> Option<usize> {
        side_panel(ui, all, false);
        if self.state.set().entries.is_empty() {
            return None;
        }
        let t = theme::of(ui.ctx());
        let all = all.with_min_x(all.left() + 1.0);
        let selected = self.state.selected();
        let solid = self.state.set().solid();
        let compared = !solid && self.state.set().study.is_ok();
        let share = if compared { 0.47 } else { 0.62 };
        let height = (all.width() * 1.14).min(share * all.height()).round();
        let (picture, below) = all.split_top_bottom_at_y(all.top() + height);
        self.portrait(ui, picture, selected);

        let inner = below.shrink2(vec2(PAD, 0.0));
        let at = pos2(inner.left(), below.top() + 16.0 + 16.0);
        // Its group is among the facts, where it can be changed.
        let y = self.title_of(ui, selected, None, at, inner.width());
        // Room for the button below, and for the distance from the mean.
        let end = all.bottom() - if compared { 132.0 } else { 72.0 };
        let room = inner.with_min_y(y + 8.0).with_max_y(end);
        let (y, wanted) = self.facts(ui, room);
        let y = y + 16.0;
        let rect = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 36.0));
        let r = widgets::button(ui, rect, "랜드마크 편집", Kind::Primary);
        if self.clicked_at_facts(&r) {
            self.state.screen = Screen::Landmarks;
        }
        self.seen.insert("edit".to_owned(), rect);
        let y = y + 36.0 + 20.0;
        if compared && all.bottom() - y >= 60.0 {
            let p = ui.painter();
            p.hline(all.x_range(), y - 0.5, Stroke::new(1.0, t.line));
            self.bent(ui, all.with_min_y(y));
        }
        wanted
    }

    /// How the chosen specimen differs from the mean, or why nobody can say.
    fn bent(&mut self, ui: &Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let inner = all.shrink2(vec2(PAD, 0.0));
        let set = self.state.set();
        let selected = self.state.selected();
        let entry = self.state.item();
        let analysed = self.state.analysed(selected);
        let words = if !entry.complete() {
            "랜드마크를 모두 찍은 표본만 평균과 비교합니다."
        } else if self.state.untraced(entry) {
            "곡선을 찍지 않은 표본은 평균과 비교하지 않습니다."
        } else if self.state.changed(selected) {
            "바뀐 랜드마크는 다음 분석에 들어갑니다."
        } else if analysed.is_none() {
            // All landmarks, or all points of a curve.
            "점이 한 자리에 모여 있어 평균과 비교할 수 없습니다."
        } else {
            ""
        };
        let study = set.study.as_ref().ok();
        let far = analysed.zip(study).map(|(k, s)| s.of_specimen(k).distance);
        let at = pos2(inner.left(), all.top() + 16.0);
        let Some(far) = far.filter(|_| words.is_empty()) else {
            note(ui, at, inner.width(), words, t.quiet);
            return;
        };
        let paper = all.with_min_y(all.top() + 40.0);
        // Smaller than this nobody sees how it is bent.
        if paper.height() < 80.0 {
            let words = format!("평균과의 거리 {far:.3}");
            note(ui, at, inner.width(), &words, t.quiet);
            return;
        }
        let head = pos2(inner.left(), all.top() + 20.0);
        let title = "평균에서 변형한 격자";
        let r = text(p, head, Align::Min, title, strong(HEAD), t.text);
        let far = format!("평균과의 거리 {far:.3}");
        if inner.right() - r.right() > widgets::width(p, &far, regular(BODY)) + 12.0 {
            let end = pos2(inner.right(), head.y);
            text(p, end, Align::Max, far, regular(BODY), t.quiet);
        }
        draw::mount(p, paper, 0.0);
        self.sketches.draw_upright(p, &self.state, selected, paper);
        self.seen.insert("bent".to_owned(), paper);
    }

    /// The name of a specimen as the title of a panel, and its group by a `variable` beside it if
    /// there is room, or else under it. `at` is the middle of the first line. Returns where the
    /// title ends.
    pub fn title_of(
        &self,
        ui: &Ui,
        item: usize,
        variable: Option<usize>,
        at: Pos2,
        width: f32,
    ) -> f32 {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let name = &self.state.set().entries[item].name;
        let group = self.sign_of(item, variable);
        let r = widgets::name(ui, at, Align::Min, width, 2, name, strong(TITLE), t.text);
        let mut end = r.bottom().max(at.y + 16.0);
        let Some(group) = group else {
            return end;
        };
        let font = if group.taxon {
            strong_italic(HEAD)
        } else {
            strong(HEAD)
        };
        let wide = widgets::width(p, group.name, font.clone());
        let mut sign = pos2(r.right() + 18.0, at.y + 2.0);
        if r.height() > 40.0 || r.width() + 30.0 + wide > width {
            sign = pos2(at.x + 6.0, end + 12.0);
            end += 24.0;
        }
        draw::marker(p, group.sign, sign, 5.5, t, t.side);
        let (at, room) = (sign + vec2(12.0, 0.0), width - (sign.x + 12.0 - at.x));
        widgets::name(ui, at, Align::Min, room, 1, group.name, font, t.text);
        end
    }

    /// What is known about the chosen specimen, line by line: first all variables, whose values can
    /// be written here, as the note can. Returns where that ends, and the first variable without
    /// room if the user wants to see it in the table.
    fn facts(&mut self, ui: &mut Ui, inner: Rect) -> (f32, Option<usize>) {
        let t = theme::of(ui.ctx());
        let p = ui.painter().clone();
        let set = self.state.set();
        let selected = self.state.selected();
        let entry = self.state.item();

        let labels = set.variables.iter().map(|v| v.name.as_str());
        let labels = labels.map(|l| widgets::width(&p, l, regular(BODY)) + 20.0);
        // Long ones take what the values leave, or the smaller half.
        let values = (0..set.variables.len()).filter_map(|v| self.sign_of(selected, Some(v)));
        let values = values.map(|v| widgets::width(&p, v.name, regular(BODY)) + 18.0);
        let most = inner.width() - values.fold(0.0, f32::max);
        let label_width = (labels.fold(LABEL, f32::max)).min(most.max(0.4 * inner.width()));
        let own = |field: Field, label: &str| Fact {
            field: Some(field),
            font: letters_of(set, field, Align::Min).font,
            ..Fact::new(label, &set.line(selected, field), t.text)
        };
        let mut facts: Vec<Fact> = Vec::new();
        for (v, variable) in set.variables.iter().enumerate() {
            let sorting = self.sorting().filter(|s| *s == v);
            facts.push(Fact {
                sign: self.sign_of(selected, sorting).map(|s| s.sign),
                ..own(Field::Value(v), &variable.name)
            });
        }
        let variables = facts.len();
        if let Some(words) = size_text(set, entry) {
            let words = match set.unit {
                Unit::Nothing => words,
                unit => format!("{words} {}", unit.label()),
            };
            facts.push(Fact::new("중심 크기", &words, t.text));
        }
        if !entry.complete() {
            let words = format!("{}/{}", entry.placed(), entry.landmarks.len());
            facts.push(Fact::new("랜드마크", &words, t.alert));
        }
        if self.state.untraced(entry) {
            let open = || (entry.traces.iter().zip(&set.curves)).filter(|(_, c)| !c.closed);
            let traced = open().filter(|(trace, _)| trace.len() > 1).count();
            let words = format!("{traced}/{}", open().count());
            facts.push(Fact::new("곡선", &words, t.alert));
        }
        for (label, marks) in [("남은 것", entry.open()), ("없는 점", entry.absent())] {
            if marks.is_empty() {
                continue;
            }
            let all = |name: fn(&modan3_study::Landmark) -> &str| {
                let names = marks.iter().filter_map(|m| set.landmarks.get(*m)).map(name);
                names.collect::<Vec<_>>().join(", ")
            };
            let (names, codes) = (all(|l| &l.name), all(|l| &l.code));
            let count = format!("{}개", amount(marks.len()));
            let width = inner.width() - label_width;
            let words = [names.as_str(), &codes, &count];
            let whole = marks.len() < 20 && !codes.contains(", ,");
            let words = if whole { &words[..] } else { &words[2..] };
            let words = widgets::fitting(&p, width, &regular(BODY), words);
            facts.push(Fact::new(label, words, t.text));
        }
        facts.push(own(Field::Note, "메모"));
        if let Some(why) = self.problem(selected) {
            facts.push(Fact {
                whole: true,
                ..Fact::new("파일", &why, t.alert)
            });
        }

        let width = inner.width() - label_width;
        // Where not all fit, the last variables are what matters least, but not the one in hand, nor
        // the one that says to which group the specimen belongs.
        let hand = self.library.cells.hand();
        let hand = hand.filter(|h| h.place == Part::Facts && h.entry == selected);
        let kept = hand.map(|h| h.field);
        let shown = self.library.cells.kept.filter(|k| k.0 == selected);
        let kept = [
            kept.or(shown.map(|k| k.1)),
            self.sorting().map(Field::Value),
        ];
        let mut heights: Vec<f32> = (facts.iter())
            .map(|f| f.height(ui, width - if f.sign.is_some() { 16.0 } else { 0.0 }))
            .collect();
        let (mut left_out, mut first) = (0, None);
        for v in (0..variables).rev() {
            let more = if left_out > 0 { REST } else { 0.0 };
            if heights.iter().sum::<f32>() + more <= inner.height() {
                break;
            }
            if !kept.contains(&facts[v].field) {
                heights.remove(v);
                facts.remove(v);
                left_out += 1;
                first = Some(v);
            }
        }
        let mut wanted = None;
        let mut y = inner.top();
        for (k, (fact, height)) in facts.iter().zip(heights).enumerate() {
            if left_out > 0 && k == variables - left_out {
                let words = format!("변수 {}개는 표에 있습니다", amount(left_out));
                // The line under it keeps away from the next fact.
                let r = widgets::link(ui, pos2(inner.left(), y + 10.0), &words);
                self.seen.insert("facts in the table".to_owned(), r.rect);
                wanted = first.filter(|_| self.clicked_at_facts(&r));
                y += REST;
            }
            let written = fact.field.is_some();
            let at = pos2(inner.left(), y + if written { 14.0 } else { 10.0 });
            let font = regular(BODY);
            let room = label_width - 12.0;
            widgets::name(ui, at, Align::Min, room, 1, &fact.label, font, t.quiet);
            let at = at + vec2(label_width, 0.0);
            let row = Rect::from_min_max(pos2(at.x, y), pos2(inner.right(), y + height));
            if let Some(field) = fact.field {
                self.fact_cell(ui, row.expand2(vec2(8.0, 0.0)), field, fact);
            } else if fact.whole {
                note(ui, row.min, width, &fact.words, fact.color);
            } else {
                let font = fact.font.clone();
                widgets::name(ui, at, Align::Min, width, 2, &fact.words, font, fact.color);
            }
            y += height;
        }
        (y, wanted)
    }

    /// Whether something was clicked that stands among the facts or below them. It may have come up
    /// under the pointer, and the second press of a double click is still for the fact.
    fn clicked_at_facts(&self, r: &Response) -> bool {
        let hand = self.library.cells.hand();
        let fact = hand.is_some_and(|h| h.place == Part::Facts);
        r.clicked() && !(fact && (r.double_clicked() || r.triple_clicked()))
    }

    /// A fact that can be written.
    fn fact_cell(&mut self, ui: &mut Ui, cell: Rect, field: Field, fact: &Fact) {
        let t = theme::of(ui.ctx());
        let selected = self.state.selected();
        self.library.cells.facts.push((field, cell));
        self.seen.insert(
            match field {
                Field::Value(v) => format!("fact {v}"),
                _ => "fact note".to_owned(),
            },
            cell,
        );
        let hand = self.library.cells.hand();
        if hand.is_some_and(|h| h.is(selected, field, Part::Facts)) {
            let line = cell.with_max_y(cell.top() + 28.0);
            let most = line.width();
            self.held_cell(ui, line, most, selected, field, Align::Min, Part::Facts);
            return;
        }
        let p = ui.painter();
        let mut at = pos2(cell.left() + 8.0, cell.top() + 14.0);
        let hovered = ui.rect_contains_pointer(cell);
        if hovered {
            p.rect_stroke(cell, 6.0, Stroke::new(1.0, t.edge), StrokeKind::Inside);
            ui.set_cursor_icon(CursorIcon::Text);
        }
        if let Some(sign) = fact.sign {
            draw::marker(p, sign, at + vec2(5.0, 0.0), 4.5, t, t.side);
            at.x += 16.0;
        }
        let width = cell.right() - 8.0 - at.x;
        let font = fact.font.clone();
        if !fact.words.is_empty() {
            widgets::name(ui, at, Align::Min, width, 2, &fact.words, font, fact.color);
        } else if field == Field::Note {
            text(p, at, Align::Min, "메모 쓰기", font, t.quiet);
        }
    }

    /// Why the fact in hand cannot be changed, right below it. Beside the table that stands below
    /// the table.
    fn fact_problem(&self, ui: &Ui) {
        let hand = self.library.cells.hand();
        let own = hand.is_some_and(|h| h.place == Part::Facts) && !self.library.table;
        let (Some(why), Some(spot)) = (self.cell_problem(), self.library.cells.spot) else {
            return;
        };
        if !own {
            return;
        }
        let t = theme::of(ui.ctx());
        // Over the other facts: they must not move away from under the pointer.
        let layer = LayerId::new(Order::Foreground, Id::unique("why not"));
        let p = ui.ctx().layer_painter(layer);
        let min = spot.left_bottom() + vec2(0.0, 4.0);
        let rect = Rect::from_min_size(min, vec2(spot.width(), 28.0));
        p.add(ui.visuals().popup_shadow.as_shape(rect, 6.0));
        let edge = Stroke::new(1.0, t.line);
        p.rect(rect, 6.0, t.raised, edge, StrokeKind::Inside);
        let (at, room) = (rect.left_center() + vec2(8.0, 0.0), rect.width() - 16.0);
        let words = widgets::reason(&p, room, why);
        widgets::text_within(&p, at, Align::Min, room, words, regular(BODY), t.alert);
    }

    /// The chosen specimen, large, with everything that is marked on it.
    fn portrait(&mut self, ui: &mut Ui, rect: Rect, i: usize) {
        let p = ui.painter().with_clip_rect(rect);
        draw::mount(&p, rect, 0.0);
        self.seen.insert("portrait".to_owned(), rect);
        let entry = self.state.item();
        if entry.model.is_some() {
            let marks = entry.landmarks.clone();
            let camera = Camera::default();
            let dot = (3.5 * draw::crowded(marks.len())).max(1.75);
            if self.model(ui, rect, ("portrait", 0, 0), i, camera, &marks, dot) {
                let set = self.state.set();
                if let Some(solid) = self.pictures.solid(set, i).ready() {
                    let at = marks.iter().map(|m| {
                        let at = camera.project(solid.ball.to_unit(m.at()?), rect.size());
                        Some(rect.min + at)
                    });
                    let at: Vec<Option<Pos2>> = at.collect();
                    draw::wireframe(&p, &set.edges, &at, 1.25, dot + 0.5, |_| true);
                }
                return;
            }
            if self.pictures.problem(self.state.set(), i).is_none() {
                return;
            }
        }
        let entry = self.state.item();
        let Some(picture) = &entry.picture else {
            self.sketches.draw(&p, &self.state, i, rect);
            return;
        };
        let tall = f64::from(rect.height() / rect.width());
        let map = Map::fit(framed(entry, picture, 0.08, tall), rect, 1.0);
        self.photograph(&p, i, &map);
        let expected = self.expected();
        let state = &self.state;
        draw_work(&p, state, &map, 1.25);
        let factor = draw::crowded(state.item().landmarks.len());
        for (m, mark) in state.item().landmarks.iter().enumerate() {
            if let Some(at) = mark.at() {
                let at = map.to([at[0], at[1]]);
                draw::small_dot(&p, at, 3.25, LANDMARK_ON_MOUNT, factor);
            } else if let Some(at) = expected[m].filter(|_| *mark == Mark::Open) {
                draw::missing_on_mount(&p, map.to(at), 7.0);
            }
        }
    }

    /// The whole photograph, or its miniature enlarged until that is made. Says whether there is
    /// anything to see.
    pub fn photograph(&mut self, p: &Painter, i: usize, map: &Map) -> Loaded<()> {
        let set = self.state.set();
        let Some(picture) = set.entries.get(i).and_then(|e| e.picture.as_ref()) else {
            return Loaded::Nothing;
        };
        let place =
            |[low, high]: modan3_study::Region| Rect::from_min_max(map.to(low), map.to(high));
        let whole = place([[0.0; 2], picture.size.map(|v| v as f64)]);
        p.rect_filled(whole, 0.0, theme::MOUNT);
        let pixels = whole.width() * p.pixels_per_point();
        let mut shown = self.pictures.whole(set, i, pixels);
        if let Loaded::Waiting = shown
            && let Some(thumb) = self.pictures.thumb(set, i, f32::INFINITY).ready()
        {
            shown = Loaded::Ready(thumb);
        }
        shown.map(|s| draw::image(p, place(s.region), 0.0, s.texture))
    }
}

/// The least from the names of the facts to the facts.
const LABEL: f32 = 72.0;
/// The line that says how many variables have no room.
const REST: f32 = 24.0;

struct Fact {
    label: String,
    words: String,
    color: Color32,
    font: eframe::egui::FontId,
    /// A sentence, not a name: nothing of it is left out.
    whole: bool,
    /// What stands before it, if it says to which group the specimen belongs.
    sign: Option<Option<usize>>,
    /// If it can be written here.
    field: Option<Field>,
}

impl Fact {
    fn new(label: &str, words: &str, color: Color32) -> Self {
        Self {
            label: label.to_owned(),
            words: words.to_owned(),
            color,
            font: regular(BODY),
            whole: false,
            sign: None,
            field: None,
        }
    }

    /// How much room it takes with values as wide as this.
    fn height(&self, ui: &Ui, width: f32) -> f32 {
        if self.whole {
            return note_height(ui, width, &self.words) + 2.0;
        }
        let rows = widgets::name_rows(ui.painter(), width, 2, &self.words, &self.font);
        let words = 20.0 * rows as f32;
        if self.field.is_some() {
            words + 8.0
        } else {
            words + 2.0
        }
    }
}

/// With one more decimal than on the sheet.
fn size_text(set: &Set, entry: &Entry) -> Option<String> {
    Some(thousands(entry.size()?, set.decimals))
}

fn size_title(set: &Set) -> String {
    match set.unit {
        Unit::Nothing => "중심 크기".to_owned(),
        unit => format!("중심 크기 ({})", unit.label()),
    }
}

/// Wireframe and curves of the chosen specimen on its photograph.
pub fn draw_work(p: &Painter, state: &State, map: &Map, width: f32) {
    let (set, entry) = (state.set(), state.item());
    for (trace, curve) in entry.traces.iter().zip(&set.curves) {
        if !curve.closed && !trace.is_empty() {
            draw::curve_on_mount(p, &map.all(trace), false, width + 0.25);
        }
    }
    let at = entry.landmarks.iter();
    let at: Vec<Option<Pos2>> = at.map(|m| m.at().map(|a| map.to([a[0], a[1]]))).collect();
    draw::wireframe(p, &set.edges, &at, width, 3.75, |_| true);
}

/// The empty ring and 17/18 of an unfinished specimen, ending at `end`. Nothing for the others.
pub fn missing(p: &Painter, end: Pos2, entry: &Entry, t: &Theme) {
    if !entry.complete() {
        missing_in(p, end, entry, t.alert);
    }
}

fn missing_in(p: &Painter, end: Pos2, entry: &Entry, color: Color32) {
    let r = text(
        p,
        end,
        Align::Max,
        missing_words(entry),
        strong(BODY),
        color,
    );
    draw::empty_ring(p, pos2(r.left() - 10.0, end.y), color);
}

/// How much room [`missing`] takes, with a gap before it.
pub fn missing_width(p: &Painter, entry: &Entry) -> f32 {
    if entry.complete() {
        return 0.0;
    }
    widgets::width(p, &missing_words(entry), strong(BODY)) + 20.0
}

fn missing_words(entry: &Entry) -> String {
    format!("{}/{}", entry.placed(), entry.landmarks.len())
}

/// In lower case, and Korean taken apart into the letters that are typed: a syllable that is still
/// being composed must find the whole one, as 탭 on the way to 태백.
fn letters(words: &str) -> String {
    const FIRST: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
    const MIDDLE: &str =
        "ㅏ ㅐ ㅑ ㅒ ㅓ ㅔ ㅕ ㅖ ㅗ ㅗㅏ ㅗㅐ ㅗㅣ ㅛ ㅜ ㅜㅓ ㅜㅔ ㅜㅣ ㅠ ㅡ ㅡㅣ ㅣ";
    const LAST: &str = "ㄱ ㄲ ㄱㅅ ㄴ ㄴㅈ ㄴㅎ ㄷ ㄹ ㄹㄱ ㄹㅁ ㄹㅂ ㄹㅅ ㄹㅌ ㄹㅍ ㄹㅎ ㅁ ㅂ ㅂㅅ ㅅ ㅆ ㅇ ㅈ ㅊ ㅋ ㅌ ㅍ ㅎ";
    let mut out = String::new();
    for c in words.to_lowercase().chars() {
        if !('가'..='힣').contains(&c) {
            out.push(c);
            continue;
        }
        let k = c as usize - '가' as usize;
        out.extend(FIRST.chars().nth(k / 588));
        out.extend(MIDDLE.split(' ').nth(k / 28 % 21));
        if !k.is_multiple_of(28) {
            out.extend(LAST.split(' ').nth(k % 28 - 1));
        }
    }
    out
}

/// How many there are of something.
pub fn amount(count: usize) -> String {
    thousands(count as f64, 0)
}

/// 12345.6 as 12,345.6
pub fn thousands(value: f64, decimals: usize) -> String {
    let plain = format!("{value:.decimals$}");
    let whole = plain.find('.').unwrap_or(plain.len());
    let mut out = String::new();
    for (i, c) in plain.chars().enumerate() {
        if i > 0 && i < whole && (whole - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{letters, thousands};

    #[test]
    fn a_syllable_that_is_still_being_typed_finds_the_whole_one() {
        let place = letters("태백 직운산");
        for typed in [
            "ㅌ",
            "태",
            "탭",
            "태배",
            "태백",
            "태백 지",
            "태백 직",
            "직운사",
        ] {
            assert!(place.contains(&letters(typed)), "{typed}");
        }
        assert!(!place.contains(&letters("영")));
        assert_eq!(letters("값 과 힣 KE"), "ㄱㅏㅂㅅ ㄱㅗㅏ ㅎㅣㅎ ke");
    }

    #[test]
    fn thousands_are_set_apart() {
        assert_eq!(thousands(1090.14, 1), "1,090.1");
        assert_eq!(thousands(712.0, 0), "712");
        assert_eq!(thousands(1234567.0, 0), "1,234,567");
    }
}
