//! Placing landmarks and correcting curves, on a photograph or on a model.

use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;
use std::sync::Arc;

use eframe::egui::{
    Align, Color32, CursorIcon, Key, Modifiers, Painter, PointerButton, Pos2, Rect, Response, Role,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use glam::{Quat, Vec3};
use modan3_study::{Mark, Region, Unit, around};

use crate::draw::{self, Map};
use crate::library::amount;
use crate::pictures::{Ball, Loaded, Solid};
use crate::scene::Camera;
use crate::sketch;
use crate::state::{Marks, Place, Tool};
use crate::theme::{
    self, BODY, CURVE_ON_MOUNT, DARK_ON_MOUNT, HEAD, LANDMARK_ON_MOUNT, SMALL, italic, regular,
    strong,
};
use crate::widgets::{self, Icon, Kind, text, text_within};
use crate::{App, PAD, note, side_panel, sides};

pub struct Look {
    /// How the photograph lies in the window; `None` fits `frame` into it.
    pub map: Option<Map>,
    /// Around what was marked when the specimen was opened. It stays while landmarks are moved, or
    /// the picture would run away from the pointer.
    frame: Region,
    /// How the photograph lay when it came to rest last, and since when.
    rest: Option<(Map, f64)>,
    pub camera: Camera,
    /// Whether what is farther away looks smaller. It stays as chosen for every specimen, and
    /// each view gets the eye from it.
    pub perspective: bool,
    /// The views turn and grow together, but each has its own place.
    pans: [Vec2; 4],
    /// Around the landmarks of a specimen in space without a model.
    ball: Ball,
    /// Whether the landmarks are all there is to see: no model, or none that can be opened.
    bare: bool,
    /// The specimen all of these belong to: its set and its place there.
    of: (u64, usize),
    /// Where the landmarks that are not placed should be, with the version it holds for.
    expected: Option<Expected>,
    pub four: bool,
    numbers: bool,
    pub wires: bool,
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
    strip_at: (Option<(u64, usize)>, f32),
    aim: Option<Aim>,
    /// Which way the surface faces at each landmark of the model, with the place it holds for.
    facing: Vec<([f64; 3], Vec3)>,
    /// A coordinate that is being typed.
    pub draft: Option<Draft>,
    /// Why what was typed for a landmark was not taken, with what it holds for: the specimen, its
    /// version and the landmark.
    pub refused: Option<(Typed, String)>,
    /// Whether the names in the strip need two lines, with the set and the changes of names that
    /// this holds for.
    strip_rows: Option<((u64, u64), usize)>,
}

type Typed = ((u64, usize), u64, Option<usize>);

/// It must never end up at another landmark than the one it is typed for.
pub struct Draft {
    /// The specimen: its set and its place there.
    of: (u64, usize),
    mark: usize,
    axis: usize,
    text: String,
    /// The field.
    place: Rect,
}

impl Draft {
    /// Whether something else than its field is pressed in this frame.
    pub fn is_left(&self, ui: &Ui) -> bool {
        ui.input(|i| {
            let at = i.pointer.interact_pos();
            i.pointer.any_pressed() && !at.is_some_and(|at| self.place.contains(at))
        })
    }
}

/// For a specimen in one of its versions.
type Expected = ((u64, usize, u64), Rc<Vec<Option<[f64; 2]>>>);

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
            frame: Region::default(),
            rest: None,
            ball: UNIT,
            bare: false,
            expected: None,
            camera: Camera::default(),
            perspective: false,
            pans: [Vec2::ZERO; 4],
            of: (0, 0),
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
            draft: None,
            refused: None,
            strip_rows: None,
        }
    }
}

/// The choices of the top bar: how many views of a model, whether what is farther away is smaller,
/// and what is shown.
const VIEWS: [&str; 2] = ["한 뷰", "네 뷰"];
const DEPTHS: [&str; 2] = ["직교", "원근"];
const CHECKS: [&str; 3] = ["곡선", "와이어프레임", "번호"];

const UNIT: Ball = Ball {
    centre: [0.0; 3],
    radius: 1.0,
    eye: 4.0,
};
const RAIL: f32 = 72.0;
const FOOT: f32 = 48.0;
/// How close to a landmark the pointer must be to mean it.
const REACH: f32 = 12.0;
/// Radius of a landmark, and of the ring around the one in hand with its rim.
const DOT: f32 = 4.5;
/// Radius of a landmark where there are four views.
pub const DOT_OF_FOUR: f32 = 3.75;
const RING: f32 = 12.0;
/// Rows of the list of landmarks.
const ROW: f32 = 28.0;
/// Rows of the list of curves.
const CURVE: f32 = 38.0;
/// Seconds that a photograph must lie still before the part in sight is read in full.
const STILL: f64 = 0.15;

impl App {
    pub fn editor(&mut self, ui: &mut Ui, all: Rect) {
        let (left, right) = sides(all, 0.25, 440.0);
        if self.state.set().entries.is_empty() {
            let (tools, rest) = all.split_left_right_at_x(all.left() + left);
            let (canvas, panel) = rest.split_left_right_at_x(rest.right() - right);
            side_panel(ui, tools, true);
            side_panel(ui, panel, false);
            draw::mount(ui.painter(), canvas, 0.0);
            say_on_mount(ui, canvas, "표본이 없습니다.");
            return;
        }
        self.editor_keys(ui);
        let now = (self.state.set().id, self.state.selected());
        if self.editor.of != now {
            self.editor.of = now;
            self.editor.hold = None;
            self.whole();
        }
        self.editor.aim = None;

        let left = if self.editor.strip { left } else { RAIL };
        let (tools, rest) = all.split_left_right_at_x(all.left() + left);
        let (middle, panel) = rest.split_left_right_at_x(rest.right() - right);
        let (canvas, foot) = middle.split_top_bottom_at_y(middle.bottom() - FOOT);
        // First what is worked on: its picture is made before the small ones of the strip.
        widgets::pane(ui, canvas, "canvas", |ui| {
            draw::mount(ui.painter(), canvas, 0.0);
            if self.state.set().solid() {
                self.model_canvas(ui, canvas);
            } else {
                self.photo_canvas(ui, canvas);
            }
        });
        widgets::pane(ui, tools, "tools", |ui| self.tools(ui, tools));
        widgets::pane(ui, foot, "foot", |ui| self.foot(ui, foot, canvas));
        widgets::pane(ui, panel, "panel", |ui| self.landmark_panel(ui, panel));
    }

    /// Shows all that is marked with a margin, or the whole photograph if that is nothing, and a
    /// specimen in space from its front.
    fn whole(&mut self) {
        let expected = self.expected();
        let bare = matches!(self.chosen_model(), Loaded::Nothing);
        let set = self.state.set();
        let entry = self.state.item();
        let look = &mut self.editor;
        look.bare = bare;
        look.map = None;
        look.pans = [Vec2::ZERO; 4];
        look.camera = Camera::default();
        if !set.solid() {
            // The places that are asked for next must be in sight as well.
            let mut all = entry.clone();
            for (mark, at) in all.landmarks.iter_mut().zip(expected.iter()) {
                if let (Mark::Open, Some([x, y])) = (*mark, at) {
                    *mark = Mark::At([*x, *y, 0.0]);
                }
            }
            look.frame = all.region(0.07).unwrap_or_else(|| all.extent());
            // Landmarks beside the picture need to be seen to be put right.
            let [low, high] = all.extent();
            let at = all.landmarks.iter().filter_map(|m| m.at());
            let at = at.map(|a| [a[0], a[1]]);
            let at: Vec<_> = at.chain(all.traces.iter().flatten().copied()).collect();
            let beside = |p: &[f64; 2]| (0..2).any(|k| p[k] < low[k] || p[k] > high[k]);
            if at.iter().any(beside)
                && let Some([from, to]) = around(&at, 0.07)
            {
                let [low, high] = look.frame;
                look.frame = [
                    [0, 1].map(|k| low[k].min(from[k])),
                    [0, 1].map(|k| high[k].max(to[k])),
                ];
            }
        } else if bare {
            let ball = sketch::ball(entry);
            look.ball = if ball.radius.is_normal() {
                ball
            } else {
                Ball {
                    centre: ball.centre,
                    ..UNIT
                }
            };
            look.camera = look.camera.turned(sketch::side(set, entry));
        }
    }

    /// Where the landmarks of the chosen specimen that are not placed should be. Found again
    /// after a change, but not in the middle of one.
    pub fn expected(&mut self) -> Rc<Vec<Option<[f64; 2]>>> {
        let item = self.state.selected();
        let now = (self.state.set().id, item, self.state.version(item));
        let count = self.state.item().landmarks.len();
        let holding = matches!(self.editor.hold, Some(Hold::Mark(..) | Hold::Point(..)));
        if let Some((of, known)) = &self.editor.expected
            && known.len() == count
            && (*of == now || (holding && (of.0, of.1) == (now.0, now.1)))
        {
            return known.clone();
        }
        let expected = Rc::new(self.state.expected());
        self.editor.expected = Some((now, expected.clone()));
        expected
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
        let (at, count) = (self.state.selected(), set.entries.len());
        if count == 0 {
            return;
        }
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

        let mut end = bar.right() - 16.0;
        let can = [self.state.can_undo(), self.state.can_redo()];
        if let Some(again) = widgets::undo_buttons(ui, pos2(end, y), can) {
            self.undo(again);
        }
        end -= 56.0;
        let set = self.state.set();
        let solid = set.solid();
        let (curved, wired) = (!set.curves.is_empty(), !set.edges.is_empty());
        let four = solid && self.editor.four;

        // The name before anything else, but a long one leaves room for where it is.
        let p = ui.painter();
        let count = format!("{} / {}", amount(at + 1), amount(count));
        let place = widgets::width(p, &count, regular(BODY)) + 12.0;
        let whole = widgets::width(p, &self.state.item().name, strong(BODY));
        let least = |end: f32| if end - x > place + 110.0 { place } else { 0.0 };
        let room = |end: f32| (end - x - 8.0 - least(end)).max(0.0);
        let views = [VIEWS, DEPTHS].map(|names| widgets::segmented_width(ui, &names) + 20.0);
        let checks = [(CHECKS[0], curved), (CHECKS[1], wired), (CHECKS[2], !four)];
        let checks = checks.iter().filter(|c| c.1);
        let checks: f32 = checks.map(|c| widgets::check_width(ui, c.0) + 18.0).sum();
        let others = 16.0 + checks + if solid { views.iter().sum() } else { 0.0 };
        // How the set is saved is left out as a whole before anything of the name is.
        let saving = self.saving_room(ui);
        if saving > 0.0 && whole <= room(end - saving - others) {
            self.show_saving(ui, pos2(end, y));
            end -= saving;
        }

        divider(end);
        end -= 16.0;
        let look = &mut self.editor;
        if solid {
            for (names, second) in [(VIEWS, &mut look.four), (DEPTHS, &mut look.perspective)] {
                let mut chosen = usize::from(*second);
                let width = widgets::segmented_width(ui, &names);
                widgets::segmented(ui, pos2(end - width, y), None, &names, &mut chosen);
                *second = chosen == 1;
                end -= width + 20.0;
            }
        }
        // Four views have no numbers anyway.
        for (name, on, used) in [
            (CHECKS[0], &mut look.curves, curved),
            (CHECKS[1], &mut look.wires, wired),
            (CHECKS[2], &mut look.numbers, !four),
        ] {
            if used {
                end -= widgets::check_width(ui, name);
                widgets::check(ui, pos2(end, y), name, on);
                end -= 18.0;
            }
        }

        let (least, room) = (least(end), room(end));
        let name = &self.state.item().name;
        let at_name = pos2(x, y);
        let font = strong(BODY);
        let r = widgets::name(ui, at_name, Align::Min, room, 1, name, font, t.text);
        x = r.right() + 12.0;
        if let Some(group) = self.sign_of(at, self.sorting()).filter(|_| whole <= room) {
            let font = if group.taxon {
                italic(BODY)
            } else {
                regular(BODY)
            };
            let wide = widgets::width(p, group.name, font.clone()) + 28.0;
            if x + wide + least <= end {
                draw::marker(p, group.sign, pos2(x + 5.0, y), 4.5, t, t.ground);
                let at = pos2(x + 16.0, y);
                text(p, at, Align::Min, group.name, font, t.text);
                x += wide;
            }
        }
        if self.state.set().entries.len() > 1 && (least > 0.0 || end - x > place) {
            text(p, pos2(x, y), Align::Min, count, regular(BODY), t.quiet);
        }
    }

    fn editor_keys(&mut self, ui: &Ui) {
        let taken = self.typing || self.keyboard.astray || self.holding(ui);
        if taken || ui.memory(|m| m.focused().is_some()) {
            return;
        }
        let pressed = |m, k| ui.input_mut(|i| i.count_and_consume_key(m, k));
        let (at, last) = (self.state.selected(), self.state.set().entries.len() - 1);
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
            if steps == 0 {
                continue;
            }
            let by = steps as f32 * vec2(x, y);
            let step = self.state.item().step();
            if !self.state.set().solid() {
                self.state
                    .nudge([step * f64::from(by.x), step * f64::from(by.y), 0.0]);
            } else if !matches!(self.chosen_model(), Loaded::Nothing) {
                self.nudge_on_model(mark, by);
            } else {
                let by = Vec3::new(by.x, -by.y, 0.0);
                let by = self.editor.camera.rotation.inverse() * by;
                self.state.nudge(by.to_array().map(|v| step * f64::from(v)));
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
            if tool == Tool::Curve && self.state.set().curves.is_empty() {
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
                        self.state.mark = self.state.item().next_open().or(self.state.mark);
                    }
                    Tool::Select => {}
                }
            }
        }
        if self.state.set().entries.len() > 1 {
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

    /// How many lines the names in the strip have: the same for all, or it would jump. A short
    /// name leaves room for 17/18 beside it.
    fn strip_rows(&mut self, p: &Painter, width: f32) -> usize {
        let set = self.state.set();
        let now = (set.id, self.state.words);
        if let Some((_, rows)) = self.editor.strip_rows.filter(|r| r.0 == now) {
            return rows;
        }
        let long = |name: &str| widgets::width(p, name, strong(BODY)) > width - 58.0;
        let rows = 1 + usize::from(set.entries.iter().any(|e| long(&e.name)));
        self.editor.strip_rows = Some((now, rows));
        rows
    }

    /// The specimens before and after this one.
    fn strip(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let count = self.state.set().entries.len();
        let photo = vec2(all.width() - 28.0, ((all.width() - 28.0) * 1.1).round());
        let rows = self.strip_rows(ui.painter(), photo.x);
        let height = photo.y + 6.0 + 20.0 * rows as f32 + 12.0;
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
            let first = ((viewport.top() - 12.0) / height).max(0.0) as usize;
            let last = ((viewport.bottom() / height).ceil() as usize).min(count);
            for i in first..last {
                let top = start + i as f32 * height;
                let min = pos2(all.left() + 12.0, top);
                let rect = Rect::from_min_size(min, vec2(photo.x, height - 12.0));
                let r = ui.interact(rect, ui.scope_id().with(("strip", i)), Sense::click());
                if r.clicked() {
                    self.state.choose(i);
                }
                let picture = Rect::from_min_size(rect.min, photo);
                self.miniature(ui, picture, ("strip", i), 4.0);
                self.seen.insert(format!("strip {i}"), picture);
                let entry = &self.state.set().entries[i];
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
                crate::library::missing(p, pos2(rect.right(), y), entry, t);
                let font = if on { strong(BODY) } else { regular(BODY) };
                let ink = if on { t.text } else { t.quiet };
                let width = rect.width();
                let widths = [width - crate::library::missing_width(p, entry), width];
                let at = pos2(rect.left(), y);
                let words = &entry.name;
                widgets::name_beside(ui, at, Align::Min, widths, rows, words, font, ink);
                widgets::describe(&r, Role::ListBoxOption, &entry.name, Some(on));
            }
        });
        self.editor.strip_at = (Some(now), shown.state.clamped_offset().y);
    }

    /// The photograph as it lies in the canvas before anyone has moved it.
    pub fn fitted(&self, canvas: Rect) -> Map {
        Map::fit(self.editor.frame, canvas, 1.0)
    }

    /// How large the photograph lies when it is shown at 100%: point for pixel, or without one as
    /// it fits into the window.
    fn natural(&self, canvas: Rect) -> f64 {
        if self.state.item().picture.is_some() {
            1.0
        } else {
            self.fitted(canvas).scale
        }
    }

    fn photo_canvas(&mut self, ui: &mut Ui, canvas: Rect) {
        let r = ui.interact(canvas, ui.scope_id().with("photo"), Sense::click_and_drag());
        let mut map = self.editor.map.unwrap_or_else(|| self.fitted(canvas));
        if let Some(at) = r.hover_pos()
            && let Some(factor) = zoom_wish(ui)
        {
            let natural = self.natural(canvas);
            let least = (0.1 * natural).min(0.5 * self.fitted(canvas).scale);
            let factor = (map.scale * f64::from(factor)).clamp(least, 40.0 * natural) / map.scale;
            map = map.zoomed(at, factor);
            self.editor.map = Some(map);
        }
        self.editor.over = None;
        self.photo_pointer(ui, &r, &mut map);

        let i = self.state.selected();
        let p = ui.painter().with_clip_rect(canvas);
        match self.photograph(&p, i, &map) {
            Loaded::Ready(()) => self.sharpened(ui, &p, i, &map),
            Loaded::Waiting => say_on_mount(ui, canvas, "불러오는 중"),
            Loaded::Nothing => {}
        }
        let expected = self.expected();
        if self.editor.aim.is_none()
            && let Some(m) = self.state.mark
            && let Some(mark) = self.state.item().landmarks.get(m)
        {
            let at = mark.at().map(|a| [a[0], a[1]]);
            self.editor.aim = at.or(expected[m]).map(Aim::Photo);
        }
        let look = &self.editor;
        let state = &self.state;
        let set = state.set();
        let entry = state.item();
        let dot = DOT * crowded(entry.landmarks.len());
        // Where nothing else is worked on, the rest steps back behind the outline.
        let outline = state.curve.filter(|c| set.curves[*c].closed);
        let mut rest = p.clone();
        if outline.is_some() {
            rest.set_opacity(0.4);
        }
        let mut crowd = Crowd::default();
        if look.curves {
            for (c, trace) in entry.traces.iter().enumerate() {
                if set.curves[c].closed || trace.is_empty() {
                    continue;
                }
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
        let spots: Vec<Option<Pos2>> = (entry.landmarks.iter().enumerate())
            .map(|(m, mark)| {
                let at = mark.at().map(|a| [a[0], a[1]]);
                // A point that is not there has no place, unless someone asks for it.
                let asked = *mark != Mark::Absent || state.mark == Some(m);
                at.or(expected[m].filter(|_| asked)).map(|a| map.to(a))
            })
            .collect();
        let placed = |m: usize| entry.landmarks[m].at().is_some();
        if look.wires {
            let there = |m: usize| spots[m].filter(|_| placed(m));
            let at: Vec<Option<Pos2>> = (0..spots.len()).map(there).collect();
            draw::wireframe(&rest, &set.edges, &at, 1.25, dot + 0.5, |_| true);
            if let Some(place) = middle_of_a_line(&set.edges, &at) {
                self.seen.insert("wire".to_owned(), place);
            }
        }
        for (m, spot) in spots.iter().enumerate() {
            let Some(at) = spot else { continue };
            if placed(m) {
                draw::small_dot(&rest, *at, DOT, LANDMARK_ON_MOUNT, dot / DOT);
            } else {
                draw::missing_on_mount(&rest, *at, 9.0);
            }
            let place = Rect::from_center_size(*at, Vec2::splat(24.0));
            self.seen.insert(format!("mark {m}"), place);
        }
        crowd.dots = spots;
        if let Some(c) = outline {
            let trace = map.all(&entry.traces[c]);
            let line = draw::smooth(&trace, true);
            for stroke in [
                Stroke::new(2.75, Color32::from_black_alpha(120)),
                Stroke::new(1.25, Color32::WHITE),
            ] {
                p.add(eframe::egui::Shape::closed_line(line.clone(), stroke));
            }
            if let Some(again) = state.outline_again(c) {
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

    /// The part in sight in all its pixels, if the photograph in memory has fewer than the file
    /// and than the screen. It is read when the photograph has come to rest; until then the last
    /// part stays.
    fn sharpened(&mut self, ui: &Ui, p: &Painter, i: usize, map: &Map) {
        let set = self.state.set();
        let Some(picture) = &set.entries[i].picture else {
            return;
        };
        let canvas = p.clip_rect();
        let pixels = canvas.size() * p.pixels_per_point();
        let dense = map.scale * f64::from(p.pixels_per_point());
        let kept = self.pictures.reduced(picture);
        if kept.is_none_or(|kept| dense < 1.05 * kept) {
            return;
        }
        if let Some(shown) = self.pictures.detail(set, i) {
            let [low, high] = shown.region;
            let place = Rect::from_min_max(map.to(low), map.to(high));
            // Zoomed out again the whole is just as sharp.
            draw::image(p, place, 0.0, shown.texture);
        }
        let now = ui.input(|i| i.time);
        let since = match self.editor.rest {
            Some((lay, since)) if lay == *map => since,
            _ => now,
        };
        self.editor.rest = Some((*map, since));
        if now - since < STILL {
            let left = std::time::Duration::from_secs_f64(STILL - (now - since));
            ui.ctx().request_repaint_after(left);
            return;
        }
        let edge = picture.size.map(|v| v as f64);
        let corner = |at: Pos2| {
            let at = map.from(at);
            [0, 1].map(|k| at[k].clamp(0.0, edge[k]))
        };
        let part = [corner(canvas.min), corner(canvas.max)];
        let most = [pixels.x, pixels.y].map(|v| v as usize);
        self.pictures.sharpen(set, i, part, most);
    }

    fn photo_pointer(&mut self, ui: &Ui, r: &Response, map: &mut Map) {
        let entry = self.state.item();
        let flat = |m: &Mark| m.at().map(|a| map.to([a[0], a[1]]));
        let marks: Vec<Option<Pos2>> = entry.landmarks.iter().map(flat).collect();
        let near_mark = |at: Pos2| nearest(&marks, at);
        let tool = self.state.tool;
        let pressed = ui.input(|i| i.pointer.press_origin());
        if r.drag_started_by(PointerButton::Primary)
            && let Some(at) = pressed
        {
            let hold = if tool == Tool::Curve {
                self.near_point(map, at)
                    .map(|(c, k, _)| Hold::Point(c, k, map.to(entry.traces[c][k]) - at))
            } else {
                near_mark(at).and_then(|m| Some(Hold::Mark(m, marks[m]? - at)))
            };
            let free = match hold {
                Some(Hold::Mark(m, _)) => {
                    self.take(Some(m), None);
                    self.state.grab()
                }
                Some(Hold::Point(c, ..)) => {
                    self.take(None, Some(c));
                    self.state.grab()
                }
                _ => true,
            };
            self.editor.hold = free.then(|| hold.unwrap_or(Hold::Ground));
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
            let placing = tool == Tool::Landmark && self.can_place();
            if placing && !over && self.editor.hold.is_none() {
                self.editor.aim = Some(Aim::Photo(map.from(at)));
            }
        }
        self.editor.map = self.editor.map.map(|_| *map);
    }

    /// The point of a curve under the pointer: which curve, which point, how far away.
    fn near_point(&self, map: &Map, at: Pos2) -> Option<(usize, usize, f32)> {
        let curves = &self.state.set().curves;
        let held = self.state.curve;
        let lines = self.state.item().traces.iter().enumerate();
        lines
            .filter(|(c, _)| !curves[*c].closed || held == Some(*c))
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

    /// Whether a click can place a landmark.
    fn can_place(&self) -> bool {
        let open = self.state.item().next_open().is_some() || !self.state.named();
        open && !self.state.fixed()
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
        let marks = &self.state.item().landmarks;
        let lines: Vec<[Pos2; 2]> = (self.state.set().edges.iter())
            .filter_map(|[a, b]| Some([(*crowd.dots.get(*a)?)?, (*crowd.dots.get(*b)?)?]))
            .collect();
        let bends: Vec<[Pos2; 2]> = (crowd.curves.iter())
            .flat_map(|c| c.windows(2).map(|w| [w[0], w[1]]))
            .collect();
        let mut written: Vec<Rect> = Vec::new();
        // The one in hand first: it is written in any case.
        let mut order: Vec<usize> = (0..crowd.dots.len()).filter(|m| front(*m)).collect();
        order.sort_by_key(|m| held != Some(*m));
        let dot = DOT * crowded(crowd.dots.len());
        for m in order {
            let Some(at) = crowd.dots[m] else { continue };
            let on = held == Some(m);
            let ringed = on && marks[m].at().is_some();
            if ringed {
                p.circle_stroke(at, 10.0, Stroke::new(4.0, DARK_ON_MOUNT));
                p.circle_stroke(at, 10.0, Stroke::new(2.0, Color32::WHITE));
            }
            let wanted = on || numbers || self.editor.over == Some(m);
            if !wanted || !p.clip_rect().expand(20.0).contains(at) {
                continue;
            }
            let short = self.state.landmark_name(m).0;
            let number = (m + 1).to_string();
            let words = if on && !short.is_empty() && short != number {
                format!("{number}  {short}")
            } else {
                number
            };
            let font = strong(SMALL);
            let size = vec2(widgets::width(p, &words, font.clone()) + 3.0, 12.0);
            let reach = if on { RING + 5.0 } else { dot + 4.5 };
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
            // Only what is close enough to matter for any of the places.
            let around = Rect::from_center_size(at, 2.0 * (size + Vec2::splat(reach + 8.0)));
            let close = |points: &[Pos2]| -> Vec<Pos2> {
                points
                    .iter()
                    .filter(|s| around.contains(**s))
                    .copied()
                    .collect()
            };
            let near = |lines: &[[Pos2; 2]]| -> Vec<[Pos2; 2]> {
                let touches = |l: &&[Pos2; 2]| Rect::from_two_pos(l[0], l[1]).intersects(around);
                lines.iter().filter(touches).copied().collect()
            };
            let others = crowd.dots.iter().enumerate().filter(|(j, _)| *j != m);
            let others: Vec<Pos2> = others.filter_map(|(_, s)| *s).collect();
            let (others, small) = (close(&others), close(&crowd.small));
            let (bends, wires) = (near(&bends), near(&lines));
            let taken: Vec<Rect> = (written.iter().copied())
                .filter(|w| w.intersects(around))
                .collect();
            let cost = |label: &Rect| {
                let own = label.distance_to_pos(at);
                let others = others.iter().map(|s| label.distance_to_pos(*s));
                let wrong = others.filter(|d| *d < (own + 1.0).max(dot + 2.0)).count()
                    + taken.iter().filter(|w| w.intersects(*label)).count();
                let small = small.iter();
                let small = small.filter(|s| label.distance_to_pos(**s) < 5.0).count();
                let crossed = |lines: &[[Pos2; 2]]| {
                    let crossed = lines.iter().filter(|l| draw::crosses(*label, l[0], l[1]));
                    crossed.count()
                };
                let outside = usize::from(!p.clip_rect().contains_rect(*label));
                WRONG * wrong as f32
                    + 60.0 * (small + crossed(&bends).min(2) + 5 * outside) as f32
                    + 15.0 * crossed(&wires) as f32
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
    pub fn views(&self, canvas: Rect) -> Vec<(Rect, Quat)> {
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

    /// How a view shows a specimen that lies like this.
    pub fn camera(&self, view: usize, side: Quat, ball: Ball) -> Camera {
        let look = &self.editor;
        Camera {
            pan: look.pans[view],
            eye: look.perspective.then_some(ball.eye as f32),
            ..look.camera
        }
        .turned(side)
    }

    /// The model of the chosen specimen.
    fn chosen_model(&mut self) -> Loaded<Arc<Solid>> {
        self.pictures.solid(self.state.set(), self.state.selected())
    }

    /// Where the chosen specimen lies in space. `None` while its model is not there.
    fn ball(&mut self) -> Option<Ball> {
        match self.chosen_model() {
            Loaded::Ready(solid) => Some(solid.ball),
            Loaded::Waiting => None,
            Loaded::Nothing => Some(self.editor.ball),
        }
    }

    fn model_canvas(&mut self, ui: &mut Ui, canvas: Rect) {
        let t = theme::of(ui.ctx());
        let solid = match self.chosen_model() {
            Loaded::Waiting => return say_on_mount(ui, canvas, "불러오는 중"),
            Loaded::Ready(solid) => {
                if self.editor.bare {
                    // It could not be opened until now.
                    self.whole();
                }
                Some(solid)
            }
            // Its landmarks alone can be looked at as well.
            Loaded::Nothing => {
                if !self.editor.bare {
                    // Only now it turns out that the file cannot be opened.
                    self.whole();
                }
                None
            }
        };
        let ball = solid.as_ref().map_or(self.editor.ball, |s| s.ball);
        let views = self.views(canvas);
        if views.len() > 1 {
            ui.painter().rect_filled(canvas, 0.0, t.ground);
        }
        self.editor.view = views[0].0.size();
        self.editor.over = None;
        let facing = self.facing(solid.as_deref());
        for (v, (rect, side)) in views.iter().enumerate() {
            let id = ui.scope_id().with(("view", v));
            let r = ui.interact(*rect, id, Sense::click_and_drag());
            self.model_pointer(ui, &r, v, *side, solid.as_deref(), &facing);
        }
        let four = self.editor.four;
        let facing = self.facing(solid.as_deref());
        let marks = self.state.item().landmarks.clone();
        let factor = crowded(marks.len());
        let dot = factor * if four { DOT_OF_FOUR } else { DOT };
        for (v, (rect, side)) in views.into_iter().enumerate() {
            let camera = self.camera(v, side, ball);
            self.seen.insert(format!("view {v}"), rect);
            let p = ui.painter().with_clip_rect(rect);
            let front = |m: usize| in_front(&camera, ball, &marks[m], facing.get(m));
            let place = |mark: &Mark| {
                let at = camera.project(ball.to_unit(mark.at()?), rect.size());
                Some(rect.min + at)
            };
            let dots: Vec<Option<Pos2>> = marks.iter().map(place).collect();
            if solid.is_some() {
                let item = self.state.selected();
                self.model(ui, rect, ("view", 0, v), item, camera, &marks, dot);
            } else {
                draw::mount(&p, rect, 0.0);
            }
            let edges = &self.state.set().edges;
            if self.editor.wires && !edges.is_empty() {
                for near in [false, true] {
                    let mut p = p.clone();
                    if !near {
                        p.set_opacity(0.3);
                    }
                    let wanted = |[a, b]: [usize; 2]| (front(a) && front(b)) == near;
                    draw::wireframe(&p, edges, &dots, 1.25, dot + 0.5, wanted);
                }
            }
            if solid.is_none() {
                for at in dots.iter().flatten() {
                    draw::small_dot(&p, *at, dot, LANDMARK_ON_MOUNT, 1.0);
                }
            }
            if v == 0 {
                if let Some(place) = middle_of_a_line(edges, &dots) {
                    self.seen.insert("wire".to_owned(), place);
                }
                for (m, at) in dots.iter().enumerate() {
                    if let Some(at) = at {
                        let place = Rect::from_center_size(*at, Vec2::splat(24.0));
                        self.seen.insert(format!("mark {m}"), place);
                    }
                }
            }
            let crowd = Crowd {
                dots,
                ..Crowd::default()
            };
            self.labels(&p, &crowd, front, self.editor.numbers && !four);
        }
    }

    /// Which way the surface faces at each landmark. Without one all face the viewer.
    fn facing(&mut self, solid: Option<&Solid>) -> Vec<Vec3> {
        let Some(solid) = solid else {
            return Vec::new();
        };
        let marks = &self.state.item().landmarks;
        let known = &mut self.editor.facing;
        known.resize(marks.len(), ([f64::NAN; 3], Vec3::Z));
        for (mark, known) in marks.iter().zip(known.iter_mut()) {
            if let Some(at) = mark.at()
                && known.0 != at
            {
                *known = (at, solid.normal_at(solid.ball.to_unit(at)));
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
        solid: Option<&Solid>,
        facing: &[Vec3],
    ) {
        let (rect, size) = (r.rect, r.rect.size());
        let ball = solid.map_or(self.editor.ball, |s| s.ball);
        let camera = self.camera(v, side, ball);
        if let Some(at) = r.hover_pos()
            && let Some(factor) = zoom_wish(ui)
        {
            self.zoom_model(factor, Some((v, at - rect.center())));
        }
        let marks = self.state.item().landmarks.iter().enumerate();
        let spots: Vec<Option<Pos2>> = marks
            .map(|(m, mark)| {
                let front = in_front(&camera, ball, mark, facing.get(m));
                let at = ball.to_unit(mark.at().filter(|_| front)?);
                Some(rect.min + camera.project(at, size))
            })
            .collect();
        let pick = |at: Pos2| camera.pick(&solid?.mesh, at - rect.min, size);
        if r.drag_started() {
            let at = ui.input(|i| i.pointer.press_origin());
            let mark = at
                .filter(|_| r.drag_started_by(PointerButton::Primary))
                .and_then(|at| nearest(&spots, at));
            self.editor.hold = match mark {
                Some(m) => {
                    self.take(Some(m), None);
                    self.state.grab().then_some(Hold::Mark(m, Vec2::ZERO))
                }
                None => Some(Hold::Ground),
            };
        }
        if r.dragged()
            && let Some(at) = r.interact_pointer_pos()
        {
            match self.editor.hold {
                Some(Hold::Mark(m, _)) => {
                    // Without a surface it stays as far from the viewer as it is.
                    let beside = || {
                        let from = self.state.item().landmarks.get(m)?.at()?;
                        let to = camera.beside(ball.to_unit(from), at - rect.min, size);
                        Some(to.to_array().map(f64::from))
                    };
                    let to = if solid.is_some() { pick(at) } else { beside() };
                    if let Some(to) = to {
                        self.state.drag_mark(m, ball.to_model(to));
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
                    self.state.place(ball.to_model(hit));
                }
                (mark, _) => self.take(mark, None),
            }
        }
        if let Some(at) = r.hover_pos() {
            self.editor.over = nearest(&spots, at);
            let over = self.editor.over.is_some();
            let placing = solid.is_some() && self.state.tool == Tool::Landmark && self.can_place();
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
                .and_then(|m| self.state.item().landmarks.get(m)?.at());
            if let Some(at) = held {
                let camera = self.camera(v, side, ball);
                let at = camera.project(ball.to_unit(at), size);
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
        let at = self.state.item().landmarks.get(mark).and_then(|m| m.at());
        let (Some(solid), Some(at)) = (self.chosen_model().ready(), at) else {
            return;
        };
        let camera = self.camera(0, Quat::IDENTITY, solid.ball);
        let to = camera.project(solid.ball.to_unit(at), size) + by;
        // Along the edge of the model a step can lead beside it: then a little further in.
        let inwards = (size / 2.0 + camera.pan - to).normalized();
        let hit = (0..8)
            .find_map(|k| camera.pick(&solid.mesh, to + 0.5 * k as f32 * inwards, size))
            .map(|hit| solid.ball.to_model(hit));
        if let Some(hit) = hit {
            self.state.nudge([0, 1, 2].map(|k| hit[k] - at[k]));
        }
    }

    /// What to do next on the left, how the picture is shown on the right.
    fn foot(&mut self, ui: &mut Ui, all: Rect, canvas: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.side);
        let y = all.center().y;
        let solid = self.state.set().solid();
        let map = self.editor.map.unwrap_or_else(|| self.fitted(canvas));
        let entry = self.state.item();
        let pictured = entry.picture.is_some();
        // The unit of a model is that of its file.
        let real = entry.pixels_per_mm.filter(|_| !solid);
        let real = real.filter(|s| s.is_finite() && *s > 0.0);
        // Points of the window for one unit of the data, and the size that counts as 100 %.
        let (scale, percent) = if solid {
            let unit = self.ball().map_or(1.0, |b| b.radius);
            let half = f64::from(canvas.size().min_elem()) / 2.0;
            let half = if self.editor.four { half / 2.0 } else { half };
            let zoom = f64::from(self.editor.camera.zoom);
            (zoom * half / unit, zoom / f64::from(Camera::default().zoom))
        } else {
            let percent = map.scale / self.natural(canvas);
            (map.scale * real.unwrap_or(1.0), percent)
        };

        let mut x = all.right() - PAD;
        let mut factor = None;
        let name = if solid {
            "처음 방향으로"
        } else {
            "창에 맞춤"
        };
        let whole = widgets::icon_button(ui, pos2(x - 8.0, y), Icon::Fit, name, true);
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
            let nothing = !pictured && self.state.set().unit == Unit::Nothing;
            let words = match (real, nothing) {
                (Some(_), _) => [format!("{number} mm"), number],
                (None, false) => [format!("{number} px"), number],
                (None, true) => [format!("{number} (단위 없음)"), number],
            };
            // In perspective every depth has a scale of its own. The room stays free, or the words
            // on the left would change with the view.
            let shown = !(solid && self.editor.perspective);
            let mut p = ui.painter().clone();
            if !shown {
                p.set_invisible();
            }
            // What to do next needs more room than the unit.
            let words = &words[usize::from(nothing && all.width() < 640.0)];
            let r = text(&p, pos2(x, y), Align::Max, words, regular(SMALL), t.quiet);
            let end = r.left() - 8.0;
            let start = end - (length * scale) as f32;
            let stroke = Stroke::new(1.5, t.text);
            p.hline(start..=end, y, stroke);
            for x in [start, end] {
                p.vline(x, y - 4.0..=y + 4.0, stroke);
            }
            if shown {
                let place = r.with_min_x(start - 1.0);
                self.seen.insert("scale".to_owned(), place);
            }
            x = start - 16.0;
        }
        self.next_step(ui, all.with_max_x(x).with_min_x(all.left() + PAD));
    }

    fn next_step(&mut self, ui: &Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let at = all.left_center();
        let write = |words: &str, ink| {
            text_within(p, at, Align::Min, all.width(), words, regular(BODY), ink);
        };
        let say = |words: &[&str]| {
            let words = widgets::fitting(p, all.width(), &regular(BODY), words);
            write(words, t.quiet);
        };
        let set = self.state.set();
        let entry = self.state.item();
        if let Some(why) = self.state.refused_at(Place::Landmarks) {
            return write(widgets::reason(p, all.width(), why), t.alert);
        }
        if let Some(why) = self.problem(self.state.selected()) {
            return write(&why, t.alert);
        }
        if self.state.tool == Tool::Curve {
            let closed = self.state.curve.is_some_and(|c| set.curves[c].closed);
            return say(if closed {
                &[
                    "흰 선은 찍은 윤곽, 파란 선은 하모닉으로 복원한 윤곽입니다",
                    "흰 선은 찍은 윤곽, 파란 선은 복원한 윤곽",
                    "파란 선은 복원한 윤곽",
                ]
            } else {
                &["흰 점을 끌어 곡선을 고치세요"]
            });
        }
        if set.solid() && entry.model.is_none() {
            return say(&["모델이 없어 새로 찍을 수 없습니다"]);
        }
        if !self.state.named() {
            return say(if set.solid() {
                &[
                    "모델을 눌러 찍으세요. 끌면 돌아갑니다.",
                    "모델을 눌러 찍으세요",
                ]
            } else {
                &["사진을 눌러 찍으세요"]
            });
        }
        let unplaced = |m: &usize| entry.landmarks.get(*m).is_some_and(|m| m.at().is_none());
        let Some(m) = self.state.mark.filter(unplaced).or(entry.next_open()) else {
            let absent = entry.absent().len();
            return if absent > 0 {
                say(&[&format!(
                    "{}개를 찍었고 {absent}개는 없는 점입니다",
                    entry.placed()
                )])
            } else {
                say(&["랜드마크를 모두 찍었습니다"])
            };
        };
        let absent = entry.landmarks[m] == Mark::Absent;
        let label = if absent {
            "다시 찍기"
        } else {
            "없는 점으로 두기"
        };
        let width = widgets::button_width(ui, label);
        let name = self.state.landmark_name(m).1;
        draw::empty_ring(p, at + vec2(6.0, 0.0), t.alert);
        let at = at + vec2(20.0, 0.0);
        let words = self.numbered(m);
        let room = (all.right() - at.x - width - 16.0).max(0.0);
        let font = strong(BODY);
        let r = widgets::name(ui, at, Align::Min, room, 1, &words, font, t.text);
        let mut end = r.right();
        let hint = match (absent, set.solid()) {
            (true, _) => "없는 점",
            (false, true) => "모델을 눌러 찍으세요",
            (false, false) if entry.picture.is_some() => "사진을 눌러 찍으세요",
            (false, false) => "그림을 눌러 찍으세요",
        };
        // What to do comes before the full name, which also stands in the panel.
        let room = all.right() - end - width - 16.0;
        let wide = |words: &str| widgets::width(p, words, regular(BODY)) + 12.0;
        let both = wide(name) + wide(hint) <= room;
        for (words, ink, fits) in [
            (name, t.text, both),
            (hint, t.quiet, both || wide(hint) <= room),
        ] {
            if fits && !words.is_empty() {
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
        let curves = self.state.set().curves.len();
        // Few enough to leave some of the landmarks.
        let most = (((all.height() - 460.0) / CURVE).floor()).clamp(3.0, 8.0) as usize;
        let foot = match curves {
            0 => 0.0,
            n => 58.0 + CURVE * n.min(most) as f32,
        };
        // The magnifier takes what is left beside whole rows of the list.
        let least = (0.2 * all.height()).clamp(136.0, 280.0);
        let room = all.height() - foot - held - HEADING;
        let rows = ((room - least) / ROW).floor().max(1.0);
        let glass = if self.state.item().landmarks.len() as f32 >= rows {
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

    /// Decimals of coordinates: tenths of a pixel, or what the size of the specimen asks for.
    fn decimals(&mut self) -> usize {
        if self.state.set().solid() {
            return self.ball().map_or(3, |b| b.decimals());
        }
        let entry = self.state.item();
        if entry.picture.is_some() || self.state.set().unit != Unit::Nothing {
            1
        } else {
            widgets::decimals(entry.step())
        }
    }

    /// Whether the numbers of a model are so long that their fields need a row each.
    fn stacked_fields(&mut self, ui: &Ui, width: f32) -> bool {
        if !self.state.set().solid() {
            return false;
        }
        let decimals = self.decimals();
        let Some(ball) = self.ball() else {
            return false;
        };
        let ends = |k: usize| [-1.0, 1.0].map(|s| ball.centre[k] + s * ball.radius);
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
        let marks = self.state.item().landmarks.clone();
        let factor = crowded(marks.len());
        match self.editor.aim {
            None => {
                return say_on_mount(
                    ui,
                    glass,
                    if self.state.tool == Tool::Curve {
                        "끌고 있는 점이 여기에 크게 보입니다"
                    } else {
                        "고른 랜드마크가 여기에 크게 보입니다"
                    },
                );
            }
            Some(Aim::Photo(at)) => {
                let entry = self.state.item();
                let pictured = entry.picture.is_some();
                // Without pixels as large as 100 of the steps that the arrow keys make.
                let natural = if pictured { 1.0 } else { 0.4 / entry.step() };
                let scale = self.editor.map.map_or(1.2 * natural, |m| m.scale);
                let mut map = Map {
                    scale: (2.5 * scale).clamp(4.0 * natural, 60.0 * natural),
                    origin: Pos2::ZERO,
                    down: 1.0,
                };
                map.origin = glass.center() - map.to(at).to_vec2();
                if pictured {
                    let i = self.state.selected();
                    self.photograph(&p, i, &map);
                } else {
                    // The lines are all there is to aim at.
                    crate::library::draw_work(&p, &self.state, &map, 1.5);
                }
                for mark in marks.iter().filter_map(|m| m.at()) {
                    let spot = map.to([mark[0], mark[1]]);
                    if glass.contains(spot) && spot.distance(glass.center()) > 12.0 {
                        draw::small_dot(&p, spot, 4.0, LANDMARK_ON_MOUNT, factor);
                    }
                }
            }
            Some(Aim::Model(v, at, size)) => {
                const LARGER: f32 = 4.0;
                let side = self
                    .views(Rect::from_min_size(Pos2::ZERO, size))
                    .get(v)
                    .map_or(Quat::IDENTITY, |v| v.1);
                let ball = self.ball().unwrap_or(self.editor.ball);
                let mut camera = self.camera(v, side, ball);
                camera.pan = LARGER * (camera.pan - (at - size / 2.0));
                camera.zoom *= LARGER * size.min_elem() / glass.size().min_elem();
                let item = self.state.selected();
                if !self.model(ui, glass, ("glass", 0, 0), item, camera, &[], 1.0) {
                    let at = marks.iter().map(|m| {
                        let at = camera.project(ball.to_unit(m.at()?), glass.size());
                        Some(glass.min + at)
                    });
                    let at: Vec<Option<Pos2>> = at.collect();
                    draw::wireframe(&p, &self.state.set().edges, &at, 1.5, 3.75, |_| true);
                    for at in at.iter().flatten().filter(|at| glass.contains(**at)) {
                        if at.distance(glass.center()) > 12.0 {
                            draw::small_dot(&p, *at, 4.0, LANDMARK_ON_MOUNT, factor);
                        }
                    }
                }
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

    /// Number and short name of a landmark, or the word and the number if it has no name at all.
    fn numbered(&self, mark: usize) -> String {
        match self.state.landmark_name(mark) {
            ("", "") => crate::state::numbered(mark),
            (short, _) => format!("{} {short}", mark + 1),
        }
    }

    /// The landmark in hand and its coordinates.
    fn held_mark(&mut self, ui: &mut Ui, all: Rect, stacked: bool) {
        let t = theme::of(ui.ctx());
        let inner = all.shrink2(vec2(PAD, 0.0));
        let y = all.top() + 24.0;
        let entry = self.state.item();
        let held = self.state.mark.filter(|m| *m < entry.landmarks.len());
        let mark = held.map(|m| entry.landmarks[m]);
        let of = (self.state.set().id, self.state.selected());
        let now = (of, self.state.version(of.1), held);
        self.editor.refused.take_if(|r| r.0 != now);
        let p = ui.painter();
        let at = pos2(inner.left(), y);
        let mut remove = None;
        if let Some(m) = held {
            let placed = mark.is_some_and(|m| m.at().is_some());
            let end = inner.right() - if placed { 64.0 } else { 0.0 };
            let name = self.state.landmark_name(m).1;
            let words = self.numbered(m);
            let font = strong(HEAD);
            let r = widgets::name(ui, at, Align::Min, end - at.x, 1, &words, font, t.text);
            let at = pos2(r.right() + 8.0, y);
            let room = (end - at.x).max(0.0);
            if let Some((_, why)) = &self.editor.refused {
                let r = pos2(inner.left(), y);
                p.rect_filled(
                    Rect::from_min_max(r - vec2(0.0, 14.0), pos2(end, y + 14.0)),
                    0.0,
                    t.side,
                );
                text_within(p, r, Align::Min, end - r.x, why, regular(BODY), t.alert);
            } else if room > 40.0 {
                widgets::name(ui, at, Align::Min, room, 1, name, regular(BODY), t.quiet);
            }
            if placed {
                let min = pos2(inner.right() - 56.0, y - 14.0);
                let rect = Rect::from_min_size(min, vec2(56.0, 28.0));
                let r = widgets::button(ui, rect, "지우기", Kind::Plain);
                let r = r.on_hover_text("찍은 자리를 지웁니다 (Delete)");
                remove = r.clicked().then_some(m);
            }
        } else if let Some(c) = self.state.curve {
            let words = match entry.traces.get(c).map_or(0, Vec::len) {
                0 => ", 찍은 것이 없습니다".to_owned(),
                n => format!(", 점 {n}개"),
            };
            let font = regular(BODY);
            let room = inner.width() - widgets::width(p, &words, font.clone());
            let name = &self.state.set().curves[c].name;
            let r = widgets::name(ui, at, Align::Min, room, 1, name, font.clone(), t.quiet);
            text(p, pos2(r.right(), y), Align::Min, words, font, t.quiet);
        } else {
            let words = "고른 랜드마크가 없습니다";
            text(p, at, Align::Min, words, regular(BODY), t.quiet);
        }

        let decimals = self.decimals();
        let names = self.directions();
        let gap = 8.0;
        let count = if stacked { 1.0 } else { names.len() as f32 };
        let width = (inner.width() - gap * (count - 1.0)) / count;
        let at = mark.and_then(|m| m.at());
        let open = !self.state.fixed();
        for (k, name) in names.iter().enumerate() {
            let shift = if stacked {
                vec2(0.0, k as f32 * 36.0)
            } else {
                vec2(k as f32 * (width + gap), 0.0)
            };
            let min = pos2(inner.left(), all.top() + 46.0) + shift;
            let rect = Rect::from_min_size(min, vec2(width, widgets::CONTROL));
            let own = |d: &mut Draft| (d.of, Some(d.mark), d.axis) == (of, held, k);
            let mut draft = self.editor.draft.take_if(own).map(|d| d.text);
            let shown = at.map(|a| a[k]);
            let typed = widgets::number(ui, rect, name, &mut draft, shown, decimals, open);
            self.seen.insert(format!("field {name}"), rect);
            if let (Some(text), Some(mark)) = (draft, held) {
                self.editor.draft = Some(Draft {
                    of,
                    mark,
                    axis: k,
                    text,
                    place: rect,
                });
            }
            if let (Some(value), Some(m)) = (typed, held) {
                self.type_in(m, k, value);
            }
            // The field does not open, but says why.
            let id = ui.scope_id().with(("closed", k));
            if !open && at.is_some() && ui.interact(rect, id, Sense::click()).clicked() {
                self.state.allows(Place::Landmarks);
            }
        }
        // Of a landmark that is no longer in hand.
        self.editor
            .draft
            .take_if(|d| (d.of, Some(d.mark)) != (of, held));
        if let Some(m) = remove {
            self.state.remove_mark(m);
        }
    }

    /// Gives a landmark of the chosen specimen a coordinate that was typed, if it can be there.
    fn type_in(&mut self, mark: usize, axis: usize, value: f64) {
        let Some(mut at) = (self.state.item().landmarks.get(mark)).and_then(|m| m.at()) else {
            return;
        };
        at[axis] = value;
        let accepted = self.state.accepts(axis, value);
        let most = self.state.limit(axis).filter(|_| !accepted);
        let item = self.state.selected();
        let of = (self.state.set().id, item);
        let now = (of, self.state.version(item), Some(mark));
        let name = self.directions()[axis];
        self.editor.refused = most.map(|most| (now, format!("{name}는 0부터 {most}까지입니다")));
        if accepted {
            self.state.move_mark(mark, at);
        }
    }

    /// Takes over a coordinate that is still being typed, as if something else had been pressed.
    pub fn settle_number(&mut self) {
        let Some(draft) = self.editor.draft.take() else {
            return;
        };
        if draft.of != (self.state.set().id, self.state.selected()) {
            return;
        }
        let mark = self.state.item().landmarks.get(draft.mark);
        let Some(at) = mark.and_then(|m| m.at()) else {
            return;
        };
        let decimals = self.decimals();
        let before = Some(at[draft.axis]);
        if let Some(value) = widgets::typed_number(&draft.text, before, decimals) {
            self.type_in(draft.mark, draft.axis, value);
        }
    }

    /// Names of the coordinates.
    fn directions(&self) -> &'static [&'static str] {
        if self.state.set().solid() {
            &["x", "y", "z"]
        } else {
            &["x", "y"]
        }
    }

    fn mark_list(&mut self, ui: &mut Ui, all: Rect, heading: f32) {
        let t = theme::of(ui.ctx());
        let marks = self.state.item().landmarks.clone();
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let decimals = self.decimals();
        let p = ui.painter();
        // As wide as the longest number: one of the two at the ends.
        let ends = marks.iter().filter_map(|m| m.at()).flatten();
        let ends = [f64::min, f64::max].map(|pick| ends.clone().fold(0.0, pick));
        let longest = ends
            .map(|v| widgets::width(p, &widgets::decimal(v, decimals), regular(BODY)))
            .into_iter()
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
        let entry = self.state.item();
        let ink = if entry.complete() { t.quiet } else { t.alert };
        let words = if self.state.named() {
            format!("{}/{}", entry.placed(), marks.len())
        } else {
            entry.placed().to_string()
        };
        let at = pos2(r.right() + 8.0, y + 1.0);
        text(p, at, Align::Min, words, regular(BODY), ink);
        for (k, name) in names.iter().rev().enumerate() {
            let at = pos2(right - k as f32 * wide, y + 1.0);
            text(p, at, Align::Max, *name, regular(SMALL), t.quiet);
        }
        let body = all.with_min_y(all.top() + heading);
        p.hline(all.x_range(), body.top() - 0.5, Stroke::new(1.0, t.line));

        let target = entry.next_open();
        let held = self.state.mark;
        let digits = widgets::width(p, &marks.len().to_string(), regular(BODY)).max(18.0);
        let (before, offset) = self.editor.listed;
        let mut scroll = ScrollArea::vertical().id_salt("marks").auto_shrink(false);
        if let Some(m) = held.filter(|_| before != held) {
            let offset = widgets::reveal(offset, body.height(), ROW, m);
            scroll = scroll.vertical_scroll_offset(offset);
        }
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        let shown = scroll.show_rows(&mut child, ROW, marks.len(), |ui, rows| {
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
                let at = pos2(left + digits, y);
                text(p, at, Align::Max, &number, regular(BODY), soft);
                let mut end = right;
                if let Some(at) = marks[m].at() {
                    for (k, value) in at[..names.len()].iter().enumerate().rev() {
                        let words = widgets::decimal(*value, decimals);
                        let x = right - (names.len() - 1 - k) as f32 * wide;
                        text(p, pos2(x, y), Align::Max, words, regular(BODY), ink);
                    }
                    end -= names.len() as f32 * wide - 4.0;
                } else {
                    let absent = marks[m] == Mark::Absent;
                    let (words, color) = match (absent, target == Some(m)) {
                        (true, _) => ("없는 점", soft),
                        (false, true) => ("찍을 차례", if on { t.on_hand } else { t.alert }),
                        (false, false) => ("안 찍음", if on { t.on_hand } else { t.alert }),
                    };
                    let r = text(p, pos2(end, y), Align::Max, words, regular(BODY), color);
                    end = r.left() - 12.0;
                    if !absent {
                        draw::empty_ring(p, pos2(end, y), color);
                        end -= 12.0;
                    }
                }
                let (short, name) = self.state.landmark_name(m);
                let at = pos2(left + digits + 10.0, y);
                let room = end - 8.0 - at.x;
                let font = strong(BODY);
                let code = widgets::name(ui, at, Align::Min, room, 1, short, font, ink);
                let at = if short.is_empty() {
                    at
                } else {
                    pos2((code.right() + 8.0).max(at.x + 36.0), y)
                };
                // Cut off names say nothing; the one in hand stands above the list.
                if end - at.x > widgets::width(p, name, regular(BODY)) {
                    text(p, at, Align::Min, name, regular(BODY), soft);
                }
                widgets::describe(&r, Role::ListBoxOption, &number, Some(on));
            }
        });
        self.editor.listed = (held, shown.state.clamped_offset().y);
        if marks.is_empty() {
            let at = pos2(left, body.top() + 12.0);
            let words = "랜드마크를 정하지 않은 자료입니다.";
            let below = note(ui, at, right - left, words, t.text) + 8.0;
            let entry = self.state.item();
            let words = match (&entry.picture, &entry.model) {
                (_, Some(_)) if !self.editor.bare => "모델을 누르면 찍은 자리가 여기에 적힙니다.",
                (Some(_), None) => "사진을 누르면 찍은 자리가 여기에 적힙니다.",
                _ => "",
            };
            note(ui, at + vec2(0.0, below), right - left, words, t.quiet);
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
        let body = all.with_min_y(all.top() + 46.0);
        let count = self.state.set().curves.len();
        let mut child = ui.new_child(UiBuilder::new().max_rect(body));
        ScrollArea::vertical()
            .id_salt("curves")
            .auto_shrink(false)
            .show_rows(&mut child, CURVE, count, |ui, rows| {
                for c in rows {
                    let size = vec2(all.width(), CURVE);
                    let (row, _) = ui.allocate_exact_size(size, Sense::hover());
                    self.curve_row(ui, row, c);
                }
            });
    }

    fn curve_row(&mut self, ui: &Ui, row: Rect, c: usize) {
        let t = theme::of(ui.ctx());
        let (left, right) = (row.left() + PAD, row.right() - PAD);
        let top = row.top();
        let back = Rect::from_x_y_ranges(row.left() + 8.0..=right - 100.0, top..=top + 32.0);
        let r = ui.interact(back, ui.scope_id().with(("curve", c)), Sense::click());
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
        let curve = &self.state.set().curves[c];
        let (closed, count) = (curve.closed, curve.count);
        widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
        widgets::describe(&r, Role::ListBoxOption, &curve.name, Some(on));
        let y = back.center().y;
        let traced = !self.state.item().traces[c].is_empty();
        let mut end = back.right() - 8.0;
        let (what, ink) = match (traced, closed) {
            (false, _) => ("안 찍음", t.alert),
            (true, true) => ("하모닉", t.quiet),
            (true, false) => ("", t.quiet),
        };
        if !what.is_empty() {
            let ink = if on { t.on_hand } else { ink };
            let r = text(p, pos2(end, y), Align::Max, what, regular(SMALL), ink);
            end = r.left() - 8.0;
        }
        let ink = match (on, traced) {
            (true, _) => t.on_hand,
            (false, true) => t.text,
            (false, false) => t.quiet,
        };
        let font = regular(BODY);
        let at = pos2(left, y);
        widgets::name(ui, at, Align::Min, end - left, 1, &curve.name, font, ink);
        let rect = Rect::from_min_size(pos2(right - 92.0, top + 1.0), vec2(92.0, 30.0));
        if closed {
            widgets::stepper(ui, rect, "하모닉", &mut self.state.harmonics, (1, 40));
        } else {
            let label = format!("{} 준랜드마크", curve.name);
            let mut now = self.state.semi(c);
            widgets::stepper(ui, rect, &label, &mut now, (2, count.max(60)));
            self.state.set_semi(c, now);
        }
        self.seen.insert(format!("stepper {c}"), rect);
        let more = rect.with_min_x(rect.right() - 28.0);
        self.seen.insert(format!("more {c}"), more);
    }
}

/// How much smaller landmarks are drawn if there are many. Here they still have to be taken
/// hold of.
fn crowded(count: usize) -> f32 {
    draw::crowded(count).max(0.6)
}

fn say_on_mount(ui: &Ui, rect: Rect, words: &str) {
    let ink = Color32::from_gray(236);
    let p = ui.painter();
    text(p, rect.center(), Align::Center, words, regular(BODY), ink);
}

/// A place on a line of the wireframe, for the self-test.
fn middle_of_a_line(edges: &[[usize; 2]], at: &[Option<Pos2>]) -> Option<Rect> {
    let ends = |e: &[usize; 2]| Some((at[e[0]]?, at[e[1]]?));
    let long = |(a, b): &(Pos2, Pos2)| a.distance(*b) > 40.0;
    let (a, b) = edges.iter().filter_map(ends).find(long)?;
    Some(Rect::from_center_size(a.lerp(b, 0.5), Vec2::splat(8.0)))
}

/// Whether a landmark is on the side of the model that the viewer sees, if the surface faces
/// this way there. Landmarks on the very edge count as seen, and so does everything without a
/// surface.
fn in_front(camera: &Camera, ball: Ball, mark: &Mark, normal: Option<&Vec3>) -> bool {
    let (Some(normal), Some(at)) = (normal, mark.at()) else {
        return true;
    };
    let viewer = camera.viewer(ball.to_unit(at));
    (camera.rotation * *normal).dot(viewer) > -0.5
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_landmark_is_hidden_if_the_surface_turns_away_from_the_eye() {
        let rotation = Quat::from_rotation_y(0.8) * Quat::from_rotation_x(-0.5);
        let ball = Ball { eye: 2.4, ..UNIT };
        // Far to the right, where the eye looks at it from the left.
        let mark = Mark::At(
            (rotation.inverse() * (0.9 * Vec3::X))
                .to_array()
                .map(f64::from),
        );
        for (faces, flat, near) in [
            (Vec3::Z, true, true),
            (-Vec3::Z, false, false),
            (Vec3::new(0.9, 0.0, -0.436), true, false),
            (Vec3::new(-0.8, 0.0, -0.6), false, true),
        ] {
            let normal = rotation.inverse() * faces;
            for (eye, expected) in [(None, flat), (Some(2.4), near)] {
                let camera = Camera {
                    rotation,
                    eye,
                    ..Camera::default()
                };
                let found = in_front(&camera, ball, &mark, Some(&normal));
                assert_eq!(found, expected, "{faces:?} from {eye:?}");
                assert!(in_front(&camera, ball, &mark, None));
            }
        }
    }
}
