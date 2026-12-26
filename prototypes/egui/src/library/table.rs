//! The table of the specimens: its columns and rows, what stands above and below them.

use std::rc::Rc;

use eframe::egui::{
    Align, Event, Id, MouseWheelUnit, Painter, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui,
    pos2, vec2,
};
use modan3_study::{Field, Set};

use super::cells::{INSET, Letters, Part, Range, Shown};
use super::{Layout, MARGIN, Measured, amount, missing_in, missing_width, size_text, size_title};
use crate::App;
use crate::draw;
use crate::state::{Marks, Screen};
use crate::theme::{self, BODY, SMALL, italic, regular, strong};
use crate::widgets::{self, CONTROL, Icon, text};

pub(super) const ROW: f32 = 36.0;
const HEAD: f32 = 36.0;
/// The line that says what can be done.
const FOOT: f32 = 40.0;
/// The column of the pictures.
const PICTURE: f32 = 36.0;
/// Left and right of the words in a column together.
const SIDES: f32 = 16.0;
/// For an arrow beside the variables.
const ARROW: f32 = 24.0;
/// Enough to say that a note can be written, and what notes should have if there are any.
const NOTE: f32 = 84.0;
const NOTES: f32 = 120.0;

/// Up to a multiple of 4: then a column ends between two pixels of the screen also at a scale of
/// 1.25 or 1.5.
fn whole(width: f32) -> f32 {
    4.0 * (width / 4.0).ceil()
}

/// How wide the columns want to be.
#[derive(Default)]
pub(super) struct Widths {
    /// Of the longest name alone.
    name: f32,
    /// Of each variable, and whether its values are numbers.
    values: Vec<(f32, bool)>,
    size: f32,
    /// Whether there are any notes.
    notes: bool,
}

/// Which have different fonts, and are measured apart from each other.
#[derive(Clone, Copy)]
enum Words {
    Names,
    Values,
    Taxa,
}

/// The table: left edges, but the size stands at its right one.
pub(super) struct Columns {
    left: f32,
    name: f32,
    values: Vec<Column>,
    size: f32,
    remark: f32,
    right: f32,
    /// From where to where each column can be pressed. The size is no cell.
    cells: Vec<(Field, f32, f32)>,
    /// The arrows to columns that have no room, and whether there are any on that side.
    arrows: Option<[(Pos2, bool); 2]>,
}

struct Column {
    variable: usize,
    left: f32,
    width: f32,
    /// Numbers stand at the right edge.
    align: Align,
}

impl Column {
    /// Where the words start or end.
    fn at(&self) -> f32 {
        self.left + self.align.to_factor() * self.width
    }
}

impl Columns {
    /// The cell at this distance from the left.
    pub fn cell_at(&self, x: f32) -> Option<Field> {
        let on = |c: &&(Field, f32, f32)| c.1 <= x && x < c.2;
        self.cells.iter().find(on).map(|c| c.0)
    }

    pub fn nearest(&self, x: f32) -> Option<Field> {
        let far = |c: &(Field, f32, f32)| (c.1 - x).max(x - c.2);
        let nearest = self.cells.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        nearest.map(|c| c.0)
    }

    /// Those that are seen.
    pub fn fields(&self) -> impl Iterator<Item = Field> {
        self.cells.iter().map(|c| c.0)
    }

    pub fn arrows(&self) -> Vec<Rect> {
        let place = |a: (Pos2, bool)| Rect::from_center_size(a.0, vec2(CONTROL, CONTROL));
        self.arrows.into_iter().flatten().map(place).collect()
    }
}

impl App {
    pub(super) fn table(&mut self, ui: &mut Ui, body: Rect, layout: &Rc<Layout>) {
        let (body, foot) = body.split_top_bottom_at_y(body.bottom() - FOOT);
        let (head, rows) = body.split_top_bottom_at_y(body.top() + HEAD);
        self.turn_columns(ui, body);
        let columns = Rc::new(self.columns(&layout.widths, head));
        self.table_head(ui, head, &columns);

        self.enter(ui, layout);
        let offset = self.follow_hand(layout, rows.height());
        let range = self.range(layout);
        let now = self.scrolled(ui, rows, layout, offset, |app, ui, row, rect| {
            for &i in row {
                app.table_row(ui, rect, &columns, i, range.as_ref());
            }
        });
        let cells = &mut self.library.cells;
        cells.offset = now;
        cells.shown = Some(Shown { rows, columns });
        // If there are more rows than before, the list only goes to the last of the old ones.
        if let Some(to) = offset.filter(|to| (to - now).abs() > 0.5) {
            cells.pull = Some(to);
            ui.ctx().request_repaint();
        }
        self.table_foot(ui, foot, range.as_ref());
    }

    pub(super) fn widths(&self, p: &Painter) -> Widths {
        let set = self.state.set();
        let mut measured = self.library.measured.borrow_mut();
        if measured.pixels_per_point != p.pixels_per_point() {
            *measured = Measured::default();
            measured.pixels_per_point = p.pixels_per_point();
        }
        let mut widest = |words: &mut dyn Iterator<Item = &str>, kind: Words| {
            let known = &mut measured.words[kind as usize];
            let own = [strong, regular, italic][kind as usize];
            let mut most = 0.0_f32;
            for word in words {
                let width = known.get(word).copied().unwrap_or_else(|| {
                    let width = widgets::width(p, word, own(BODY));
                    known.insert(word.to_owned(), width);
                    width
                });
                most = most.max(width);
            }
            most
        };
        let sizes: Vec<String> = set
            .entries
            .iter()
            .filter_map(|e| size_text(set, e))
            .collect();
        let sizes = widest(&mut sizes.iter().map(String::as_str), Words::Values);
        let title = widgets::width(p, &size_title(set), regular(SMALL));
        let unfinished = set.entries.iter().map(|e| missing_width(p, e));
        let sorting = self.sorting();
        let name = widest(
            &mut set.entries.iter().map(|e| e.name.as_str()),
            Words::Names,
        );
        let values = set.variables.iter().enumerate().map(|(v, variable)| {
            let words = if variable.taxon {
                Words::Taxa
            } else {
                Words::Values
            };
            let own = widest(&mut variable.used().map(|v| v.1), words);
            let title = widgets::width(p, &variable.name, regular(SMALL));
            let sign = if sorting == Some(v) { 16.0 } else { 0.0 };
            // "inf" and "nan" are words.
            let number = |w: &str| w.trim().parse::<f64>().is_ok_and(f64::is_finite);
            let numbers = variable.used().all(|v| number(v.1)) && own > 0.0;
            let width = whole((own + sign).max(title) + SIDES).min(220.0);
            (width, numbers)
        });
        Widths {
            name,
            size: whole(unfinished.fold(sizes.max(title), f32::max) + SIDES),
            values: values.collect(),
            notes: (0..set.entries.len()).any(|e| !set.line(e, Field::Note).is_empty()),
        }
    }

    /// Only whole columns. If not all fit, two arrows stand beside those that do.
    fn columns(&mut self, widths: &Widths, head: Rect) -> Columns {
        let (left, right) = (head.left() + MARGIN, head.right() - MARGIN);
        let room = right - left + 8.0;
        let need = &widths.values;
        let count = need.len();
        let every: f32 = need.iter().map(|v| v.0).sum();
        // What one variable must have beside the longest names, and what those need.
        let least = need.iter().map(|v| v.0).fold(0.0, f32::max).min(120.0);
        let names = whole((0.18 * room).max(widths.name + SIDES + 8.0));
        let rest = room - PICTURE - widths.size;
        // Rather short notes than names of which one sees little.
        let mut note = NOTE;
        if widths.notes {
            note = (rest - least - ARROW - names.min(200.0)).clamp(NOTE, NOTES);
        }
        // The names come first: without them the other columns say nothing.
        let beside = |others: f32| {
            let most = (rest - note - others).min(400.0).min(names);
            most.max(names.min(96.0))
        };
        let mut name = beside(least);
        let paged = every > rest - name - note;
        if paged {
            name = beside(least + ARROW);
        }
        let arrow = if paged { ARROW } else { 0.0 };
        let mut spare = rest - name - note - arrow;
        if !paged && widths.notes {
            spare -= (spare - every).min(32.0);
        }

        // How many there is room for from one on.
        let fit = |from: usize| {
            let mut left = spare;
            let fits = need[from..].iter().take_while(|v| {
                left -= v.0;
                left >= 0.0
            });
            fits.count().max(1)
        };
        let wanted = self.library.cells.wanted().filter(|w| *w < count);
        let mut at = self.library.cells.first.min(count.saturating_sub(1));
        if let Some(wanted) = wanted {
            at = at.min(wanted);
            while at + fit(at) <= wanted {
                at += 1;
            }
        }
        // None stays empty at the end.
        while at > 0 && at - 1 + fit(at - 1) >= count {
            at -= 1;
        }
        self.library.cells.first = at;
        let shown = at..(at + fit(at)).min(count);

        let own: Vec<f32> = need[shown.clone()].iter().map(|v| v.0.min(spare)).collect();
        spare -= own.iter().sum::<f32>();
        // A sum may be a little less than it should be.
        let down = |width: f32| 4.0 * (width / 4.0 + 0.001).floor();
        let mut x = left - 8.0 + PICTURE;
        let mut cells = vec![(Field::Name, x, x + down(name))];
        x += down(name);
        // The first arrow is in the heading of the names, the other one before the sizes.
        let y = head.bottom() - 14.0;
        let before = (pos2(x - 0.5 * ARROW, y), shown.start > 0);
        let mut values = Vec::new();
        let start = x;
        let mut end = 0.0;
        for (k, (v, width)) in shown.clone().zip(&own).enumerate() {
            // Narrow columns are easier to tell apart with some room between them. If there are
            // more than fit they take all of it, so that the others stay where they are.
            let more = if paged {
                spare / (own.len() - k) as f32
            } else {
                (0.14 * room - width).max(0.0).min(spare)
            };
            spare -= more;
            // Not each alone: then the arrow behind them would move from page to page.
            end += width + more;
            let width = start + down(end) - x;
            values.push(Column {
                variable: v,
                left: x + 8.0,
                width: width - SIDES,
                align: if need[v].1 { Align::Max } else { Align::Min },
            });
            cells.push((Field::Value(v), x, x + width));
            x += width;
        }
        let after = (pos2(x + 0.5 * ARROW, y), shown.end < count);
        x += down(widths.size + arrow);
        cells.push((Field::Note, x + 8.0, right));
        Columns {
            left,
            name: left - 8.0 + PICTURE + 8.0,
            values,
            size: x - 8.0,
            remark: x + 16.0,
            right,
            cells,
            arrows: paged.then_some([before, after]),
        }
    }

    /// The wheel to the side goes from column to column.
    fn turn_columns(&mut self, ui: &Ui, body: Rect) {
        if !ui.rect_contains_pointer(body) {
            return;
        }
        let across = ui.input(|i| {
            let by = i.events.iter().filter_map(|e| match e {
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    // As everywhere, Shift turns the wheel to the side.
                    let by = if modifiers.shift && delta.x == 0.0 {
                        delta.y
                    } else {
                        delta.x
                    };
                    Some(match unit {
                        MouseWheelUnit::Point => by / 60.0,
                        MouseWheelUnit::Line | MouseWheelUnit::Page => by,
                    })
                }
                _ => None,
            });
            by.sum::<f32>()
        });
        let cells = &mut self.library.cells;
        cells.turned -= across;
        let whole = cells.turned.trunc();
        if whole != 0.0 {
            cells.turned -= whole;
            cells.turn(whole as isize);
        }
    }

    fn table_head(&mut self, ui: &Ui, head: Rect, columns: &Columns) {
        let t = theme::of(ui.ctx());
        let set = self.state.set();
        let y = head.bottom() - 14.0;
        let p = ui.painter();
        let title = |x: f32, align, words: &str| {
            text(p, pos2(x, y), align, words, regular(SMALL), t.quiet);
        };
        title(columns.name, Align::Min, "이름");
        let mut opened = None;
        for (c, (_, from, to)) in columns.values.iter().zip(&columns.cells[1..]) {
            let at = pos2(c.at(), y);
            let name = &set.variables[c.variable].name;
            let place = Rect::from_x_y_ranges(*from..=*to, y - 14.0..=y + 14.0);
            let id = ui.scope_id().with(("variable", c.variable));
            let r = ui.interact(place, id, Sense::click());
            let ink = if r.hovered() { t.text } else { t.quiet };
            widgets::name(ui, at, c.align, c.width, 1, name, regular(SMALL), ink);
            widgets::focus_ring(ui, &r, place, 6.0);
            widgets::describe(&r, Role::Button, name, None);
            if r.clicked() {
                opened = Some(c.variable);
            }
            let r = r.on_hover_cursor(eframe::egui::CursorIcon::PointingHand);
            self.seen.insert(format!("heading {}", c.variable), r.rect);
        }
        title(columns.size, Align::Max, &size_title(set));
        title(columns.remark, Align::Min, "메모");
        let across = columns.left - 8.0..=columns.right;
        p.hline(across, head.bottom() - 0.5, Stroke::new(1.0, t.line));

        let ways = [
            (Icon::Previous, "앞 변수 보기", -1, "columns before"),
            (Icon::Next, "다음 변수 보기", 1, "columns after"),
        ];
        for ((at, more), (icon, tip, by, name)) in columns.arrows.into_iter().flatten().zip(ways) {
            let r = widgets::icon_button(ui, at, icon, tip, more);
            self.seen.insert(name.to_owned(), r.rect);
            if r.clicked() {
                self.library.cells.turn(by);
                ui.ctx().request_repaint();
            }
        }
        if let Some(variable) = opened {
            self.open_variables_at(variable);
        }
    }

    fn table_row(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        columns: &Columns,
        i: usize,
        range: Option<&Range>,
    ) {
        let t = theme::of(ui.ctx());
        let back = Rect::from_x_y_ranges(columns.left - 8.0..=columns.right, rect.y_range());
        let r = ui.interact(back, ui.scope_id().with(("row", i)), Sense::click());
        let pointer = r.contains_pointer().then(|| r.hover_pos()).flatten();
        let on_cell = pointer.and_then(|at| columns.cell_at(at.x));
        // What the pointer presses is seen to when all is drawn.
        if r.clicked() && !ui.input(|i| i.pointer.primary_clicked()) {
            self.state.choose(i);
        }
        if r.double_clicked() && on_cell.is_none() {
            self.state.screen = Screen::Landmarks;
        }
        let selected = self.state.selected() == i;
        // The ground of a row under the pointer would look like that of a chosen cell.
        let several = range.is_some_and(|r| r.count() > 1);
        if selected {
            ui.painter().rect_filled(back, 6.0, t.hand);
        } else if pointer.is_some() && !several {
            ui.painter().rect_filled(back, 6.0, t.hover);
        }
        widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
        self.seen.insert(format!("row {i}"), back);
        let y = rect.center().y;
        let stamp = Rect::from_center_size(pos2(columns.left + 14.0, y), vec2(28.0, 31.0));
        self.miniature(ui, stamp, ("table", i), 3.0);

        let set = self.state.set();
        let entry = &set.entries[i];
        widgets::describe(&r, Role::ListBoxOption, &entry.name, Some(selected));
        let at = pos2(columns.size, y);
        if !entry.complete() {
            // Where the size would be, if it could be known.
            let ink = if selected { t.on_hand } else { t.alert };
            missing_in(ui.painter(), at, entry, ink);
        } else if let Some(words) = size_text(set, entry) {
            let ink = if selected { t.on_hand } else { t.text };
            text(ui.painter(), at, Align::Max, words, regular(BODY), ink);
        }

        let row = (self.library.layout.as_ref()).and_then(|l| l.1.row(i));
        let own = self.library.cells.hand();
        let own = own.filter(|h| h.place == Part::Table && h.entry == i);
        let own = own.map(|h| h.field);
        let mut held = None;
        for (k, (field, from, to)) in columns.cells.iter().enumerate() {
            let cell = Rect::from_x_y_ranges(*from..=*to, y - 16.0..=y + 16.0);
            let align = match field {
                Field::Value(_) => columns.values[k - 1].align,
                _ => Align::Min,
            };
            self.seen.insert(name_of(*field, i), cell);
            let look = Look {
                align,
                selected,
                chosen: row.is_some_and(|r| range.is_some_and(|g| g.contains(r, *field))),
                hovered: on_cell == Some(*field),
            };
            if own == Some(*field) && ui.is_rect_visible(cell.shrink(4.0)) {
                held = Some((cell, *field, align));
            } else {
                self.table_cell(ui, cell, i, *field, &look);
            }
        }
        // Over the cells beside it, as in a spreadsheet, there is room for a long text.
        if let Some((cell, field, align)) = held {
            let most = columns.right - cell.left();
            self.held_cell(ui, cell, most, i, field, align, Part::Table);
        }
    }

    /// A cell that is only read.
    fn table_cell(&self, ui: &Ui, cell: Rect, i: usize, field: Field, look: &Look) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        if look.chosen {
            let ground = if look.selected {
                t.on_hand.gamma_multiply(0.15)
            } else {
                t.hover
            };
            // Cells that are chosen together are one area.
            p.rect_filled(
                cell.expand2(vec2(0.0, 0.5 * (ROW - cell.height()))),
                0.0,
                ground,
            );
        }
        if look.hovered {
            p.rect_stroke(cell, 6.0, Stroke::new(1.0, t.edge), StrokeKind::Inside);
        }
        let ink = if look.selected { t.on_hand } else { t.text };
        let set = self.state.set();
        let words = &*set.line(i, field);
        let mut inner = cell.shrink2(INSET);
        let letters = letters_of(set, field, look.align);
        if words.is_empty() {
            if !letters.hint.is_empty() && (look.hovered || look.selected) && !look.chosen {
                let ink = ink.gamma_multiply(0.65);
                let (at, font) = (inner.left_center(), letters.font);
                text(p, at, Align::Min, letters.hint, font, ink);
            }
            return;
        }
        let sign = self.sign_in(i, field);
        if sign.is_some() {
            inner.min.x += 16.0;
        }
        let x = inner.left() + letters.align.to_factor() * inner.width();
        let (at, room) = (pos2(x, inner.center().y), inner.width());
        let r = widgets::name(ui, at, letters.align, room, 1, words, letters.font, ink);
        if let Some(sign) = sign {
            let rim = if look.selected { t.on_hand } else { t.sheet };
            draw::marker(p, sign, pos2(r.left() - 11.0, at.y), 4.5, t, rim);
        }
    }

    /// The cell in hand, in the table or among the facts. While it is written in it becomes as wide
    /// as the text needs, up to `most`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn held_cell(
        &mut self,
        ui: &mut Ui,
        cell: Rect,
        most: f32,
        i: usize,
        field: Field,
        align: Align,
        place: Part,
    ) {
        let t = theme::of(ui.ctx());
        let edge = Stroke::new(2.0, t.edge);
        let p = ui.painter();
        let sign = self.sign_in(i, field);
        let letters = letters_of(self.state.set(), field, align);
        let mut cell = cell;
        if let Some(draft) = self.library.cells.draft() {
            let words = widgets::width(p, draft, letters.font.clone()).ceil();
            // With the cursor.
            let needed = words + 2.0 * INSET.x + 4.0 + if sign.is_some() { 16.0 } else { 0.0 };
            cell.set_width(needed.min(most).max(cell.width()));
        }
        p.rect(cell, 6.0, t.well, edge, StrokeKind::Inside);
        let mut inner = cell.shrink2(INSET);
        if let Some(sign) = sign {
            // While something else is written it would be that of the value before.
            if !self.library.cells.writing() {
                let at = pos2(inner.left() + 5.0, cell.center().y);
                draw::marker(p, sign, at, 4.5, t, t.well);
            }
            inner.min.x += 16.0;
        }
        self.cell_field(ui, inner, &letters);
        if !self.library.cells.writing() {
            // Pressing it is not yet for the text in it: the pointer may go on to other cells.
            let sense = match place {
                Part::Table => Sense::CLICK | Sense::DRAG,
                Part::Facts => Sense::CLICK,
            };
            ui.interact(cell, Id::unique("cell that is held"), sense);
        }
        self.library.cells.spot = Some(cell);
        self.seen.insert("hand".to_owned(), cell);
    }

    /// The mark before a value, if its variable has marks and the specimen a value.
    fn sign_in(&self, i: usize, field: Field) -> Option<Option<usize>> {
        let Field::Value(v) = field else { return None };
        let own = self.sorting().filter(|s| *s == v);
        Some(self.sign_of(i, own)?.sign)
    }

    /// What can be done now, or why something could not be done.
    fn table_foot(&self, ui: &Ui, foot: Rect, range: Option<&Range>) {
        const ALL: &str = if cfg!(target_os = "macos") {
            "Cmd+Enter"
        } else {
            "Ctrl+Enter"
        };
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        p.rect_filled(foot, 0.0, t.side);
        p.hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, t.line));
        let count = range.map_or(1, Range::count);
        let cells = &self.library.cells;
        let at = pos2(foot.left() + MARGIN, foot.center().y);
        let room = foot.width() - 2.0 * MARGIN;
        let (words, ink) = if let Some(why) = self.cell_problem() {
            (widgets::reason(p, room, why).to_owned(), t.alert)
        } else if cells.hand().is_none() {
            let words = "칸을 눌러 고치세요. 스프레드시트에서 복사한 것도 붙일 수 있습니다.";
            (words.to_owned(), t.quiet)
        } else if cells.writing() {
            ("Enter로 넣고 Esc로 그만둡니다.".to_owned(), t.quiet)
        } else if count > 1 {
            let count = amount(count);
            let words = format!("칸 {count}개. 쓴 뒤 {ALL}는 모두 채우기, Delete는 비우기입니다.");
            (words, t.quiet)
        } else {
            let words = "바로 쓰면 새로 쓰고, Enter를 누르면 고쳐 씁니다.";
            (words.to_owned(), t.quiet)
        };
        widgets::text_within(p, at, Align::Min, room, words, regular(BODY), ink);
    }
}

struct Look {
    align: Align,
    /// Of the specimen in hand.
    selected: bool,
    /// Among several that are chosen.
    chosen: bool,
    hovered: bool,
}

pub(super) fn letters_of(set: &Set, field: Field, align: Align) -> Letters {
    let font = match field {
        Field::Name => strong(BODY),
        Field::Value(v) if set.variables[v].taxon => italic(BODY),
        _ => regular(BODY),
    };
    let hint = if field == Field::Note {
        "메모 쓰기"
    } else {
        ""
    };
    Letters { font, align, hint }
}

/// What the self-test and the tests call a cell.
fn name_of(field: Field, i: usize) -> String {
    match field {
        Field::Name => format!("name {i}"),
        Field::Note => format!("note {i}"),
        Field::Value(v) => format!("value {v} {i}"),
    }
}
