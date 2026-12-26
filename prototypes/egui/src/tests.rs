//! The window without a window: pointer and keyboard as events, and what they change.

mod arriving;
mod cells;
mod saving;

use std::path::{Path, PathBuf};

use eframe::egui::{
    self, Event, ImeEvent, Key, Modifiers, MouseWheelUnit, OutputCommand, PointerButton, Pos2,
    RawInput, Rect, Shape, TouchPhase, Vec2, ViewportCommand, ViewportEvent, ViewportId, vec2,
};

use glam::DVec3;
use modan3_core::library::{LandmarkValue, Library, Trace};
use modan3_study::{Mark, Model, Shelf, eye_distance, points};

use crate::draw::Map;
use crate::pictures::Pictures;
use crate::state::{Marks as _, Screen, Tool};
use crate::theme::LANDMARK_ON_MOUNT;
use crate::{App, Options};

/// Where the invented sets are if nothing else is open.
const PHOTOS: usize = 1;
const SCANS: usize = 2;
/// The closed curve.
const OUTLINE: usize = 2;

pub struct Desk {
    ctx: egui::Context,
    pub app: App,
    pub size: Vec2,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
    /// What was put on the clipboard last.
    copied: Option<String>,
    /// Whether the system was told in the last frame that something can be composed.
    composing: bool,
    /// Whether pictures and models are made. That takes long, and few tests look at them.
    making: bool,
    /// Whether the window hears in the next frame that it is to be closed, and whether it is.
    closing: bool,
    closed: bool,
    /// What the window told the system in the last frame.
    commands: Vec<ViewportCommand>,
}

impl Desk {
    fn new(screen: Screen) -> Self {
        Self::with(screen, Options::default())
    }

    pub fn with(screen: Screen, options: Options) -> Self {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, options, None);
        app.state.screen = screen;
        let sets = app.state.sets.iter().map(|s| s.id).collect();
        app.pictures = Pictures::idle(&ctx, sets);
        let mut desk = Self {
            ctx,
            app,
            size: vec2(1440.0, 900.0),
            time: 0.0,
            shapes: Vec::new(),
            copied: None,
            composing: false,
            making: false,
            closing: false,
            closed: false,
            commands: Vec::new(),
        };
        desk.frames(3);
        desk
    }

    /// Lets the threads make pictures and models from now on.
    fn make_pictures(&mut self) {
        if !self.making {
            self.making = true;
            let sets = self.app.state.sets.iter().map(|s| s.id).collect();
            self.app.pictures = Pictures::new(&self.ctx, sets);
        }
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let closing = std::mem::take(&mut self.closing);
        if closing {
            let window = input.viewports.entry(ViewportId::ROOT).or_default();
            window.events.push(ViewportEvent::Close);
        }
        let app = &mut self.app;
        app.leave_out(&mut input);
        let mut out = self.ctx.run_ui(input, |ui| {
            app.follow_closing(ui.ctx());
            app.show(ui);
        });
        let window = out.viewport_output.get(&ViewportId::ROOT);
        self.commands = window.map_or(Vec::new(), |w| w.commands.clone());
        self.closed |= closing && !self.commands.contains(&ViewportCommand::CancelClose);
        self.closing = self.commands.contains(&ViewportCommand::Close);
        self.shapes = std::mem::take(&mut out.shapes);
        self.composing = out.platform_output.ime.is_some();
        for command in &out.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.copied = Some(text.clone());
            }
        }
        out.drop_without_applying_deltas();
    }

    pub fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(Vec::new());
        }
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![button(pos, pressed, Modifiers::NONE)]);
    }

    pub fn click(&mut self, at: Pos2) {
        // Not a double click with the one before.
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(at)]);
        self.button(at, true);
        self.button(at, false);
        self.frames(2);
    }

    fn drag(&mut self, from: Pos2, by: Vec2) {
        self.time += 1.0;
        self.frame(vec![Event::PointerMoved(from)]);
        self.button(from, true);
        for step in 1..=5 {
            let at = from + by * step as f32 / 5.0;
            self.frame(vec![Event::PointerMoved(at)]);
        }
        self.button(from + by, false);
        self.frames(2);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        self.frame(vec![Event::ModifiersChanged(modifiers)]);
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            }]);
        }
        self.frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn write(&mut self, words: &str) {
        self.frame(vec![Event::Text(words.to_owned())]);
    }

    /// Until something that a thread makes is on the screen.
    fn wait_for(&mut self, name: &str) {
        self.make_pictures();
        for _ in 0..600 {
            self.frames(1);
            if self.app.seen.contains_key(name) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{name} never came");
    }

    /// That every word can be read: none is cut off at a side or lies on another.
    pub fn check_words(&self) {
        let (screen, size) = (self.app.state.screen, self.size);
        let set = &self.app.state.set().name;
        let place_of = format!("{set} at {size:?} on {screen:?}");
        let mut written: Vec<(&str, Rect)> = Vec::new();
        for clipped in &self.shapes {
            let Shape::Text(text) = &clipped.shape else {
                continue;
            };
            let seen = clipped.clip_rect;
            let words = text.galley.text();
            for row in &text.galley.rows {
                let from = text.pos + row.pos.to_vec2();
                let place = row.visuals.mesh_bounds.translate(from.to_vec2());
                let cut = place.left() < seen.left() - 0.5 || place.right() > seen.right() + 0.5;
                assert!(!cut, "{words:?} is cut off in {place_of}");
                let place = place.intersect(seen).shrink(1.0);
                if !place.is_positive() {
                    continue;
                }
                let over = (written.iter()).find(|w| w.0 != words && w.1.intersects(place));
                assert!(over.is_none(), "{words:?} on {over:?} in {place_of}");
                written.push((words, place));
            }
        }
    }

    /// Until a library that is being opened is there, or is not.
    pub fn wait_for_library(&mut self) {
        for _ in 0..600 {
            self.frames(1);
            if !self.app.import.running() {
                // What it brought is drawn from the next frame on, and heard a little later.
                self.time += 1.0;
                self.frames(2);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the library was never opened");
    }

    /// Where something was drawn in the last frame.
    pub fn at(&self, name: &str) -> Pos2 {
        let rect = self.app.seen.get(name);
        rect.unwrap_or_else(|| panic!("{name} is not on the screen"))
            .center()
    }

    /// All that is written in the window.
    fn texts(&self) -> impl Iterator<Item = &str> {
        self.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
    }

    /// Whether these words are in the window.
    pub fn says(&self, words: &str) -> bool {
        self.texts().any(|t| t.contains(words))
    }

    /// Where these words are written.
    fn written(&self, words: &str) -> Pos2 {
        let place = |s: &egui::epaint::ClippedShape| match &s.shape {
            Shape::Text(text) if text.galley.text() == words => {
                Some(text.visual_bounding_rect().center())
            }
            _ => None,
        };
        let place = self.shapes.iter().find_map(place);
        place.unwrap_or_else(|| panic!("{words} is not in the window"))
    }

    fn map(&self) -> Map {
        let fitted = || self.app.fitted(self.app.seen["canvas"]);
        self.app.editor.map.unwrap_or_else(fitted)
    }

    fn mark(&self, m: usize) -> [f64; 3] {
        self.app.state.item().landmarks[m]
            .at()
            .expect("it is placed")
    }
}

/// The left button going down or up.
fn button(pos: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    }
}

/// A key going down.
fn press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// A folder of a test. It goes with the test.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let name = format!("modan3-egui-test-{}-{name}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).expect("a directory for the test");
        Self(folder)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Options as if a library was given that is copied into this folder.
    pub fn options(&self, database: &Path) -> Options {
        Options {
            shelf: Some(Shelf::at(self.file("shelf"))),
            database: Some(database.to_owned()),
            ..Options::default()
        }
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // Something may still be saved in there.
        for _ in 0..100 {
            let _ = std::fs::remove_dir_all(&self.0);
            if !self.0.exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// A small library that Modan2 made: photographs, models, and a set without either.
pub fn modan2_library() -> PathBuf {
    let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/modan3-core");
    core.join("tests/fixtures/modan2_library/Modan2.db")
}

/// A desk with a set of seven specimens that differ in many directions, as the program keeps it:
/// with so many landmarks and with a curve or without. The last specimen is `flawed`: all its
/// landmarks lie at one place, or all points of its curve if there is one.
fn small_set(folder: &Folder, landmarks: usize, curve: bool, flawed: bool) -> Desk {
    let at = |i: usize, k: usize| {
        let (i, k) = (i as f64, k as f64);
        let x = 100.0 * k + 9.0 * (i * k).sin();
        [x, 40.0 * (k - 2.0).powi(2) + 9.0 * (2.0 * i + k * k).cos()]
    };
    let make = || -> modan3_core::Result<()> {
        let mut library = Library::create(&folder.file("shelf").join("library-1"))?;
        let set = library.add_dataset(None, "small", 2)?;
        let marks = (0..landmarks).map(|k| library.add_landmark_def(set, &format!("L{k}"), ""));
        let marks: Vec<_> = marks.collect::<Result<_, _>>()?;
        let line = curve.then(|| library.add_curve_def(set, "back", false, 10));
        let line = line.transpose()?;
        for i in 0..7 {
            let specimen = library.add_specimen(set, &format!("S{i}"))?;
            let one = |here: bool| flawed && i == 6 && here;
            let of = |k: usize| if one(!curve) { [50.0, 60.0] } else { at(i, k) };
            let values = marks.iter().enumerate();
            let values = values.map(|(k, m)| (*m, Some(LandmarkValue::At(of(k).to_vec()))));
            library.set_landmarks(specimen, &values.collect::<Vec<_>>())?;
            if let Some(line) = line {
                let trace = (0..5).map(|k| if one(curve) { [50.0, 60.0] } else { at(i, k) });
                let points = points(&trace.collect::<Vec<_>>());
                let trace = Trace {
                    points,
                    anchors: None,
                };
                library.set_trace(specimen, line, Some(&trace))?;
            }
        }
        Ok(())
    };
    make().expect("a library for the test");
    let options = Options {
        shelf: Some(Shelf::at(folder.file("shelf"))),
        ..Options::default()
    };
    let mut desk = Desk::with(Screen::Library, options);
    desk.wait_for_library();
    assert_eq!(desk.app.state.imported(), 1);
    desk.app.state.choose_set(0);
    desk
}

/// How far apart, in pixels of the picture.
fn moved(from: [f64; 3], to: [f64; 3]) -> [f64; 2] {
    [to[0] - from[0], to[1] - from[1]]
}

#[test]
fn no_words_are_cut_off_or_on_top_of_others_in_any_window() {
    for size in [
        vec2(1100.0, 700.0),
        vec2(1440.0, 900.0),
        vec2(2560.0, 1440.0),
    ] {
        for (set, screen, table) in [
            (PHOTOS, Screen::Library, false),
            (PHOTOS, Screen::Library, true),
            (SCANS, Screen::Library, true),
            (PHOTOS, Screen::Landmarks, false),
            (SCANS, Screen::Landmarks, false),
            (PHOTOS, Screen::Space, false),
            (SCANS, Screen::Space, false),
        ] {
            let mut desk = Desk::new(screen);
            desk.size = size;
            desk.app.state.choose_set(set);
            // Unfinished, which says the most.
            desk.app.state.choose(if set == PHOTOS { 2 } else { 0 });
            desk.app.library.table = table;
            desk.frames(3);
            desk.check_words();
        }
    }
}

#[test]
fn long_names_can_be_told_apart_wherever_there_are_two_lines() {
    for size in [vec2(1100.0, 700.0), vec2(1440.0, 900.0)] {
        let mut desk = Desk::new(Screen::Library);
        desk.size = size;
        for (i, e) in desk.app.state.sets[PHOTOS].entries.iter_mut().enumerate() {
            e.name = format!(
                "Estaingia 20240{}-5{}-0{}-east {i:02}",
                i % 10,
                i % 7,
                i % 9
            );
        }
        desk.app.state.words += 1;
        for i in [2, 7] {
            desk.app.state.choose(i);
            for screen in [Screen::Landmarks, Screen::Library, Screen::Space] {
                desk.app.state.screen = screen;
                desk.frames(3);
                desk.check_words();
                // One line at the top has no room for all of it.
                let names = desk.texts().filter(|t| t.starts_with("Estaingia"));
                let short = names.filter(|t| t.contains('…')).count();
                assert!(short <= usize::from(screen == Screen::Landmarks));
            }
            let near = desk
                .texts()
                .filter(|t| t.contains('\n') && t.contains("ast"));
            assert!(near.count() >= 3, "at {size:?}");
        }
    }
}

#[test]
fn the_name_in_the_plot_covers_no_specimen() {
    let mut desk = Desk::new(Screen::Space);
    let mut written = 0;
    for i in 0..desk.app.state.set().entries.len() {
        desk.app.state.choose(i);
        desk.frames(2);
        desk.check_words();
        let Some(name) = desk.app.seen.get("name in the plot") else {
            continue;
        };
        written += 1;
        let points = desk.app.seen.iter().filter(|s| s.0.starts_with("point "));
        assert!(
            points
                .into_iter()
                .all(|(_, at)| !name.contains(at.center()))
        );
    }
    assert!(written > 5, "{written}");
}

#[test]
fn a_set_without_groups_has_a_border_all_the_same() {
    let mut desk = Desk::new(Screen::Space);
    for v in &mut desk.app.state.sets[PHOTOS].variables {
        v.values.truncate(1);
    }
    for e in &mut desk.app.state.sets[PHOTOS].entries {
        e.values.fill(None);
    }
    desk.app.space = crate::space::Look::new(desk.app.state.set());
    desk.frames(2);
    assert!(desk.says("무리 테두리") && desk.app.seen.contains_key("border"));
    desk.check_words();
}

#[test]
fn a_specimen_is_chosen_in_the_sheet_and_opened_with_the_button() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("cell 3"));
    assert_eq!(desk.app.state.selected(), 3);
    desk.click(desk.at("edit"));
    assert!(desk.app.state.screen == Screen::Landmarks);
}

#[test]
fn the_search_finds_names_places_and_genera() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("search"));
    desk.write("ke-00");
    desk.app.seen.clear();
    desk.frames(2);
    assert!(desk.app.seen.contains_key("cell 0"));
    assert!(!desk.app.seen.contains_key("cell 6"));
}

/// As an input method sends it: every step of a letter before the letter itself.
fn compose(desk: &mut Desk, steps: &[&str], word: &str) {
    for step in steps {
        let preedit = ImeEvent::Preedit {
            text: (*step).to_owned(),
            active_range_chars: None,
        };
        desk.frame(vec![Event::Ime(preedit)]);
        desk.frames(1);
    }
    desk.frame(vec![Event::Ime(ImeEvent::Commit(word.to_owned()))]);
}

#[test]
fn korean_is_composed_in_the_table() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.library.table = true;
    desk.frames(2);
    desk.click(desk.at("note 3"));
    compose(&mut desk, &["ㅎ", "하", "한"], "한");
    compose(&mut desk, &["ㅆ", "쏘", "쏙"], "쪽");
    assert_eq!(desk.app.state.selected(), 3);
    desk.key(Key::Enter, Modifiers::NONE);
    assert_eq!(desk.app.state.set().entries[3].note, "한쪽");
}

#[test]
fn a_row_stays_while_its_name_is_typed_even_if_the_search_no_longer_finds_it() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.library.table = true;
    desk.click(desk.at("search"));
    desk.write("KE-004");
    desk.frames(2);
    desk.click(desk.at("name 3"));
    desk.key(Key::A, Modifiers::COMMAND);
    compose(&mut desk, &["ㄱ", "가"], "가");
    desk.frames(2);
    compose(&mut desk, &["ㅇ", "으", "은"], "은");
    desk.key(Key::Enter, Modifiers::NONE);
    assert_eq!(desk.app.state.sets[PHOTOS].entries[3].name, "가은");
    let there = |desk: &mut Desk| {
        desk.app.seen.clear();
        desk.frames(2);
        desk.app.seen.contains_key("row 3")
    };
    assert!(there(&mut desk));
    desk.key(Key::Escape, Modifiers::NONE);
    assert!(!there(&mut desk));
}

#[test]
fn a_landmark_follows_the_pointer_and_goes_back() {
    let mut desk = Desk::new(Screen::Landmarks);
    let before = desk.mark(3);
    let scale = desk.map().scale;
    desk.drag(desk.at("mark 3"), vec2(30.0, -12.0));
    let [x, y] = moved(before, desk.mark(3));
    assert!((x - 30.0 / scale).abs() < 0.2 && (y + 12.0 / scale).abs() < 0.2);
    desk.key(Key::ArrowRight, Modifiers::NONE);
    assert!((moved(before, desk.mark(3))[0] - x - 1.0).abs() < 1e-6);
    desk.key(Key::Z, Modifiers::COMMAND);
    desk.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(desk.mark(3), before);
}

#[test]
fn a_missing_landmark_is_placed_where_the_picture_is_pressed() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.app.state.choose(2);
    desk.frames(2);
    let open = desk.app.state.item().next_open().expect("one is missing");
    let at = desk.at(&format!("mark {open}")) + vec2(14.0, 5.0);
    desk.click(at);
    assert!(desk.app.state.item().complete());
    let placed = desk.at(&format!("mark {open}"));
    assert!(placed.distance(at) < 0.5, "{placed:?} instead of {at:?}");
    desk.key(Key::Delete, Modifiers::NONE);
    assert!(!desk.app.state.item().complete());
}

#[test]
fn a_typed_coordinate_belongs_to_the_landmark_it_was_typed_for() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.click(desk.at("mark 4"));
    let other = desk.mark(5);
    desk.click(desk.at("field x"));
    desk.key(Key::A, Modifiers::COMMAND);
    desk.write("321.5");
    desk.click(desk.at("mark 5"));
    assert_eq!(desk.mark(4)[0], 321.5);
    assert_eq!(desk.mark(5), other);
    assert_eq!(desk.app.state.mark, Some(5));
}

#[test]
fn the_wheel_enlarges_what_is_under_the_pointer() {
    let mut desk = Desk::new(Screen::Landmarks);
    let at = desk.at("mark 9");
    let far = desk.at("mark 1").distance(at);
    desk.frame(vec![Event::PointerMoved(at)]);
    desk.frame(vec![Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, 2.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    }]);
    desk.frames(20);
    assert!(desk.at("mark 9").distance(at) < 0.5);
    assert!(desk.at("mark 1").distance(desk.at("mark 9")) > 1.1 * far);
    let before = desk.mark(9);
    desk.app.state.tool = Tool::Select;
    desk.drag(at + vec2(60.0, 0.0), vec2(-40.0, 25.0));
    assert!(desk.at("mark 9").distance(at + vec2(-40.0, 25.0)) < 0.5);
    assert_eq!(desk.mark(9), before);
}

#[test]
fn a_curve_takes_its_semi_landmarks_along() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.app.state.tool = Tool::Curve;
    desk.app.state.curve = Some(0);
    desk.frames(2);
    let before = desk.app.state.semi_landmarks(0).expect("they are there");
    let stepper = desk.app.seen["stepper 0"];
    desk.click(stepper.right_center() - vec2(14.0, 0.0));
    let more = desk.app.state.semi_landmarks(0).expect("they are there");
    assert_eq!(more.len(), before.len() + 1);
    let trace = desk.app.state.item().traces[0].clone();
    let point = desk.map().to(trace[8]);
    desk.drag(point, vec2(0.0, -25.0));
    let after = &desk.app.state.item().traces[0];
    assert!(after[8][1] < trace[8][1] - 20.0 / desk.map().scale);
    assert_ne!(desk.app.state.semi_landmarks(0), Some(more));
    desk.app.state.curve = Some(OUTLINE);
    desk.frames(2);
    let rough = desk.app.state.outline_again(OUTLINE);
    let stepper = desk.app.seen["stepper 2"];
    desk.click(stepper.right_center() - vec2(14.0, 0.0));
    assert_ne!(desk.app.state.outline_again(OUTLINE), rough);
}

#[test]
fn points_in_the_plot_lead_to_their_specimens() {
    let mut desk = Desk::new(Screen::Space);
    desk.click(desk.at("point 5"));
    assert_eq!(desk.app.state.selected(), 5);
    assert!(desk.app.space.place.is_none());
    desk.drag(desk.at("point 5"), vec2(-60.0, 40.0));
    let place = desk.app.space.place.expect("it was dragged away");
    desk.drag(desk.at("place"), vec2(30.0, 0.0));
    let on = desk.app.space.place.expect("it is still away");
    assert!(on[0] > place[0] && (on[1] - place[1]).abs() < 1e-9);
}

#[test]
fn the_place_can_be_dragged_however_small_the_plot_is() {
    let mut desk = Desk::new(Screen::Space);
    let mut small = [0; 2];
    let low = (240..=700).step_by(8).map(|h| vec2(1100.0, h as f32));
    let narrow = (600..=1100).step_by(8).map(|w| vec2(w as f32, 700.0));
    for size in low.chain(narrow) {
        desk.size = size;
        desk.frames(2);
        let plot = desk.app.seen["points"];
        // Too small for the ring.
        if plot.is_positive() && plot.size().min_elem() < 28.0 {
            for k in [0, 1] {
                small[k] += usize::from(plot.size()[k] < 28.0);
            }
            desk.drag(plot.center(), vec2(9.0, -5.0));
            let place = desk.app.space.place.expect("it was dragged there");
            assert!(place.iter().all(|v| v.is_finite()));
        }
    }
    assert!(small[0] > 1 && small[1] > 1, "{small:?}");
}

/// The window is never smaller than the screens need, but its points could become larger.
#[test]
fn no_key_enlarges_the_whole_window() {
    let mut desk = Desk::new(Screen::Library);
    for key in [Key::Plus, Key::Equals, Key::Minus] {
        desk.key(key, Modifiers::COMMAND);
        desk.frames(2);
        assert_eq!(desk.ctx.zoom_factor(), 1.0, "after {key:?}");
    }
}

#[test]
fn a_shape_that_differs_only_in_a_curve_is_not_called_the_mean() {
    for landmarks in [0, 4] {
        let folder = Folder::new(&format!("curve-{landmarks}"));
        let mut desk = small_set(&folder, landmarks, true, false);
        desk.app.state.screen = Screen::Space;
        for i in 0..7 {
            desk.app.state.choose(i);
            desk.frames(2);
            assert!(!desk.says("평균 형상 그대로입니다"));
            assert_eq!(desk.says("곡선만 다릅니다"), landmarks == 0);
            desk.check_words();
        }
        desk.app.space.place = Some([0.0; 2]);
        desk.frames(2);
        assert!(desk.says("평균 형상 그대로입니다"));
    }
}

#[test]
fn a_specimen_without_a_shape_is_not_taken_for_a_changed_one() {
    for curve in [false, true] {
        let folder = Folder::new(if curve { "flawed-curve" } else { "flawed" });
        let mut desk = small_set(&folder, 4, curve, true);
        desk.app.state.choose(6);
        desk.frames(2);
        assert_eq!(desk.app.state.analysed(6), None);
        assert!(desk.says("한 자리에 모여 있어") && !desk.says("바뀐 랜드마크"));
        desk.check_words();
        desk.app.state.move_mark(0, [1.0, 2.0, 0.0]);
        desk.frames(2);
        assert!(!desk.says("한 자리에 모여 있어") && desk.says("바뀐 랜드마크"));
        desk.app.state.choose(0);
        desk.frames(2);
        assert!(desk.app.seen.contains_key("bent"));
    }
}

#[test]
fn a_model_is_marked_on_its_surface_and_turned_beside_it() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.app.state.choose_set(SCANS);
    desk.wait_for("view 0");
    desk.app.state.remove_mark(2);
    desk.frames(1);
    let view = desk.app.seen["view 0"];
    desk.click(view.center() + vec2(0.0, 12.0));
    let [x, y, z] = desk.mark(2);
    assert!(x.abs() < 0.2 && y.abs() < 0.4 && z > 0.1, "{x} {y} {z}");
    let before = desk.app.editor.camera.rotation;
    let ground = view.left_top() + vec2(12.0, 12.0);
    desk.drag(ground, vec2(50.0, 0.0));
    assert!(desk.app.editor.camera.rotation.angle_between(before) > 0.1);
    assert_eq!(desk.mark(2), [x, y, z]);
}

#[test]
fn an_unreadable_file_is_named_in_the_window() {
    let options = crate::read_options(["/nowhere/skull.obj".into()].into_iter());
    let notice = options.notice.expect("there is no such file");
    assert!(notice.starts_with("skull.obj"));
    let mut desk = Desk::new(Screen::Library);
    desk.app.notice = Some(notice);
    desk.frames(2);
    assert!(desk.app.seen.contains_key("notice"));
}

#[test]
fn groups_can_be_hidden_one_by_one() {
    let mut desk = Desk::new(Screen::Space);
    let photos = &desk.app.state.sets[PHOTOS];
    let groups = photos.legend(photos.grouping());
    let own = groups.iter().position(|g| g.members.contains(&0));
    let own = own.expect("every specimen is in a group");
    desk.app.seen.remove("point 0");
    desk.click(desk.at(&format!("group {own}")));
    desk.app.seen.clear();
    desk.frames(1);
    assert!(!desk.app.seen.contains_key("point 0"));
    assert!(desk.app.seen.contains_key("point 5"));
}

#[test]
fn an_outermost_landmark_stays_under_the_pointer_that_drags_it() {
    let mut desk = Desk::new(Screen::Landmarks);
    for (m, by) in [(17, vec2(0.0, 40.0)), (0, vec2(5.0, -30.0))] {
        let from = desk.at(&format!("mark {m}"));
        let (before, scale) = (desk.mark(m), desk.map().scale);
        desk.frame(vec![Event::PointerMoved(from)]);
        desk.button(from, true);
        for step in 1..=4 {
            let at = from + by * step as f32 / 4.0;
            desk.frame(vec![Event::PointerMoved(at)]);
        }
        desk.frames(60);
        desk.button(from + by, false);
        let [x, y] = moved(before, desk.mark(m));
        let [u, v] = [by.x, by.y].map(|v| f64::from(v) / scale);
        assert!((x - u).abs() < 0.2 && (y - v).abs() < 0.2, "{x} {y}");
        assert!(desk.at(&format!("mark {m}")).distance(from + by) < 0.5);
    }
}

#[test]
fn placing_a_landmark_far_out_does_not_move_the_picture() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.app.state.choose(2);
    desk.frames(2);
    let other = desk.at("mark 0");
    let at = desk.at("mark 17") + vec2(0.0, 40.0);
    desk.click(at);
    assert!(desk.app.state.item().complete());
    assert!(desk.at("mark 17").distance(at) < 0.5);
    assert!(desk.at("mark 0").distance(other) < 0.5);
}

/// A desk with the scans, once the first model is made.
fn scans() -> Desk {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.app.state.choose_set(SCANS);
    desk.wait_for("view 0");
    desk
}

/// A desk with the scans, but only their landmarks are left.
fn landmarks_alone() -> Desk {
    let mut desk = Desk::new(Screen::Landmarks);
    for e in &mut desk.app.state.sets[SCANS].entries {
        e.model = None;
    }
    desk.app.state.choose_set(SCANS);
    desk.frames(3);
    desk
}

#[test]
fn arrow_keys_move_a_landmark_over_a_model() {
    let mut desk = scans();
    for m in [0, 1, 2, 4, 11] {
        desk.app.state.mark = Some(m);
        desk.frames(1);
        let before = desk.mark(m);
        desk.key(Key::ArrowDown, Modifiers::NONE);
        let one = moved(before, desk.mark(m))[1];
        assert!(one < 0.0, "landmark {m} moved by {one}");
        desk.key(Key::ArrowDown, Modifiers::SHIFT);
        let more = moved(before, desk.mark(m))[1];
        assert!(more < 8.0 * one, "landmark {m} moved by {more} after {one}");
        desk.key(Key::Z, Modifiers::COMMAND);
        assert_eq!(desk.mark(m), before);
    }
}

/// Scanners measure in their own units and from anywhere, and not every format can be opened.
#[test]
fn landmarks_are_in_sight_also_if_the_model_cannot_be_opened() {
    let [without, unreadable] = [false, true].map(|unreadable| {
        let mut desk = Desk::new(Screen::Landmarks);
        let entries = &mut desk.app.state.sets[SCANS].entries;
        for (i, e) in entries.iter_mut().enumerate() {
            e.model = unreadable.then(|| Model::File("/nowhere/skull.ply".into()));
            for m in &mut e.landmarks {
                if let Mark::At(at) = m {
                    // Not as the mean lies.
                    let [x, y, z] = *at;
                    *m = Mark::At([y, -x, z].map(|v| 40.0 * v + 100.0 + 300.0 * i as f64));
                }
            }
        }
        desk.app.state.choose_set(SCANS);
        desk.make_pictures();
        [0, 1].map(|i| {
            desk.app.state.choose(i);
            for _ in 0..600 {
                desk.frames(1);
                if !unreadable || desk.says("모델을 열지 못했습니다.") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            desk.frames(2);
            assert_eq!(unreadable, desk.says("모델을 열지 못했습니다."));
            let view = desk.app.seen["view 0"];
            let numbers = desk.app.seen.iter();
            let numbers = numbers
                .filter(|(name, at)| name.starts_with("number ") && view.contains_rect(**at));
            assert!(numbers.count() > 12, "specimen {i}");
            let before = desk.mark(3);
            desk.app.state.mark = Some(3);
            desk.key(Key::ArrowRight, Modifiers::NONE);
            assert_ne!(desk.mark(3), before);
            desk.app.editor.camera
        })
    });
    assert!(without == unreadable, "not seen from the same side");
}

#[test]
fn keys_during_a_drag_change_nothing_else() {
    for (key, modifiers) in [
        (Key::PageDown, Modifiers::NONE),
        (Key::Z, Modifiers::COMMAND),
    ] {
        let mut desk = Desk::new(Screen::Landmarks);
        desk.app.state.choose(5);
        desk.frames(2);
        let works = |desk: &Desk| {
            let items = desk.app.state.sets[PHOTOS].entries.iter();
            items
                .map(|i| (i.landmarks.clone(), i.traces.clone()))
                .collect::<Vec<_>>()
        };
        let before = works(&desk);
        let from = desk.at("mark 3");
        desk.frame(vec![Event::PointerMoved(from)]);
        desk.button(from, true);
        desk.frame(vec![Event::PointerMoved(from + vec2(20.0, 10.0))]);
        desk.key(key, modifiers);
        desk.frame(vec![Event::PointerMoved(from + vec2(60.0, 30.0))]);
        desk.frames(2);
        desk.button(from + vec2(60.0, 30.0), false);
        assert!(
            works(&desk)[6] == before[6],
            "the next specimen after {key:?}"
        );
        while desk.app.state.can_undo() {
            desk.app.state.undo();
        }
        assert!(works(&desk) == before, "not all is undone after {key:?}");
    }
}

#[test]
fn enter_in_the_search_stays_in_the_library() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("search"));
    desk.write("KE");
    desk.key(Key::Enter, Modifiers::NONE);
    desk.frames(2);
    assert_eq!(desk.app.state.screen, Screen::Library);
    // Without a field it opens the specimen.
    desk.key(Key::Enter, Modifiers::NONE);
    assert_eq!(desk.app.state.screen, Screen::Landmarks);
}

#[test]
fn undo_works_only_where_its_button_is() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.state.remove_mark(4);
    desk.app.state.choose(3);
    desk.frames(1);
    desk.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(desk.app.state.selected(), 3);
    assert_eq!(desk.app.state.sets[PHOTOS].entries[0].placed(), 17);
}

#[test]
fn a_row_that_was_typed_in_does_not_stay_in_the_sheet() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.library.table = true;
    desk.frames(2);
    desk.click(desk.at("note 3"));
    desk.write("x");
    desk.app.library.table = false;
    desk.frames(2);
    desk.click(desk.at("search"));
    desk.write("zzzz");
    desk.frames(2);
    assert!(!desk.app.seen.contains_key("cell 3"));
}

#[test]
fn a_place_in_the_plot_is_given_up_for_another_specimen() {
    let mut desk = Desk::new(Screen::Space);
    desk.drag(desk.at("point 5"), vec2(-60.0, 40.0));
    assert!(desk.app.space.place.is_some());
    desk.app.state.screen = Screen::Library;
    desk.frames(2);
    desk.click(desk.at("cell 3"));
    desk.app.state.screen = Screen::Space;
    desk.frames(2);
    assert!(desk.app.space.place.is_none());
}

#[test]
fn landmarks_stay_within_the_photograph() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.click(desk.at("mark 4"));
    let before = desk.mark(4);
    for words in ["99999", "-5"] {
        desk.click(desk.at("field y"));
        desk.key(Key::A, Modifiers::COMMAND);
        desk.write(words);
        desk.key(Key::Enter, Modifiers::NONE);
        desk.frames(2);
        assert_eq!(desk.mark(4), before, "after typing {words}");
        assert!(desk.says("y는 0부터 1100까지입니다"));
    }
    desk.click(desk.at("mark 5"));
    assert!(!desk.says("까지입니다"));
    desk.click(desk.at("mark 4"));
    assert!(!desk.says("까지입니다"));
    desk.drag(desk.at("mark 4"), vec2(0.0, -2000.0));
    assert_eq!(desk.mark(4)[1], 0.0);
    desk.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(desk.mark(4)[1], 0.0);
}

#[test]
fn a_refused_coordinate_is_not_reported_for_another_specimen() {
    for go in [
        (|desk: &mut Desk| desk.key(Key::PageDown, Modifiers::NONE)) as fn(&mut Desk),
        |desk| {
            desk.app.state.screen = Screen::Library;
            desk.frames(1);
            desk.app.state.screen = Screen::Landmarks;
        },
        |desk| desk.key(Key::ArrowRight, Modifiers::NONE),
    ] {
        let mut desk = Desk::new(Screen::Landmarks);
        desk.click(desk.at("mark 0"));
        desk.click(desk.at("field x"));
        desk.key(Key::A, Modifiers::COMMAND);
        desk.write("9999");
        desk.key(Key::Enter, Modifiers::NONE);
        desk.frames(1);
        assert!(desk.says("x는 0부터"));
        go(&mut desk);
        desk.frames(2);
        assert!(!desk.says("x는 0부터"));
    }
}

#[test]
fn up_and_down_keep_to_the_column() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("cell 3"));
    let column = desk.at("cell 3").x;
    for key in [[Key::ArrowDown; 6], [Key::ArrowUp; 6]].concat() {
        desk.key(key, Modifiers::NONE);
        desk.frames(12);
        let now = desk.app.state.selected();
        let x = desk.at(&format!("cell {now}")).x;
        // Shorter rows end before it.
        assert!(x < column + 1.0, "{now} at {x}, not {column}");
    }
    assert_eq!(desk.app.state.selected(), 3);
}

#[test]
fn shift_makes_steps_of_ten() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.click(desk.at("mark 2"));
    let before = desk.mark(2);
    desk.key(Key::ArrowRight, Modifiers::SHIFT);
    desk.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(moved(before, desk.mark(2)), [10.0, 1.0]);
}

#[test]
fn fitting_shows_a_model_from_its_front_again() {
    let mut desk = scans();
    let front = desk.app.editor.camera.rotation;
    desk.drag(
        desk.app.seen["view 0"].left_top() + vec2(12.0, 12.0),
        vec2(80.0, 30.0),
    );
    assert!(desk.app.editor.camera.rotation.angle_between(front) > 0.1);
    desk.click(desk.at("fit"));
    assert!(desk.app.editor.camera.rotation.angle_between(front) < 1e-3);
}

#[test]
fn perspective_is_chosen_once_for_all_specimens_and_has_no_scale() {
    let mut desk = scans();
    let shown = |desk: &Desk| {
        let scale = desk.app.seen.contains_key("scale");
        (desk.app.editor.perspective, scale)
    };
    assert_eq!(shown(&desk), (false, true));
    let places = |desk: &Desk| {
        let marks = 0..desk.app.state.item().landmarks.len();
        let places = marks.map(|m| desk.at(&format!("mark {m}")));
        places.collect::<Vec<_>>()
    };
    let foot = |desk: &Desk| {
        let height = desk.app.seen["view 0"].bottom();
        let own = |s: &&egui::epaint::ClippedShape| s.clip_rect.top() >= height;
        let words = desk.shapes.iter().filter(own);
        let words = words.filter_map(|s| match &s.shape {
            Shape::Text(t) => Some((t.galley.text().to_owned(), t.pos)),
            _ => None,
        });
        words.collect::<Vec<_>>()
    };
    let (flat, before) = (places(&desk), foot(&desk));
    desk.click(desk.written("원근"));
    assert_eq!(shown(&desk), (true, false));
    // Everything else at the foot stays where it is.
    let after = foot(&desk);
    assert_eq!(after.len() + 1, before.len());
    assert!(after.iter().all(|w| before.contains(w)) && desk.says("100%"));
    let gaps = places(&desk);
    let gaps = gaps.iter().zip(&flat).map(|(a, b)| a.distance(*b));
    assert!(gaps.fold(0.0, f32::max) > 8.0);

    desk.app.state.choose(1);
    desk.wait_for("view 0");
    assert_eq!(shown(&desk), (true, false));
    desk.click(desk.at("fit"));
    assert_eq!(shown(&desk), (true, false));
    // Photographs have a scale and nothing to choose.
    desk.app.state.choose_set(PHOTOS);
    desk.frames(2);
    assert!(!desk.says("원근") && desk.app.seen.contains_key("scale"));
    desk.app.state.choose_set(SCANS);
    desk.wait_for("view 0");
    assert_eq!(shown(&desk), (true, false));
    desk.app.state.choose(0);
    desk.wait_for("view 0");
    desk.click(desk.written("직교"));
    assert_eq!(shown(&desk), (false, true));
    assert_eq!(places(&desk), flat);
}

#[test]
fn a_model_is_marked_and_a_landmark_dragged_where_the_pointer_is_in_perspective() {
    let mut desk = scans();
    desk.app.editor.perspective = true;
    desk.app.state.remove_mark(2);
    desk.frames(2);
    let ground = desk.app.seen["view 0"].left_top() + vec2(12.0, 12.0);
    desk.drag(ground, vec2(25.0, 10.0));
    let at = desk.app.seen["view 0"].center() + vec2(8.0, -70.0);
    desk.click(at);
    assert!(desk.app.state.item().complete());
    assert!(desk.at("mark 2").distance(at) < 0.1);
    desk.drag(at, vec2(-14.0, 60.0));
    let to = desk.at("mark 2");
    assert!(to.distance(at + vec2(-14.0, 60.0)) < 0.1, "{to:?}");
    // Far enough to tell the steps from those without perspective.
    desk.key(Key::ArrowDown, Modifiers::SHIFT);
    let gap = desk.at("mark 2") - to - vec2(0.0, 10.0);
    assert!(gap.length() < 0.05, "{gap:?}");
}

#[test]
fn the_eye_is_as_far_away_as_the_size_of_the_specimen_asks_for() {
    for mut desk in [scans(), landmarks_alone()] {
        desk.app.editor.perspective = true;
        desk.frames(2);
        let entry = desk.app.state.item();
        let placed = |(m, mark): (usize, &Mark)| Some((m, DVec3::from_array(mark.at()?)));
        let marks = entry.landmarks.iter().enumerate().filter_map(placed);
        let marks: Vec<(usize, DVec3)> = marks.collect();
        let seen: Vec<DVec3> = if let Some(model) = &entry.model {
            let mesh = model.mesh().expect("it is on the screen");
            let corners = mesh.triangles().iter().flatten();
            let corners = corners.map(|i| mesh.vertices()[*i as usize]);
            corners.map(DVec3::from_array).collect()
        } else {
            marks.iter().map(|m| m.1).collect()
        };
        let low = seen.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let high = seen.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        let centre = low.midpoint(high);
        let radius = seen.iter().map(|v| v.distance(centre)).fold(0.0, f64::max);
        let eye = eye_distance((high - low).to_array(), radius);
        assert!(eye < 3.96, "{eye} does not differ from that of a ball");

        let (view, camera) = (desk.app.seen["view 0"], desk.app.editor.camera);
        for (m, at) in marks {
            let at = camera.rotation.as_dquat() * ((at - centre) / radius);
            let larger = (eye / (eye - at.z)) as f32;
            let points = 0.5 * camera.zoom * view.size().min_elem() * larger;
            let expected = view.center() + points * vec2(at.x as f32, -at.y as f32);
            let found = desk.at(&format!("mark {m}"));
            assert!(found.distance(expected) < 0.05, "{found:?} {expected:?}");
        }
    }
}

#[test]
fn the_magnifier_shows_the_same_perspective_only_larger() {
    let mut desk = landmarks_alone();
    desk.app.editor.perspective = true;
    // Small, so that some others are in the glass as well.
    desk.app.editor.camera.zoom = 0.1;
    desk.frames(2);
    let held = desk.at("mark 3");
    desk.click(held);
    let glass = desk.app.seen["magnifier"];
    let marks = 0..desk.app.state.item().landmarks.len();
    let places = marks.map(|m| glass.center() + 4.0 * (desk.at(&format!("mark {m}")) - held));
    // Nothing lies on the one in the middle.
    let shown = |at: &Pos2| glass.contains(*at) && at.distance(glass.center()) > 12.0;
    let expected: Vec<Pos2> = places.filter(shown).collect();
    let own = desk.shapes.iter().filter(|s| s.clip_rect == glass);
    let dots = own.filter_map(|s| match &s.shape {
        Shape::Circle(c) if c.fill == LANDMARK_ON_MOUNT => Some(c.center),
        _ => None,
    });
    let dots: Vec<Pos2> = dots.collect();
    assert!(dots.len() > 2 && dots.len() == expected.len(), "{dots:?}");
    for (found, expected) in dots.iter().zip(&expected) {
        assert!(found.distance(*expected) < 0.2, "{found:?} {expected:?}");
    }
}

#[test]
fn landmarks_alone_are_moved_in_the_plane_of_the_view_in_perspective() {
    let mut desk = landmarks_alone();
    desk.app.editor.perspective = true;
    desk.frames(2);
    assert!(desk.says("직교") && !desk.app.seen.contains_key("scale"));
    let depth = |desk: &Desk, m: usize| {
        let at = desk.mark(m).map(|v| v as f32);
        (desk.app.editor.camera.rotation * glam::Vec3::from_array(at)).z
    };
    let (from, before) = (desk.at("mark 3"), depth(&desk, 3));
    desk.drag(from, vec2(40.0, -30.0));
    assert!(desk.at("mark 3").distance(from + vec2(40.0, -30.0)) < 0.1);
    assert!((depth(&desk, 3) - before).abs() < 1e-4);
    // Someone types a place at the eye, or behind it, or far away.
    let towards = desk.app.editor.camera.rotation.inverse() * glam::Vec3::Z;
    for far in [2.0, 5.0, 100.0, 1e5, -1e5] {
        let to = (far * towards + 0.05 * glam::Vec3::X).to_array();
        desk.app.state.move_mark(3, to.map(f64::from));
        for four in [false, true] {
            desk.app.editor.four = four;
            desk.frames(2);
            let at = desk.at("mark 3");
            assert!(at.x.is_finite() && at.y.is_finite(), "{far}: {at:?}");
        }
        for shape in &desk.shapes {
            let place = shape.shape.visual_bounding_rect();
            assert!(!place.any_nan(), "{far}: {:?}", shape.shape);
        }
    }
}

#[test]
fn the_bar_has_room_for_long_names_in_the_smallest_window() {
    let mut desk = Desk::new(Screen::Landmarks);
    desk.size = vec2(1024.0, 768.0);
    let set = &mut desk.app.state.sets[SCANS];
    for (i, e) in set.entries.iter_mut().enumerate() {
        e.name = format!("Estaingia bilobata Pocock 2024-{i:03} left cheek, second scan");
    }
    desk.app.state.words += 1;
    desk.app.state.choose_set(SCANS);
    desk.wait_for("view 0");
    for four in [false, true] {
        desk.app.editor.four = four;
        desk.frames(2);
        desk.check_words();
        let [name, view] = ["Esta", "직교"].map(|start| {
            let mut own = desk.shapes.iter().filter_map(|s| match &s.shape {
                Shape::Text(t) if s.clip_rect.bottom() < 60.0 => {
                    let rect = t.visual_bounding_rect();
                    t.galley.text().starts_with(start).then_some(rect)
                }
                _ => None,
            });
            own.next().expect("it is in the bar")
        });
        assert!(name.width() > 100.0 && name.right() < view.left());
        assert!(desk.written("원근").x < desk.written("한 뷰").x);
        let count = desk.app.state.set().entries.len();
        assert!(desk.says(&format!("1 / {count}")), "four views: {four}");
    }
}

#[test]
fn the_specimen_chosen_elsewhere_is_in_view_in_the_library() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.state.screen = Screen::Landmarks;
    desk.app.state.choose(40);
    desk.frames(2);
    desk.app.state.screen = Screen::Library;
    desk.frames(20);
    let window = Rect::from_min_size(Pos2::ZERO, desk.size);
    assert!(window.contains_rect(desk.app.seen["cell 40"]));
}

#[test]
fn a_file_is_opened_or_the_reason_is_given_in_korean() {
    let folder = Folder::new("models");
    let corners = |far: f64| {
        let far = format!("{far:e}");
        format!("v 5 5 5\nv {far} 5 5\nv 5 {far} 5\nv 5 5 {far}\n")
    };
    let sides = "f 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";
    for (words, expected) in [
        (corners(6.0) + sides, None),
        (corners(6.0), Some("면이 없습니다")),
        (corners(5.0) + sides, Some("크기가 0")),
        (corners(1e200) + sides, Some("크기가 0")),
        (corners(6.0) + "f 1 2 9\n", Some("없는 꼭짓점")),
        ("v 1 2\n".to_owned(), Some("1번째 줄")),
    ] {
        let path = folder.file("stone.obj");
        std::fs::write(&path, &words).expect("the file of the test");
        let options = crate::read_options([path.into_os_string()].into_iter());
        let notice = options.notice;
        assert_eq!(notice.is_none(), expected.is_none(), "{words}: {notice:?}");
        let notice = notice.unwrap_or_default();
        assert!(notice.contains(expected.unwrap_or("")), "{words}: {notice}");
    }
}

/// As on disks that were written before file names were UTF-8.
#[cfg(unix)]
#[test]
fn a_name_that_is_no_text_is_a_name_as_well() {
    use std::os::unix::ffi::OsStringExt as _;
    let named = |end: &[u8]| std::ffi::OsString::from_vec([b"/nowhere/\xc7\xd1", end].concat());
    let options = crate::read_options([named(b".db")].into_iter());
    assert_eq!(options.database, Some(named(b".db").into()));
    let options = crate::read_options([named(b".obj")].into_iter());
    assert!(options.notice.is_some_and(|n| n.contains(".obj 파일을")));
}

#[test]
fn every_screen_shows_every_set_of_a_library() {
    let folder = Folder::new("screens");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    let count = desk.app.state.imported();
    assert!(count > 1);
    // The smallest window that there can be, and one that a system makes even smaller.
    let sizes = [vec2(1440.0, 900.0), vec2(1100.0, 700.0), vec2(640.0, 400.0)];
    for (n, size) in sizes.into_iter().enumerate() {
        desk.size = size;
        for set in 0..desk.app.state.sets.len() {
            desk.app.state.choose_set(set);
            for (screen, other) in [
                (Screen::Library, false),
                (Screen::Library, true),
                (Screen::Landmarks, false),
                (Screen::Landmarks, true),
                (Screen::Space, false),
            ] {
                desk.app.state.screen = screen;
                desk.frames(1);
                desk.app.library.table = other;
                desk.app.editor.four = other;
                desk.app.editor.perspective = other;
                desk.frames(2);
                if n < 2 {
                    desk.check_words();
                }
                // Also with no landmark in hand.
                desk.app.state.mark = None;
                desk.frames(1);
            }
        }
    }
}

#[test]
fn what_a_library_has_none_of_is_not_missed() {
    let folder = Folder::new("empty");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    // Nothing chosen, nothing to compare, nothing to place.
    let set = desk.app.state.set;
    desk.app.state.sets[set].entries.clear();
    desk.app.state.sets[set].study = Err("표본이 없습니다.".to_owned());
    let id = desk.app.state.sets[set].id;
    desk.app.looks.remove(&id);
    for screen in [Screen::Library, Screen::Landmarks, Screen::Space] {
        desk.app.state.screen = screen;
        desk.frames(2);
        for key in [Key::ArrowDown, Key::Enter, Key::Delete, Key::PageDown] {
            desk.key(key, Modifiers::NONE);
            desk.app.state.screen = screen;
        }
        desk.check_words();
    }
}

#[test]
fn a_library_is_chosen_unless_the_user_already_does_something() {
    for touched in [false, true] {
        let folder = Folder::new(if touched { "touched" } else { "calm" });
        // It was imported some other day.
        Desk::with(Screen::Library, folder.options(&modan2_library())).wait_for_library();
        let mut options = folder.options(&modan2_library());
        options.database = None;
        let ctx = egui::Context::default();
        let mut desk = Desk {
            app: App::new(&ctx, options, None),
            ctx,
            size: vec2(1440.0, 900.0),
            time: 0.0,
            shapes: Vec::new(),
            copied: None,
            composing: false,
            making: true,
            closing: false,
            closed: false,
            commands: Vec::new(),
        };
        if touched {
            desk.app.touched = true;
        }
        desk.wait_for_library();
        let own = desk.app.state.imported();
        assert!(own > 0);
        assert_eq!(desk.app.state.set < own, !touched);
        assert!(!desk.app.state.set().entries.is_empty());
        assert!(!desk.says("가져왔습니다"), "that was another day");
    }
}

#[test]
fn a_library_that_is_opened_again_takes_the_place_of_the_first() {
    let folder = Folder::new("again");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    let ids = |desk: &Desk| -> Vec<u64> { desk.app.state.sets.iter().map(|s| s.id).collect() };
    let (before, own) = (ids(&desk), desk.app.state.imported());
    desk.app.state.move_mark(0, [1.0, 2.0, 0.0]);
    // Its pictures are only just being made.
    desk.make_pictures();
    desk.frames(1);
    let second = folder.options(&modan2_library());
    desk.app.import = crate::opening::Import::new(&desk.ctx, second.shelf, second.database);
    desk.wait_for_library();
    let after = ids(&desk);
    assert_eq!(
        (after.len(), desk.app.state.imported()),
        (before.len(), own)
    );
    assert!(before[..own].iter().all(|id| !after.contains(id)));
    assert_eq!(before[own..], after[own..]);
    assert!(desk.app.state.set < own && !desk.app.state.can_undo());
    for screen in [Screen::Library, Screen::Landmarks, Screen::Space] {
        desk.app.state.screen = screen;
        for _ in 0..600 {
            desk.frames(1);
            if desk.app.pictures.waiting() == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(desk.app.pictures.waiting(), 0);
    }
}

#[test]
fn a_photograph_lies_under_its_landmarks() {
    let folder = Folder::new("photograph");
    let mut desk = Desk::with(Screen::Landmarks, folder.options(&modan2_library()));
    desk.wait_for_library();
    let sets = desk.app.state.sets.iter();
    let flat = |s: &modan3_study::Set| s.entries.iter().position(|e| e.picture.is_some());
    let (set, item) = sets
        .enumerate()
        .find_map(|(i, s)| Some((i, flat(s)?)))
        .expect("there are photographs");
    desk.app.state.choose_set(set);
    desk.app.state.choose(item);
    let size = desk.app.state.item().picture.as_ref().map(|p| p.size);
    let [w, h] = size.expect("it has one").map(|v| v as f64);
    desk.make_pictures();
    for _ in 0..600 {
        desk.frames(1);
        if desk.app.pictures.waiting() == 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let map = desk.map();
    let place = Rect::from_min_max(map.to([0.0; 2]), map.to([w, h]));
    let drawn = desk.shapes.iter().any(|s| match &s.shape {
        Shape::Rect(r) => r.brush.as_ref().is_some_and(|b| {
            let all = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            (r.rect.min - place.min).length() < 0.1
                && (r.rect.max - place.max).length() < 0.1
                && (b.uv.min - all.min).length() + (b.uv.max - all.max).length() < 1e-4
        }),
        _ => false,
    });
    assert!(drawn, "all of the photograph at {place:?}");
}

#[test]
fn a_drawing_begun_at_the_edge_of_the_sheet_is_complete() {
    let mut desk = Desk::new(Screen::Library);
    // One without a photograph.
    let bare = |e: &modan3_study::Entry| e.picture.is_none();
    let set = desk.app.state.set();
    let item = set.entries.iter().position(bare).expect("some have none");
    for e in &mut desk.app.state.sets[PHOTOS].entries {
        e.picture = None;
    }
    let vertices = |desk: &Desk| {
        let cell = desk.app.seen[&format!("cell {item}")];
        let inside = |s: &&egui::epaint::ClippedShape| cell.contains_rect(s.clip_rect);
        let sizes = desk
            .shapes
            .iter()
            .filter(inside)
            .filter_map(|s| match &s.shape {
                Shape::Mesh(m) if m.texture_id == Default::default() => Some(m.vertices.len()),
                _ => None,
            });
        sizes.max()
    };
    // Seen whole, and then made again while only a corner of it is in the window.
    desk.app.state.choose(item);
    desk.frames(20);
    let whole = vertices(&desk).expect("it is drawn");
    assert!(whole > 500);
    let cell = desk.app.seen[&format!("cell {item}")];
    desk.app.sketches.keep(&Default::default());
    let size = desk.size;
    desk.size.y = cell.top() + 10.0;
    desk.frames(1);
    desk.size = size;
    desk.frames(1);
    assert_eq!(vertices(&desk), Some(whole));
}

#[test]
fn every_set_is_looked_at_in_its_own_way() {
    let mut desk = Desk::new(Screen::Library);
    desk.app.library.table = true;
    desk.frames(1);
    desk.app.state.choose(7);
    desk.click(desk.at(&format!("set {SCANS}")));
    assert_eq!((desk.app.state.set, desk.app.state.selected()), (SCANS, 0));
    desk.click(desk.at("search"));
    desk.write("nirgends");
    // The sheet or the table is one choice for all of them.
    assert!(desk.app.library.table);
    desk.click(desk.written("도판"));
    desk.click(desk.at(&format!("set {PHOTOS}")));
    assert!(!desk.app.library.table && !desk.says("nirgends"));
    assert_eq!(desk.app.state.selected(), 7);
    // The row above them only holds them.
    desk.click(desk.at("set 0"));
    assert_eq!(desk.app.state.set, PHOTOS);
}
