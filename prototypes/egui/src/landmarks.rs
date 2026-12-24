//! Placing landmarks and correcting curves, on a photograph or on a model.

use std::f32::consts::FRAC_PI_2;

use eframe::egui::{
    Align, Color32, CursorIcon, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Response, Role,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use glam::{Quat, Vec3};
use modan3_demo::{CURVES, EDGES, PICTURE, around};

use crate::draw::{self, Map};
use crate::pictures::{Solid, Want};
use crate::scene::Camera;
use crate::state::{Mark, OUTLINE, Tool};
use crate::theme::{
    self, BODY, CURVE_ON_MOUNT, DARK_ON_MOUNT, HEAD, LANDMARK_ON_MOUNT, SMALL, italic, regular,
    strong,
};
use crate::widgets::{self, Icon, Kind, text, text_within};
use crate::{App, PAD, note, side_panel, sides};

pub struct Look {
    /// How the photograph lies in the window; `None` fits `frame` into it.
    pub map: Option<Map>,
    /// Two corners around what was marked when the specimen was opened. It stays while landmarks
    /// are moved, or the picture would run away from the pointer.
    frame: ([f64; 2], [f64; 2]),
    pub camera: Camera,
    /// The views turn and grow together, but each has its own place.
    pans: [Vec2; 4],
    /// The specimen all of these belong to.
    of: (usize, usize),
    pub four: bool,
    numbers: bool,
    wires: bool,
    curves: bool,
    strip: bool,
    hold: Option<Hold>,
    /// The landmark under the pointer.
    over: Option<usize>,
    /// The size of the first view of the model, for keys that move landmarks by its points.
    view: Vec2,
    /// The landmark the list was last scrolled to, and how far it is scrolled.
    listed: (Option<usize>, f32),
    /// The same for the specimen in the strip.
    strip_at: (Option<(usize, usize)>, f32),
    aim: Option<Aim>,
    /// Which way the surface faces at each landmark of the model, with the place it holds for.
    facing: Vec<([f64; 3], Vec3)>,
    /// Why what was typed for a landmark was not taken.
    refused: Option<(usize, String)>,
}

/// What the magnifier shows.
#[derive(Clone, Copy, PartialEq)]
enum Aim {
    /// A point of the photograph.
    Photo([f64; 2]),
    /// A point in one of the views of the model, whose size comes after it.
    Model(usize, Vec2, Vec2),
}

/// What the pointer has taken hold of, and how far from its middle.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Mark(usize, Vec2),
    Point(usize, usize, Vec2),
    /// The photograph, or the model to turn it.
    Ground,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            map: None,
            frame: ([0.0; 2], PICTURE.map(|v| v as f64)),
            camera: Camera::default(),
            pans: [Vec2::ZERO; 4],
            of: (usize::MAX, 0),
            four: false,
            numbers: true,
            wires: true,
            curves: true,
            strip: true,
            hold: None,
            over: None,
            view: Vec2::ZERO,
            listed: (None, 0.0),
            strip_at: (None, 0.0),
            aim: None,
            facing: Vec::new(),
            refused: None,
        }
    }
}

const RAIL: f32 = 72.0;
const FOOT: f32 = 48.0;
/// How close to a landmark the pointer must be to mean it.
const REACH: f32 = 12.0;
/// Radius of a landmark, and of the ring around the one in hand with its rim.
const DOT: f32 = 4.5;
const RING: f32 = 12.0;
/// Rows of the list of landmarks.
const ROW: f32 = 28.0;

impl App {
    pub fn editor(&mut self, ui: &mut Ui, all: Rect) {
        self.editor_keys(ui);
        let now = (self.state.set, self.state.set().selected);
        if self.editor.of != now {
            self.editor.of = now;
            self.editor.hold = None;
            self.whole();
        }
        self.editor.aim = None;

        let (left, right) = sides(all, 0.25, 440.0);
        let left = if self.editor.strip { left } else { RAIL };
        let (tools, rest) = all.split_left_right_at_x(all.left() + left);
        let (middle, panel) = rest.split_left_right_at_x(rest.right() - right);
        let (canvas, foot) = middle.split_top_bottom_at_y(middle.bottom() - FOOT);
        widgets::pane(ui, tools, "tools", |ui| self.tools(ui, tools));
        widgets::pane(ui, canvas, "canvas", |ui| {
            draw::mount(ui.painter(), canvas, 0.0);
            if self.state.set().solid {
                self.model_canvas(ui, canvas);
            } else {
                self.photo_canvas(ui, canvas);
            }
        });
        widgets::pane(ui, foot, "foot", |ui| self.foot(ui, foot, canvas));
        widgets::pane(ui, panel, "panel", |ui| self.landmark_panel(ui, panel));
    }

    /// Shows all that is marked with a margin, or the whole photograph if that is nothing, and a
    /// model from its front.
    fn whole(&mut self) {
        let work = &self.state.item().work;
        let marks = work.marks.iter().filter_map(|m| m.at);
        let mut all: Vec<[f64; 2]> = marks.map(|a| [a[0], a[1]]).collect();
        all.extend(work.outline.iter().chain(work.traces.iter().flatten()));
        // The places that are asked for next must be in sight as well.
        all.extend(work.open().filter_map(|m| self.state.expected(m)));
        self.editor.frame = if all.len() < 3 {
            ([0.0; 2], PICTURE.map(|v| v as f64))
        } else {
            around(&all, 0.07)
        };
        self.editor.map = None;
        self.editor.camera = Camera::default();
        self.editor.pans = [Vec2::ZERO; 4];
    }

    /// Whether the pointer is dragging something, so that keys must not change it as well.
    pub fn holding(&self, ui: &Ui) -> bool {
        self.editor.hold.is_some() && ui.input(|i| i.pointer.any_down())
    }

    /// The part of the top bar that belongs to this screen.
    pub fn editor_bar(&mut self, ui: &mut Ui, bar: Rect) {
        let t = theme::of(ui.ctx());
        let y = bar.center().y;
        let divider = |x: f32| {
            let stroke = Stroke::new(1.0, t.line);
            ui.painter().vline(x + 0.5, y - 10.0..=y + 10.0, stroke);
        };
        divider(bar.left());
        let set = self.state.set();
        let (at, count) = (set.selected, set.items.len());
        let mut x = bar.left() + 24.0;
        for (icon, tip, to) in [
            (Icon::Previous, "이전 표본 (Page Up)", at.checked_sub(1)),
            (
                Icon::Next,
                "다음 표본 (Page Down)",
                Some(at + 1).filter(|i| *i < count),
            ),
        ] {
            let r = widgets::icon_button(ui, pos2(x, y), icon, tip, to.is_some());
            if let Some(to) = to
                && r.clicked()
            {
                self.state.choose(to);
            }
            x += 32.0;
        }
        x -= 8.0;

        let undo = [
            (Icon::Undo, "되돌리기 (Ctrl+Z)", self.state.can_undo()),
            (
                Icon::Redo,
                "다시 하기 (Ctrl+Shift+Z)",
                self.state.can_redo(),
            ),
        ];
        let mut end = bar.right() - 16.0;
        for (icon, tip, can) in undo.into_iter().rev() {
            if widgets::icon_button(ui, pos2(end, y), icon, tip, can).clicked() {
                if icon == Icon::Undo {
                    self.state.undo();
                } else {
                    self.state.redo();
                }
            }
            end -= 32.0;
        }
        end += 8.0;
        divider(end);
        end -= 16.0;
        let solid = self.state.set().solid;
        if solid {
            let views = ["한 뷰", "네 뷰"];
            let mut four = usize::from(self.editor.four);
            let width = widgets::segmented_width(ui, &views);
            widgets::segmented(ui, pos2(end - width, y), None, &views, &mut four);
            self.editor.four = four == 1;
            end -= width + 20.0;
        }
        let named = self.state.set().named;
        let look = &mut self.editor;
        // Four views have no numbers anyway.
        let four = solid && look.four;
        for (name, on, used) in [
            ("곡선", &mut look.curves, !solid),
            ("와이어프레임", &mut look.wires, named),
            ("번호", &mut look.numbers, !four),
        ] {
            if used {
                end -= widgets::check_width(ui, name);
                widgets::check(ui, pos2(end, y), name, on);
                end -= 18.0;
            }
        }

        let item = self.state.item();
        let p = ui.painter();
        let width = end - x - 8.0;
        let at_name = pos2(x, y);
        let r = text_within(
            p,
            at_name,
            Align::Min,
            width,
            &item.name,
            strong(BODY),
            t.text,
        );
        x = r.right() + 12.0;
        if named && end - x > 110.0 {
            draw::marker(p, item.genus, pos2(x + 5.0, y), 4.5, t, t.ground);
            let name = modan3_demo::GROUPS[item.genus];
            let r = text(p, pos2(x + 16.0, y), Align::Min, name, italic(BODY), t.text);
            x = r.right() + 12.0;
        }
        if count > 1 && end - x > 50.0 {
            let words = format!("{} / {count}", at + 1);
            text(p, pos2(x, y), Align::Min, words, regular(BODY), t.quiet);
        }
    }

    fn editor_keys(&mut self, ui: &Ui) {
        if self.typing || ui.memory(|m| m.focused().is_some()) || self.holding(ui) {
            return;
        }
        let pressed = |m, k| ui.input_mut(|i| i.count_and_consume_key(m, k));
        let set = self.state.set();
        let (at, last) = (set.selected, set.items.len() - 1);
        if pressed(Modifiers::NONE, Key::PageUp) > 0 {
            self.state.choose(at.saturating_sub(1));
        }
        if pressed(Modifiers::NONE, Key::PageDown) > 0 {
            self.state.choose((at + 1).min(last));
        }
        if pressed(Modifiers::NONE, Key::Escape) > 0 {
            self.state.mark = None;
            self.state.curve = None;
        }
        let Some(mark) = self.state.mark else { return };
        if pressed(Modifiers::NONE, Key::Delete) + pressed(Modifiers::NONE, Key::Backspace) > 0 {
            self.state.remove_mark(mark);
        }
        for (key, x, y) in [
            (Key::ArrowLeft, -1.0, 0.0),
            (Key::ArrowRight, 1.0, 0.0),
            (Key::ArrowUp, 0.0, -1.0),
            (Key::ArrowDown, 0.0, 1.0),
        ] {
            // With shift first: without it means with or without.
            let steps = 10 * pressed(Modifiers::SHIFT, key) + pressed(Modifiers::NONE, key);
            if steps > 0 {
                let by = steps as f32 * vec2(x, y);
                if self.state.set().solid {
                    self.nudge_on_model(mark, by);
                } else {
                    self.state.nudge([f64::from(by.x), f64::from(by.y), 0.0]);
                }
            }
        }
    }

    fn tools(&mut self, ui: &mut Ui, all: Rect) {
        side_panel(ui, all, true);
        let t = theme::of(ui.ctx());
        let mut y = all.top() + 8.0;
        let mut slot = |ui: &Ui, icon: Icon, name: &str, on: bool, at: Option<f32>| {
            let top = at.unwrap_or(y);
            let rect = Rect::from_min_size(pos2(all.left() + 8.0, top), vec2(RAIL - 16.0, 56.0));
            y = top + 60.0;
            let r = ui.interact(rect, ui.scope_id().with(name), Sense::click());
            let (fill, ink) = match (on, r.hovered()) {
                (true, _) => (t.hand, t.on_hand),
                (false, true) => (t.hover, t.text),
                (false, false) => (t.side, t.text),
            };
            let p = ui.painter();
            p.rect_filled(rect, 6.0, fill);
            widgets::draw_icon(p, rect.center() - vec2(0.0, 9.0), icon, ink);
            let font = if on { strong(SMALL) } else { regular(SMALL) };
            let at = rect.center() + vec2(0.0, 14.0);
            text(p, at, Align::Center, name, font, ink);
            widgets::focus_ring(ui, &r, rect.shrink(1.0), 6.0);
            widgets::describe(&r, Role::RadioButton, name, Some(on));
            r.clicked()
        };
        for (tool, icon, name) in [
            (Tool::Select, Icon::Select, "선택"),
            (Tool::Landmark, Icon::Landmark, "랜드마크"),
            (Tool::Curve, Icon::Curve, "곡선"),
        ] {
            if tool == Tool::Curve && self.state.set().solid {
                continue;
            }
            if slot(ui, icon, name, self.state.tool == tool, None) {
                self.state.tool = tool;
                match tool {
                    Tool::Curve => {
                        self.state.mark = None;
                        self.state.curve = self.state.curve.or(Some(0));
                        self.editor.curves = true;
                    }
                    Tool::Landmark => {
                        self.state.curve = None;
                        self.state.mark = self.state.next_open().or(self.state.mark);
                    }
                    Tool::Select => {}
                }
            }
        }
        if self.state.set().items.len() > 1 {
            let name = if self.editor.strip {
                "띠 접기"
            } else {
                "띠 펴기"
            };
            if slot(ui, Icon::Strip, name, false, Some(all.bottom() - 64.0)) {
                self.editor.strip = !self.editor.strip;
            }
        }
        if self.editor.strip {
            let strip = all
                .with_min_x(all.left() + RAIL)
                .with_max_x(all.right() - 1.0);
            widgets::pane(ui, strip, "strip", |ui| self.strip(ui, strip));
        }
    }

    /// The specimens before and after this one.
    fn strip(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let count = self.state.set().items.len();
        let photo = vec2(all.width() - 28.0, ((all.width() - 28.0) * 1.1).round());
        let height = photo.y + 6.0 + 18.0 + 14.0;
        let now = self.editor.of;
        let (before, mut offset) = self.editor.strip_at;
        if before.is_none_or(|b| b.0 != now.0) {
            offset = 0.0;
        }
        let mut scroll = ScrollArea::vertical().id_salt("strip").auto_shrink(false);
        if before != Some(now) {
            // By whole specimens, so that none is cut off at the top.
            offset = widgets::reveal(offset, all.height() - 12.0, height, now.1);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let shown = scroll.show_viewport(ui, |ui, viewport| {
            ui.set_height(count as f32 * height + 12.0);
            let start = ui.min_rect().top() + 12.0;
            for i in 0..count {
                let top = start + i as f32 * height;
                let min = pos2(all.left() + 12.0, top);
                let rect = Rect::from_min_size(min, vec2(photo.x, height - 14.0));
                let seen = viewport.translate(vec2(0.0, start - 12.0));
                if rect.bottom() < seen.top() || rect.top() > seen.bottom() {
                    continue;
                }
                let r = ui.interact(rect, ui.scope_id().with(("strip", i)), Sense::click());
                if r.clicked() {
                    self.state.choose(i);
                }
                let picture = Rect::from_min_size(rect.min, photo);
                self.miniature(ui, picture, i, 4.0);
                self.seen.insert(format!("strip {i}"), picture);
                let item = &self.state.set().items[i];
                let on = i == now.1;
                let p = ui.painter();
                if on {
                    let stroke = Stroke::new(3.0, t.hand);
                    p.rect_stroke(picture.expand(2.0), 6.0, stroke, StrokeKind::Outside);
                } else if r.hovered() || r.has_focus() {
                    let stroke = Stroke::new(1.0, t.quiet);
                    p.rect_stroke(picture, 4.0, stroke, StrokeKind::Outside);
                }
                let y = picture.bottom() + 6.0 + 9.0;
                let left = crate::library::missing(p, pos2(rect.right(), y), item, t);
                let font = if on { strong(BODY) } else { regular(BODY) };
                let ink = if on { t.text } else { t.quiet };
                let width = left - rect.left() - 4.0;
                let at = pos2(rect.left(), y);
                text_within(p, at, Align::Min, width, &item.name, font, ink);
                widgets::describe(&r, Role::ListBoxOption, &item.name, Some(on));
            }
        });
        self.editor.strip_at = (Some(now), shown.state.clamped_offset().y);
    }

    /// The photograph as it lies in the canvas before anyone has moved it.
    pub fn fitted(&self, canvas: Rect) -> Map {
        let (low, high) = self.editor.frame;
        Map::fit(low, high, canvas, 1.0)
    }

    fn photo_canvas(&mut self, ui: &mut Ui, canvas: Rect) {
        let r = ui.interact(canvas, ui.scope_id().with("photo"), Sense::click_and_drag());
        let mut map = self.editor.map.unwrap_or_else(|| self.fitted(canvas));
        if let Some(at) = r.hover_pos()
            && let Some(factor) = zoom_wish(ui)
        {
            let factor = f64::from(factor);
            let factor = (map.scale * factor).clamp(0.1, 40.0) / map.scale;
            map = map.zoomed(at, factor);
            self.editor.map = Some(map);
        }
        self.editor.over = None;
        self.photo_pointer(ui, &r, &mut map);

        let i = self.state.set().selected;
        let p = ui.painter().with_clip_rect(canvas);
        if self.state.item().pictured {
            self.photograph(&p, i, &map);
        }
        if self.editor.aim.is_none()
            && let Some(m) = self.state.mark
            && let Some(mark) = self.state.item().work.marks.get(m)
        {
            let at = mark.at.map(|a| [a[0], a[1]]);
            self.editor.aim = at.or(self.state.expected(m)).map(Aim::Photo);
        }
        let look = &self.editor;
        let state = &self.state;
        let work = &state.item().work;
        // Where nothing else is worked on, the rest steps back behind the outline.
        let outline = state.curve == Some(OUTLINE);
        let mut rest = p.clone();
        if outline {
            rest.set_opacity(0.4);
        }
        let mut crowd = Crowd::default();
        if look.curves {
            for (c, trace) in work.traces.iter().enumerate() {
                let line = map.all(trace);
                draw::curve_on_mount(&rest, &line, false, 2.0);
                let held = state.curve == Some(c);
                for at in map.all(&state.semi_landmarks(c).unwrap_or_default()) {
                    draw::dot(&rest, at, if held { 2.25 } else { 2.75 }, CURVE_ON_MOUNT);
                    crowd.small.push(at);
                }
                if held {
                    handles(&p, &line, 3.25, CURVE_ON_MOUNT);
                }
                let middle = line.get(line.len() / 2).copied().unwrap_or(canvas.min);
                let place = Rect::from_center_size(middle, Vec2::splat(24.0));
                self.seen.insert(format!("curve {c}"), place);
                crowd.curves.push(line);
            }
        }
        let spots: Vec<Option<Pos2>> = (0..work.marks.len())
            .map(|m| {
                let at = work.marks[m].at.map(|a| [a[0], a[1]]);
                // A point that is not there has no place, unless someone asks for it.
                let asked = !work.marks[m].absent || state.mark == Some(m);
                at.or(state.expected(m).filter(|_| asked))
                    .map(|a| map.to(a))
            })
            .collect();
        if look.wires {
            let placed = |m: usize| spots[m].filter(|_| work.marks[m].at.is_some());
            let at: Vec<Option<Pos2>> = (0..spots.len()).map(placed).collect();
            draw::wireframe(&rest, &at, 1.25, DOT + 0.5, |_| true);
            if let [_, Some(a), Some(b), ..] = at[..] {
                let place = Rect::from_center_size(a.lerp(b, 0.4), Vec2::splat(8.0));
                self.seen.insert("wire".to_owned(), place);
            }
        }
        for (m, spot) in spots.iter().enumerate() {
            let Some(at) = spot else { continue };
            if work.marks[m].at.is_some() {
                draw::dot(&rest, *at, DOT, LANDMARK_ON_MOUNT);
            } else {
                draw::missing_on_mount(&rest, *at, 9.0);
            }
            let place = Rect::from_center_size(*at, Vec2::splat(24.0));
            self.seen.insert(format!("mark {m}"), place);
        }
        crowd.dots = spots;
        if outline {
            let trace = map.all(&work.outline);
            let line = draw::smooth(&trace, true);
            for stroke in [
                Stroke::new(2.75, Color32::from_black_alpha(120)),
                Stroke::new(1.25, Color32::WHITE),
            ] {
                p.add(eframe::egui::Shape::closed_line(line.clone(), stroke));
            }
            if let Some(again) = state.outline_again() {
                draw::curve_on_mount(&p, &map.all(&again), true, 2.0);
            }
            // All of its points at once would hide it.
            if let Some(over) = r.hover_pos() {
                let near = trace.iter().filter(|at| at.distance(over) < 48.0);
                handles(&p, &near.copied().collect::<Vec<_>>(), 3.25, DARK_ON_MOUNT);
            }
        }
        self.labels(&rest, &crowd, |_| true, self.editor.numbers);
        self.seen.insert("canvas".to_owned(), canvas);
    }

    fn photo_pointer(&mut self, ui: &Ui, r: &Response, map: &mut Map) {
        let work = self.state.item().work.clone();
        let flat = |m: &Mark| m.at.map(|a| map.to([a[0], a[1]]));
        let marks: Vec<Option<Pos2>> = work.marks.iter().map(flat).collect();
        let near_mark = |at: Pos2| nearest(&marks, at);
        let tool = self.state.tool;
        let pressed = ui.input(|i| i.pointer.press_origin());
        if r.drag_started_by(PointerButton::Primary)
            && let Some(at) = pressed
        {
            let hold = if tool == Tool::Curve {
                self.near_point(map, at).map(|(c, k, _)| {
                    let line = if c == OUTLINE {
                        &work.outline
                    } else {
                        &work.traces[c]
                    };
                    Hold::Point(c, k, map.to(line[k]) - at)
                })
            } else {
                near_mark(at).and_then(|m| Some(Hold::Mark(m, marks[m]? - at)))
            };
            match hold {
                Some(Hold::Mark(m, _)) => {
                    self.state.grab();
                    self.take(Some(m), None);
                }
                Some(Hold::Point(c, ..)) => {
                    self.state.grab();
                    self.take(None, Some(c));
                }
                _ => {}
            }
            self.editor.hold = Some(hold.unwrap_or(Hold::Ground));
        } else if r.drag_started_by(PointerButton::Middle) {
            self.editor.hold = Some(Hold::Ground);
        }
        if let Some(at) = r.interact_pointer_pos() {
            match self.editor.hold {
                Some(Hold::Mark(m, off)) => {
                    let [x, y] = map.from(at + off);
                    self.state.drag_mark(m, [x, y, 0.0]);
                    self.editor.aim = Some(Aim::Photo([x, y]));
                }
                Some(Hold::Point(c, k, off)) => {
                    let to = map.from(at + off);
                    self.state.drag_curve(c, k, to);
                    self.editor.aim = Some(Aim::Photo(to));
                }
                Some(Hold::Ground) if r.dragged() => {
                    map.origin += r.drag_delta();
                    self.editor.map = Some(*map);
                }
                _ => {}
            }
        }
        if r.drag_stopped() {
            self.editor.hold = None;
        }
        if r.clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            let on = near_mark(at);
            match tool {
                Tool::Curve => {
                    if let Some((c, ..)) = self.near_point(map, at) {
                        self.take(None, Some(c));
                    }
                }
                Tool::Landmark if on.is_none() => {
                    let [x, y] = map.from(at);
                    self.state.place([x, y, 0.0]);
                }
                _ => self.take(on, None),
            }
        }
        if let Some(at) = r.hover_pos() {
            let over = if tool == Tool::Curve {
                self.near_point(map, at).is_some()
            } else {
                self.editor.over = near_mark(at);
                self.editor.over.is_some()
            };
            let icon = match self.editor.hold {
                Some(Hold::Ground) => CursorIcon::Grabbing,
                Some(_) => CursorIcon::None,
                None if over => CursorIcon::Grab,
                None if tool == Tool::Landmark => CursorIcon::Crosshair,
                None => CursorIcon::Default,
            };
            ui.ctx().set_cursor_icon(icon);
            let placing = tool == Tool::Landmark && self.state.next_open().is_some();
            if placing && !over && self.editor.hold.is_none() {
                self.editor.aim = Some(Aim::Photo(map.from(at)));
            }
        }
        self.editor.map = self.editor.map.map(|_| *map);
    }

    /// The point of a curve under the pointer: which curve, which point, how far away.
    fn near_point(&self, map: &Map, at: Pos2) -> Option<(usize, usize, f32)> {
        let work = &self.state.item().work;
        let held = self.state.curve;
        let lines = work.traces.iter().chain([&work.outline]).enumerate();
        lines
            .filter(|(c, _)| *c != OUTLINE || held == Some(OUTLINE))
            .filter_map(|(c, line)| {
                let points: Vec<_> = map.all(line).into_iter().map(Some).collect();
                let k = nearest(&points, at)?;
                Some((c, k, points[k]?.distance(at)))
            })
            .min_by(|a, b| {
                // Of two that are about equally near, the one in hand.
                let rank =
                    |x: &(usize, usize, f32)| x.2 - if held == Some(x.0) { 4.0 } else { 0.0 };
                rank(a).total_cmp(&rank(b))
            })
    }

    /// One thing in hand at a time.
    fn take(&mut self, mark: Option<usize>, curve: Option<usize>) {
        self.state.mark = mark;
        self.state.curve = curve;
    }

    /// Numbers beside the landmarks and the name of the one in hand. A number that would cover
    /// another landmark, or lie nearer to it than to its own, is left out: better none than a
    /// wrong one. Without `numbers` only the ones in hand and under the pointer have one.
    fn labels(&mut self, p: &Painter, crowd: &Crowd, front: impl Fn(usize) -> bool, numbers: bool) {
        const DIRECTIONS: usize = 16;
        const WRONG: f32 = 1000.0;
        let held = self.state.mark;
        let lines: Vec<[Pos2; 2]> = EDGES
            .iter()
            .filter_map(|[a, b]| Some([(*crowd.dots.get(*a)?)?, (*crowd.dots.get(*b)?)?]))
            .collect();
        let mut written: Vec<Rect> = Vec::new();
        // The one in hand first: it is written in any case.
        let mut order: Vec<usize> = (0..crowd.dots.len()).filter(|m| front(*m)).collect();
        order.sort_by_key(|m| held != Some(*m));
        for m in order {
            let Some(at) = crowd.dots[m] else { continue };
            let on = held == Some(m);
            let ringed = on && self.state.item().work.marks[m].at.is_some();
            if ringed {
                p.circle_stroke(at, 10.0, Stroke::new(4.0, DARK_ON_MOUNT));
                p.circle_stroke(at, 10.0, Stroke::new(2.0, Color32::WHITE));
            }
            if !(on || numbers || self.editor.over == Some(m)) {
                continue;
            }
            let short = self.state.landmark_name(m).0;
            let words = if on && !short.is_empty() {
                format!("{}  {short}", m + 1)
            } else {
                (m + 1).to_string()
            };
            let font = strong(SMALL);
            let size = vec2(widgets::width(p, &words, font.clone()) + 3.0, 12.0);
            let reach = if on { RING + 5.0 } else { DOT + 4.5 };
            let place = |k: usize| {
                // Counted from the upper right, always equally far from the landmark.
                let turn = (k as f32 - 2.0) / DIRECTIONS as f32;
                let towards = Vec2::angled(std::f32::consts::TAU * turn);
                let mut far = reach;
                loop {
                    let label = Rect::from_center_size(at + far * towards, size);
                    if label.distance_to_pos(at) >= reach {
                        return label;
                    }
                    far += 1.0;
                }
            };
            let cost = |label: &Rect| {
                let own = label.distance_to_pos(at);
                let others = crowd.dots.iter().enumerate().filter(|(j, _)| *j != m);
                let others = others.filter_map(|(_, s)| Some(label.distance_to_pos((*s)?)));
                let wrong = others.filter(|d| *d < (own + 1.0).max(DOT + 2.0)).count()
                    + written.iter().filter(|w| w.intersects(*label)).count();
                let small = crowd.small.iter();
                let small = small.filter(|s| label.distance_to_pos(**s) < 5.0).count();
                let curves = crowd.curves.iter().flat_map(|c| c.windows(2));
                let curves = curves.filter(|w| draw::crosses(*label, w[0], w[1])).count();
                let wires = lines
                    .iter()
                    .filter(|l| draw::crosses(*label, l[0], l[1]))
                    .count();
                let outside = usize::from(!p.clip_rect().contains_rect(*label));
                WRONG * wrong as f32
                    + 60.0 * (small + curves.min(2) + 5 * outside) as f32
                    + 15.0 * wires as f32
            };
            let places = (0..DIRECTIONS).map(place).map(|l| (cost(&l), l));
            let best = places.min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, label)) = best.filter(|b| on || b.0 < WRONG) else {
                continue;
            };
            widgets::rimmed(p, label.center(), Align::Center, &words, font);
            self.seen.insert(format!("number {m}"), label);
            written.push(label.expand(1.0));
        }
    }

    /// Rectangles of the views and the sides they are seen from: from above, below that from
    /// behind and beside it from the right, as in a technical drawing, and one at an angle.
    fn views(&self, canvas: Rect) -> Vec<(Rect, Quat)> {
        if !self.editor.four {
            return vec![(canvas, Quat::IDENTITY)];
        }
        let half = ((canvas.size() - Vec2::splat(2.0)) / 2.0).floor();
        let slot = |x: f32, y: f32| {
            Rect::from_min_size(canvas.min + vec2(x, y) * (half + Vec2::splat(2.0)), half)
        };
        vec![
            (slot(0.0, 0.0), Quat::IDENTITY),
            (slot(1.0, 0.0), Quat::from_rotation_y(-FRAC_PI_2)),
            (slot(0.0, 1.0), Quat::from_rotation_x(-FRAC_PI_2)),
            (
                slot(1.0, 1.0),
                Quat::from_rotation_x(-0.55) * Quat::from_rotation_y(-0.5),
            ),
        ]
    }

    fn camera(&self, view: usize, side: Quat) -> Camera {
        let pan = self.editor.pans[view];
        Camera {
            pan,
            ..self.editor.camera
        }
        .turned(side)
    }

    fn chosen_model(&self) -> Want {
        if self.state.set().named {
            Want::Solid(self.state.set().selected)
        } else {
            Want::Opened
        }
    }

    fn model_canvas(&mut self, ui: &mut Ui, canvas: Rect) {
        let t = theme::of(ui.ctx());
        let want = self.chosen_model();
        let Some(solid) = self.pictures.solid(want) else {
            let words = "모델을 준비하고 있습니다";
            widgets::rimmed(
                ui.painter(),
                canvas.center(),
                Align::Center,
                words,
                regular(BODY),
            );
            return;
        };
        let views = self.views(canvas);
        if views.len() > 1 {
            ui.painter().rect_filled(canvas, 0.0, t.ground);
        }
        self.editor.view = views[0].0.size();
        self.editor.over = None;
        let facing = self.facing(&solid);
        for (v, (rect, side)) in views.iter().enumerate() {
            let id = ui.scope_id().with(("view", v));
            let r = ui.interact(*rect, id, Sense::click_and_drag());
            self.model_pointer(ui, &r, v, *side, &solid, &facing);
        }
        let four = self.editor.four;
        let facing = self.facing(&solid);
        for (v, (rect, side)) in views.into_iter().enumerate() {
            let camera = self.camera(v, side);
            let marks = self.state.item().work.marks.clone();
            let dot = if four { 3.75 } else { DOT };
            self.model(ui, rect, ("view", v), want, camera, &marks, dot, 0.0);
            self.seen.insert(format!("view {v}"), rect);
            let p = ui.painter().with_clip_rect(rect);
            let front = |m: usize| facing.get(m).is_none_or(|n| seen(&camera, *n));
            let place = |mark: &Mark| {
                let at = camera.project(solid.to_unit(mark.at?), rect.size());
                Some(rect.min + at)
            };
            let dots: Vec<Option<Pos2>> = marks.iter().map(place).collect();
            if self.editor.wires && self.state.set().named {
                for near in [false, true] {
                    let mut p = p.clone();
                    if !near {
                        p.set_opacity(0.3);
                    }
                    let wanted = |[a, b]: [usize; 2]| (front(a) && front(b)) == near;
                    draw::wireframe(&p, &dots, 1.25, dot + 0.5, wanted);
                }
            }
            if let ([_, Some(a), Some(b), ..], 0) = (&dots[..], v) {
                let place = Rect::from_center_size(a.lerp(*b, 0.4), Vec2::splat(8.0));
                self.seen.insert("wire".to_owned(), place);
            }
            let crowd = Crowd {
                dots,
                ..Crowd::default()
            };
            self.labels(&p, &crowd, front, self.editor.numbers && !four);
        }
    }

    fn facing(&mut self, solid: &Solid) -> Vec<Vec3> {
        let marks = &self.state.item().work.marks;
        let known = &mut self.editor.facing;
        known.resize(marks.len(), ([f64::NAN; 3], Vec3::Z));
        for (mark, known) in marks.iter().zip(known.iter_mut()) {
            if let Some(at) = mark.at
                && known.0 != at
            {
                *known = (at, solid.normal_at(solid.to_unit(at)));
            }
        }
        known.iter().map(|k| k.1).collect()
    }

    fn model_pointer(
        &mut self,
        ui: &Ui,
        r: &Response,
        v: usize,
        side: Quat,
        solid: &Solid,
        facing: &[Vec3],
    ) {
        let (rect, size) = (r.rect, r.rect.size());
        let camera = self.camera(v, side);
        if let Some(at) = r.hover_pos()
            && let Some(factor) = zoom_wish(ui)
        {
            self.zoom_model(factor, Some((v, at - rect.center())));
        }
        let spots: Vec<Option<Pos2>> = (self.state.item().work.marks.iter().zip(facing))
            .map(|(m, n)| {
                let at = solid.to_unit(m.at.filter(|_| seen(&camera, *n))?);
                Some(rect.min + camera.project(at, size))
            })
            .collect();
        let pick = |at: Pos2| camera.pick(&solid.mesh, at - rect.min, size);
        if r.drag_started() {
            let at = ui.input(|i| i.pointer.press_origin());
            let mark = at
                .filter(|_| r.drag_started_by(PointerButton::Primary))
                .and_then(|at| nearest(&spots, at));
            self.editor.hold = match mark {
                Some(m) => {
                    self.state.grab();
                    self.take(Some(m), None);
                    Some(Hold::Mark(m, Vec2::ZERO))
                }
                None => Some(Hold::Ground),
            };
        }
        if r.dragged()
            && let Some(at) = r.interact_pointer_pos()
        {
            match self.editor.hold {
                Some(Hold::Mark(m, _)) => {
                    if let Some(hit) = pick(at) {
                        self.state.drag_mark(m, solid.to_model(hit));
                    }
                    self.editor.aim = Some(Aim::Model(v, at - rect.min, size));
                }
                Some(Hold::Ground)
                    if r.dragged_by(PointerButton::Primary) && !ui.input(|i| i.modifiers.shift) =>
                {
                    self.editor.camera.drag(side, r.drag_delta(), size);
                }
                Some(Hold::Ground) => self.editor.pans[v] += r.drag_delta(),
                _ => {}
            }
        }
        if r.drag_stopped() {
            self.editor.hold = None;
        }
        if r.clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            match (nearest(&spots, at), pick(at)) {
                (None, Some(hit)) if self.state.tool == Tool::Landmark => {
                    self.state.place(solid.to_model(hit));
                }
                (mark, _) => self.take(mark, None),
            }
        }
        if let Some(at) = r.hover_pos() {
            self.editor.over = nearest(&spots, at);
            let over = self.editor.over.is_some();
            let open = self.state.next_open().is_some() || !self.state.set().named;
            let placing = self.state.tool == Tool::Landmark && open;
            ui.ctx().set_cursor_icon(match self.editor.hold {
                Some(_) => CursorIcon::Grabbing,
                None if over => CursorIcon::Grab,
                None if placing => CursorIcon::Crosshair,
                None => CursorIcon::Default,
            });
            if placing && !over && self.editor.hold.is_none() {
                self.editor.aim = Some(Aim::Model(v, at - rect.min, size));
            }
        }
        if v == 0 && self.editor.aim.is_none() {
            let held = self
                .state
                .mark
                .and_then(|m| self.state.item().work.marks.get(m)?.at);
            if let Some(at) = held {
                let at = self.camera(v, side).project(solid.to_unit(at), size);
                self.editor.aim = Some(Aim::Model(v, at, size));
            }
        }
    }

    /// All views grow alike; the one under the pointer keeps the point there.
    fn zoom_model(&mut self, factor: f32, around: Option<(usize, Vec2)>) {
        let look = &mut self.editor;
        let before = look.camera;
        for (v, pan) in look.pans.iter_mut().enumerate() {
            let mut camera = Camera {
                pan: *pan,
                ..before
            };
            let at = around.filter(|a| a.0 == v).map_or(Vec2::ZERO, |a| a.1);
            camera.zoom_at(at, factor);
            *pan = camera.pan;
            look.camera.zoom = camera.zoom;
        }
    }

    /// Moves a landmark by points of the first view and back onto the surface.
    fn nudge_on_model(&mut self, mark: usize, by: Vec2) {
        let size = self.editor.view;
        let at = self.state.item().work.marks.get(mark).and_then(|m| m.at);
        let (Some(solid), Some(at)) = (self.pictures.solid(self.chosen_model()), at) else {
            return;
        };
        let camera = self.camera(0, Quat::IDENTITY);
        let to = camera.project(solid.to_unit(at), size) + by;
        // Along the edge of the model a step can lead beside it: then a little further in.
        let inwards = (size / 2.0 + camera.pan - to).normalized();
        let hit = (0..8)
            .find_map(|k| camera.pick(&solid.mesh, to + 0.5 * k as f32 * inwards, size))
            .map(|hit| solid.to_model(hit));
        if let Some(hit) = hit {
            self.state.nudge([0, 1, 2].map(|k| hit[k] - at[k]));
        }
    }

    /// What to do next on the left, how the picture is shown on the right.
    fn foot(&mut self, ui: &mut Ui, all: Rect, canvas: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.side);
        let y = all.center().y;
        let solid = self.state.set().solid;
        let map = self.editor.map.unwrap_or_else(|| self.fitted(canvas));
        // Points of the window for one unit of the data, and the size that counts as 100 %.
        let (scale, percent) = if solid {
            let unit = self
                .pictures
                .solid(self.chosen_model())
                .map_or(1.0, |s| s.radius);
            let half = f64::from(canvas.size().min_elem()) / 2.0;
            let half = if self.editor.four { half / 2.0 } else { half };
            let zoom = f64::from(self.editor.camera.zoom);
            (zoom * half / unit, zoom / f64::from(Camera::default().zoom))
        } else {
            (map.scale, map.scale)
        };

        let mut x = all.right() - PAD;
        let mut factor = None;
        let whole = widgets::icon_button(ui, pos2(x - 8.0, y), Icon::Fit, "창에 맞춤", true);
        if whole.clicked() {
            self.whole();
        }
        self.seen.insert("fit".to_owned(), whole.rect);
        x -= 40.0;
        if widgets::icon_button(ui, pos2(x, y), Icon::Plus, "크게", true).clicked() {
            factor = Some(1.25);
        }
        let words = format!("{:.0}%", 100.0 * percent);
        let at = pos2(x - 40.0, y);
        text(
            ui.painter(),
            at,
            Align::Center,
            words,
            regular(BODY),
            t.text,
        );
        x -= 80.0;
        if widgets::icon_button(ui, pos2(x, y), Icon::Minus, "작게", true).clicked() {
            factor = Some(0.8);
        }
        if let Some(factor) = factor {
            if solid {
                self.zoom_model(factor as f32, None);
            } else {
                self.editor.map = Some(map.zoomed(canvas.center(), factor));
            }
        }
        x -= 28.0;
        // The longest of 1, 2, 5, 10, 20 and so on that fits.
        let most = 120.0 / scale;
        let power = 10f64.powf(most.log10().floor());
        let length = [5.0, 2.0, 1.0].map(|k| k * power);
        let length = length.into_iter().find(|l| *l <= most);
        let room = all.width() > 480.0;
        if let Some(length) = length.filter(|l| l.is_normal() && room) {
            let number = widgets::decimal(length, widgets::decimals(length));
            let words = if solid {
                [format!("{number} (단위 없음)"), number]
            } else {
                [format!("{number} px"), number]
            };
            let p = ui.painter();
            // What to do next needs more room than the unit.
            let words = &words[usize::from(solid && all.width() < 640.0)];
            let r = text(p, pos2(x, y), Align::Max, words, regular(SMALL), t.quiet);
            let end = r.left() - 8.0;
            let start = end - (length * scale) as f32;
            let stroke = Stroke::new(1.5, t.text);
            p.hline(start..=end, y, stroke);
            for x in [start, end] {
                p.vline(x, y - 4.0..=y + 4.0, stroke);
            }
            self.seen
                .insert("scale".to_owned(), r.with_min_x(start - 1.0));
            x = start - 16.0;
        }
        self.next_step(ui, all.with_max_x(x).with_min_x(all.left() + PAD));
    }

    fn next_step(&mut self, ui: &Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let at = all.left_center();
        let say = |words: &[&str]| {
            let words = widgets::fitting(p, all.width(), &regular(BODY), words);
            text_within(
                p,
                at,
                Align::Min,
                all.width(),
                words,
                regular(BODY),
                t.quiet,
            );
        };
        let work = &self.state.item().work;
        if self.state.tool == Tool::Curve {
            return say(if self.state.curve == Some(OUTLINE) {
                &[
                    "흰 선은 찍은 윤곽, 파란 선은 하모닉으로 복원한 윤곽입니다",
                    "흰 선은 찍은 윤곽, 파란 선은 복원한 윤곽",
                    "파란 선은 복원한 윤곽",
                ]
            } else {
                &[
                    "흰 점을 끌면 곡선이 바뀌고 준랜드마크가 따라옵니다",
                    "흰 점을 끌면 곡선이 바뀝니다",
                ]
            });
        }
        if !self.state.set().named {
            return say(&[
                "모델을 눌러 찍으세요. 끌면 돌아갑니다.",
                "모델을 눌러 찍으세요",
            ]);
        }
        let unplaced = |m: &usize| work.marks.get(*m).is_some_and(|m| m.at.is_none());
        let Some(m) = self.state.mark.filter(unplaced).or(work.next_open()) else {
            let absent = work.absent().count();
            return if absent > 0 {
                say(&[&format!(
                    "{}개를 찍었고, {absent}개는 없는 점입니다",
                    work.placed()
                )])
            } else {
                say(&["랜드마크를 모두 찍었습니다"])
            };
        };
        let absent = work.marks[m].absent;
        let label = if absent {
            "다시 찍기"
        } else {
            "없는 점으로 두기"
        };
        let width = widgets::button_width(ui, label);
        let (short, name) = self.state.landmark_name(m);
        draw::empty_ring(p, at + vec2(6.0, 0.0), t.alert);
        let at = at + vec2(20.0, 0.0);
        let words = format!("{} {short}", m + 1);
        let r = text(p, at, Align::Min, words, strong(BODY), t.text);
        let mut end = r.right();
        let hint = match (absent, self.state.set().solid) {
            (true, _) => "없는 점",
            (false, true) => "모델을 눌러 찍으세요",
            (false, false) if self.state.item().pictured => "사진을 눌러 찍으세요",
            (false, false) => "그 자리를 눌러 찍으세요",
        };
        // What to do comes before the full name, which also stands in the panel.
        let room = all.right() - end - width - 16.0;
        let wide = |words: &str| widgets::width(p, words, regular(BODY)) + 12.0;
        let both = wide(name) + wide(hint) <= room;
        for (words, ink, fits) in [
            (name, t.text, both),
            (hint, t.quiet, both || wide(hint) <= room),
        ] {
            if fits {
                let at = pos2(end + 12.0, at.y);
                end = text(p, at, Align::Min, words, regular(BODY), ink).right();
            }
        }
        let min = pos2(end + 16.0, all.center().y - 14.0);
        let rect = Rect::from_min_size(min, vec2(width, 28.0));
        if widgets::button(ui, rect, label, Kind::Plain).clicked() {
            self.state.set_absent(m, !absent);
        }
    }

    fn landmark_panel(&mut self, ui: &mut Ui, all: Rect) {
        const HEADING: f32 = 36.0;
        side_panel(ui, all, false);
        let all = all.with_min_x(all.left() + 1.0);
        let stacked = self.stacked_fields(ui, all.width() - 2.0 * PAD);
        let held = if stacked { 164.0 } else { 92.0 };
        let foot = if self.state.set().solid { 0.0 } else { 172.0 };
        // The magnifier takes what is left beside whole rows of the list.
        let least = (0.2 * all.height()).clamp(136.0, 280.0);
        let room = all.height() - foot - held - HEADING;
        let rows = ((room - least) / ROW).floor().max(1.0);
        let glass = if self.state.item().work.marks.len() as f32 >= rows {
            room - rows * ROW
        } else {
            least
        };
        let (glass, rest) = all.split_top_bottom_at_y(all.top() + glass.round());
        self.magnifier(ui, glass);
        let (held, rest) = rest.split_top_bottom_at_y(rest.top() + held);
        self.held_mark(ui, held, stacked);
        let (list, curves) = rest.split_top_bottom_at_y(rest.bottom() - foot);
        widgets::pane(ui, list, "list", |ui| self.mark_list(ui, list, HEADING));
        if foot > 0.0 {
            widgets::pane(ui, curves, "curves", |ui| self.curve_list(ui, curves));
        }
    }

    /// Decimals of coordinates: tenths of a pixel, or what the size of the model asks for.
    fn decimals(&mut self) -> usize {
        if !self.state.set().solid {
            return 1;
        }
        let solid = self.pictures.solid(self.chosen_model());
        solid.map_or(3, |s| s.decimals())
    }

    /// Whether the numbers of a model are so long that their fields need a row each.
    fn stacked_fields(&mut self, ui: &Ui, width: f32) -> bool {
        if !self.state.set().solid {
            return false;
        }
        let decimals = self.decimals();
        let Some(solid) = self.pictures.solid(self.chosen_model()) else {
            return false;
        };
        let ends = |k: usize| [-1.0, 1.0].map(|s| solid.centre[k] + s * solid.radius);
        let mut all = (0..3).flat_map(ends);
        all.any(|v| {
            let words = widgets::decimal(v, decimals);
            widgets::number_width(ui.painter(), &words) > (width - 16.0) / 3.0
        })
    }

    /// The pixel under the pointer is never covered: the cross stops short of it.
    fn magnifier(&mut self, ui: &Ui, glass: Rect) {
        let p = ui.painter().with_clip_rect(glass);
        draw::mount(&p, glass, 0.0);
        self.seen.insert("magnifier".to_owned(), glass);
        let marks = self.state.item().work.marks.clone();
        match self.editor.aim {
            None => {
                let words = if self.state.tool == Tool::Curve {
                    "끌고 있는 점이 여기에 크게 보입니다"
                } else {
                    "고른 랜드마크가 여기에 크게 보입니다"
                };
                let ink = Color32::from_gray(236);
                text(&p, glass.center(), Align::Center, words, regular(BODY), ink);
                return;
            }
            Some(Aim::Photo(at)) => {
                let scale = self.editor.map.map_or(1.2, |m| m.scale);
                let mut map = Map {
                    scale: (2.5 * scale).clamp(4.0, 60.0),
                    origin: Pos2::ZERO,
                    down: 1.0,
                };
                map.origin = glass.center() - map.to(at).to_vec2();
                if self.state.item().pictured {
                    let i = self.state.set().selected;
                    self.photograph(&p, i, &map);
                } else {
                    // The lines are all there is to aim at.
                    crate::library::draw_work(&p, &self.state, &map, 1.5);
                }
                for mark in marks.iter().filter_map(|m| m.at) {
                    let spot = map.to([mark[0], mark[1]]);
                    if spot.distance(glass.center()) > 12.0 {
                        draw::dot(&p, spot, 4.0, LANDMARK_ON_MOUNT);
                    }
                }
            }
            Some(Aim::Model(v, at, size)) => {
                const LARGER: f32 = 4.0;
                let side = self
                    .views(Rect::from_min_size(Pos2::ZERO, size))
                    .get(v)
                    .map_or(Quat::IDENTITY, |v| v.1);
                let mut camera = self.camera(v, side);
                camera.pan = LARGER * (camera.pan - (at - size / 2.0));
                camera.zoom *= LARGER * size.min_elem() / glass.size().min_elem();
                let want = self.chosen_model();
                self.model(ui, glass, ("glass", 0), want, camera, &[], 1.0, 0.0);
            }
        }
        let c = glass.center();
        for (width, ink) in [
            (3.0, Color32::from_black_alpha(120)),
            (1.25, Color32::WHITE),
        ] {
            let stroke = Stroke::new(width, ink);
            p.circle_stroke(c, 9.0, stroke);
            for d in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                p.line_segment([c + 9.0 * d, c + 32.0 * d], stroke);
            }
        }
    }

    /// The landmark in hand and its coordinates.
    fn held_mark(&mut self, ui: &mut Ui, all: Rect, stacked: bool) {
        let t = theme::of(ui.ctx());
        let inner = all.shrink2(vec2(PAD, 0.0));
        let y = all.top() + 24.0;
        let work = &self.state.item().work;
        let held = self.state.mark.filter(|m| *m < work.marks.len());
        let mark = held.map(|m| work.marks[m]);
        let p = ui.painter();
        let at = pos2(inner.left(), y);
        let mut remove = None;
        if let Some(m) = held {
            let (short, name) = self.state.landmark_name(m);
            let words = format!("{} {short}", m + 1);
            let r = text(p, at, Align::Min, words, strong(HEAD), t.text);
            let at = pos2(r.right() + 8.0, y);
            let refused = self.editor.refused.as_ref().filter(|r| r.0 == m);
            let (words, ink) = refused.map_or((name, t.quiet), |r| (r.1.as_str(), t.alert));
            let words = widgets::fitting(p, inner.right() - at.x - 64.0, &regular(BODY), &[words]);
            text(p, at, Align::Min, words, regular(BODY), ink);
            if mark.is_some_and(|m| m.at.is_some()) {
                let min = pos2(inner.right() - 56.0, y - 14.0);
                let rect = Rect::from_min_size(min, vec2(56.0, 28.0));
                let r = widgets::button(ui, rect, "지우기", Kind::Plain);
                let r = r.on_hover_text("찍은 자리를 지웁니다 (Delete)");
                remove = r.clicked().then_some(m);
            }
        } else {
            let words = match self.state.curve {
                Some(OUTLINE) => format!("몸 윤곽, 점 {}개", work.outline.len()),
                Some(c) => format!("{}, 점 {}개", CURVES[c].0, work.traces[c].len()),
                None => "고른 랜드마크가 없습니다".to_owned(),
            };
            text(p, at, Align::Min, words, regular(BODY), t.quiet);
        }

        let decimals = self.decimals();
        let names = self.directions();
        let gap = 8.0;
        let count = if stacked { 1.0 } else { names.len() as f32 };
        let width = (inner.width() - gap * (count - 1.0)) / count;
        let at = mark.and_then(|m| m.at);
        for (k, name) in names.iter().enumerate() {
            let shift = if stacked {
                vec2(0.0, k as f32 * 36.0)
            } else {
                vec2(k as f32 * (width + gap), 0.0)
            };
            let min = pos2(inner.left(), all.top() + 46.0) + shift;
            let rect = Rect::from_min_size(min, vec2(width, widgets::CONTROL));
            let owner = (self.editor.of, held);
            let typed = widgets::number(ui, rect, name, owner, at.map(|a| a[k]), decimals);
            self.seen.insert(format!("field {name}"), rect);
            if let (Some(value), Some(mut at), Some(m)) = (typed, at, held) {
                at[k] = value;
                let accepted = self.state.accepts(at);
                self.editor.refused = (!accepted).then(|| {
                    let most = PICTURE[k.min(1)];
                    (m, format!("{name}는 0부터 {most}까지입니다"))
                });
                if accepted {
                    self.state.move_mark(m, at);
                }
            }
        }
        if let Some(m) = remove {
            self.state.remove_mark(m);
        }
    }

    /// Names of the coordinates.
    fn directions(&self) -> &'static [&'static str] {
        if self.state.set().solid {
            &["x", "y", "z"]
        } else {
            &["x", "y"]
        }
    }

    fn mark_list(&mut self, ui: &mut Ui, all: Rect, heading: f32) {
        let t = theme::of(ui.ctx());
        let work = self.state.item().work.clone();
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let decimals = self.decimals();
        let p = ui.painter();
        // As wide as the longest number.
        let numbers = work.marks.iter().filter_map(|m| m.at).flatten();
        let longest = numbers
            .map(|v| widgets::width(p, &widgets::decimal(v, decimals), regular(BODY)))
            .fold(38.0, f32::max);
        let wide = longest + 12.0;
        // Where not all fit, the fields above still show every one.
        let fit = ((right - left - 28.0) / wide).floor().max(1.0) as usize;
        let names = self.directions();
        let names = &names[..names.len().min(fit)];

        let y = all.top() + heading / 2.0;
        p.hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, t.line));
        let at = pos2(left, y);
        let r = text(p, at, Align::Min, "랜드마크", strong(HEAD), t.text);
        let ink = if work.complete() { t.quiet } else { t.alert };
        let words = if self.state.set().named {
            format!("{}/{}", work.placed(), work.marks.len())
        } else {
            work.placed().to_string()
        };
        let at = pos2(r.right() + 8.0, y + 1.0);
        text(p, at, Align::Min, words, regular(BODY), ink);
        for (k, name) in names.iter().rev().enumerate() {
            let at = pos2(right - k as f32 * wide, y + 1.0);
            text(p, at, Align::Max, *name, regular(SMALL), t.quiet);
        }
        let body = all.with_min_y(all.top() + heading);
        p.hline(all.x_range(), body.top() - 0.5, Stroke::new(1.0, t.line));

        let target = work.next_open();
        let held = self.state.mark;
        let (before, offset) = self.editor.listed;
        let mut scroll = ScrollArea::vertical().id_salt("marks").auto_shrink(false);
        if let Some(m) = held.filter(|_| before != held) {
            let offset = widgets::reveal(offset, body.height(), ROW, m);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        let shown = scroll.show_rows(&mut child, ROW, work.marks.len(), |ui, rows| {
            for m in rows {
                let (rect, _) = ui.allocate_exact_size(vec2(all.width(), ROW), Sense::hover());
                let back = rect.shrink2(vec2(8.0, 0.0));
                let r = ui.interact(back, ui.scope_id().with(("mark", m)), Sense::click());
                if r.clicked() {
                    self.take(Some(m), None);
                    if self.state.tool == Tool::Curve {
                        self.state.tool = Tool::Select;
                    }
                }
                self.seen.insert(format!("row {m}"), rect);
                let on = held == Some(m);
                let p = ui.painter();
                if on {
                    p.rect_filled(back, 6.0, t.hand);
                } else if r.hovered() {
                    p.rect_filled(back, 6.0, t.hover);
                }
                widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
                let (ink, soft) = if on {
                    (t.on_hand, t.on_hand)
                } else {
                    (t.text, t.quiet)
                };
                let y = rect.center().y;
                let number = (m + 1).to_string();
                let at = pos2(left + 18.0, y);
                text(p, at, Align::Max, &number, regular(BODY), soft);
                let (short, name) = self.state.landmark_name(m);
                let at = pos2(left + 28.0, y);
                text(p, at, Align::Min, short, strong(BODY), ink);
                let mark = work.marks[m];
                let mut end = right;
                if let Some(at) = mark.at {
                    for (k, value) in at[..names.len()].iter().enumerate().rev() {
                        let words = widgets::decimal(*value, decimals);
                        let x = right - (names.len() - 1 - k) as f32 * wide;
                        text(p, pos2(x, y), Align::Max, words, regular(BODY), ink);
                    }
                    end -= names.len() as f32 * wide - 4.0;
                } else {
                    let (words, color) = match (mark.absent, target == Some(m)) {
                        (true, _) => ("없는 점", soft),
                        (false, true) => ("찍을 차례", if on { t.on_hand } else { t.alert }),
                        (false, false) => ("남음", if on { t.on_hand } else { t.alert }),
                    };
                    let r = text(p, pos2(end, y), Align::Max, words, regular(BODY), color);
                    end = r.left() - 12.0;
                    if !mark.absent {
                        draw::empty_ring(p, pos2(end, y), color);
                        end -= 12.0;
                    }
                }
                let at = pos2(left + 64.0, y);
                // Cut off names say nothing; the one in hand stands above the list.
                if end - at.x > widgets::width(p, name, regular(BODY)) {
                    text(p, at, Align::Min, name, regular(BODY), soft);
                }
                widgets::describe(&r, Role::ListBoxOption, &number, Some(on));
            }
        });
        self.editor.listed = (held, shown.state.clamped_offset().y);
        if work.marks.is_empty() {
            let words = "모델을 누르면 찍은 자리가 여기에 적힙니다.";
            let at = pos2(left, body.top() + 12.0);
            note(ui, at, right - left, words, t.quiet);
        }
    }

    fn curve_list(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        p.hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, t.line));
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let y = all.top() + 24.0;
        text(p, pos2(left, y), Align::Min, "곡선", strong(HEAD), t.text);
        let at = pos2(right, y + 1.0);
        let words = "모든 표본의 준랜드마크 수";
        text(p, at, Align::Max, words, regular(SMALL), t.quiet);
        let names = CURVES.map(|c| c.0).into_iter().chain(["몸 윤곽"]);
        for (c, name) in names.enumerate() {
            let top = all.top() + 46.0 + 38.0 * c as f32;
            let back = Rect::from_x_y_ranges(all.left() + 8.0..=right - 100.0, top..=top + 32.0);
            let r = ui.interact(back, ui.scope_id().with(name), Sense::click());
            if r.clicked() {
                self.take(None, Some(c));
                self.state.tool = Tool::Curve;
                self.editor.curves = true;
            }
            let on = self.state.curve == Some(c);
            let p = ui.painter();
            if on {
                p.rect_filled(back, 6.0, t.hand);
            } else if r.hovered() {
                p.rect_filled(back, 6.0, t.hover);
            }
            widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
            widgets::describe(&r, Role::ListBoxOption, name, Some(on));
            let y = back.center().y;
            let ink = if on { t.on_hand } else { t.text };
            text(p, pos2(left, y), Align::Min, name, regular(BODY), ink);
            let rect = Rect::from_min_size(pos2(right - 92.0, top + 1.0), vec2(92.0, 30.0));
            if c == OUTLINE {
                let ink = if on { t.on_hand } else { t.quiet };
                let at = pos2(back.right() - 8.0, y);
                text(p, at, Align::Max, "하모닉", regular(SMALL), ink);
                widgets::stepper(ui, rect, "하모닉", &mut self.state.harmonics, (1, 40));
            } else {
                let mut count = self.state.semi[c];
                let label = format!("{name} 준랜드마크");
                widgets::stepper(ui, rect, &label, &mut count, (3, 60));
                self.state.set_semi(c, count);
            }
            self.seen.insert(format!("stepper {c}"), rect);
        }
    }
}

/// Whether the surface faces the viewer. Landmarks on the very edge count as seen.
fn seen(camera: &Camera, normal: Vec3) -> bool {
    (camera.rotation * normal).z > -0.5
}

fn handles(p: &Painter, points: &[Pos2], radius: f32, color: Color32) {
    for at in points {
        p.circle(*at, radius, Color32::WHITE, Stroke::new(1.25, color));
    }
}

fn nearest(points: &[Option<Pos2>], at: Pos2) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, (*p)?.distance(at))))
        .filter(|(_, d)| *d < REACH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// What numbers should not cover.
#[derive(Default)]
struct Crowd {
    /// The landmarks, also those behind the model.
    dots: Vec<Option<Pos2>>,
    /// Semi-landmarks.
    small: Vec<Pos2>,
    curves: Vec<Vec<Pos2>>,
}

/// The wheel, or two fingers: by what factor to zoom.
fn zoom_wish(ui: &Ui) -> Option<f32> {
    let factor = ui.input(|i| (i.smooth_scroll_delta().y * 0.004).exp() * i.zoom_delta());
    (factor != 1.0).then_some(factor)
}
