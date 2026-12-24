//! The specimens of a data set: contact sheet, table, and the one that is chosen.

use eframe::egui::{
    Align, Color32, Id, Key, Modifiers, Painter, Pos2, Rect, Role, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use glam::{Quat, Vec3};
use modan3_demo::LANDMARK_NAMES;

use crate::draw::{self, Map};
use crate::pictures::{Want, frame};
use crate::scene::Camera;
use crate::state::{By, Item, Screen, State};
use crate::theme::{
    self, BODY, HEAD, LANDMARK_ON_MOUNT, SMALL, TITLE, Theme, italic, regular, strong,
    strong_italic,
};
use crate::widgets::{self, CONTROL, Icon, Kind, text, text_within};
use crate::{App, PAD, note, side_panel, sides};

pub struct Look {
    by: By,
    pub table: bool,
    query: String,
    /// Whether the tree shows the data sets.
    open: bool,
    /// The row of the table being typed into. It stays even if it no longer matches the search.
    editing: Option<usize>,
    /// The column that the up and down keys keep to, with the specimen they came to last.
    column: Option<(usize, usize)>,
    /// Where the chosen specimen was last seen: list, table or not, grouping and specimen. If any
    /// of it changes the list scrolls to it, unless it was clicked there.
    shown: Option<(usize, bool, By, usize)>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            by: By::Genus,
            table: false,
            query: String::new(),
            open: true,
            editing: None,
            column: None,
            shown: None,
        }
    }
}

/// Something in the scrolled part of the middle.
enum Block {
    /// Group and number of specimens.
    Heading(usize, usize),
    Cells(Vec<usize>),
}

const MARGIN: f32 = 24.0;
const ROW: f32 = 36.0;

impl App {
    pub fn library(&mut self, ui: &mut Ui, all: Rect) {
        let (left, right) = sides(all, 0.25, 440.0);
        let (tree, rest) = all.split_left_right_at_x(all.left() + left);
        let (middle, detail) = rest.split_left_right_at_x(rest.right() - right);
        widgets::pane(ui, tree, "tree", |ui| self.tree(ui, tree));
        widgets::pane(ui, detail, "detail", |ui| self.detail(ui, detail));
        widgets::pane(ui, middle, "specimens", |ui| self.specimens(ui, middle));
    }

    fn tree(&mut self, ui: &mut Ui, all: Rect) {
        side_panel(ui, all, true);
        let t = theme::of(ui.ctx());
        let mut y = all.top() + 12.0;
        let mut row = |ui: &Ui, name: &str, above: f32| {
            let min = pos2(all.left() + 8.0, y + above);
            let rect = Rect::from_min_size(min, vec2(all.width() - 17.0, CONTROL));
            y = rect.bottom();
            (
                rect,
                ui.interact(rect, ui.scope_id().with(name), Sense::click()),
            )
        };
        let folder = "캄브리아기 삼엽충";
        let (rect, r) = row(ui, folder, 0.0);
        if r.hovered() {
            ui.painter().rect_filled(rect, 6.0, t.hover);
        }
        if r.clicked() {
            self.library.open = !self.library.open;
        }
        let chevron = if self.library.open {
            Icon::Down
        } else {
            Icon::Next
        };
        widgets::draw_icon(
            ui.painter(),
            rect.left_center() + vec2(14.0, 0.0),
            chevron,
            t.quiet,
        );
        let at = rect.left_center() + vec2(30.0, 0.0);
        text(ui.painter(), at, Align::Min, folder, regular(BODY), t.text);
        widgets::focus_ring(ui, &r, rect.shrink(1.0), 6.0);
        widgets::describe(&r, Role::DisclosureTriangle, folder, None);

        for i in 0..self.state.sets.len() {
            let own = !self.state.sets[i].named;
            if own {
                let (rect, _) = row(ui, "opened", 16.0);
                let at = rect.left_center() + vec2(30.0, 0.0);
                let ink = t.quiet;
                text(ui.painter(), at, Align::Min, "연 파일", regular(BODY), ink);
            } else if !self.library.open {
                continue;
            }
            let set = &self.state.sets[i];
            let (rect, r) = row(ui, &set.title, 0.0);
            let on = self.state.set == i;
            if on || r.hovered() {
                ui.painter().rect_filled(rect, 6.0, t.hover);
            }
            let end = rect.right_center() - vec2(12.0, 0.0);
            let count = set.items.len().to_string();
            text(ui.painter(), end, Align::Max, count, regular(BODY), t.quiet);
            let at = rect.left_center() + vec2(30.0, 0.0);
            let font = if on { strong(BODY) } else { regular(BODY) };
            let width = rect.width() - 74.0;
            text_within(
                ui.painter(),
                at,
                Align::Min,
                width,
                &set.title,
                font,
                t.text,
            );
            widgets::focus_ring(ui, &r, rect.shrink(1.0), 6.0);
            widgets::describe(&r, Role::ListBoxOption, &set.title, Some(on));
            if r.clicked() {
                self.state.choose_set(i);
            }
        }
    }

    fn specimens(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.sheet);
        let inner = all.shrink2(vec2(MARGIN, 0.0));

        let mut y = all.top() + 16.0 + 16.0;
        let views = ["도판", "표"];
        let mut table = usize::from(self.library.table);
        let width = widgets::segmented_width(ui, &views);
        let choice =
            widgets::segmented(ui, pos2(inner.right() - width, y), None, &views, &mut table);
        self.library.table = table == 1;
        if table == 0 {
            self.library.editing = None;
        }
        let set = self.state.set();
        let width = choice.left() - inner.left() - 24.0;
        let at = pos2(inner.left(), y);
        let title = &set.title;
        text_within(
            ui.painter(),
            at,
            Align::Min,
            width,
            title,
            strong(TITLE),
            t.text,
        );
        let unfinished = set.items.iter().filter(|i| !i.work.complete()).count();
        let mut count = format!("표본 {}개", set.items.len());
        if unfinished > 0 {
            count += &format!(", 덜 찍은 표본 {unfinished}개");
        }
        let mut words = vec![count.as_str()];
        let explained = format!("{count}. 사진 아래 숫자는 중심 크기(px)");
        if !set.solid && table == 0 {
            words.insert(0, &explained);
        }
        y += 26.0;
        let at = pos2(inner.left(), y);
        let words = widgets::fitting(ui.painter(), inner.width(), &regular(BODY), &words);
        text(ui.painter(), at, Align::Min, words, regular(BODY), t.quiet);

        let mut top = y + 10.0 + 8.0;
        if self.state.has_groups() {
            y += 10.0 + 12.0 + 16.0;
            let choices = [
                (By::Genus, "속"),
                (By::Locality, "산지"),
                (By::Nothing, "없음"),
            ];
            let labels = choices.map(|c| c.1);
            let width = widgets::segmented_width(ui, &labels);
            let mut by = choices
                .iter()
                .position(|c| c.0 == self.library.by)
                .unwrap_or(0);
            let choice =
                widgets::segmented(ui, pos2(inner.right() - width, y), None, &labels, &mut by);
            self.library.by = choices[by].0;
            let at = pos2(choice.left() - 10.0, y);
            let label = text(ui.painter(), at, Align::Max, "묶기", regular(BODY), t.quiet);
            let field = Rect::from_min_size(
                pos2(inner.left(), y - 16.0),
                vec2((label.left() - 24.0 - inner.left()).min(280.0), CONTROL),
            );
            widgets::search(ui, field, &mut self.library.query, "이름, 속, 산지, 메모");
            self.seen.insert("search".to_owned(), field);
            top = y + 16.0 + 8.0;
        }
        let list = self.listed();
        let body = Rect::from_min_max(pos2(all.left(), top), all.max);
        if list.iter().all(|g| g.1.is_empty()) {
            let words = "찾는 말에 맞는 표본이 없습니다.";
            let at = pos2(inner.left(), top + 32.0);
            text(ui.painter(), at, Align::Min, words, regular(BODY), t.quiet);
        } else if self.library.table {
            self.table(ui, body, &list);
        } else {
            self.sheet(ui, body, &list);
        }
    }

    /// The specimens that match the search, by group.
    fn listed(&self) -> Vec<(usize, Vec<usize>)> {
        let by = self.grouping();
        // A file that was opened has neither a search field nor groups.
        let searched = self.state.has_groups();
        let query = letters(self.library.query.trim());
        let state = &self.state;
        let found = |i: usize, item: &Item| {
            if !searched || query.is_empty() || self.library.editing == Some(i) {
                return true;
            }
            let words = [
                item.name.as_str(),
                &item.note,
                modan3_demo::GROUPS[item.genus],
                state.localities[item.locality],
            ];
            words.iter().any(|w| letters(w).contains(&query))
        };
        let items = || state.set().items.iter().enumerate();
        (0..state.group_names(by).len())
            .map(|g| {
                let members = items()
                    .filter(|(i, item)| State::group_of(item, by) == g && found(*i, item))
                    .map(|(i, _)| i);
                (g, members.collect())
            })
            .collect()
    }

    fn grouping(&self) -> By {
        if self.state.has_groups() {
            self.library.by
        } else {
            By::Nothing
        }
    }

    /// Arrow keys go through the specimens, Enter opens the one that is chosen.
    fn walk(&mut self, ui: &Ui, list: &[(usize, Vec<usize>)], across: usize) {
        if self.typing || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        let rows: Vec<&[usize]> = list.iter().flat_map(|g| g.1.chunks(across)).collect();
        let selected = self.state.set().selected;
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

    fn sheet(&mut self, ui: &mut Ui, body: Rect, list: &[(usize, Vec<usize>)]) {
        const GAP: f32 = 12.0;
        let width = body.width() - 2.0 * MARGIN;
        let wanted = (width / 6.5).clamp(118.0, 190.0);
        let across = ((width + GAP) / (wanted + GAP)).floor().max(1.0) as usize;
        let cell = ((width + GAP) / across as f32 - GAP).floor();
        let photo = vec2(cell, (cell * 1.12).round());
        let height = photo.y + 8.0 + 20.0 + 18.0;
        self.walk(ui, list, across);
        self.scrolled(
            ui,
            body,
            list,
            across,
            height,
            20.0,
            |app, ui, row, rect| {
                for (k, &i) in row.iter().enumerate() {
                    let min = pos2(rect.left() + MARGIN + k as f32 * (cell + GAP), rect.top());
                    app.cell(ui, Rect::from_min_size(min, vec2(cell, height)), photo, i);
                }
            },
        );
    }

    /// Groups of rows below each other. Only what is visible is drawn.
    #[allow(clippy::too_many_arguments)]
    fn scrolled(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        list: &[(usize, Vec<usize>)],
        across: usize,
        height: f32,
        gap: f32,
        mut row: impl FnMut(&mut Self, &mut Ui, &[usize], Rect),
    ) {
        let by = self.grouping();
        let mut blocks = Vec::new();
        let mut y = if self.library.table { 8.0 } else { 12.0 };
        for (group, members) in list.iter().filter(|g| !g.1.is_empty()) {
            if by != By::Nothing {
                blocks.push((y, 24.0, Block::Heading(*group, members.len())));
                y += 24.0 + 8.0;
            }
            for part in members.chunks(across) {
                blocks.push((y, height, Block::Cells(part.to_vec())));
                y += height + gap;
            }
            y += 32.0 - gap;
        }
        let selected = self.state.set().selected;
        let now = |app: &Self| {
            let selected = app.state.set().selected;
            Some((app.state.set, app.library.table, by, selected))
        };
        let reveal = self.library.shown != now(self);
        let mut child = ui.new_child(eframe::egui::UiBuilder::new().max_rect(body));
        ScrollArea::vertical()
            .id_salt((self.state.set, self.library.table))
            .auto_shrink(false)
            .show_viewport(&mut child, |ui, viewport| {
                ui.set_height(y - 24.0);
                let start = ui.min_rect().top();
                for (y, height, block) in &blocks {
                    let rect = Rect::from_min_size(
                        pos2(body.left(), start + y),
                        vec2(body.width(), *height),
                    );
                    if let Block::Cells(cells) = block
                        && reveal
                        && cells.contains(&selected)
                    {
                        ui.scroll_to_rect(rect.expand2(vec2(0.0, 28.0)), None);
                    }
                    if *y > viewport.bottom() || y + height < viewport.top() - 8.0 {
                        continue;
                    }
                    match block {
                        Block::Heading(group, count) => self.heading(ui, rect, by, *group, *count),
                        Block::Cells(cells) => row(self, ui, cells, rect),
                    }
                }
            });
        self.library.shown = now(self);
    }

    fn heading(&self, ui: &Ui, rect: Rect, by: By, group: usize, count: usize) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let mut at = rect.left_center() + vec2(MARGIN, 0.0);
        let name = self.state.group_names(by)[group];
        let font = if by == By::Genus {
            draw::marker(p, group, at + vec2(6.0, 0.0), 6.0, t, t.sheet);
            at.x += 20.0;
            strong_italic(HEAD)
        } else {
            strong(HEAD)
        };
        let r = text(p, at, Align::Min, name, font, t.text);
        let at = pos2(r.right() + 8.0, at.y);
        text(p, at, Align::Min, count.to_string(), regular(BODY), t.quiet);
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
        self.miniature(ui, picture, i, 4.0);
        self.seen.insert(format!("cell {i}"), picture);
        let selected = self.state.set().selected == i;
        let p = ui.painter();
        if selected {
            let frame = picture.expand(2.0);
            p.rect_stroke(frame, 6.0, Stroke::new(3.0, t.hand), StrokeKind::Outside);
        } else if r.hovered() || r.has_focus() {
            p.rect_stroke(picture, 4.0, Stroke::new(1.0, t.quiet), StrokeKind::Outside);
        }
        let by = self.grouping();
        let item = &self.state.set().items[i];
        widgets::describe(&r, Role::ListBoxOption, &item.name, Some(selected));
        let y = picture.bottom() + 8.0 + 10.0;
        let missing = missing(p, pos2(rect.right(), y), item, t);
        let width = missing - rect.left() - 4.0;
        let at = pos2(rect.left(), y);
        text_within(p, at, Align::Min, width, &item.name, strong(BODY), t.text);
        if !self.state.has_groups() {
            return;
        }
        let y = y + 19.0;
        let size = item
            .work
            .centroid_size()
            .filter(|_| item.pictured || !self.state.set().solid);
        let end = size.map_or(rect.right(), |size| {
            let at = pos2(rect.right(), y);
            text(
                p,
                at,
                Align::Max,
                thousands(size, 0),
                regular(BODY),
                t.quiet,
            )
            .left()
        });
        let mut at = pos2(rect.left(), y);
        if by == By::Genus {
            let name = self.state.localities[item.locality];
            text_within(
                p,
                at,
                Align::Min,
                end - at.x - 4.0,
                name,
                regular(BODY),
                t.quiet,
            );
        } else {
            draw::marker(p, item.genus, at + vec2(5.0, 0.0), 4.5, t, t.sheet);
            at.x += 15.0;
            let name = modan3_demo::GROUPS[item.genus];
            text_within(
                p,
                at,
                Align::Min,
                end - at.x - 4.0,
                name,
                italic(BODY),
                t.quiet,
            );
        }
    }

    /// A specimen as small as a stamp: its photograph, its model, or its landmarks.
    pub fn miniature(&mut self, ui: &Ui, rect: Rect, i: usize, radius: f32) {
        let set = self.state.set();
        let item = &set.items[i];
        let pixels = rect.width() * ui.pixels_per_point();
        if set.solid {
            let want = if set.named {
                Want::Solid(i)
            } else {
                Want::Opened
            };
            // As small as this its landmarks would only hide it.
            let camera = Camera::default();
            if !self.model(ui, rect, ("stamp", i), want, camera, &[], 1.0, radius) {
                draw::mount(ui.painter(), rect, radius);
            }
        } else if item.pictured {
            match self.pictures.picture(Want::Thumb(i), pixels) {
                Some(picture) => {
                    // The picture is a little higher than the cell.
                    let p = ui.painter();
                    let share = rect.height() / (rect.width() * 11.0 / 9.0);
                    draw::image_part(p, rect, radius, picture, share);
                }
                None => draw::mount(ui.painter(), rect, radius),
            }
        } else {
            draw::mount(ui.painter(), rect, radius);
            let shape = self.state.configuration(i);
            draw::drawing(ui.painter(), &self.state.study, &shape, rect);
        }
    }

    /// Draws a model with its landmarks. `false` while it is still being made.
    #[allow(clippy::too_many_arguments)]
    pub fn model(
        &mut self,
        ui: &Ui,
        rect: Rect,
        view: (&'static str, usize),
        want: Want,
        camera: Camera,
        marks: &[crate::state::Mark],
        dot: f32,
        radius: f32,
    ) -> bool {
        let Some(solid) = self.pictures.solid(want) else {
            return false;
        };
        let placed = marks.iter().filter_map(|m| m.at);
        let marks: Vec<(Vec3, _)> = placed
            .map(|at| (solid.to_unit(at), LANDMARK_ON_MOUNT))
            .collect();
        if let Some(models) = &mut self.models {
            let id = models.draw(ui, rect.size(), view, (want, &solid), camera, marks, dot);
            draw::image(ui.painter(), rect, radius, id);
        }
        true
    }

    fn table(&mut self, ui: &mut Ui, body: Rect, list: &[(usize, Vec<usize>)]) {
        let t = theme::of(ui.ctx());
        let grouped = self.state.has_groups();
        // Left edges; the size stands at its right one. The titles of the groups already say the
        // genus.
        let left = body.left() + MARGIN;
        let spare = ((body.width() - 540.0) / 400.0).clamp(0.0, 1.0);
        let wide = |a: f32, b: f32| (a + spare * (b - a)).round();
        let name = left + 44.0;
        let next = name + wide(92.0, 128.0);
        let genus = (grouped && self.library.by != By::Genus).then_some(next);
        let locality = genus.map_or(next, |g| g + wide(104.0, 136.0));
        let size = locality + wide(144.0, 200.0);
        let remark = size + wide(24.0, 40.0);
        let columns = Columns {
            left,
            name,
            genus,
            locality,
            size,
            remark: if grouped { remark } else { next },
            right: body.right() - MARGIN,
        };
        let (head, rows) = body.split_top_bottom_at_y(body.top() + 44.0);
        let y = head.bottom() - 16.0;
        let p = ui.painter();
        let title = |x: f32, align, words: &str| {
            text(p, pos2(x, y), align, words, regular(SMALL), t.quiet);
        };
        title(columns.name, Align::Min, "이름");
        if let Some(genus) = columns.genus {
            title(genus, Align::Min, "속");
        }
        if grouped {
            title(columns.locality, Align::Min, "산지");
            if !self.state.set().solid {
                title(columns.size, Align::Max, "중심 크기 (px)");
            }
        }
        title(columns.remark, Align::Min, "메모");
        let across = left - 8.0..=columns.right + 8.0;
        p.hline(across, head.bottom() - 0.5, Stroke::new(1.0, t.line));

        self.walk(ui, list, 1);
        let before = self.library.editing.take();
        self.scrolled(
            ui,
            rows.with_min_y(rows.top() + 4.0),
            list,
            1,
            ROW,
            0.0,
            |app, ui, row, rect| {
                for &i in row {
                    app.table_row(ui, rect, &columns, i);
                }
            },
        );
        if self.library.editing.is_none() && before.is_some() {
            // One more frame, now without the row that was only kept for typing.
            ui.ctx().request_repaint();
        }
    }

    fn table_row(&mut self, ui: &mut Ui, rect: Rect, columns: &Columns, i: usize) {
        let t = theme::of(ui.ctx());
        let back = rect.shrink2(vec2(MARGIN - 8.0, 1.0));
        let r = ui.interact(
            back,
            ui.scope_id().with(("row", self.state.set, i)),
            Sense::click(),
        );
        if r.clicked() {
            self.state.choose(i);
        }
        if r.double_clicked() {
            self.state.screen = Screen::Landmarks;
        }
        let selected = self.state.set().selected == i;
        if selected {
            ui.painter().rect_filled(back, 6.0, t.hand);
        } else if r.contains_pointer() {
            ui.painter().rect_filled(back, 6.0, t.hover);
        }
        widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
        self.seen.insert(format!("row {i}"), back);
        let y = rect.center().y;
        let stamp = Rect::from_center_size(pos2(columns.left + 14.0, y), vec2(28.0, 31.0));
        self.miniature(ui, stamp, i, 3.0);

        let (ink, soft) = if selected {
            (t.on_hand, t.on_hand)
        } else {
            (t.text, t.quiet)
        };
        let set = self.state.set();
        let (item, solid, named) = (&set.items[i], set.solid, set.named);
        widgets::describe(&r, Role::ListBoxOption, &item.name, Some(selected));
        if named {
            let p = ui.painter();
            if let Some(genus) = columns.genus {
                let at = pos2(genus, y);
                let rim = if selected { t.on_hand } else { t.sheet };
                draw::marker(p, item.genus, at + vec2(5.0, 0.0), 4.5, t, rim);
                let name = modan3_demo::GROUPS[item.genus];
                text(p, at + vec2(16.0, 0.0), Align::Min, name, italic(BODY), ink);
            }
            let name = self.state.localities[item.locality];
            text(
                p,
                pos2(columns.locality, y),
                Align::Min,
                name,
                regular(BODY),
                ink,
            );
            let at = pos2(columns.size, y);
            if !item.work.complete() {
                // Where the size would be, if it could be known.
                let alert = if selected { t.on_hand } else { t.alert };
                missing_in(p, at, item, alert);
            } else if let Some(size) = item.work.centroid_size().filter(|_| !solid) {
                text(p, at, Align::Max, thousands(size, 1), regular(BODY), ink);
            }
        }
        for (key, from, to) in [
            (
                "name",
                columns.name,
                if named {
                    columns.genus.unwrap_or(columns.locality)
                } else {
                    columns.remark
                },
            ),
            ("note", columns.remark, columns.right + 12.0),
        ] {
            let cell = Rect::from_x_y_ranges(from - 8.0..=to - 12.0, y - 14.0..=y + 14.0);
            self.typed(ui, cell, key, i, if key == "name" { ink } else { soft });
        }
    }

    /// A cell of the table that can be typed into. It has the same identity in every frame and
    /// writes at once, so nothing is lost and no composed letter is broken off.
    fn typed(&mut self, ui: &mut Ui, cell: Rect, key: &str, i: usize, ink: Color32) {
        let t = theme::of(ui.ctx());
        let id = Id::unique((key, self.state.set, i));
        let focused = ui.memory(|m| m.has_focus(id));
        let hovered = ui.rect_contains_pointer(cell);
        let p = ui.painter();
        if focused {
            let edge = Stroke::new(2.0, t.edge);
            p.rect(cell, 6.0, t.well, edge, StrokeKind::Inside);
        } else if hovered {
            p.rect_stroke(cell, 6.0, Stroke::new(1.0, t.edge), StrokeKind::Inside);
        }
        let font = if key == "name" {
            strong(BODY)
        } else {
            regular(BODY)
        };
        let set = self.state.set;
        let inviting = key == "note" && (hovered || self.state.sets[set].selected == i);
        let hint = if inviting { "메모 쓰기" } else { "" };
        // Readable on the row in hand too.
        ui.visuals_mut().weak_text_color = Some(ink.gamma_multiply(0.7));
        let words = if key == "name" {
            &mut self.state.sets[set].items[i].name
        } else {
            &mut self.state.sets[set].items[i].note
        };
        let edit = widgets::bare_edit(words, id)
            .hint_text(hint)
            .font(font)
            .text_color(if focused { t.text } else { ink });
        let r = ui.put(
            cell.shrink2(vec2(8.0, 1.0)).translate(vec2(0.0, -0.75)),
            edit,
        );
        self.seen.insert(format!("{key} {i}"), cell);
        if r.has_focus() {
            self.library.editing = Some(i);
        }
        if r.gained_focus() {
            self.state.choose(i);
        }
    }

    fn detail(&mut self, ui: &mut Ui, all: Rect) {
        side_panel(ui, all, false);
        let t = theme::of(ui.ctx());
        let all = all.with_min_x(all.left() + 1.0);
        let selected = self.state.set().selected;
        let solid = self.state.set().solid;
        // Without a photograph the bent grid is the portrait and need not come again below.
        let drawn = solid || !self.state.item().pictured;
        let share = if drawn { 0.62 } else { 0.47 };
        let height = (all.width() * 1.14).min(share * all.height()).round();
        let (picture, below) = all.split_top_bottom_at_y(all.top() + height);
        self.portrait(ui, picture, selected);

        let inner = below.shrink2(vec2(PAD, 0.0));
        let mut y = below.top() + 16.0 + 16.0;
        let named = self.state.has_groups();
        let item = self.state.item();
        self.title_of(ui, item, pos2(inner.left(), y), inner.width(), named);
        y += 16.0 + 8.0 + 10.0;
        y = self.facts(ui, inner.with_min_y(y)) + 6.0;
        let rect = Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), 36.0));
        if widgets::button(ui, rect, "랜드마크 편집", Kind::Primary).clicked() {
            self.state.screen = Screen::Landmarks;
        }
        self.seen.insert("edit".to_owned(), rect);
        y += 36.0 + 20.0;
        if solid || all.bottom() - y < 60.0 {
            return;
        }

        let p = ui.painter();
        p.hline(all.x_range(), y - 0.5, Stroke::new(1.0, t.line));
        let work = &self.state.item().work;
        let analysed = self.state.analysed(selected);
        let words = if work.next_open().is_some() {
            "랜드마크를 모두 찍으면 평균과 어떻게 다른지 격자로 보입니다."
        } else if work.absent().next().is_some() {
            "없는 점이 있는 표본은 분석에 들어가지 않습니다."
        } else if analysed.is_none() || self.state.changed(selected) {
            "바뀐 랜드마크는 다음 분석에 들어갑니다."
        } else {
            ""
        };
        let Some(k) = analysed.filter(|_| words.is_empty()) else {
            note(
                ui,
                pos2(inner.left(), y + 16.0),
                inner.width(),
                words,
                t.quiet,
            );
            return;
        };
        if drawn {
            let far = self.state.study.of_specimen(k).distance;
            let words = format!("평균에서 변형한 격자, 평균과의 거리 {far:.3}");
            let at = pos2(inner.left(), y + 16.0);
            note(ui, at, inner.width(), &words, t.quiet);
            return;
        }
        let head = pos2(inner.left(), y + 20.0);
        let title = "평균에서 변형한 격자";
        let r = text(p, head, Align::Min, title, strong(HEAD), t.text);
        let study = &self.state.study;
        let far = format!("평균과의 거리 {:.3}", study.of_specimen(k).distance);
        if inner.right() - r.right() > widgets::width(p, &far, regular(BODY)) + 12.0 {
            let end = pos2(inner.right(), head.y);
            text(p, end, Align::Max, far, regular(BODY), t.quiet);
        }
        let paper = all.with_min_y(y + 40.0);
        draw::mount(p, paper, 0.0);
        let shape: Vec<_> = study.aligned[k].iter().copied().map(Some).collect();
        draw::drawing(p, study, &shape, paper);
        self.seen.insert("bent".to_owned(), paper);
    }

    /// The name of a specimen as the title of a panel, with its genus.
    pub fn title_of(&self, ui: &Ui, item: &Item, at: Pos2, width: f32, genus: bool) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let wide = widgets::width(p, modan3_demo::GROUPS[item.genus], strong_italic(HEAD)) + 30.0;
        let room = if genus { width - wide } else { width };
        let r = text_within(p, at, Align::Min, room, &item.name, strong(TITLE), t.text);
        if genus {
            let at = pos2(r.right() + 18.0, at.y + 2.0);
            draw::marker(p, item.genus, at, 5.5, t, t.side);
            let name = modan3_demo::GROUPS[item.genus];
            let at = at + vec2(12.0, 0.0);
            text(p, at, Align::Min, name, strong_italic(HEAD), t.text);
        }
    }

    /// What is known about the chosen specimen, line by line. Returns where that ends.
    fn facts(&self, ui: &Ui, inner: Rect) -> f32 {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let mut y = inner.top();
        // The first wording that fits.
        let mut fact = |label: &str, words: &[&str], color| {
            let at = pos2(inner.left(), y);
            text(p, at, Align::Min, label, regular(BODY), t.quiet);
            let at = pos2(inner.left() + 72.0, y);
            let width = inner.right() - at.x;
            let words = widgets::fitting(p, width, &regular(BODY), words);
            text_within(p, at, Align::Min, width, words, regular(BODY), color);
            y += 22.0;
        };
        let item = self.state.item();
        let work = &item.work;
        if self.state.has_groups() {
            fact("산지", &[self.state.localities[item.locality]], t.text);
        }
        if let Some(size) = work.centroid_size() {
            let words = if self.state.set().solid {
                let decimals = widgets::decimals(size / 1000.0);
                widgets::decimal(size, decimals)
            } else {
                format!("{} px", thousands(size, 1))
            };
            fact("중심 크기", &[&words], t.text);
        }
        if !work.complete() {
            let words = format!("{}/{}", work.placed(), work.marks.len());
            fact("랜드마크", &[&words], t.alert);
        }
        let (open, absent) = (work.open().collect::<Vec<_>>(), work.absent().collect());
        for (label, marks) in [("남은 것", open), ("없는 점", absent)] {
            if marks.is_empty() {
                continue;
            }
            let all = |name: fn(usize) -> &'static str| {
                marks
                    .iter()
                    .map(|m| name(*m))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let (names, codes) = (all(|m| LANDMARK_NAMES[m].1), all(|m| LANDMARK_NAMES[m].0));
            let count = format!("{}개", marks.len());
            fact(label, &[&names, &codes, &count], t.text);
        }
        if !item.note.is_empty() {
            fact("메모", &[&item.note], t.text);
        }
        y
    }

    /// The chosen specimen, large, with everything that is marked on it.
    fn portrait(&mut self, ui: &mut Ui, rect: Rect, i: usize) {
        let p = ui.painter().with_clip_rect(rect);
        draw::mount(&p, rect, 0.0);
        self.seen.insert("portrait".to_owned(), rect);
        let set = self.state.set();
        let item = &set.items[i];
        if set.solid {
            let want = if set.named {
                Want::Solid(i)
            } else {
                Want::Opened
            };
            let marks = item.work.marks.clone();
            let camera = Camera::default().turned(Quat::from_rotation_x(-0.35));
            self.model(ui, rect, ("portrait", 0), want, camera, &marks, 3.5, 0.0);
        } else if let Some(form) = item.form.filter(|_| item.pictured) {
            let [w, h] = frame(&form);
            let middle = modan3_demo::PICTURE.map(|v| v as f64 / 2.0);
            let low = [middle[0] - 0.5 * w, middle[1] - 0.48 * h];
            let high = [middle[0] + 0.5 * w, middle[1] + 0.48 * h];
            let map = Map::fit(low, high, rect, 1.0);
            self.photograph(&p, i, &map);
            let state = &self.state;
            let work = &state.item().work;
            draw_work(&p, state, &map, 1.25);
            for (m, mark) in work.marks.iter().enumerate() {
                if let Some(at) = mark.at {
                    draw::dot(&p, map.to([at[0], at[1]]), 3.25, LANDMARK_ON_MOUNT);
                } else if let Some(at) = state.expected(m).filter(|_| !mark.absent) {
                    draw::missing_on_mount(&p, map.to(at), 7.0);
                }
            }
        } else {
            let shape = self.state.configuration(i);
            draw::drawing(&p, &self.state.study, &shape, rect);
        }
    }

    /// The whole photograph, or its miniature enlarged until that is made.
    pub fn photograph(&mut self, p: &Painter, i: usize, map: &Map) {
        let size = modan3_demo::PICTURE.map(|v| v as f64);
        let whole = Rect::from_min_max(map.to([0.0; 2]), map.to(size));
        p.rect_filled(whole, 0.0, theme::MOUNT);
        let pixels = whole.width() * p.pixels_per_point();
        if let Some(picture) = self.pictures.picture(Want::Photo(i), pixels) {
            draw::image(p, whole, 0.0, picture);
        } else if let Some(picture) = self.pictures.picture(Want::Thumb(i), f32::INFINITY)
            && let Some(form) = self.state.study.entries.get(i).map(|e| e.form)
        {
            let part = frame(&form).map(|v| (v * map.scale) as f32);
            let part = Rect::from_center_size(whole.center(), part.into());
            draw::image(p, part, 0.0, picture);
        }
    }
}

/// Wireframe and curves of the chosen specimen on its photograph.
pub fn draw_work(p: &Painter, state: &State, map: &Map, width: f32) {
    let work = &state.item().work;
    for trace in &work.traces {
        draw::curve_on_mount(p, &map.all(trace), false, width + 0.25);
    }
    let at: Vec<Option<Pos2>> = work
        .marks
        .iter()
        .map(|m| m.at.map(|a| map.to([a[0], a[1]])))
        .collect();
    draw::wireframe(p, &at, width, 3.75, |_| true);
}

struct Columns {
    left: f32,
    name: f32,
    genus: Option<f32>,
    locality: f32,
    /// Its right edge.
    size: f32,
    remark: f32,
    right: f32,
}

/// The empty ring and 17/18 of an unfinished specimen, ending at `end`. Nothing for the others. Returns where it begins.
pub fn missing(p: &Painter, end: Pos2, item: &Item, t: &Theme) -> f32 {
    if item.work.complete() {
        return end.x;
    }
    missing_in(p, end, item, t.alert)
}

fn missing_in(p: &Painter, end: Pos2, item: &Item, color: Color32) -> f32 {
    let words = format!("{}/{}", item.work.placed(), item.work.marks.len());
    let r = text(p, end, Align::Max, words, strong(BODY), color);
    let ring = pos2(r.left() - 10.0, end.y);
    draw::empty_ring(p, ring, color);
    ring.x - 6.0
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
