//! The few controls the screens are made of. Each is drawn into a rectangle the screen chooses.

use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    self, Align, Color32, Context, FontId, Frame, Id, Margin, Painter, Pos2, Rect, Response, Role,
    Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use crate::theme::{self, BODY, DARK_ON_MOUNT, regular, strong};

/// Height of buttons, fields and choices.
pub const CONTROL: f32 = 32.0;

/// One line of text whose letters are centred on `at.y`, whatever the font: the three fonts
/// have different ascents. Returns where it is.
pub fn text(
    p: &Painter,
    at: Pos2,
    align: Align,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> Rect {
    text_within(p, at, align, f32::INFINITY, text, font, color)
}

/// The same, cut off with an ellipsis if it is wider than `width`.
pub fn text_within(
    p: &Painter,
    at: Pos2,
    align: Align,
    width: f32,
    text: impl Into<String>,
    font: FontId,
    color: Color32,
) -> Rect {
    let (pos, galley) = place(p, at, align, width, text.into(), font, color);
    let rect = Rect::from_min_size(pos, galley.size());
    p.galley(pos, galley, color);
    rect
}

/// The first of several wordings that fits, or else the last: what matters least is left out as a
/// whole instead of being cut off in the middle.
pub fn fitting<'a>(p: &Painter, width_there: f32, font: &FontId, words: &[&'a str]) -> &'a str {
    let fits = |w: &&&str| width(p, w, font.clone()) <= width_there;
    let last = words.last().copied().unwrap_or_default();
    words.iter().find(fits).copied().unwrap_or(last)
}

/// Text on a specimen: with a rim, so that it needs no plate behind it.
pub fn rimmed(p: &Painter, at: Pos2, align: Align, text: &str, font: FontId) -> Rect {
    let (pos, galley) = place(
        p,
        at,
        align,
        f32::INFINITY,
        text.into(),
        font,
        Color32::WHITE,
    );
    for i in 0..12 {
        let shift = 1.5 * Vec2::angled(std::f32::consts::TAU * i as f32 / 12.0);
        p.galley_with_override_text_color(pos + shift, galley.clone(), DARK_ON_MOUNT);
    }
    let rect = Rect::from_min_size(pos, galley.size());
    p.galley(pos, galley, Color32::WHITE);
    rect
}

fn place(
    p: &Painter,
    at: Pos2,
    align: Align,
    width: f32,
    text: String,
    font: FontId,
    color: Color32,
) -> (Pos2, std::sync::Arc<egui::Galley>) {
    let size = font.size;
    // A name without a space can only be cut within a word.
    let break_anywhere = !text.trim().contains(' ');
    let mut job = LayoutJob::simple_singleline(text, font, color);
    job.wrap = TextWrapping {
        max_width: width,
        max_rows: 1,
        break_anywhere,
        overflow_character: Some('…'),
    };
    let galley = p.layout_job(job);
    let baseline = galley.rows.first().map_or(0.0, |row| {
        row.pos.y + row.glyphs.first().map_or(0.0, |g| g.pos.y)
    });
    let scale = p.pixels_per_point();
    let pixel = |v: f32| (v * scale).round() / scale;
    let x = at.x - align.to_factor() * galley.size().x;
    (pos2(pixel(x), pixel(at.y + 0.34 * size) - baseline), galley)
}

pub fn width(p: &Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// A part of the window with its own identity for the controls in it.
pub fn pane<R>(ui: &mut Ui, rect: Rect, name: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .id_salt(name)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    child.shrink_clip_rect(rect);
    add(&mut child)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// The one thing to do next on a screen.
    Primary,
    Plain,
}

pub fn button(ui: &Ui, rect: Rect, label: &str, kind: Kind) -> Response {
    let t = theme::of(ui.ctx());
    let r = ui.interact(rect, ui.scope_id().with(label), Sense::click());
    let (fill, ink) = match kind {
        Kind::Primary if r.hovered() => (t.hand.gamma_multiply(0.88), t.on_hand),
        Kind::Primary => (t.hand, t.on_hand),
        Kind::Plain if r.hovered() => (t.hover, t.text),
        Kind::Plain => (t.raised, t.text),
    };
    let p = ui.painter();
    p.rect_filled(rect, 6.0, fill);
    if kind == Kind::Plain {
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, t.line), StrokeKind::Inside);
    }
    let font = if kind == Kind::Primary {
        strong(BODY)
    } else {
        regular(BODY)
    };
    text(p, rect.center(), Align::Center, label, font, ink);
    focus_ring(ui, &r, rect, 6.0);
    describe(&r, Role::Button, label, None);
    r
}

pub fn button_width(ui: &Ui, label: &str) -> f32 {
    width(ui.painter(), label, regular(BODY)) + 24.0
}

pub fn icon_button(ui: &Ui, center: Pos2, icon: Icon, tip: &str, enabled: bool) -> Response {
    let t = theme::of(ui.ctx());
    let rect = Rect::from_center_size(center, Vec2::splat(CONTROL));
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let r = ui.interact(rect, ui.scope_id().with(tip), sense);
    if enabled && r.hovered() {
        ui.painter().rect_filled(rect, 6.0, t.hover);
    }
    let ink = if enabled {
        t.text
    } else {
        t.edge.gamma_multiply(0.6)
    };
    draw_icon(ui.painter(), center, icon, ink);
    focus_ring(ui, &r, rect, 6.0);
    describe(&r, Role::Button, tip, None);
    r.on_hover_text(tip)
}

/// One of a few, side by side. As wide as the labels need, or `width` in equal parts.
/// Returns the space it took; `at` is the left end at half height.
pub fn segmented(
    ui: &Ui,
    at: Pos2,
    width: Option<f32>,
    labels: &[&str],
    chosen: &mut usize,
) -> Rect {
    let t = theme::of(ui.ctx());
    let p = ui.painter();
    let total = width.unwrap_or_else(|| segmented_width(ui, labels));
    let rect = Rect::from_min_size(at - vec2(0.0, CONTROL / 2.0), vec2(total, CONTROL));
    p.rect_filled(rect, 6.0, t.track);
    let inner = rect.shrink(3.0);
    let spare =
        (inner.width() - labels.iter().map(|l| segment(ui, l)).sum::<f32>()) / labels.len() as f32;
    let mut x = inner.left();
    for (i, label) in labels.iter().enumerate() {
        let part = if width.is_some() {
            inner.width() / labels.len() as f32
        } else {
            segment(ui, label) + spare
        };
        let cell = Rect::from_min_size(pos2(x, inner.top()), vec2(part, inner.height()));
        x += part;
        let r = ui.interact(
            cell.expand2(vec2(0.0, 3.0)),
            ui.scope_id().with((labels[0], i)),
            Sense::click(),
        );
        if r.clicked() {
            *chosen = i;
        }
        let on = *chosen == i;
        if on {
            p.rect_filled(cell, 4.0, t.raised);
            if !ui.visuals().dark_mode {
                p.rect_stroke(cell, 4.0, Stroke::new(1.0, t.edge), StrokeKind::Inside);
            }
        }
        let (font, ink) = match (on, r.hovered()) {
            (true, _) => (strong(BODY), t.text),
            (false, true) => (regular(BODY), t.text),
            (false, false) => (regular(BODY), t.quiet),
        };
        text(p, cell.center(), Align::Center, *label, font, ink);
        focus_ring(ui, &r, cell, 4.0);
        describe(&r, Role::RadioButton, label, Some(on));
    }
    rect
}

pub fn segmented_width(ui: &Ui, labels: &[&str]) -> f32 {
    labels.iter().map(|l| segment(ui, l)).sum::<f32>() + 6.0
}

fn segment(ui: &Ui, label: &str) -> f32 {
    (width(ui.painter(), label, strong(BODY)) + 22.0).ceil()
}

/// Returns the space it took; `at` is the left end at half height.
pub fn check(ui: &Ui, at: Pos2, label: &str, on: &mut bool) -> Rect {
    let t = theme::of(ui.ctx());
    let p = ui.painter();
    let rect = Rect::from_min_size(at - vec2(0.0, 14.0), vec2(check_width(ui, label), 28.0));
    let r = ui.interact(rect, ui.scope_id().with(("check", label)), Sense::click());
    if r.clicked() {
        *on = !*on;
    }
    tick_box(p, at + vec2(8.0, 0.0), *on, r.hovered(), t);
    let ink = if *on || r.hovered() { t.text } else { t.quiet };
    text(
        p,
        at + vec2(24.0, 0.0),
        Align::Min,
        label,
        regular(BODY),
        ink,
    );
    focus_ring(ui, &r, rect.expand2(vec2(4.0, 0.0)), 6.0);
    describe(&r, Role::CheckBox, label, Some(*on));
    rect
}

pub fn check_width(ui: &Ui, label: &str) -> f32 {
    24.0 + width(ui.painter(), label, regular(BODY))
}

/// The box of a check mark, for rows that are clickable as a whole. Never filled with `hand`,
/// which is for the one thing in hand.
pub fn tick_box(p: &Painter, center: Pos2, on: bool, hovered: bool, t: &theme::Theme) {
    let rect = Rect::from_center_size(center, Vec2::splat(16.0));
    let edge = Stroke::new(1.0, if hovered { t.text } else { t.edge });
    p.rect(rect, 4.0, t.well, edge, StrokeKind::Inside);
    if on {
        let at = |x, y| center + vec2(x, y);
        let mark = vec![at(-4.0, 0.25), at(-1.25, 3.0), at(4.0, -3.0)];
        p.line(mark, Stroke::new(2.0, t.text));
    }
}

pub fn radio(ui: &Ui, center: Pos2, name: &str, on: bool) -> bool {
    let t = theme::of(ui.ctx());
    let p = ui.painter();
    let rect = Rect::from_center_size(center, Vec2::splat(28.0));
    let r = ui.interact(rect, ui.scope_id().with(name), Sense::click());
    let edge = if r.hovered() { t.text } else { t.edge };
    p.circle(center, 7.5, t.well, Stroke::new(1.0, edge));
    if on {
        p.circle_filled(center, 4.0, t.text);
    }
    focus_ring(ui, &r, rect.shrink(3.0), 11.0);
    describe(&r, Role::RadioButton, name, Some(on));
    r.clicked()
}

/// A small whole number with a button on each side.
pub fn stepper(ui: &Ui, rect: Rect, name: &str, value: &mut usize, range: (usize, usize)) {
    let t = theme::of(ui.ctx());
    let p = ui.painter();
    p.rect(
        rect,
        6.0,
        t.well,
        Stroke::new(1.0, t.line),
        StrokeKind::Inside,
    );
    let side = vec2(28.0, rect.height());
    for (icon, tip, cell) in [
        (
            Icon::Minus,
            format!("{name} 줄이기"),
            Rect::from_min_size(rect.min, side),
        ),
        (
            Icon::Plus,
            format!("{name} 늘리기"),
            Rect::from_min_size(rect.right_top() - vec2(28.0, 0.0), side),
        ),
    ] {
        let up = icon == Icon::Plus;
        let possible = if up {
            *value < range.1
        } else {
            *value > range.0
        };
        let r = ui.interact(cell, ui.scope_id().with(&tip), Sense::click());
        if r.clicked() && possible {
            *value = if up { *value + 1 } else { *value - 1 };
        }
        let ink = match (possible, r.hovered()) {
            (false, _) => t.line,
            (true, true) => t.text,
            (true, false) => t.quiet,
        };
        draw_icon(p, cell.center(), icon, ink);
        focus_ring(ui, &r, cell.shrink(2.0), 4.0);
        describe(&r, Role::Button, &tip, None);
    }
    let font = regular(BODY);
    text(
        p,
        rect.center(),
        Align::Center,
        value.to_string(),
        font,
        t.text,
    );
}

/// The sunken box of a text field.
fn field_box(ui: &Ui, rect: Rect, focused: bool, hovered: bool) {
    let t = theme::of(ui.ctx());
    let stroke = match (focused, hovered) {
        (true, _) => Stroke::new(2.0, t.hand),
        (false, true) => Stroke::new(1.0, t.text),
        (false, false) => Stroke::new(1.0, t.edge),
    };
    let p = ui.painter();
    p.rect(rect, 6.0, t.well, stroke, StrokeKind::Inside);
}

pub fn search(ui: &mut Ui, rect: Rect, query: &mut String, hint: &str) {
    let t = theme::of(ui.ctx());
    let id = ui.scope_id().with("search");
    let focused = ui.memory(|m| m.has_focus(id));
    field_box(ui, rect, focused, ui.rect_contains_pointer(rect));
    let icon = rect.left_center() + vec2(18.0, 0.0);
    draw_icon(ui.painter(), icon, Icon::Search, t.quiet);
    let end = if query.is_empty() { 8.0 } else { 32.0 };
    let inner = Rect::from_min_max(rect.min + vec2(32.0, 1.0), rect.max - vec2(end, 1.0));
    ui.put(inner, bare_edit(query, id).hint_text(hint));
    if !query.is_empty() {
        let at = rect.right_center() - vec2(16.0, 0.0);
        let r = ui.interact(
            Rect::from_center_size(at, Vec2::splat(28.0)),
            id.with("clear"),
            Sense::click(),
        );
        draw_icon(
            ui.painter(),
            at,
            Icon::Close,
            if r.hovered() { t.text } else { t.quiet },
        );
        describe(&r, Role::Button, "찾는 말 지우기", None);
        if r.clicked() {
            query.clear();
        }
    }
}

/// How far to scroll a list of equal rows so that row `i` is seen: not at all if it is, or else by
/// whole rows.
pub fn reveal(offset: f32, view: f32, row: f32, i: usize) -> f32 {
    let top = i as f32 * row;
    if top < offset {
        top
    } else if top + row > offset + view {
        ((top + row - view) / row).ceil() * row
    } else {
        offset
    }
}

/// A text field without any decoration of its own.
pub fn bare_edit<'a>(text: &'a mut String, id: Id) -> TextEdit<'a> {
    TextEdit::singleline(text)
        .id(id)
        .frame(Frame::NONE)
        .margin(Margin::ZERO)
        .desired_width(f32::INFINITY)
        .align(egui::Align2::LEFT_CENTER)
}

/// Beside the digits in [`number`]: the label on the left and a margin on the right.
const NUMBER_LABEL: f32 = 24.0;
const NUMBER_END: f32 = 10.0;

/// How wide a field for this number must be to show all of it.
pub fn number_width(p: &Painter, words: &str) -> f32 {
    NUMBER_LABEL + width(p, words, regular(BODY)) + NUMBER_END + 2.0
}

/// A number to type, belonging to `owner`. The new value comes with Enter or when the field is
/// left.
pub fn number(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    owner: impl std::hash::Hash + std::fmt::Debug,
    value: Option<f64>,
    decimals: usize,
) -> Option<f64> {
    let t = theme::of(ui.ctx());
    let id = ui.scope_id().with(("number", label));
    let owner = id.with(owner);
    let shown = value.map_or(String::new(), |v| decimal(v, decimals));
    let focused = ui.memory(|m| m.has_focus(id));
    // What is being typed must never end up at another landmark.
    let draft: Option<(Id, String)> = ui.data(|d| d.get_temp(id));
    let draft = draft.filter(|d| d.0 == owner);
    let mut typed = draft.map_or_else(|| shown.clone(), |d| d.1);
    field_box(
        ui,
        rect,
        focused,
        value.is_some() && ui.rect_contains_pointer(rect),
    );
    let name = rect.left_center() + vec2(10.0, 0.0);
    text(
        ui.painter(),
        name,
        Align::Min,
        label,
        regular(BODY),
        t.quiet,
    );
    let inner = Rect::from_min_max(
        rect.min + vec2(NUMBER_LABEL, 0.25),
        rect.max - vec2(NUMBER_END, 1.75),
    );
    let edit = bare_edit(&mut typed, id)
        .align(egui::Align2::RIGHT_CENTER)
        .interactive(value.is_some());
    let r = ui.put(inner, edit);
    // Already with the press, since the click may choose something else.
    let left = ui.input(|i| {
        let at = i.pointer.interact_pos();
        i.pointer.any_pressed() && !at.is_some_and(|at| rect.contains(at))
    });
    if r.has_focus() && !left {
        ui.data_mut(|d| d.insert_temp(id, (owner, typed)));
        return None;
    }
    if r.has_focus() {
        r.surrender_focus();
    }
    ui.data_mut(|d| d.remove::<(Id, String)>(id));
    let given_up = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (focused && !given_up && typed != shown)
        .then(|| typed.trim().replace('−', "-").parse().ok())
        .flatten()
        .filter(|v: &f64| v.is_finite())
}

/// A number with a real minus sign, and never minus zero.
pub fn decimal(value: f64, decimals: usize) -> String {
    let plain = format!("{value:.decimals$}");
    match plain.strip_prefix('-') {
        Some(rest) if rest.bytes().all(|b| matches!(b, b'0' | b'.')) => rest.to_owned(),
        Some(rest) => format!("−{rest}"),
        None => plain,
    }
}

/// How many decimals it takes to tell multiples of `step` apart.
pub fn decimals(step: f64) -> usize {
    let places = -(step.log10() + 1e-9).floor();
    if places.is_finite() {
        places.clamp(0.0, 12.0) as usize
    } else {
        0
    }
}

/// Keyboard focus, the same everywhere.
pub fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        let t = theme::of(ui.ctx());
        ui.painter()
            .rect_stroke(rect, radius, Stroke::new(2.0, t.hand), StrokeKind::Outside);
    }
}

/// For screen readers.
pub fn describe(r: &Response, kind: Role, label: &str, selected: Option<bool>) {
    r.widget_info(|| match selected {
        Some(on) => WidgetInfo::selected(kind, r.enabled(), on, label),
        None => WidgetInfo::labeled(kind, r.enabled(), label),
    });
}

/// Whether a text field has the keyboard, so that keys must not do anything else.
pub fn typing(ctx: &Context) -> bool {
    ctx.text_edit_focused()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Undo,
    Redo,
    Previous,
    Next,
    Down,
    Theme,
    Search,
    Close,
    Minus,
    Plus,
    Fit,
    Strip,
    Select,
    Landmark,
    Curve,
}

/// Within 16 by 16 points around `c`.
pub fn draw_icon(p: &Painter, c: Pos2, icon: Icon, ink: Color32) {
    let stroke = Stroke::new(1.5, ink);
    let at = |x: f32, y: f32| c + vec2(x, y);
    let line = |points: &[(f32, f32)]| {
        p.line(points.iter().map(|q| at(q.0, q.1)).collect(), stroke);
    };
    let arc = |center: Pos2, r: f32, from: f32, to: f32| {
        let points = (0..=16).map(|i| {
            let a = (from + (to - from) * i as f32 / 16.0).to_radians();
            center + r * Vec2::angled(a)
        });
        p.line(points.collect(), stroke);
    };
    match icon {
        Icon::Undo | Icon::Redo => {
            let m = if icon == Icon::Undo { 1.0 } else { -1.0 };
            line(&[(-2.5 * m, -6.5), (-6.0 * m, -3.0), (-2.5 * m, 0.5)]);
            line(&[(-6.0 * m, -3.0), (2.0 * m, -3.0)]);
            let (from, to) = if m > 0.0 {
                (-90.0, 90.0)
            } else {
                (270.0, 90.0)
            };
            arc(at(2.0 * m, 1.0), 4.0, from, to);
            line(&[(2.0 * m, 5.0), (-2.5 * m, 5.0)]);
        }
        Icon::Previous => line(&[(2.5, -5.0), (-2.5, 0.0), (2.5, 5.0)]),
        Icon::Next => line(&[(-2.5, -5.0), (2.5, 0.0), (-2.5, 5.0)]),
        Icon::Down => line(&[(-4.0, -2.0), (0.0, 2.0), (4.0, -2.0)]),
        Icon::Theme => {
            p.circle_stroke(c, 6.5, stroke);
            let half = (0..=16).map(|i| {
                let a = (-90.0 + 180.0 * i as f32 / 16.0).to_radians();
                c + 6.5 * Vec2::angled(a)
            });
            p.add(Shape::convex_polygon(half.collect(), ink, Stroke::NONE));
        }
        Icon::Search => {
            p.circle_stroke(at(-1.0, -1.0), 4.75, stroke);
            line(&[(2.5, 2.5), (6.0, 6.0)]);
        }
        Icon::Close => {
            line(&[(-3.75, -3.75), (3.75, 3.75)]);
            line(&[(-3.75, 3.75), (3.75, -3.75)]);
        }
        Icon::Minus => line(&[(-4.5, 0.0), (4.5, 0.0)]),
        Icon::Plus => {
            line(&[(-4.5, 0.0), (4.5, 0.0)]);
            line(&[(0.0, -4.5), (0.0, 4.5)]);
        }
        Icon::Fit => {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line(&[(2.5 * x, 6.0 * y), (6.0 * x, 6.0 * y), (6.0 * x, 2.5 * y)]);
            }
        }
        Icon::Strip => {
            let frame = Rect::from_center_size(c, vec2(13.0, 13.0));
            p.rect_stroke(frame, 2.0, stroke, StrokeKind::Middle);
            line(&[(-1.5, -6.5), (-1.5, 6.5)]);
        }
        Icon::Select => {
            let points = [
                (-4.5, -7.0),
                (-4.5, 5.0),
                (-1.5, 2.25),
                (0.75, 6.75),
                (2.75, 5.75),
                (0.75, 1.5),
                (4.75, 1.25),
            ];
            let points = points.iter().map(|q| at(q.0, q.1)).collect();
            p.add(Shape::closed_line(points, stroke));
        }
        Icon::Landmark => {
            p.circle_filled(c, 2.0, ink);
            for (x, y) in [(0.0, 1.0), (0.0, -1.0), (1.0, 0.0), (-1.0, 0.0)] {
                line(&[(4.0 * x, 4.0 * y), (7.5 * x, 7.5 * y)]);
            }
        }
        Icon::Curve => {
            arc(at(0.0, 3.5), 6.0, 180.0, 360.0);
            for (x, y) in [(-6.0, 3.5), (0.0, -2.5), (6.0, 3.5)] {
                p.circle_filled(at(x, y), 2.25, ink);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_moves_by_whole_rows_and_only_if_it_must() {
        assert_eq!(reveal(0.0, 100.0, 28.0, 2), 0.0);
        assert_eq!(reveal(0.0, 100.0, 28.0, 3), 28.0);
        assert_eq!(reveal(56.0, 100.0, 28.0, 1), 28.0);
        assert_eq!(reveal(56.0, 100.0, 28.0, 4), 56.0);
    }

    #[test]
    fn decimals_follow_the_step() {
        let of = [5.0, 0.5, 0.02, 0.001].map(decimals);
        assert_eq!(of, [0, 1, 2, 3]);
        assert_eq!(decimals(f64::NAN), 0);
    }
}
