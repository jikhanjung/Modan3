//! The shapes of all specimens as points, and the shape at any place among them.

use eframe::egui::{
    Align, Color32, CursorIcon, Painter, Pos2, Rangef, Rect, Response, Role, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use modan3_core::plot;
use modan3_demo::{At, GROUPS, LANDMARK_NAMES, around};

use crate::draw::{self, Map};
use crate::pictures::Want;
use crate::state::{By, PHOTOS, State};
use crate::theme::{
    self, BODY, DARK_ON_MOUNT, HEAD, LANDMARK_ON_MOUNT, SMALL, TITLE, italic, regular, strong,
};
use crate::widgets::{self, Kind, text, text_within};
use crate::{App, PAD, note, side_panel, sides};

pub struct Look {
    axes: [usize; 2],
    by: By,
    /// Groups that are not shown, for each way to divide.
    hidden: [Vec<usize>; 2],
    border: usize,
    /// `None` is the place of the chosen specimen.
    pub place: Option<[f64; 2]>,
    /// The specimen that was chosen when the place was.
    of: usize,
    /// The difference from the mean is drawn one more time than this.
    more: usize,
    photo: bool,
    grid: bool,
    mean: bool,
    moves: bool,
    /// The specimen whose photograph was bent last, shown until the next one is ready.
    bent: Option<usize>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            axes: [0, 1],
            by: By::Genus,
            hidden: Default::default(),
            border: 0,
            place: None,
            of: 0,
            more: 0,
            photo: true,
            grid: true,
            mean: true,
            moves: true,
            bent: None,
        }
    }
}

impl Look {
    /// Another specimen was chosen, on whatever screen: the plot goes there too.
    pub fn follow(&mut self, selected: usize) {
        if self.of != selected {
            self.of = selected;
            self.place = None;
        }
    }
}

const COMPONENTS: usize = 6;
/// The value of the place on an axis stands on a plate of this size.
const PLATE: Vec2 = vec2(52.0, 20.0);
/// Between the plates and the shapes along the axes.
const GAP: f32 = 12.0;

impl App {
    pub fn space_bar(&mut self, ui: &mut Ui, bar: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        let y = bar.center().y;
        p.vline(
            bar.left() + 0.5,
            y - 10.0..=y + 10.0,
            Stroke::new(1.0, t.line),
        );
        let set = self.state.set();
        let at = pos2(bar.left() + PAD, y);
        let r = text(p, at, Align::Min, &set.title, strong(BODY), t.text);
        let count = if self.state.set == PHOTOS {
            self.state.study.analysed.len()
        } else {
            set.items.len()
        };
        let at = pos2(r.right() + 10.0, y);
        text(
            p,
            at,
            Align::Min,
            format!("표본 {count}개"),
            regular(BODY),
            t.quiet,
        );
    }

    pub fn space(&mut self, ui: &mut Ui, all: Rect) {
        if self.state.set != PHOTOS {
            return self.no_space(ui, all);
        }
        let (left, right) = sides(all, 0.3, 640.0);
        let (choices, rest) = all.split_left_right_at_x(all.left() + left);
        let (plot, shape) = rest.split_left_right_at_x(rest.right() - right);
        widgets::pane(ui, choices, "choices", |ui| self.choices(ui, choices));
        widgets::pane(ui, plot, "plot", |ui| self.plot(ui, plot));
        widgets::pane(ui, shape, "shape", |ui| self.shape(ui, shape));
    }

    fn no_space(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        p.rect_filled(all, 0.0, t.sheet);
        let c = all.center() - vec2(0.0, 40.0);
        let title = format!("{}의 형상 공간은 아직 없습니다", self.state.set().title);
        text(p, c, Align::Center, title, strong(HEAD), t.text);
        let count = self.state.study.analysed.len();
        let words = format!("이 시제품은 등쪽 사진의 표본 {count}개만 분석합니다.");
        let at = c + vec2(0.0, 28.0);
        text(p, at, Align::Center, words, regular(BODY), t.quiet);
        let rect = Rect::from_center_size(c + vec2(0.0, 72.0), vec2(200.0, 36.0));
        let go = widgets::button(ui, rect, "등쪽 사진의 형상 공간 보기", Kind::Primary);
        if go.clicked() {
            self.state.choose_set(PHOTOS);
        }
    }

    fn choices(&mut self, ui: &mut Ui, all: Rect) {
        side_panel(ui, all, true);
        let t = theme::of(ui.ctx());
        let (left, right) = (all.left() + PAD, all.right() - PAD - 1.0);
        let mut y = all.top() + 28.0;
        let title = |y: f32, words: &str| {
            let at = pos2(left, y);
            text(ui.painter(), at, Align::Min, words, strong(HEAD), t.text);
        };
        title(y, "축");
        let columns = [right - 40.0, right - 10.0];
        for (x, name) in columns.into_iter().zip(["가로", "세로"]) {
            let at = pos2(x, y + 2.0);
            text(
                ui.painter(),
                at,
                Align::Center,
                name,
                regular(SMALL),
                t.quiet,
            );
        }
        y += 28.0;
        let shares = &self.state.study.pca.explained;
        for (k, share) in shares.iter().take(COMPONENTS).enumerate() {
            let used = self.space.axes.contains(&k);
            let p = ui.painter();
            let ink = if used { t.text } else { t.quiet };
            let font = if used { strong(BODY) } else { regular(BODY) };
            text(
                p,
                pos2(left, y),
                Align::Min,
                format!("PC{}", k + 1),
                font.clone(),
                ink,
            );
            let end = columns[0] - 20.0;
            let words = format!("{:.1}%", 100.0 * share);
            text(p, pos2(end, y), Align::Max, words, font, ink);
            let bar = Rect::from_x_y_ranges(left + 36.0..=end - 56.0, y - 3.0..=y + 3.0);
            p.rect_filled(bar, 3.0, t.track);
            let length = (bar.width() * (share / shares[0]) as f32).max(3.0);
            let filled = Rect::from_min_size(bar.min, vec2(length, 6.0));
            p.rect_filled(filled, 3.0, if used { t.hand } else { t.edge });
            for (axis, x) in columns.into_iter().enumerate() {
                let name = format!("PC{} {}", k + 1, ["가로축", "세로축"][axis]);
                let on = self.space.axes[axis] == k;
                if widgets::radio(ui, pos2(x, y), &name, on) && !on {
                    // Both axes the same would be a line: they change places.
                    if self.space.axes[1 - axis] == k {
                        self.space.axes.swap(0, 1);
                    } else {
                        self.space.axes[axis] = k;
                    }
                    self.space.place = None;
                }
            }
            y += 28.0;
        }

        y += 24.0;
        title(y, "색");
        y += 32.0;
        let width = right - left;
        let mut by = usize::from(self.space.by == By::Locality);
        widgets::segmented(ui, pos2(left, y), Some(width), &["속", "산지"], &mut by);
        self.space.by = [By::Genus, By::Locality][by];
        y += 36.0;
        for (g, name) in self
            .state
            .group_names(self.space.by)
            .into_iter()
            .enumerate()
        {
            let back = Rect::from_x_y_ranges(left - 8.0..=right + 8.0, y - 14.0..=y + 14.0);
            let r = ui.interact(back, ui.scope_id().with(name), Sense::click());
            self.seen.insert(format!("group {g}"), back);
            let hidden = &mut self.space.hidden[by];
            if r.clicked() {
                match hidden.iter().position(|h| *h == g) {
                    Some(i) => drop(hidden.remove(i)),
                    None => hidden.push(g),
                }
            }
            let on = !hidden.contains(&g);
            let p = ui.painter();
            if r.hovered() {
                p.rect_filled(back, 6.0, t.hover);
            }
            widgets::tick_box(p, pos2(left + 8.0, y), on, r.hovered(), t);
            draw::marker(p, g, pos2(left + 32.0, y), 5.0, t, t.side);
            let font = if self.space.by == By::Genus {
                italic(BODY)
            } else {
                regular(BODY)
            };
            let ink = if on { t.text } else { t.quiet };
            text(p, pos2(left + 46.0, y), Align::Min, name, font, ink);
            let count = self.members(g).len().to_string();
            text(p, pos2(right, y), Align::Max, count, regular(BODY), t.quiet);
            widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
            widgets::describe(&r, Role::CheckBox, name, Some(on));
            y += 28.0;
        }

        y += 24.0;
        title(y, "무리 테두리");
        y += 32.0;
        let borders = ["볼록 껍질", "90% 타원", "없음"];
        let border = &mut self.space.border;
        widgets::segmented(ui, pos2(left, y), Some(width), &borders, border);

        let study = &self.state.study;
        let missing = study.entries.len() - study.analysed.len();
        let mut y = y + 28.0;
        let words = format!("덜 찍은 표본 {missing}개는 분석에서 빠졌습니다.");
        y += note(ui, pos2(left, y), width, &words, t.quiet) + 8.0;
        if self.state.outdated() {
            let words = "바뀐 랜드마크는 다음 분석에 들어갑니다.";
            note(ui, pos2(left, y), width, words, t.text);
        }
    }

    /// Positions in the analysis of the members of a group.
    fn members(&self, group: usize) -> Vec<usize> {
        let state = &self.state;
        let items = &state.sets[PHOTOS].items;
        (0..state.study.analysed.len())
            .filter(|k| State::group_of(&items[state.study.analysed[*k]], self.space.by) == group)
            .collect()
    }

    /// The chosen specimen in the analysis, unless another place is pointed at.
    fn at_specimen(&self) -> Option<usize> {
        let selected = self.state.sets[PHOTOS].selected;
        self.state
            .analysed(selected)
            .filter(|_| self.space.place.is_none())
    }

    fn position(&self) -> [f64; 2] {
        let specimen = || Some(self.state.study.score(self.at_specimen()?, self.space.axes));
        self.space.place.or_else(specimen).unwrap_or([0.0; 2])
    }

    fn plot(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.sheet);
        let study = &self.state.study;
        let (low, high) = around(&study.mean, 0.0);
        // Shapes along the axes from 80 to 96 high.
        let high_up = 84.0 + 12.0 * ((all.width() - 760.0) / 600.0).clamp(0.0, 1.0);
        let stamp = vec2(
            high_up * ((high[0] - low[0]) / (high[1] - low[1])) as f32,
            high_up,
        );
        let area = Rect::from_min_max(
            all.min + vec2(PAD + stamp.x + GAP + PLATE.x + 4.0, 44.0),
            all.max - vec2(24.0, 5.0 + PLATE.y + GAP + stamp.y + 28.0),
        );
        let axes = self.space.axes;
        let scores: Vec<[f64; 2]> = (0..study.analysed.len())
            .map(|k| study.score(k, axes))
            .collect();
        let groups: Vec<(usize, Vec<usize>)> = (0..self.state.group_names(self.space.by).len())
            .map(|g| (g, self.members(g)))
            .collect();
        // The ellipses reach farther than the points. The axes stay the same with and without them
        // and with groups hidden.
        let mut reach = scores.clone();
        for (_, members) in &groups {
            reach.extend(ellipse(members, &scores).unwrap_or_default());
        }
        let (low, high) = around(&reach, 0.03);
        let map = Map::fit(low, high, area, -1.0);
        self.axes(ui.painter(), all, area, &map, stamp, &scores);
        for (name, place) in [
            ("axis 0", all.with_min_y(area.bottom())),
            ("axis 1", { all.with_max_x(area.left()) }),
        ] {
            self.seen.insert(name.to_owned(), place);
        }

        let hidden = &self.space.hidden[usize::from(self.space.by == By::Locality)];
        let shown: Vec<(usize, Vec<usize>)> = groups
            .into_iter()
            .filter(|(g, _)| !hidden.contains(g))
            .collect();
        let spots: Vec<(usize, Pos2)> = shown
            .iter()
            .flat_map(|(_, members)| members.iter().map(|k| (*k, map.to(scores[*k]))))
            .collect();
        let r = ui.interact(area, ui.scope_id().with("points"), Sense::click_and_drag());
        self.seen.insert("points".to_owned(), area);
        for (k, at) in &spots {
            let rect = Rect::from_center_size(*at, Vec2::splat(10.0));
            self.seen
                .insert(format!("point {}", study.analysed[*k]), rect);
        }
        let over = self.plot_pointer(ui, &r, &map, &spots);

        let p = ui.painter().with_clip_rect(all);
        let outlines: Vec<(usize, Vec<Pos2>)> = shown
            .iter()
            .filter_map(|(g, members)| Some((*g, map.all(&self.border(members, &scores)?))))
            .collect();
        let held = self.at_specimen();
        let ring = Rect::from_center_size(map.to(self.position()), Vec2::splat(30.0));
        let place = ring.center();
        // From the place to the values on the axes.
        let guides = [pos2(place.x, area.bottom()), pos2(area.left(), place.y)];
        let guides = guides.map(|end| [place, end]);
        let written = self.borders(&p, &outlines, &spots, area, ring, &guides);
        if let Some((_, line)) = outlines.first() {
            let sides = line.iter().zip(line.iter().skip(1));
            let long = sides.max_by(|a, b| a.0.distance(*a.1).total_cmp(&b.0.distance(*b.1)));
            if let Some((a, b)) = long {
                let place = Rect::from_center_size(a.lerp(*b, 0.5), Vec2::splat(8.0));
                self.seen.insert("border".to_owned(), place);
            }
        }
        self.guides(&p, area, map.to(self.position()));
        for (g, members) in &shown {
            for k in members.iter().filter(|k| Some(**k) != held) {
                draw::marker(&p, *g, map.to(scores[*k]), 5.0, t, t.sheet);
            }
        }
        let names: Vec<(Pos2, &str)> = spots
            .iter()
            .filter(|(k, _)| Some(*k) == held)
            .map(|(k, at)| (*at, self.name_of(*k)))
            .collect();
        for (at, name) in names {
            for (g, _) in shown
                .iter()
                .filter(|g| g.1.iter().any(|k| Some(*k) == held))
            {
                draw::marker(&p, *g, at, 6.0, t, t.sheet);
            }
            p.circle_stroke(at, 12.0, Stroke::new(2.0, t.hand));
            // Beside, above or below the ring, where it covers the fewest others.
            let size = vec2(widgets::width(&p, name, strong(BODY)) + 6.0, 18.0);
            let beside = vec2(17.0 + size.x / 2.0, 0.0);
            let above = vec2(0.0, -24.0);
            let covered = |by: &Vec2| {
                let label = Rect::from_center_size(at + *by, size);
                let inside = spots.iter().filter(|s| label.expand(4.0).contains(s.1));
                let names = written.iter().filter(|w| w.intersects(label));
                inside.count()
                    + 10 * names.count()
                    + 100 * usize::from(!area.expand(20.0).contains_rect(label))
            };
            let places = [beside, above, -beside, -above];
            let by = places.into_iter().min_by_key(covered).unwrap_or(beside);
            let label = Rect::from_center_size(at + by, size);
            p.rect_filled(label, 4.0, t.sheet.gamma_multiply(0.8));
            text(
                &p,
                label.center(),
                Align::Center,
                name,
                strong(BODY),
                t.text,
            );
        }
        if held.is_none() {
            let at = map.to(self.position());
            p.circle(at, 7.0, t.sheet, Stroke::new(2.0, t.hand));
            p.circle_filled(at, 2.0, t.hand);
            self.seen.insert(
                "place".to_owned(),
                Rect::from_center_size(at, Vec2::splat(14.0)),
            );
        }
        if let Some((k, at)) = over
            && Some(k) != held
        {
            self.name_tag(&p, all, at, k);
        }
    }

    fn name_of(&self, analysed: usize) -> &str {
        &self.state.sets[PHOTOS].items[self.state.study.analysed[analysed]].name
    }

    /// The name of the point under the pointer.
    fn name_tag(&self, p: &Painter, all: Rect, at: Pos2, k: usize) {
        let t = theme::of(p.ctx());
        let item = &self.state.sets[PHOTOS].items[self.state.study.analysed[k]];
        let genus = GROUPS[item.genus];
        let name = widgets::width(p, &item.name, strong(BODY));
        let size = vec2(
            name + 8.0 + widgets::width(p, genus, italic(BODY)) + 20.0,
            28.0,
        );
        let mut min = at + vec2(-size.x / 2.0, -size.y - 12.0);
        min.x = min.x.clamp(all.left() + 4.0, all.right() - size.x - 4.0);
        let tag = Rect::from_min_size(min, size);
        let shadow = p.ctx().global_style().visuals.popup_shadow;
        p.add(shadow.as_shape(tag, 6.0));
        p.rect(
            tag,
            6.0,
            t.raised,
            Stroke::new(1.0, t.line),
            StrokeKind::Inside,
        );
        let at = tag.left_center() + vec2(10.0, 0.0);
        let r = text(p, at, Align::Min, &item.name, strong(BODY), t.text);
        text(
            p,
            pos2(r.right() + 8.0, at.y),
            Align::Min,
            genus,
            italic(BODY),
            t.quiet,
        );
    }

    /// A press on a point chooses that specimen, anywhere else moves the place there.
    fn plot_pointer(
        &mut self,
        ui: &Ui,
        r: &Response,
        map: &Map,
        spots: &[(usize, Pos2)],
    ) -> Option<(usize, Pos2)> {
        // The ring stays whole.
        let inner = r.rect.shrink(14.0);
        let near = |at: Pos2| {
            let gap = |s: &&(usize, Pos2)| s.1.distance(at);
            let best = spots.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
            (gap(&best) < 10.0).then_some(*best)
        };
        if r.clicked()
            && let Some(at) = r.interact_pointer_pos()
        {
            if let Some((k, _)) = near(at) {
                self.go_to(k);
            } else {
                self.space.place = Some(map.from(inner.clamp(at)));
            }
        }
        if r.dragged()
            && let Some(at) = r.interact_pointer_pos()
        {
            self.space.place = Some(map.from(inner.clamp(at)));
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            return None;
        }
        let at = r.hover_pos()?;
        let over = near(at);
        ui.ctx().set_cursor_icon(if over.is_some() {
            CursorIcon::PointingHand
        } else {
            CursorIcon::Crosshair
        });
        over
    }

    fn go_to(&mut self, analysed: usize) {
        self.state.choose(self.state.study.analysed[analysed]);
        self.space.place = None;
    }

    /// Both axes with round numbers, and along each the shapes at its ends and in the middle.
    fn axes(
        &self,
        p: &Painter,
        all: Rect,
        area: Rect,
        map: &Map,
        stamp: Vec2,
        scores: &[[f64; 2]],
    ) {
        let t = theme::of(p.ctx());
        let study = &self.state.study;
        let thin = Stroke::new(1.0, t.edge);
        p.hline(area.x_range(), area.bottom() + 0.5, thin);
        p.vline(area.left() - 0.5, area.y_range(), thin);
        let zero = map.to([0.0; 2]);
        let faint = Stroke::new(1.0, t.line);
        p.vline(zero.x, area.y_range(), faint);
        p.hline(area.x_range(), zero.y, faint);

        // The value of the place covers the number next to it.
        let place = map.to(self.position());
        let ([across, up], decimals) = ticks(map, area);
        for x in across {
            let at = pos2(map.to([x, 0.0]).x, area.bottom());
            p.vline(at.x, at.y..=at.y + 5.0, thin);
            if (at.x - place.x).abs() > 48.0 {
                let at = at + vec2(0.0, 5.0 + PLATE.y / 2.0);
                let words = widgets::decimal(x, decimals);
                text(p, at, Align::Center, words, regular(SMALL), t.quiet);
            }
        }
        for y in up {
            let at = pos2(area.left(), map.to([0.0, y]).y);
            p.hline(at.x - 5.0..=at.x, at.y, thin);
            if (at.y - place.y).abs() > 18.0 {
                let at = at - vec2(9.0, 0.0);
                let words = widgets::decimal(y, decimals);
                text(p, at, Align::Max, words, regular(SMALL), t.quiet);
            }
        }

        let (from, to) = around(&study.mean, 0.0);
        let draw_at = |center: Pos2, values: [f64; 2], end: bool| {
            let rect = Rect::from_center_size(center, stamp);
            let small = Map::fit(from, to, rect, 1.0);
            if end {
                // What the difference is measured from.
                let mean = Stroke::new(1.0, t.edge);
                draw::figure(p, &small.all(&study.mean), mean, mean);
            }
            let at = small.all(&study.at(self.space.axes, values).shape);
            let (wire, curve) = (Stroke::new(1.25, t.text), Stroke::new(1.75, t.curve));
            draw::figure(p, &at, wire, curve);
        };
        let row = area.bottom() + 5.0 + PLATE.y + GAP + stamp.y / 2.0;
        let column = area.left() - 4.0 - PLATE.x - GAP - stamp.x / 2.0;
        for axis in [0, 1] {
            let values = scores.iter().map(|s| s[axis]);
            let low = values.clone().fold(0.0, f64::min);
            let ends = [low, 0.0, values.fold(0.0, f64::max)];
            let (size, room) = if axis == 0 {
                let room = Rangef::new(all.left() + PAD, all.right() - 8.0);
                (stamp.x, room)
            } else {
                (stamp.y, Rangef::new(area.top() - 4.0, area.bottom() + 16.0))
            };
            let along = ends.map(|v| map.to([v, v])[axis]);
            for (k, v) in spread(along, size, room).into_iter().enumerate() {
                let mut values = [0.0; 2];
                values[axis] = ends[k];
                let at = if axis == 0 {
                    pos2(v, row)
                } else {
                    pos2(column, v)
                };
                draw_at(at, values, k != 1);
            }
        }

        let name = |k: usize| {
            let axis = self.space.axes[k];
            let share = 100.0 * study.pca.explained[axis];
            (format!("PC{}", axis + 1), format!("{share:.1}%"))
        };
        for (k, at) in [
            pos2(area.right(), row + stamp.y / 2.0 + 14.0),
            pos2(area.left() - 9.0, area.top() - 18.0),
        ]
        .into_iter()
        .enumerate()
        {
            let (pc, share) = name(k);
            let r = text(p, at, Align::Max, share, regular(BODY), t.quiet);
            let at = pos2(r.left() - 5.0, at.y);
            text(p, at, Align::Max, pc, strong(BODY), t.text);
        }
    }

    /// From the place to its value on each axis.
    fn guides(&self, p: &Painter, area: Rect, at: Pos2) {
        let t = theme::of(p.ctx());
        let dash = Stroke::new(1.0, t.quiet);
        let across = [pos2(area.left(), at.y), at - vec2(12.0, 0.0)];
        let down = [at + vec2(0.0, 12.0), pos2(at.x, area.bottom())];
        for line in [across, down] {
            if line[1].x >= line[0].x && line[1].y >= line[0].y {
                p.extend(Shape::dashed_line(&line, dash, 3.0, 3.0));
            }
        }
        let value = self.position();
        let plate = |center: Pos2, v: f64| {
            let rect = Rect::from_center_size(center, PLATE);
            p.rect_filled(rect, 4.0, t.hand);
            text(
                p,
                center,
                Align::Center,
                widgets::decimal(v, 3),
                strong(SMALL),
                t.on_hand,
            );
        };
        plate(pos2(at.x, area.bottom() + 5.0 + PLATE.y / 2.0), value[0]);
        plate(pos2(area.left() - 4.0 - PLATE.x / 2.0, at.y), value[1]);
    }

    fn border(&self, members: &[usize], scores: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
        let around = match self.space.border {
            0 => self.state.study.hull(members, self.space.axes),
            1 => ellipse(members, scores)?,
            _ => return None,
        };
        (around.len() > 2).then_some(around)
    }

    /// The borders of the groups, and their names where there is room for them. Returns where
    /// these are.
    fn borders(
        &self,
        p: &Painter,
        outlines: &[(usize, Vec<Pos2>)],
        spots: &[(usize, Pos2)],
        area: Rect,
        ring: Rect,
        guides: &[[Pos2; 2]],
    ) -> Vec<Rect> {
        let t = theme::of(p.ctx());
        for (g, line) in outlines {
            let color = t.groups[(*g).min(5)];
            let edge = Stroke::new(1.25, color.gamma_multiply(0.8));
            let fill = color.gamma_multiply(0.09);
            p.add(Shape::convex_polygon(line.clone(), fill, edge));
        }
        let names = self.state.group_names(self.space.by);
        let font = if self.space.by == By::Genus {
            italic(BODY)
        } else {
            regular(BODY)
        };
        let mut written: Vec<Rect> = Vec::new();
        for (g, line) in outlines {
            let size = vec2(widgets::width(p, names[*g], font.clone()) + 16.0, 18.0);
            let middle = line.iter().fold(Vec2::ZERO, |sum, q| sum + q.to_vec2());
            let middle = (middle / line.len() as f32).to_pos2();
            // Just outside the border, all around it, best above.
            let ends = line.iter().zip(line.iter().cycle().skip(1));
            let places = ends.flat_map(|(a, b)| [*a, a.lerp(*b, 0.5)]).flat_map(|q| {
                let out = (q - middle).normalized();
                let half = out.x.abs() * size.x / 2.0 + out.y.abs() * size.y / 2.0;
                [6.0, 14.0].map(|far| Rect::from_center_size(q + out * (far + half), size))
            });
            let free = |label: &Rect| {
                let lines = outlines.iter().flat_map(|(_, o)| {
                    let next = o.iter().cycle().skip(1);
                    o.iter().zip(next).map(|(a, b)| (*a, *b))
                });
                area.contains_rect(*label)
                    && !label.intersects(ring)
                    && !guides.iter().any(|[a, b]| draw::crosses(*label, *a, *b))
                    && !written.iter().any(|w| w.intersects(*label))
                    && !spots.iter().any(|s| label.expand(5.0).contains(s.1))
                    && !lines.into_iter().any(|(a, b)| draw::crosses(*label, a, b))
            };
            let mut places: Vec<Rect> = places.collect();
            places.sort_by(|a, b| a.top().total_cmp(&b.top()));
            if let Some(label) = places.into_iter().find(free) {
                let at = label.left_center();
                draw::marker(p, *g, at + vec2(5.0, 0.0), 4.5, t, t.sheet);
                let at = at + vec2(14.0, 0.0);
                text(p, at, Align::Min, names[*g], font.clone(), t.text);
                written.push(label);
            }
        }
        written
    }

    fn shape(&mut self, ui: &mut Ui, all: Rect) {
        const HEADER: f32 = 92.0;
        const CONTROLS: f32 = 96.0;
        const LISTS: f32 = 134.0;
        side_panel(ui, all, false);
        let t = theme::of(ui.ctx());
        let all = all.with_min_x(all.left() + 1.0);
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let place = self.position();
        let held = self.at_specimen();
        let at = match held {
            Some(k) => self.state.study.of_specimen(k),
            None => self.state.study.at(self.space.axes, place),
        };
        let end = all.bottom() - LISTS - CONTROLS;
        let paper = Rect::from_x_y_ranges(all.x_range(), all.top() + HEADER..=end);
        let source = self.bent_shape(ui, paper, &at);

        let p = ui.painter();
        let y = all.top() + 28.0;
        let factor = self.space.more + 1;
        let mut room = right - left;
        if factor > 1 {
            let words = format!("{factor}배로 과장");
            let at = pos2(right, y + 2.0);
            let r = text(p, at, Align::Max, words, strong(BODY), t.text);
            room = r.left() - left - 12.0;
        }
        match held {
            Some(k) => {
                let item = &self.state.sets[PHOTOS].items[self.state.study.analysed[k]];
                let wide = widgets::width(p, GROUPS[item.genus], theme::strong_italic(HEAD)) + 30.0;
                let name = widgets::width(p, &item.name, strong(TITLE));
                self.title_of(ui, item, pos2(left, y), room, name + wide <= room);
            }
            None => {
                let at = pos2(left, y);
                text(p, at, Align::Min, "이 자리의 형상", strong(TITLE), t.text);
            }
        }
        let [x, y_value] = place.map(|v| widgets::decimal(v, 3));
        let [a, b] = self.space.axes.map(|k| k + 1);
        let far = format!("평균과의 거리 {:.3}", at.distance);
        let all_words = format!("PC{a} {x}, PC{b} {y_value}, {far}");
        let font = regular(BODY);
        let words = widgets::fitting(p, right - left, &font, &[&all_words, &far]);
        let at_words = pos2(left, y + 26.0);
        text(p, at_words, Align::Min, words, font.clone(), t.quiet);
        let own = held.map(|k| self.state.study.analysed[k]);
        if let Some(source) = source.filter(|s| Some(*s) != own) {
            let name = &self.state.sets[PHOTOS].items[source].name;
            let words = format!("사진은 {name}{} 이 형상으로 휜 것", object(name));
            let at = pos2(left, y + 46.0);
            text_within(p, at, Align::Min, right - left, words, font, t.text);
        }

        let mut x = left;
        let y = paper.bottom() + 24.0;
        let look = &mut self.space;
        for (name, on) in [
            ("사진", &mut look.photo),
            ("격자", &mut look.grid),
            ("평균", &mut look.mean),
            ("이동", &mut look.moves),
        ] {
            x = widgets::check(ui, pos2(x, y), name, on).right() + 18.0;
        }
        let y = y + 38.0;
        let at_left = pos2(left, y);
        let r = text(p, at_left, Align::Min, "과장", regular(BODY), t.quiet);
        let at_choice = pos2(r.right() + 10.0, y);
        let factors = ["1배", "2배", "3배"];
        widgets::segmented(ui, at_choice, None, &factors, &mut look.more);
        self.neighbours(ui, all.with_min_y(all.bottom() - LISTS), &at);
    }

    /// The grid that takes the mean to the shape, with both on top. Returns the specimen whose
    /// photograph was bent with it.
    fn bent_shape(&mut self, ui: &Ui, paper: Rect, at: &At) -> Option<usize> {
        let t = theme::of(ui.ctx());
        let p = ui.painter().with_clip_rect(paper);
        draw::mount(&p, paper, 0.0);
        self.seen.insert("shape".to_owned(), paper);
        let factor = (self.space.more + 1) as f64;
        let shape = self.state.study.exaggerated(&at.shape, factor);
        let mean = self.state.study.mean.clone();
        // Always the same part, so that the drawing stands still while the place moves.
        let (low, high) = around(&mean, 0.18);
        let map = Map::fit(low, high, paper, 1.0);

        let mut source = None;
        if self.space.photo {
            // The nearest one that can be bent; at a specimen that is itself.
            let entries = &self.state.study.entries;
            let pictured = |i: &usize| entries[*i].kind == modan3_demo::Kind::Photograph;
            let wanted = at.nearest.iter().map(|n| n.0).find(pictured);
            let pixels = (900.0 * 1.2 * map.scale / 600.0) as f32 * ui.pixels_per_point();
            source = [wanted, self.space.bent]
                .into_iter()
                .flatten()
                .find_map(|i| {
                    let texture = self.pictures.picture(Want::Cutout(i), pixels)?;
                    let bent = self.state.study.draped(i, &shape, [36, 44])?;
                    Some((i, texture, bent))
                });
        }
        self.space.bent = source.as_ref().map(|s| s.0).or(self.space.bent);
        let grid = self.space.grid;
        let bent = grid.then(|| self.state.study.grid(&shape, draw::SQUARES));
        if let Some(bent) = &bent {
            let line = Stroke::new(1.0, Color32::from_white_alpha(89));
            draw::grid(&p, bent, &map, line, true);
        }
        if let Some((_, texture, photo)) = &source {
            draw::bent_picture(&p, photo, &map, *texture, Color32::WHITE);
            if let Some(bent) = &bent {
                // White lines cannot be seen on a whitened fossil.
                let line = Stroke::new(1.0, DARK_ON_MOUNT.gamma_multiply(0.16));
                draw::grid(&p, bent, &map, line, false);
            }
        }
        let (from, to) = (map.all(&mean), map.all(&shape));
        if self.space.mean {
            let thin = Stroke::new(1.0, DARK_ON_MOUNT);
            draw::figure(&p, &from, thin, thin);
        }
        let ends: Vec<Option<Pos2>> = to.iter().copied().map(Some).collect();
        for curve in draw::curves(&ends) {
            draw::curve_on_mount(&p, &curve, false, 2.0);
        }
        draw::wireframe(&p, &ends, 2.0, 0.0, |_| true);
        let moved = || from.iter().zip(&to).take(LANDMARK_NAMES.len());
        if self.space.moves {
            for stroke in [
                Stroke::new(4.5, Color32::from_white_alpha(200)),
                Stroke::new(2.5, LANDMARK_ON_MOUNT),
            ] {
                for (a, b) in moved() {
                    p.line_segment([*a, *b], stroke);
                }
            }
        }
        for (_, b) in moved() {
            draw::dot(&p, *b, 3.5, LANDMARK_ON_MOUNT);
        }
        let edge = Stroke::new(1.0, t.line);
        p.hline(paper.x_range(), paper.top() + 0.5, edge);
        p.hline(paper.x_range(), paper.bottom() - 0.5, edge);
        source.map(|s| s.0)
    }

    /// The nearest specimens and the landmarks that differ the most.
    fn neighbours(&mut self, ui: &Ui, all: Rect, at: &At) {
        const ROW: f32 = 28.0;
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        p.hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, t.line));
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        // The names of landmarks need more room than those of specimens.
        let gap = 12.0 + 0.05 * (all.width() - 320.0);
        let first = (0.4 * (right - left - gap)).round();
        let second = left + first + gap;
        let y = all.top() + 24.0;
        for (x, words) in [(left, "가까운 표본"), (second, "많이 움직인 곳")] {
            text(p, pos2(x, y), Align::Min, words, strong(HEAD), t.text);
        }
        let held = self.at_specimen().map(|k| self.state.study.analysed[k]);
        let near = at.nearest.iter().filter(|n| Some(n.0) != held).take(3);
        let mut go = None;
        for (k, (i, distance)) in near.enumerate() {
            let y = y + 28.0 + ROW * k as f32;
            let end = left + first;
            let back = Rect::from_x_y_ranges(left - 6.0..=end + 6.0, y - 14.0..=y + 14.0);
            let r = ui.interact(back, ui.scope_id().with(("near", k)), Sense::click());
            if r.hovered() {
                p.rect_filled(back, 6.0, t.hover);
            }
            let item = &self.state.sets[PHOTOS].items[*i];
            draw::marker(p, item.genus, pos2(left + 5.0, y), 5.0, t, t.side);
            let words = format!("{distance:.3}");
            let end = pos2(end, y);
            let end = text(p, end, Align::Max, words, regular(BODY), t.quiet).left();
            let at = pos2(left + 18.0, y);
            let room = end - at.x - 6.0;
            text_within(p, at, Align::Min, room, &item.name, regular(BODY), t.text);
            widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
            widgets::describe(&r, Role::Button, &item.name, None);
            if r.clicked() {
                go = self.state.analysed(*i);
            }
        }
        // Less than what is written as 0.001 is no movement.
        let moved = at.moved.iter().filter(|m| m.1 >= 0.0005).take(3);
        for (k, (m, distance)) in moved.clone().enumerate() {
            let y = y + 28.0 + ROW * k as f32;
            let words = format!("{distance:.3}");
            let end = pos2(right, y);
            let end = text(p, end, Align::Max, words, regular(BODY), t.quiet).left();
            let (short, name) = LANDMARK_NAMES[*m];
            let at = pos2(second, y);
            text(p, at, Align::Min, short, strong(BODY), t.text);
            let at = pos2(second + 32.0, y);
            if widgets::width(p, name, regular(BODY)) <= end - at.x - 4.0 {
                text(p, at, Align::Min, name, regular(BODY), t.quiet);
            }
        }
        if moved.count() == 0 {
            let at = pos2(second, y + 28.0);
            let words = "평균 형상 그대로입니다";
            text(p, at, Align::Min, words, regular(BODY), t.quiet);
        }
        if let Some(k) = go {
            self.go_to(k);
        }
    }
}

/// Around 90% of a group, if its members differ in two directions.
fn ellipse(members: &[usize], scores: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let points: Vec<[f64; 2]> = members.iter().map(|k| scores[*k]).collect();
    plot::ellipse(&points, 0.9, 96)
}

/// Round numbers along both axes of a plot, equally far apart on both, and how many decimals
/// they need.
fn ticks(map: &Map, area: Rect) -> ([Vec<f64>; 2], usize) {
    let (low, high) = (map.from(area.left_bottom()), map.from(area.right_top()));
    let count = (area.width() / 84.0).round().max(2.0) as usize;
    let steps = plot::ticks(0.0, high[0] - low[0], count);
    let Some(step) = steps.get(1) else {
        return Default::default();
    };
    let along = |k: usize| {
        let (first, last) = ((low[k] / step).ceil(), (high[k] / step).floor());
        (first as i64..=last as i64).map(|i| i as f64 * step)
    };
    (
        [along(0).collect(), along(1).collect()],
        widgets::decimals(*step),
    )
}

/// Middles for three things of this size that belong to places on a line: as near to these as
/// goes without overlapping or leaving the room there is. The one in the middle stays.
fn spread([a, b, c]: [f32; 3], size: f32, room: Rangef) -> [f32; 3] {
    let least = size + 8.0;
    let towards = if c < a { -1.0 } else { 1.0 };
    let at = [
        b - towards * (b - a).abs().max(least),
        b,
        b + towards * (c - b).abs().max(least),
    ];
    let (low, high) = (at[0].min(at[2]), at[0].max(at[2]));
    let over = (room.min + size / 2.0 - low).max(0.0) - (high - room.max + size / 2.0).max(0.0);
    at.map(|v| v + over)
}

/// The ending of the object after a name: 을 after a consonant, 를 after a vowel, also after
/// digits as they are read. Both where nobody can tell.
fn object(name: &str) -> &'static str {
    match name.chars().last() {
        Some('0' | '1' | '3' | '6' | '7' | '8') => "을",
        Some('2' | '4' | '5' | '9') => "를",
        Some(c) if ('가'..='힣').contains(&c) => {
            if (c as u32 - '가' as u32).is_multiple_of(28) {
                "를"
            } else {
                "을"
            }
        }
        _ => "을(를)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_along_both_axes_are_equally_far_apart() {
        for size in [vec2(356.0, 460.0), vec2(580.0, 680.0), vec2(1490.0, 1200.0)] {
            let area = Rect::from_min_size(pos2(150.0, 90.0), size);
            let map = Map::fit([-0.084, -0.066], [0.085, 0.071], area, -1.0);
            let (along, decimals) = ticks(&map, area);
            let step = along[0][1] - along[0][0];
            for values in &along {
                assert!(values.len() > 2, "{values:?}");
                let gaps = values.windows(2).map(|w| w[1] - w[0]);
                assert!(gaps.into_iter().all(|g| (g - step).abs() < 1e-9));
            }
            let last_digit = step * 10f64.powi(decimals as i32);
            assert!((last_digit - last_digit.round()).abs() < 1e-9);
        }
    }

    #[test]
    fn shapes_along_an_axis_do_not_overlap() {
        let room = Rangef::new(0.0, 400.0);
        assert_eq!(
            spread([50.0, 200.0, 330.0], 80.0, room),
            [50.0, 200.0, 330.0]
        );
        assert_eq!(
            spread([210.0, 200.0, 190.0], 80.0, room),
            [288.0, 200.0, 112.0]
        );
        assert_eq!(spread([60.0, 70.0, 80.0], 80.0, room), [40.0, 128.0, 216.0]);
    }

    #[test]
    fn names_take_the_ending_they_are_read_with() {
        for (name, ending) in [
            ("KR-027", "을"),
            ("KE-032", "를"),
            ("가은", "을"),
            ("머리", "를"),
            ("scan", "을(를)"),
        ] {
            assert_eq!(object(name), ending, "{name}");
        }
    }
}
