//! The list of the variables, which floats over the table: their names, their order, new ones and
//! those that go.

use eframe::egui::text::CCursorRange;
use eframe::egui::text_edit::TextEditState;
use eframe::egui::{
    Align, Area, Color32, Context, Frame, Id, Key, LayerId, Margin, Order, Pos2, Rect, Response,
    ScrollArea, Sense, Stroke, Ui, vec2,
};
use modan3_study::{Change, Done, Field, Set};

use super::amount;
use super::cells::is_anew;
use crate::state::Place;
use crate::theme::{self, BODY, regular};
use crate::widgets::{self, CONTROL, Icon, Kind};
use crate::{App, note, note_height};

#[derive(Default)]
pub struct Panel {
    pub open: bool,
    /// The field that gets the keyboard next.
    focus: Option<Name>,
    /// A name that is being typed, with its variable.
    draft: Option<(usize, String)>,
    /// The name for a new variable.
    new: String,
    problem: Option<String>,
    /// Whether a name was refused since something was pressed last.
    refused: bool,
    /// Whether a heading was clicked in this frame, which is no press elsewhere.
    called: bool,
    /// What was taken away, as long as nothing was changed after it.
    removed: Option<(String, u64)>,
    /// The words that bring it back, as they were drawn last.
    back: Option<Id>,
    /// The words that open it, as they were drawn last.
    link: Option<Rect>,
}

/// A field of the list.
#[derive(Clone, Copy, PartialEq)]
enum Name {
    Of(usize),
    New,
}

const WIDTH: f32 = 360.0;
/// Around everything in it.
const EDGE: f32 = 12.0;
const LINE: f32 = 36.0;
/// The line between the variables and a new one, with the room around it.
const PART: f32 = 13.0;

fn panel_id() -> Id {
    Id::unique("variables")
}

pub fn new_name_id() -> Id {
    Id::unique("new variable")
}

/// Whether a field that does not open was clicked.
fn is_clicked(ui: &Ui, field: Rect, id: Id) -> bool {
    ui.interact(field, id.with("closed"), Sense::click())
        .clicked()
}

/// Forgets what was in a field before, if it has got the keyboard just now: that may have been the
/// name of another variable, and undo would bring it back.
fn begin_anew(field: &Response) {
    let state = TextEditState::load(&field.ctx, field.id);
    if let Some(mut state) = state.filter(|_| field.gained_focus()) {
        state.clear_undoer();
        state.store(&field.ctx, field.id);
    }
}

impl Panel {
    /// Opens the list with the keyboard in the name of a variable.
    fn open_at(&mut self, variable: usize) {
        // Why a name was refused with the same press is still to be read.
        if !self.open || !self.refused {
            self.problem = None;
        }
        self.open = true;
        self.called = true;
        self.focus = Some(Name::Of(variable));
    }

    /// Whether the words that bring a variable back are pressed, or were in this frame.
    pub fn on_way_back(&self, ctx: &Context) -> bool {
        let back = self.back.and_then(|id| ctx.read_response(id));
        back.is_some_and(|r| r.is_pointer_button_down_on() || r.clicked())
    }

    /// Whether a new variable is being named.
    pub fn names_one(&self) -> bool {
        !self.new.is_empty()
    }

    /// Whether a variable has another name than the one that is being typed, or a new one is typed.
    pub fn unfinished(&self, set: &Set) -> bool {
        let own = |v: usize| set.variables.get(v).map(|v| v.name.as_str());
        let draft = self.draft.as_ref();
        draft.is_some_and(|(v, name)| own(*v) != Some(name)) || !self.new.trim().is_empty()
    }

    pub fn moved(&mut self, done: &Done) {
        let place = |v: usize| done.places.get(v).copied().flatten();
        self.draft = (self.draft.take()).and_then(|(v, name)| Some((place(v)?, name)));
    }
}

impl App {
    /// The words at the end of a line that open the list. Returns how much room they take.
    pub(super) fn variables_link(&mut self, ui: &Ui, end: Pos2) -> f32 {
        let words = if self.state.set().variables.is_empty() {
            "변수 더하기"
        } else {
            "변수 고치기"
        };
        let width = widgets::width(ui.painter(), words, regular(BODY));
        let r = widgets::link(ui, end - vec2(width, 0.0), words);
        let panel = &mut self.library.variables;
        if r.clicked() {
            if panel.open {
                self.close_variables();
            } else {
                panel.open = true;
                panel.focus = Some(Name::New);
                panel.problem = None;
                self.state.allows(Place::Variables);
            }
        }
        self.seen.insert("variables".to_owned(), r.rect);
        self.library.variables.link = Some(r.rect);
        width
    }

    /// Opens the list at a variable whose heading was clicked.
    pub(super) fn open_variables_at(&mut self, variable: usize) {
        self.library.variables.open_at(variable);
        self.state.allows(Place::Variables);
    }

    /// Takes over the names that are being typed. One that is refused stays in its field.
    pub fn settle_names(&mut self) {
        self.settle_name(true);
        self.settle_new(true);
    }

    /// Closes the list. A name that is still being typed is taken over, also that of a new variable.
    /// If it cannot be the list stays and says why, and can be closed then.
    fn close_variables(&mut self) {
        self.settle_name(false);
        self.settle_new(false);
        if !self.library.variables.refused {
            self.shut_variables();
        }
    }

    /// Closes the list since something else is shown than the table that it belongs to. Why a name
    /// was refused just now stands at the top then.
    pub fn hide_variables(&mut self) {
        self.settle_name(false);
        self.settle_new(false);
        let panel = &mut self.library.variables;
        if let Some(why) = panel.problem.take().filter(|_| panel.open) {
            self.notice = Some(why);
        }
        self.shut_variables();
    }

    fn shut_variables(&mut self) {
        self.keyboard.part();
        let panel = &mut self.library.variables;
        panel.open = false;
        panel.new.clear();
        panel.problem = None;
        panel.removed = None;
    }

    /// Gives a variable the name that was typed. If that cannot be the reason is written, and the
    /// draft goes unless it is `kept`.
    fn settle_name(&mut self, kept: bool) {
        let Some((variable, name)) = self.library.variables.draft.take() else {
            return;
        };
        let change = Change::Rename {
            variable,
            name: name.clone(),
        };
        let before = self.state.words;
        let done = self.change(self.showing, change);
        self.ended(before);
        if let Err(why) = done {
            let panel = &mut self.library.variables;
            panel.problem = Some(why);
            panel.refused = true;
            if kept {
                panel.draft = Some((variable, name));
                panel.focus = Some(Name::Of(variable));
            }
        }
    }

    /// Adds the variable whose name was typed, if there is one. If that cannot be the reason is
    /// written, and the name goes unless it is `kept`.
    pub(super) fn settle_new(&mut self, kept: bool) {
        let name = std::mem::take(&mut self.library.variables.new);
        if name.is_empty() {
            return;
        }
        let before = self.state.words;
        if name.trim().is_empty() {
            return self.ended(before);
        }
        let done = self.change(self.showing, Change::Add(name.clone()));
        self.ended(before);
        match done {
            Ok(done) => {
                if let Some(Field::Value(v)) = done.and_then(|d| d.field) {
                    self.library.cells.show = Some(v);
                }
            }
            Err(why) => {
                let panel = &mut self.library.variables;
                panel.problem = Some(why);
                panel.refused = true;
                if kept {
                    panel.new = name;
                }
            }
        }
    }

    /// Draws the list, if it is open, and closes it when something else is pressed.
    pub(super) fn variables(&mut self, ui: &Ui, all: Rect) {
        let panel = &self.library.variables;
        let Some(link) = panel.link.filter(|_| panel.open) else {
            return;
        };
        if !self.library.table {
            return self.hide_variables();
        }
        if ui.input(|i| i.events.iter().any(is_anew)) {
            self.library.variables.refused = false;
        }
        let panel = &self.library.variables;
        // Before the fields hear of Escape and give up what is typed in them.
        let idle = panel.draft.is_none() && panel.new.is_empty();
        let area = Area::new(panel_id())
            .order(Order::Middle)
            .fixed_pos(link.right_bottom() + vec2(-WIDTH, 0.0))
            .constrain(false)
            .fade_in(false);
        let room = all.bottom() - link.bottom() - 16.0;
        area.show(ui.ctx(), |ui| {
            let frame = Frame::popup(ui.style()).inner_margin(Margin::same(EDGE as i8));
            frame.show(ui, |ui| {
                ui.set_width(WIDTH - 2.0 * EDGE - 2.0);
                self.variable_list(ui, room);
            });
        });
        let layer = LayerId::new(Order::Middle, panel_id());
        let elsewhere = ui.input(|i| {
            let at = i.pointer.interact_pos().filter(|_| i.pointer.any_pressed());
            at.filter(|at| !link.contains(*at))
        });
        let elsewhere = elsewhere.is_some_and(|at| ui.ctx().layer_id_at(at) != Some(layer));
        let called = std::mem::take(&mut self.library.variables.called);
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let given_up = escape && (idle || !self.keyboard.was_somewhere());
        if given_up {
            self.shut_variables();
        } else if elsewhere {
            if called {
                // It was let go in the same frame, and has led to a name of the list.
                self.settle_name(false);
                self.settle_new(false);
            } else {
                self.close_variables();
            }
            if self.library.variables.refused {
                // A name was refused and is gone. What is still being composed belongs to it, and not
                // to what stands in the field now.
                self.keyboard.part();
                if let Some(field) = ui.memory(|m| m.focused()) {
                    TextEditState::default().store(ui.ctx(), field);
                }
            }
        }
        if elsewhere || given_up {
            ui.ctx().request_repaint();
        }
    }

    fn variable_list(&mut self, ui: &mut Ui, room: f32) {
        let t = theme::of(ui.ctx());
        let width = ui.available_width();
        let count = self.state.set().variables.len();
        let words = self.state.words;
        // Then its fields do not open, and everything else only says why.
        let fixed = self.state.fixed();
        let panel = &mut self.library.variables;
        if fixed {
            panel.focus = None;
        }
        let back = panel.back.take().and_then(|id| ui.ctx().read_response(id));
        if back.is_some_and(|r| r.clicked()) {
            // What is being written would go in now, and be the last change.
            panel.draft = None;
            panel.new.clear();
            self.hold_again();
        }
        let panel = &self.library.variables;
        let removed = panel.removed.clone().filter(|r| r.1 == words);
        let below = |text: &Option<String>| {
            let height = |w: &String| note_height(ui, width, w) + 8.0;
            text.as_ref().map_or(0.0, height)
        };
        let refused = self.state.refused_at(Place::Variables);
        let refused = refused.map(|why| widgets::reason(ui.painter(), width, why).to_owned());
        let problem = refused.or(panel.problem.clone());
        let gone = removed.map(|r| r.0);
        let part = if count > 0 { PART } else { 0.0 };
        // The reason comes and goes with every press: nothing must move for that.
        let least = if fixed { 28.0 } else { 0.0 };
        let others = 2.0 * EDGE + LINE + part + below(&problem).max(least);
        let others = others + below(&gone) + if gone.is_some() { 24.0 } else { 0.0 };

        let mut change = None;
        if count > 0 {
            let most = ((room - others) / LINE).floor().max(1.0) * LINE;
            let long = count as f32 * LINE > most;
            let own = widgets::row_width(ui.ctx(), width, long);
            ScrollArea::vertical()
                .id_salt("list of variables")
                .auto_shrink([false, true])
                .max_height(most)
                .show(ui, |ui| {
                    for v in 0..count {
                        let (row, _) = ui.allocate_exact_size(vec2(own, LINE), Sense::hover());
                        let own = ui.push_id(v, |ui| self.variable_row(ui, row, v, count));
                        change = own.inner.or(change.take());
                    }
                });
            let (part, _) = ui.allocate_exact_size(vec2(width, PART), Sense::hover());
            let line = Stroke::new(1.0, t.line);
            let across = part.expand2(vec2(EDGE, 0.0)).x_range();
            ui.painter().hline(across, part.center().y, line);
        }

        let (row, _) = ui.allocate_exact_size(vec2(width, LINE), Sense::hover());
        let button = widgets::button_width(ui, "더하기");
        let field = Rect::from_min_size(row.min + vec2(0.0, 2.0), vec2(width, CONTROL));
        let (field, button) = field.split_left_right_at_x(field.right() - button - 8.0);
        let button = button.with_min_x(button.left() + 8.0);
        let id = new_name_id();
        let panel = &mut self.library.variables;
        // See the names above.
        if panel.focus == Some(Name::New) && !ui.input(|i| i.pointer.any_released()) {
            panel.focus = None;
            ui.memory_mut(|m| m.request_focus(id));
        }
        let focused = ui.memory(|m| m.has_focus(id));
        widgets::field_box(ui, field, focused, ui.rect_contains_pointer(field));
        let edit = widgets::bare_edit(&mut panel.new, id).hint_text("새 변수 이름");
        let r = ui.put(field.shrink2(vec2(10.0, 1.0)), edit.interactive(!fixed));
        let tried = fixed && is_clicked(ui, field, id);
        begin_anew(&r);
        if r.changed() {
            panel.problem = None;
        }
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if r.lost_focus() && !panel.new.is_empty() && ui.input(|i| i.key_pressed(Key::Escape)) {
            panel.new.clear();
            panel.problem = None;
            panel.focus = Some(Name::New);
        }
        let add = widgets::button(ui, button, "더하기", Kind::Raised);
        self.seen.insert("new variable".to_owned(), field);
        self.seen.insert("add variable".to_owned(), button);
        if enter || add.clicked() || tried {
            change = Some(Change::Add(self.library.variables.new.clone()));
        }

        if let Some(why) = &problem {
            ui.add_space(8.0);
            let height = note(ui, ui.cursor().min, width, why, t.alert);
            ui.allocate_exact_size(vec2(width, height), Sense::hover());
        }
        if let Some(gone) = &gone {
            ui.add_space(8.0);
            let start = ui.cursor().min;
            let height = note(ui, start, width, gone, t.quiet);
            ui.allocate_exact_size(vec2(width, height), Sense::hover());
            let wide = |words: &str| widgets::width(ui.painter(), words, regular(BODY));
            let behind = wide(gone) + 4.0;
            let at = if behind + wide("되돌리기") <= width {
                start + vec2(behind, 10.0)
            } else {
                let (row, _) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
                row.left_center()
            };
            let back = widgets::link(ui, at, "되돌리기");
            self.seen.insert("variable back".to_owned(), back.rect);
            self.library.variables.back = Some(back.id);
            if back.clicked() {
                self.take_back(false);
                ui.ctx().request_repaint();
            }
        }
        if let Some(change) = change {
            self.change_variables(ui, change);
            ui.ctx().request_repaint();
        }
    }

    /// The name of a variable, and buttons to move it and to take it away.
    fn variable_row(&mut self, ui: &mut Ui, row: Rect, v: usize, count: usize) -> Option<Change> {
        let t = theme::of(ui.ctx());
        let set = self.state.set();
        let id = Id::unique(("variable", set.id, v));
        let field = Rect::from_min_size(row.min + vec2(0.0, 2.0), vec2(row.width(), CONTROL));
        let gone = widgets::width(ui.painter(), "지우기", regular(BODY)) + 12.0;
        let gone = field.with_min_x(field.right() - gone);
        let field = field.with_max_x(gone.left() - 2.0 * CONTROL - 16.0);
        let inner = field.shrink2(vec2(10.0, 1.0));
        let fixed = self.state.fixed();
        let panel = &mut self.library.variables;
        // The click that asks for it would take the keyboard away from the field again.
        if panel.focus == Some(Name::Of(v)) && !ui.input(|i| i.pointer.any_released()) {
            panel.focus = None;
            let name = panel.draft.as_ref().filter(|d| d.0 == v);
            let name = name.map_or(set.variables[v].name.as_str(), |d| &d.1);
            let mut state = TextEditState::default();
            let all = CCursorRange::select_all_str(name);
            state.cursor.set_char_range(Some(all));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
            ui.scroll_to_rect(row, None);
        }
        let focused = ui.memory(|m| m.has_focus(id));
        widgets::field_box(ui, field, focused, ui.rect_contains_pointer(field));
        let own = panel.draft.as_ref().filter(|d| d.0 == v);
        let mut name = own.map_or(&set.variables[v].name, |d| &d.1).clone();
        // The field itself would cut off the end.
        let long = widgets::width(ui.painter(), &name, regular(BODY)) > inner.width();
        let ink = if long && !focused {
            Color32::TRANSPARENT
        } else {
            t.text
        };
        let edit = widgets::bare_edit(&mut name, id).text_color(ink);
        let r = ui.put(inner, edit.interactive(!fixed));
        begin_anew(&r);
        if long && !focused {
            let (at, font) = (inner.left_center(), regular(BODY));
            widgets::name(ui, at, Align::Min, inner.width(), 1, &name, font, t.text);
        }
        if r.changed() {
            panel.draft = Some((v, name));
            panel.problem = None;
        }
        self.seen.insert(format!("name of variable {v}"), field);
        if fixed && is_clicked(ui, field, id) {
            self.state.allows(Place::Variables);
            ui.ctx().request_repaint();
        }
        if !r.has_focus()
            && self
                .library
                .variables
                .draft
                .as_ref()
                .is_some_and(|d| d.0 == v)
        {
            if ui.input(|i| i.key_pressed(Key::Escape)) {
                let panel = &mut self.library.variables;
                panel.draft = None;
                panel.focus = Some(Name::Of(v));
            } else {
                // With Enter it can be put right at once.
                self.settle_name(ui.input(|i| i.key_pressed(Key::Enter)));
            }
            ui.ctx().request_repaint();
        }

        let mut change = None;
        let to = |to: usize| Change::Move { variable: v, to };
        for (back, (icon, tip, can, act)) in [
            (36.0, (Icon::Up, "위로", v > 0, to(v.saturating_sub(1)))),
            (0.0, (Icon::Lower, "아래로", v + 1 < count, to(v + 1))),
        ] {
            let at = gone.left_center() - vec2(4.0 + back + 0.5 * CONTROL, 0.0);
            let r = widgets::icon_button(ui, at, icon, tip, can);
            self.seen.insert(format!("{tip} {v}"), r.rect);
            if r.clicked() {
                change = Some(act);
            }
        }
        self.seen.insert(format!("지우기 {v}"), gone);
        if widgets::button(ui, gone, "지우기", Kind::Bare).clicked() {
            change = Some(Change::Remove(v));
        }
        change
    }

    fn change_variables(&mut self, ui: &Ui, change: Change) {
        if !self.state.allows(Place::Variables) {
            return;
        }
        let set = self.state.set();
        let gone = match &change {
            Change::Remove(v) => {
                let filled = set.entries.iter().filter(|e| e.values[*v].is_some());
                let name = &set.variables[*v].name;
                Some(match filled.count() {
                    0 => format!("{name} 변수를 지웠습니다."),
                    n => format!("{name} 변수와 값 {}개를 지웠습니다.", amount(n)),
                })
            }
            _ => None,
        };
        let adds = matches!(change, Change::Add(_));
        let done = self.change(self.showing, change);
        if adds {
            // For the next one, or to put this one right.
            ui.memory_mut(|m| m.request_focus(new_name_id()));
        }
        let words = self.state.words;
        let panel = &mut self.library.variables;
        match done {
            Ok(done) => {
                panel.problem = None;
                panel.removed = gone.map(|g| (g, words));
                if adds {
                    panel.new.clear();
                    // What is still being composed is in the name already.
                    TextEditState::default().store(ui.ctx(), new_name_id());
                    self.keyboard.part();
                }
                if let Some(Field::Value(v)) = done.and_then(|d| d.field) {
                    self.library.cells.show = Some(v);
                }
            }
            Err(why) => panel.problem = Some(why),
        }
    }
}
