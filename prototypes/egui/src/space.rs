//! The shapes of all specimens as points, and the shape at any place among them.

use std::collections::HashMap;
use std::rc::Rc;

use eframe::egui::{
    Align, Color32, CursorIcon, FontId, Painter, Pos2, Rangef, Rect, Response, Role, ScrollArea,
    Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use modan3_core::plot;
use modan3_core::warp::Grid;
use modan3_study::{At, Done, Field, Group, Region, Set, Study, around};

use crate::draw::{self, Map};
use crate::library::{Gone, Way, amount, groupings};
use crate::pictures::{Loaded, Shown};
use crate::sketch::SQUARES;
use crate::theme::{
    self, BODY, DARK_ON_MOUNT, HEAD, LANDMARK_ON_MOUNT, SMALL, TITLE, italic, regular, strong,
};
use crate::widgets::{self, text, text_within};
use crate::{App, PAD, note, side_panel, sides};

pub struct Look {
    axes: [usize; 2],
    /// The variable whose values have colours.
    by: Option<usize>,
    /// Groups that are not shown, for each variable: by sign and name, since a group without
    /// specimens is no longer in the list.
    hidden: HashMap<usize, Vec<Hidden>>,
    /// For each variable that was taken away: the one that gave the colours before and after
    /// that, and its hidden groups.
    gone: Gone<([Option<usize>; 2], Vec<Hidden>)>,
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
    /// What was calculated last, with what it is for.
    ends: Option<([usize; 2], Rc<Ends>)>,
    /// How the lists below the shape share their room, with the width and the changes of names
    /// that this holds for.
    lists: Option<([u32; 2], u64, Lists)>,
    at: Option<(Spot, Rc<At>)>,
    paper: Option<((Spot, usize), Bent)>,
    photograph: Option<((Spot, usize, usize), Bent)>,
}

/// See [`Group`].
type Hidden = (Option<usize>, String);

/// Squared paper that follows a shape, if that can be calculated.
type Bent = Rc<Option<Grid>>;

/// For each axis the values at its ends and in the middle and the shapes there.
type Ends = [[(f64, Vec<[f64; 2]>); 3]; 2];

/// The nearest specimens on the left, the landmarks that moved on the right.
#[derive(Clone, Copy)]
struct Lists {
    /// Width of the left one.
    first: f32,
    gap: f32,
    /// Height of its rows: names of two lines need more.
    row: f32,
}

impl Lists {
    fn height(self) -> f32 {
        50.0 + 3.0 * self.row
    }
}

/// A place in the plot: the axes, the position, and the specimen that is there, if it is one.
type Spot = ([usize; 2], [f64; 2], Option<usize>);

impl Look {
    pub fn new(set: &Set) -> Self {
        Self {
            axes: [0, 1],
            by: set.grouping(),
            hidden: HashMap::new(),
            gone: Gone::default(),
            border: 0,
            place: None,
            of: 0,
            more: 0,
            photo: true,
            grid: true,
            mean: true,
            moves: true,
            bent: None,
            ends: None,
            lists: None,
            at: None,
            paper: None,
            photograph: None,
        }
    }

    /// The variables of the set have other places now.
    pub fn moved(&mut self, done: &Done, set: &Set, way: Way) {
        let now = |v: usize| done.places.get(v).copied().flatten();
        let before = self.by;
        self.by = before.and_then(now).or_else(|| set.grouping());
        let mut lost = Vec::new();
        for (v, all) in std::mem::take(&mut self.hidden) {
            match now(v) {
                Some(v) => drop(self.hidden.insert(v, all)),
                None => lost = all,
            }
        }
        let state = ([before, self.by], lost);
        if let Some(([was, then], hidden)) = self.gone.follow(done, set, way, state) {
            if before == then {
                self.by = was;
            }
            if let Some(Field::Value(v)) = done.field {
                self.hidden.insert(v, hidden);
            }
        }
    }

    /// Another specimen was chosen, on whatever screen: the plot goes there too.
    pub fn follow(&mut self, selected: usize) {
        if self.of != selected {
            self.of = selected;
            self.place = None;
        }
    }
}

const COMPONENTS: usize = 6;
const NEAR_AND_MOVED: [&str; 2] = ["가까운 표본", "많이 움직인 곳"];
/// From the mark of a group to the name beside it.
const SIGN: f32 = 18.0;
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
        let count = set
            .study
            .as_ref()
            .map_or(set.entries.len(), |s| s.analysed.len());
        let count = format!("표본 {}개", amount(count));
        let font = regular(BODY);
        let room = bar.width() - PAD - 10.0 - widgets::width(p, &count, font.clone());
        let at = pos2(bar.left() + PAD, y);
        let name = strong(BODY);
        let r = widgets::name(ui, at, Align::Min, room, 1, &set.name, name, t.text);
        let at = pos2(r.right() + 10.0, y);
        text(p, at, Align::Min, count, font, t.quiet);
    }

    pub fn space(&mut self, ui: &mut Ui, all: Rect) {
        let (left, right) = sides(all, 0.3, 640.0);
        let (choices, rest) = all.split_left_right_at_x(all.left() + left);
        let (plot, shape) = rest.split_left_right_at_x(rest.right() - right);
        side_panel(ui, choices, true);
        side_panel(ui, shape, false);
        if let Err(why) = &self.state.set().study {
            let t = theme::of(ui.ctx());
            ui.painter().rect_filled(plot, 0.0, t.sheet);
            let width = widgets::width(ui.painter(), why, regular(BODY));
            let width = width.min(plot.width() - 2.0 * PAD).ceil();
            let at = plot.center() - vec2(width / 2.0, 40.0);
            note(ui, at, width + 1.0, why, t.text);
            self.seen.insert("no space".to_owned(), plot);
            return;
        }
        widgets::pane(ui, choices, "choices", |ui| self.choices(ui, choices));
        widgets::pane(ui, plot, "plot", |ui| self.plot(ui, plot));
        widgets::pane(ui, shape, "shape", |ui| self.shape(ui, shape));
    }

    fn study(&self) -> Option<&Study> {
        self.state.set().study.as_ref().ok()
    }

    /// The groups that have a sign of their own and the rest, by their position in the analysis.
    fn groups(&self) -> Vec<Group> {
        let mut groups = self.state.set().legend(self.space.by);
        for group in &mut groups {
            let analysed = group.members.iter().filter_map(|i| self.state.analysed(*i));
            group.members = analysed.collect();
        }
        groups
    }

    /// Whether a group has the name of a taxon.
    fn is_taxon(&self, group: &Group) -> bool {
        group.sign.is_some() && (self.space.by).is_some_and(|v| self.state.set().variables[v].taxon)
    }

    fn font_of(&self, group: &Group) -> FontId {
        if self.is_taxon(group) {
            italic(BODY)
        } else {
            regular(BODY)
        }
    }

    /// Axes, colours and borders. Scrolls if the window is too low for all of it.
    fn choices(&mut self, ui: &mut Ui, all: Rect) {
        let all = all.with_max_x(all.right() - 1.0);
        let mut child = ui.new_child(UiBuilder::new().max_rect(all));
        ScrollArea::vertical()
            .id_salt("choices")
            .auto_shrink(false)
            .show(&mut child, |ui| {
                let top = ui.min_rect().top();
                let bottom = self.all_choices(ui, all.translate(vec2(0.0, top - all.top())));
                let drawn = Rect::from_x_y_ranges(all.x_range(), top..=bottom);
                ui.allocate_rect(drawn, Sense::hover());
            });
    }

    /// Returns where it ends.
    fn all_choices(&mut self, ui: &Ui, all: Rect) -> f32 {
        let t = theme::of(ui.ctx());
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let width = right - left;
        let mut y = all.top() + 28.0;
        let title = |y: f32, words: &str| {
            let at = pos2(left, y);
            text(ui.painter(), at, Align::Min, words, strong(HEAD), t.text)
        };
        title(y, "축");
        let columns = [right - 40.0, right - 10.0];
        for (x, name) in columns.into_iter().zip(["가로", "세로"]) {
            let at = pos2(x, y + 2.0);
            let font = regular(SMALL);
            text(ui.painter(), at, Align::Center, name, font, t.quiet);
        }
        y += 28.0;
        let Some(study) = self.study() else { return y };
        let shares: Vec<f64> = (study.pca.explained.iter())
            .take(COMPONENTS)
            .copied()
            .collect();
        for (k, share) in shares.iter().enumerate() {
            let used = self.space.axes.contains(&k);
            let p = ui.painter();
            let ink = if used { t.text } else { t.quiet };
            let font = if used { strong(BODY) } else { regular(BODY) };
            let name = format!("PC{}", k + 1);
            text(p, pos2(left, y), Align::Min, name, font.clone(), ink);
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

        if let Some(by) = self.space.by {
            y += 24.0;
            y = self.colours(ui, by, pos2(left, y), width);
        }
        y += 24.0;
        title(y, "무리 테두리");
        y += 32.0;
        let borders = ["볼록 껍질", "90% 타원", "없음"];
        let border = &mut self.space.border;
        widgets::segmented(ui, pos2(left, y), Some(width), &borders, border);
        y += 28.0;

        let why = ["덜 찍은", "곡선을 찍지 않은", "형상을 비교할 수 없는"];
        for (what, count) in why.into_iter().zip(self.state.left_out()) {
            if count > 0 {
                let count = amount(count);
                let words = format!("{what} 표본 {count}개는 분석에서 빠졌습니다.");
                y += note(ui, pos2(left, y), width, &words, t.quiet) + 8.0;
            }
        }
        let study = self.state.set().study.as_ref().ok();
        if let Some(words) = study.and_then(|s| s.caution()) {
            y += note(ui, pos2(left, y), width, words, t.text) + 8.0;
        }
        if self.state.outdated() {
            let words = "바뀐 랜드마크는 다음 분석에 들어갑니다.";
            y += note(ui, pos2(left, y), width, words, t.text) + 8.0;
        }
        y + 8.0
    }

    /// The variable that gives the colours, and its groups to show or hide. `at` is the left end
    /// of the title. Returns the end.
    fn colours(&mut self, ui: &Ui, by: usize, at: Pos2, width: f32) -> f32 {
        let t = theme::of(ui.ctx());
        let (left, right) = (at.x, at.x + width);
        let mut y = at.y;
        let r = text(ui.painter(), at, Align::Min, "색", strong(HEAD), t.text);
        let set = self.state.set();
        let choices = groupings(set, Some(by));
        let labels: Vec<&str> = (choices.iter())
            .map(|v| set.variables[*v].name.as_str())
            .collect();
        let mut now = choices.iter().position(|v| *v == by).unwrap_or(0);
        if let [only] = labels[..] {
            let at = pos2(r.right() + 10.0, y + 1.0);
            let room = right - at.x;
            widgets::name(ui, at, Align::Min, room, 1, only, regular(BODY), t.quiet);
            y += 30.0;
        } else {
            y += 32.0;
            if labels.len() <= 3 && widgets::segmented_width(ui, &labels) <= width {
                widgets::segmented(ui, pos2(left, y), Some(width), &labels, &mut now);
            } else {
                let min = pos2(left, y - widgets::CONTROL / 2.0);
                let rect = Rect::from_min_size(min, vec2(width, widgets::CONTROL));
                widgets::menu(ui, rect, &labels, &mut now);
            }
            y += 36.0;
        }
        self.space.by = choices.get(now).copied();
        for (g, group) in self.groups().iter().enumerate() {
            let back = Rect::from_x_y_ranges(left - 8.0..=right + 8.0, y - 14.0..=y + 14.0);
            let r = ui.interact(back, ui.scope_id().with(("group", now, g)), Sense::click());
            self.seen.insert(format!("group {g}"), back);
            let hidden = self.space.hidden.entry(choices[now]).or_default();
            let own = hidden.iter().position(|h| is(h, group));
            if r.clicked() {
                match own {
                    Some(i) => drop(hidden.remove(i)),
                    None => hidden.push((group.sign, group.name.clone())),
                }
            }
            let on = own.is_none() != r.clicked();
            let p = ui.painter();
            if r.hovered() {
                p.rect_filled(back, 6.0, t.hover);
            }
            widgets::tick_box(p, pos2(left + 8.0, y), on, r.hovered(), t);
            draw::marker(p, group.sign, pos2(left + 32.0, y), 5.0, t, t.side);
            let count = amount(group.members.len());
            let count = text(p, pos2(right, y), Align::Max, count, regular(BODY), t.quiet);
            let at = pos2(left + 46.0, y);
            let (font, ink) = (self.font_of(group), if on { t.text } else { t.quiet });
            let room = count.left() - 8.0 - at.x;
            widgets::name(ui, at, Align::Min, room, 1, &group.name, font, ink);
            widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
            widgets::describe(&r, Role::CheckBox, &group.name, Some(on));
            y += 28.0;
        }
        y - 4.0
    }

    /// The chosen specimen in the analysis, unless another place is pointed at.
    fn at_specimen(&self) -> Option<usize> {
        let selected = self.state.analysed(self.state.selected());
        selected.filter(|_| self.space.place.is_none())
    }

    fn position(&self) -> [f64; 2] {
        let specimen = || Some(self.study()?.score(self.at_specimen()?, self.space.axes));
        self.space.place.or_else(specimen).unwrap_or([0.0; 2])
    }

    /// The shape at the place.
    fn at_place(&mut self) -> Option<(Spot, Rc<At>)> {
        let spot = (self.space.axes, self.position(), self.at_specimen());
        if let Some(known) = self.space.at.as_ref().filter(|a| a.0 == spot) {
            return Some(known.clone());
        }
        let study = self.study()?;
        let at = match spot.2 {
            Some(k) => study.of_specimen(k),
            None => study.at(spot.0, spot.1),
        };
        self.space.at = Some((spot, Rc::new(at)));
        self.space.at.clone()
    }

    fn plot(&mut self, ui: &mut Ui, all: Rect) {
        let t = theme::of(ui.ctx());
        ui.painter().rect_filled(all, 0.0, t.sheet);
        self.find_ends();
        let Ok(study) = &self.state.set().study else {
            return;
        };
        let [low, high] = self.widest();
        // Shapes along the axes from 80 to 96 high, or as wide as there is room for.
        let high_up = 84.0 + 12.0 * ((all.width() - 760.0) / 600.0).clamp(0.0, 1.0);
        let long = ((high[0] - low[0]) / (high[1] - low[1])) as f32;
        let most = (1.6 * high_up).min(0.22 * all.width());
        let stamp = vec2((high_up * long).min(most), high_up.min(most / long));
        let area = Rect::from_min_max(
            all.min + vec2(PAD + stamp.x + GAP + PLATE.x + 4.0, 44.0),
            all.max - vec2(24.0, 5.0 + PLATE.y + GAP + stamp.y + 28.0),
        );
        let axes = self.space.axes;
        let scores: Vec<[f64; 2]> = (0..study.analysed.len())
            .map(|k| study.score(k, axes))
            .collect();
        let groups = self.groups();
        // The ellipses reach farther than the points. The axes stay the same with and without them
        // and with groups hidden.
        let mut reach = scores.clone();
        for group in &groups {
            reach.extend(ellipse(&group.members, &scores).unwrap_or_default());
        }
        let map = Map::fit(around(&reach, 0.03).unwrap_or_default(), area, -1.0);
        self.axes(ui.painter(), all, area, &map, stamp);
        for (name, place) in [
            ("axis 0", all.with_min_y(area.bottom())),
            ("axis 1", { all.with_max_x(area.left()) }),
        ] {
            self.seen.insert(name.to_owned(), place);
        }

        let hidden = self.space.by.and_then(|v| self.space.hidden.get(&v));
        let shown: Vec<&Group> = (groups.iter())
            .filter(|group| hidden.is_none_or(|all| !all.iter().any(|h| is(h, group))))
            .collect();
        let members = shown.iter().flat_map(|g| &g.members);
        let spots: Vec<(usize, Pos2)> = members.map(|k| (*k, map.to(scores[*k]))).collect();
        let r = ui.interact(area, ui.scope_id().with("points"), Sense::click_and_drag());
        self.seen.insert("points".to_owned(), area);
        for (k, at) in &spots {
            let rect = Rect::from_center_size(*at, Vec2::splat(10.0));
            self.seen
                .insert(format!("point {}", study.analysed[*k]), rect);
        }
        let over = self.plot_pointer(ui, &r, &map, &spots);

        let p = ui.painter().with_clip_rect(all);
        let outlines: Vec<(&Group, Vec<Pos2>)> = shown
            .iter()
            .filter_map(|g| Some((*g, map.all(&self.border(&g.members, &scores)?))))
            .collect();
        let held = self.at_specimen();
        let ring = Rect::from_center_size(map.to(self.position()), Vec2::splat(30.0));
        let place = ring.center();
        // From the place to the values on the axes.
        let guides = [pos2(place.x, area.bottom()), pos2(area.left(), place.y)];
        let guides = guides.map(|end| [place, end]);
        let labels = self.borders(&p, &outlines, &spots, area, ring, &guides);
        if let Some((_, line)) = outlines.first() {
            let sides = line.iter().zip(line.iter().skip(1));
            let long = sides.max_by(|a, b| a.0.distance(*a.1).total_cmp(&b.0.distance(*b.1)));
            if let Some((a, b)) = long {
                let place = Rect::from_center_size(a.lerp(*b, 0.5), Vec2::splat(8.0));
                self.seen.insert("border".to_owned(), place);
            }
        }
        self.guides(&p, area, map.to(self.position()));
        // Of many points each has less room.
        let small = (150.0 / spots.len().max(1) as f32).sqrt().clamp(0.7, 1.0);
        let sheet = t.sheet;
        for group in &shown {
            for k in group.members.iter().filter(|k| Some(**k) != held) {
                let at = map.to(scores[*k]);
                draw::marker(&p, group.sign, at, 5.0 * small, t, sheet);
            }
        }
        if let Some((k, at)) = spots.iter().copied().find(|(k, _)| Some(*k) == held) {
            if let Some(group) = shown.iter().find(|g| g.members.contains(&k)) {
                draw::marker(&p, group.sign, at, 6.0, t, sheet);
            }
            p.circle_stroke(at, 12.0, Stroke::new(2.0, t.hand));
            // Around the ring, best beside it. The name is the title on the right as well: where
            // it would hide anything it is left out.
            let name = self.name_of(k);
            let wide = widgets::width(&p, name, strong(BODY));
            let size = vec2(wide + 6.0, 18.0);
            let (x, y) = (17.0 + size.x / 2.0, 24.0);
            let (dx, dy) = (8.0 + size.x / 2.0, 20.0);
            let places = [
                vec2(x, 0.0),
                vec2(0.0, -y),
                vec2(dx, -dy),
                vec2(dx, dy),
                vec2(0.0, y),
                vec2(-dx, -dy),
                vec2(-dx, dy),
                vec2(-x, 0.0),
            ];
            let mut places = places
                .map(|by| Rect::from_center_size(at + by, size))
                .into_iter();
            let free = |label: &Rect| labels.free(*label);
            if let Some(label) = places.find(free) {
                let font = strong(BODY);
                text(&p, label.center(), Align::Center, name, font, t.text);
                self.seen.insert("name in the plot".to_owned(), label);
            }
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
        let item = self.study().and_then(|s| s.analysed.get(analysed));
        item.map_or("", |i| &self.state.set().entries[*i].name)
    }

    /// The name of the point under the pointer, and its group.
    fn name_tag(&self, p: &Painter, all: Rect, at: Pos2, k: usize) {
        let t = theme::of(p.ctx());
        let item = self.study().and_then(|s| s.analysed.get(k).copied());
        let group = item.and_then(|i| self.sign_of(i, self.space.by));
        let name = self.name_of(k);
        let wide = widgets::width(p, name, strong(BODY)).min(320.0);
        let group = group.map(|g| {
            let font = if g.taxon { italic(BODY) } else { regular(BODY) };
            (
                g.name,
                widgets::width(p, g.name, font.clone()).min(160.0),
                font,
            )
        });
        let more = group.as_ref().map_or(0.0, |g| g.1 + 8.0);
        let size = vec2(wide + more + 20.0, 28.0);
        let mut min = at + vec2(-size.x / 2.0, -size.y - 12.0);
        min.x = min.x.min(all.right() - size.x - 4.0).max(all.left() + 4.0);
        let tag = Rect::from_min_size(min, size);
        let shadow = p.ctx().global_style().visuals.popup_shadow;
        p.add(shadow.as_shape(tag, 6.0));
        let edge = Stroke::new(1.0, t.line);
        p.rect(tag, 6.0, t.raised, edge, StrokeKind::Inside);
        let at = tag.left_center() + vec2(10.0, 0.0);
        let font = strong(BODY);
        widgets::name_on(p, at, Align::Min, [wide + 1.0; 2], 1, name, font, t.text);
        if let Some((name, room, font)) = group {
            let at = at + vec2(wide + 8.0, 0.0);
            widgets::name_on(p, at, Align::Min, [room + 1.0; 2], 1, name, font, t.quiet);
        }
    }

    /// A press on a point chooses that specimen, anywhere else moves the place there.
    fn plot_pointer(
        &mut self,
        ui: &Ui,
        r: &Response,
        map: &Map,
        spots: &[(usize, Pos2)],
    ) -> Option<(usize, Pos2)> {
        // The ring stays whole. `Rect::clamp` would panic in a plot that is too small for that.
        let inner = r.rect.shrink(14.0);
        let within = |at: Pos2| at.min(inner.max).max(inner.min);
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
                self.space.place = Some(map.from(within(at)));
            }
        }
        if r.dragged()
            && let Some(at) = r.interact_pointer_pos()
        {
            self.space.place = Some(map.from(within(at)));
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
        if let Some(item) = self.study().and_then(|s| s.analysed.get(analysed).copied()) {
            self.state.choose(item);
            self.space.place = None;
        }
    }

    /// The shapes at the ends and in the middle of the axes, for as long as these are the same.
    fn find_ends(&mut self) {
        let axes = self.space.axes;
        if self.space.ends.as_ref().is_some_and(|e| e.0 == axes) {
            return;
        }
        let Some(study) = self.study() else { return };
        let ends = [0, 1].map(|axis| {
            let values = (0..study.analysed.len()).map(|k| study.score(k, axes)[axis]);
            let low = values.clone().fold(0.0, f64::min);
            [low, 0.0, values.fold(0.0, f64::max)].map(|value| {
                let mut place = [0.0; 2];
                place[axis] = value;
                (value, study.at(axes, place).shape)
            })
        });
        self.space.ends = Some((axes, Rc::new(ends)));
    }

    /// Around all shapes that stand along the axes.
    fn widest(&self) -> Region {
        let ends = self.space.ends.iter().flat_map(|e| e.1.iter().flatten());
        let all: Vec<[f64; 2]> = ends.flat_map(|e| e.1.iter().copied()).collect();
        around(&all, 0.0).unwrap_or([[0.0; 2], [1.0; 2]])
    }

    /// Both axes with round numbers, and along each the shapes at its ends and in the middle.
    fn axes(&self, p: &Painter, all: Rect, area: Rect, map: &Map, stamp: Vec2) {
        let t = theme::of(p.ctx());
        let set = self.state.set();
        let (Ok(study), Some((_, ends))) = (&set.study, &self.space.ends) else {
            return;
        };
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

        let widest = self.widest();
        // Points that no line leads to belong to the rest by a common ground and a wider gap.
        let ground = (!draw::single(set).is_empty()).then(|| t.text.gamma_multiply(0.07));
        let draw_at = |center: Pos2, shape: &[[f64; 2]], end: bool| {
            let rect = Rect::from_center_size(center, stamp);
            let small = Map::fit(widest, rect, 1.0);
            if let Some(ground) = ground {
                let hull = plot::convex_hull(shape);
                let hull = hull.into_iter().map(|i| small.to(shape[i])).collect();
                p.add(Shape::convex_polygon(hull, ground, Stroke::NONE));
            }
            if end {
                // What the difference is measured from.
                let mean = Stroke::new(1.0, t.edge);
                draw::figure(p, set, &small.all(&study.mean), mean, mean);
            }
            let (wire, curve) = (Stroke::new(1.25, t.text), Stroke::new(1.75, t.curve));
            draw::figure(p, set, &small.all(shape), wire, curve);
        };
        let row = area.bottom() + 5.0 + PLATE.y + GAP + stamp.y / 2.0;
        let column = area.left() - 4.0 - PLATE.x - GAP - stamp.x / 2.0;
        let apart = if ground.is_some() { 0.35 } else { 0.14 };
        for (axis, ends) in ends.iter().enumerate() {
            let (size, room) = if axis == 0 {
                let room = Rangef::new(all.left() + PAD, all.right() - 8.0);
                (stamp.x, room)
            } else {
                (stamp.y, Rangef::new(area.top() - 4.0, area.bottom() + 16.0))
            };
            let along = [0, 1, 2].map(|k| map.to([ends[k].0; 2])[axis]);
            for (k, v) in spread(along, size, apart * size, room)
                .into_iter()
                .enumerate()
            {
                let at = if axis == 0 {
                    pos2(v, row)
                } else {
                    pos2(column, v)
                };
                draw_at(at, &ends[k].1, k != 1);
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
            0 => self.study()?.hull(members, self.space.axes),
            1 => ellipse(members, scores)?,
            _ => return None,
        };
        (around.len() > 2).then_some(around)
    }

    /// The borders of the groups, and their names where there is room for them. Returns what
    /// another label must not cover.
    fn borders(
        &self,
        p: &Painter,
        outlines: &[(&Group, Vec<Pos2>)],
        spots: &[(usize, Pos2)],
        area: Rect,
        ring: Rect,
        guides: &[[Pos2; 2]],
    ) -> Labels {
        let t = theme::of(p.ctx());
        for (g, line) in outlines {
            let color = draw::group_color(t, g.sign);
            let edge = Stroke::new(1.25, color.gamma_multiply(0.8));
            let fill = color.gamma_multiply(0.09);
            p.add(Shape::convex_polygon(line.clone(), fill, edge));
        }
        let mut lines = guides.to_vec();
        for (_, line) in outlines {
            let next = line.iter().cycle().skip(1);
            lines.extend(line.iter().zip(next).map(|(a, b)| [*a, *b]));
        }
        let mut labels = Labels {
            area,
            lines,
            points: spots.iter().map(|s| s.1).collect(),
            written: Vec::new(),
        };
        for (g, line) in outlines.iter().filter(|(g, _)| !g.name.is_empty()) {
            let font = self.font_of(g);
            let wide = widgets::width(p, &g.name, font.clone()).min(160.0) + 1.0;
            let size = vec2(wide + 16.0, 18.0);
            let middle = line.iter().fold(Vec2::ZERO, |sum, q| sum + q.to_vec2());
            let middle = (middle / line.len() as f32).to_pos2();
            // Just outside the border, all around it, best above.
            let ends = line.iter().zip(line.iter().cycle().skip(1));
            let places = ends.flat_map(|(a, b)| [*a, a.lerp(*b, 0.5)]).flat_map(|q| {
                let out = (q - middle).normalized();
                let half = out.x.abs() * size.x / 2.0 + out.y.abs() * size.y / 2.0;
                [6.0, 14.0].map(|far| Rect::from_center_size(q + out * (far + half), size))
            });
            let free = |label: &Rect| !label.intersects(ring) && labels.free(*label);
            let mut places: Vec<Rect> = places.collect();
            places.sort_by(|a, b| a.top().total_cmp(&b.top()));
            if let Some(label) = places.into_iter().find(free) {
                let at = label.left_center();
                draw::marker(p, g.sign, at + vec2(5.0, 0.0), 4.5, t, t.sheet);
                let at = at + vec2(14.0, 0.0);
                widgets::name_on(p, at, Align::Min, [wide; 2], 1, &g.name, font, t.text);
                labels.written.push(label);
            }
        }
        labels
    }

    fn shape(&mut self, ui: &mut Ui, all: Rect) {
        const CONTROLS: f32 = 96.0;
        let t = theme::of(ui.ctx());
        let all = all.with_min_x(all.left() + 1.0);
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let Some((spot, at)) = self.at_place() else {
            return;
        };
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
        let own = spot.2.and_then(|k| Some(self.study()?.analysed[k]));
        let title = pos2(left, y);
        let y = match own {
            Some(i) => self.title_of(ui, i, self.space.by, title, room),
            None => {
                let words = "이 자리의 형상";
                text(p, title, Align::Min, words, strong(TITLE), t.text);
                y + 16.0
            }
        };
        let [x, y_value] = spot.1.map(|v| widgets::decimal(v, 3));
        let [a, b] = self.space.axes.map(|k| k + 1);
        let far = format!("평균과의 거리 {:.3}", at.distance);
        let all_words = format!("PC{a} {x}, PC{b} {y_value}, {far}");
        let font = regular(BODY);
        let words = widgets::fitting(p, right - left, &font, &[&all_words, &far]);
        text(
            p,
            pos2(left, y + 10.0),
            Align::Min,
            words,
            font.clone(),
            t.quiet,
        );

        let set = self.state.set();
        let flat = !set.solid();
        let pictured = flat && set.entries.iter().any(|e| e.picture.is_some());
        // The line about the photograph always has its place, or the drawing would jump.
        let top = y + if pictured { 48.0 } else { 28.0 };
        let lists = self.lists(ui.painter(), all);
        let end = all.bottom() - lists.height() - CONTROLS;
        let paper = Rect::from_x_y_ranges(all.x_range(), top..=end);
        let source = self.bent_shape(ui, paper, spot, &at);
        let under = all.with_min_y(all.bottom() - lists.height());
        let p = ui.painter();
        if let Some(source) = source.filter(|s| Some(*s) != own) {
            let name = &self.state.set().entries[source].name;
            let after = format!("{} 이 형상으로 휜 것", object(name));
            let before = text(
                p,
                pos2(left, y + 30.0),
                Align::Min,
                "사진은 ",
                font.clone(),
                t.text,
            );
            let at = pos2(before.right(), y + 30.0);
            let room = right - at.x - widgets::width(p, &after, font.clone());
            let r = widgets::name(ui, at, Align::Min, room, 1, name, font.clone(), t.text);
            text(p, pos2(r.right(), at.y), Align::Min, after, font, t.text);
        }

        let mut x = left;
        let y = paper.bottom() + 24.0;
        let look = &mut self.space;
        for (name, on, used) in [
            ("사진", &mut look.photo, pictured),
            ("격자", &mut look.grid, flat),
            ("평균", &mut look.mean, true),
            ("이동", &mut look.moves, true),
        ] {
            if used {
                x = widgets::check(ui, pos2(x, y), name, on).right() + 18.0;
            }
        }
        let y = y + 38.0;
        let at_left = pos2(left, y);
        let r = text(p, at_left, Align::Min, "과장", regular(BODY), t.quiet);
        let at_choice = pos2(r.right() + 10.0, y);
        let factors = ["1배", "2배", "3배"];
        widgets::segmented(ui, at_choice, None, &factors, &mut look.more);
        self.neighbours(ui, under, own, &at, lists);
    }

    /// The names of landmarks get what they need, up to 60%, and those of specimens the rest,
    /// but at least enough to be whole in two lines. The same whatever is near, so that nothing
    /// moves with the place.
    fn lists(&mut self, p: &Painter, all: Rect) -> Lists {
        let key = [all.width(), p.pixels_per_point()].map(f32::to_bits);
        if let Some((of, words, lists)) = self.space.lists
            && (of, words) == (key, self.state.words)
        {
            return lists;
        }
        let set = self.state.set();
        let bold = |words: &str| widgets::width(p, words, strong(BODY));
        let plain = |words: &str| widgets::width(p, words, regular(BODY));
        let heading = |k: usize| widgets::width(p, NEAR_AND_MOVED[k], strong(HEAD));
        let number = plain("0.000") + 6.0;
        // Of the landmarks with and without their full names.
        let (mut marks, mut codes) = (heading(1), heading(1));
        for m in 0..set.landmarks.len() {
            let (short, name) = self.state.landmark_name(m);
            let code = bold(short).max(24.0) + number;
            codes = codes.max(code);
            if !name.is_empty() {
                marks = marks.max(code + 12.0 + plain(name));
            }
        }
        let names = set.entries.iter().map(|e| plain(&e.name));
        let names = names.fold(0.0, f32::max);
        let sign = if self.space.by.is_some() { SIGN } else { 0.0 };
        let one = (names + sign + number).max(heading(0));
        let two = names / 2.0 + 12.0 + sign + number;

        let gap = 12.0 + 0.05 * (all.width() - 320.0);
        let width = all.width() - 2.0 * PAD - gap;
        let marks = marks.max(codes).min(0.6 * width);
        let spare = (width - marks - one).max(0.0);
        let first = (width - marks - spare / 2.0).max(two.min(width - codes));
        let lists = Lists {
            first,
            gap,
            row: if one <= first { 28.0 } else { 48.0 },
        };
        self.space.lists = Some((key, self.state.words, lists));
        lists
    }

    /// The nearest specimen whose photograph can be bent to a shape, or until that is ready the
    /// one before, with the photograph and how it is bent.
    fn bent_photograph(
        &mut self,
        spot: Spot,
        at: &At,
        shape: &[[f64; 2]],
        pixels: f32,
    ) -> Option<(usize, Shown, Bent)> {
        let set = self.state.set();
        let mut ready = None;
        // Bent from where the analysis found the landmarks: they may have been moved since.
        let mut cutout = |i: usize| {
            let found = self.state.as_analysed(i);
            self.pictures.cutout(set, i, &found, pixels)
        };
        for (i, _) in &at.nearest {
            match cutout(*i) {
                Loaded::Nothing => {}
                Loaded::Waiting => break,
                Loaded::Ready(shown) => {
                    ready = Some((*i, shown));
                    break;
                }
            }
        }
        if ready.is_none()
            && let Some(i) = self.space.bent
        {
            ready = cutout(i).ready().map(|s| (i, s));
        }
        let (i, shown) = ready?;
        self.space.bent = Some(i);
        let key = (spot, self.space.more, i);
        let known = self.space.photograph.as_ref().filter(|k| k.0 == key);
        let bent = known.map(|k| k.1.clone()).unwrap_or_else(|| {
            let placed = self.state.configuration(&self.state.as_analysed(i));
            let placed: Option<Vec<_>> = placed.into_iter().collect();
            let study = set.study.as_ref().ok();
            let bent = study
                .zip(placed)
                .and_then(|(study, placed)| study.draped(&placed, shown.region, shape, [36, 44]));
            Rc::new(bent)
        });
        self.space.photograph = Some((key, bent.clone()));
        Some((i, shown, bent))
    }

    /// The grid that takes the mean to the shape, with both on top. Returns the specimen whose
    /// photograph was bent with it.
    fn bent_shape(&mut self, ui: &Ui, paper: Rect, spot: Spot, at: &At) -> Option<usize> {
        let t = theme::of(ui.ctx());
        let p = ui.painter().with_clip_rect(paper);
        draw::mount(&p, paper, 0.0);
        self.seen.insert("shape".to_owned(), paper);
        let more = self.space.more;
        let study = self.study()?;
        let shape = study.exaggerated(&at.shape, (more + 1) as f64);
        let mean = study.mean.clone();
        // Always the same part, so that the drawing stands still while the place moves.
        let map = Map::fit(around(&mean, 0.18)?, paper, 1.0);

        let wide = around(&mean, 0.15).map_or(0.0, |[low, high]| high[0] - low[0]);
        let pixels = (wide * map.scale) as f32 * ui.pixels_per_point();
        let photo = self
            .space
            .photo
            .then(|| self.bent_photograph(spot, at, &shape, pixels));
        let photo = photo.flatten();
        let known = self.space.paper.as_ref().filter(|k| k.0 == (spot, more));
        let bent = known
            .map(|k| k.1.clone())
            .unwrap_or_else(|| Rc::new(self.study().and_then(|s| s.grid(&shape, SQUARES))));
        self.space.paper = Some(((spot, more), bent.clone()));
        let bent = bent.as_ref().as_ref().filter(|_| self.space.grid);
        if let Some(bent) = bent {
            let line = Stroke::new(1.0, Color32::from_white_alpha(89));
            draw::grid(&p, bent, &map, line, true);
        }
        let mut source = None;
        if let Some((i, shown, photo)) = &photo
            && let Some(photo) = photo.as_ref()
        {
            source = Some(*i);
            draw::bent_picture(&p, photo, &map, shown.texture, Color32::WHITE);
            if let Some(bent) = bent {
                // White lines cannot be seen on a whitened fossil.
                let line = Stroke::new(1.0, DARK_ON_MOUNT.gamma_multiply(0.16));
                draw::grid(&p, bent, &map, line, false);
            }
        }
        let set = self.state.set();
        let (from, to) = (map.all(&mean), map.all(&shape));
        if self.space.mean {
            let thin = Stroke::new(1.0, DARK_ON_MOUNT);
            draw::figure(&p, set, &from, thin, thin);
        }
        let ends: Vec<Option<Pos2>> = to.iter().copied().map(Some).collect();
        for curve in draw::curves(set, &ends) {
            draw::curve_on_mount(&p, &curve, false, 2.0);
        }
        draw::wireframe(&p, &set.edges, &ends, 2.0, 0.0, |_| true);
        let factor = draw::crowded(set.landmarks.len());
        let moved = || from.iter().zip(&to).take(set.landmarks.len());
        if self.space.moves {
            for stroke in [
                Stroke::new(4.5 * factor, Color32::from_white_alpha(200)),
                Stroke::new(2.5 * factor, LANDMARK_ON_MOUNT),
            ] {
                for (a, b) in moved() {
                    p.line_segment([*a, *b], stroke);
                }
            }
        }
        for (_, b) in moved() {
            draw::small_dot(&p, *b, 3.5, LANDMARK_ON_MOUNT, factor);
        }
        let edge = Stroke::new(1.0, t.line);
        p.hline(paper.x_range(), paper.top() + 0.5, edge);
        p.hline(paper.x_range(), paper.bottom() - 0.5, edge);
        source
    }

    /// The nearest specimens, without the one that is there itself, and the landmarks that differ
    /// the most.
    fn neighbours(&mut self, ui: &Ui, all: Rect, own: Option<usize>, at: &At, lists: Lists) {
        const LINE: f32 = 28.0;
        let Lists { first, gap, row } = lists;
        let t = theme::of(ui.ctx());
        let p = ui.painter();
        p.hline(all.x_range(), all.top() + 0.5, Stroke::new(1.0, t.line));
        let (left, right) = (all.left() + PAD, all.right() - PAD);
        let set = self.state.set();
        let second = left + first + gap;
        let y = all.top() + 24.0;
        for (x, words) in [left, second].into_iter().zip(NEAR_AND_MOVED) {
            text(p, pos2(x, y), Align::Min, words, strong(HEAD), t.text);
        }
        let near = at.nearest.iter().filter(|n| Some(n.0) != own).take(3);
        let mut go = None;
        for (k, (i, distance)) in near.enumerate() {
            let top = y + 14.0 + row * k as f32;
            let end = left + first;
            let back = Rect::from_x_y_ranges(left - 6.0..=end + 6.0, top..=top + row);
            let r = ui.interact(back, ui.scope_id().with(("near", k)), Sense::click());
            if r.hovered() {
                p.rect_filled(back, 6.0, t.hover);
            }
            let name = &set.entries[*i].name;
            let words = format!("{distance:.3}");
            let font = regular(BODY);
            let mut x = left;
            if self.space.by.is_some() {
                x += SIGN;
            }
            let room = end - widgets::width(p, &words, font.clone()) - x - 6.0;
            // The mark and the distance stand beside the first of two lines.
            let y = top + LINE / 2.0;
            if self.space.by.is_some() {
                let sign = self.sign_of(*i, self.space.by).and_then(|s| s.sign);
                draw::marker(p, sign, pos2(left + 5.0, y), 5.0, t, t.side);
            }
            text(p, pos2(end, y), Align::Max, words, font.clone(), t.quiet);
            widgets::name(ui, pos2(x, y), Align::Min, room, 2, name, font, t.text);
            self.seen.insert(format!("near {k}"), back);
            widgets::focus_ring(ui, &r, back.shrink(1.0), 6.0);
            widgets::describe(&r, Role::Button, name, None);
            if r.clicked() {
                go = self.state.analysed(*i);
            }
        }
        // Less than what is written as 0.001 is no movement.
        let moved = at.moved.iter().filter(|m| m.1 >= 0.0005).take(3);
        let curved = at.distance >= 0.0005 && !set.counts().is_empty();
        for (k, (m, distance)) in moved.clone().enumerate() {
            let y = y + 28.0 + LINE * k as f32;
            let words = format!("{distance:.3}");
            let end = pos2(right, y);
            let end = text(p, end, Align::Max, words, regular(BODY), t.quiet).left();
            let (short, name) = self.state.landmark_name(*m);
            let number = (m + 1).to_string();
            let short = if short.is_empty() { &number } else { short };
            let at = pos2(second, y);
            let room = end - second - 6.0;
            let r = text_within(p, at, Align::Min, room, short, strong(BODY), t.text);
            let at = pos2((r.right() + 8.0).max(second + 32.0), y);
            if widgets::width(p, name, regular(BODY)) <= end - at.x - 4.0 {
                text(p, at, Align::Min, name, regular(BODY), t.quiet);
            }
        }
        if moved.count() == 0 {
            let at = pos2(second, y + 28.0);
            let words = if curved {
                "곡선만 다릅니다"
            } else {
                "평균 형상 그대로입니다"
            };
            text(p, at, Align::Min, words, regular(BODY), t.quiet);
        }
        if let Some(k) = go {
            self.go_to(k);
        }
    }
}

/// What nothing may be written over in the plot.
struct Labels {
    area: Rect,
    lines: Vec<[Pos2; 2]>,
    points: Vec<Pos2>,
    /// The names that are there already.
    written: Vec<Rect>,
}

impl Labels {
    fn free(&self, label: Rect) -> bool {
        self.area.contains_rect(label)
            && !self.points.iter().any(|at| label.expand(5.0).contains(*at))
            && !self.written.iter().any(|w| w.intersects(label))
            && !(self.lines.iter()).any(|[a, b]| draw::crosses(label, *a, *b))
    }
}

fn is(hidden: &Hidden, group: &Group) -> bool {
    hidden.0 == group.sign && hidden.1 == group.name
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
/// goes with a gap between them and without leaving the room there is. The one in the middle
/// stays.
fn spread([a, b, c]: [f32; 3], size: f32, gap: f32, room: Rangef) -> [f32; 3] {
    let least = size + gap;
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
            let map = Map::fit([[-0.084, -0.066], [0.085, 0.071]], area, -1.0);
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
            spread([50.0, 200.0, 330.0], 80.0, 12.0, room),
            [50.0, 200.0, 330.0]
        );
        assert_eq!(
            spread([210.0, 200.0, 190.0], 80.0, 12.0, room),
            [292.0, 200.0, 108.0]
        );
        assert_eq!(
            spread([60.0, 70.0, 80.0], 80.0, 12.0, room),
            [40.0, 132.0, 224.0]
        );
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
