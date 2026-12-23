//! The window without a window: pointer and keyboard as events, and what they change.

use eframe::egui::{
    self, Event, ImeEvent, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect,
    Shape, TouchPhase, Vec2, vec2,
};

use crate::draw::Map;
use crate::state::{OUTLINE, PHOTOS, SCANS, Screen, Tool};
use crate::{App, Options};

struct Desk {
    ctx: egui::Context,
    app: App,
    size: Vec2,
    time: f64,
    shapes: Vec<egui::epaint::ClippedShape>,
}

impl Desk {
    fn new(screen: Screen) -> Self {
        let ctx = egui::Context::default();
        let mut app = App::new(&ctx, Options::default(), None);
        app.state.screen = screen;
        let mut desk = Self {
            ctx,
            app,
            size: vec2(1440.0, 900.0),
            time: 0.0,
            shapes: Vec::new(),
        };
        desk.frames(3);
        desk
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            focused: true,
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut out = self.ctx.run_ui(input, |ui| app.show(ui));
        self.shapes = std::mem::take(&mut out.shapes);
        out.drop_without_applying_deltas();
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.frame(Vec::new());
        }
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn click(&mut self, at: Pos2) {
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
        for _ in 0..600 {
            self.frames(1);
            if self.app.seen.contains_key(name) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("{name} never came");
    }

    /// Where something was drawn in the last frame.
    fn at(&self, name: &str) -> Pos2 {
        let rect = self.app.seen.get(name);
        rect.unwrap_or_else(|| panic!("{name} is not on the screen"))
            .center()
    }

    /// Whether these words are in the window.
    fn says(&self, words: &str) -> bool {
        let mut texts = self.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(text) => Some(text),
            _ => None,
        });
        texts.any(|t| t.galley.text().contains(words))
    }

    fn map(&self) -> Map {
        let fitted = || self.app.fitted(self.app.seen["canvas"]);
        self.app.editor.map.unwrap_or_else(fitted)
    }

    fn mark(&self, m: usize) -> [f64; 3] {
        self.app.state.item().work.marks[m]
            .at
            .expect("it is placed")
    }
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
            let mut written: Vec<(&str, Rect)> = Vec::new();
            for clipped in &desk.shapes {
                let Shape::Text(text) = &clipped.shape else {
                    continue;
                };
                let seen = clipped.clip_rect;
                let place = Shape::Text(text.clone()).visual_bounding_rect();
                let words = text.galley.text();
                let cut = place.left() < seen.left() - 0.5 || place.right() > seen.right() + 0.5;
                assert!(
                    !cut,
                    "{words:?} is cut off at {size:?} on screen {screen:?}"
                );
                let place = place.intersect(seen).shrink(1.0);
                if words.is_empty() || !place.is_positive() {
                    continue;
                }
                let over = written
                    .iter()
                    .find(|w| w.0 != words && w.1.intersects(place));
                assert!(
                    over.is_none(),
                    "{words:?} on {over:?} at {size:?} on {screen:?}"
                );
                written.push((words, place));
            }
        }
    }
}

#[test]
fn a_specimen_is_chosen_in_the_sheet_and_opened_with_the_button() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("cell 3"));
    assert_eq!(desk.app.state.set().selected, 3);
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
    assert_eq!(desk.app.state.item().note, "한쪽");
    assert_eq!(desk.app.state.set().selected, 3);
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
    assert_eq!(desk.app.state.sets[PHOTOS].items[3].name, "가은");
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
    let open = desk.app.state.next_open().expect("one is missing");
    let at = desk.at(&format!("mark {open}")) + vec2(14.0, 5.0);
    desk.click(at);
    assert!(desk.app.state.item().work.complete());
    let placed = desk.at(&format!("mark {open}"));
    assert!(placed.distance(at) < 0.5, "{placed:?} instead of {at:?}");
    desk.key(Key::Delete, Modifiers::NONE);
    assert!(!desk.app.state.item().work.complete());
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
    let trace = desk.app.state.item().work.traces[0].clone();
    let point = desk.map().to(trace[8]);
    desk.drag(point, vec2(0.0, -25.0));
    let after = &desk.app.state.item().work.traces[0];
    assert!(after[8][1] < trace[8][1] - 20.0 / desk.map().scale);
    assert_ne!(desk.app.state.semi_landmarks(0), Some(more));
    desk.app.state.curve = Some(OUTLINE);
    desk.frames(2);
    let rough = desk.app.state.outline_again();
    let stepper = desk.app.seen["stepper 2"];
    desk.click(stepper.right_center() - vec2(14.0, 0.0));
    assert_ne!(desk.app.state.outline_again(), rough);
}

#[test]
fn points_in_the_plot_lead_to_their_specimens() {
    let mut desk = Desk::new(Screen::Space);
    desk.click(desk.at("point 5"));
    assert_eq!(desk.app.state.set().selected, 5);
    assert!(desk.app.space.place.is_none());
    desk.drag(desk.at("point 5"), vec2(-60.0, 40.0));
    let place = desk.app.space.place.expect("it was dragged away");
    desk.drag(desk.at("place"), vec2(30.0, 0.0));
    let on = desk.app.space.place.expect("it is still away");
    assert!(on[0] > place[0] && (on[1] - place[1]).abs() < 1e-9);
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
    let arguments = ["/nowhere/skull.obj".to_owned()];
    let options = crate::read_options(arguments.into_iter());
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
    let genus = desk.app.state.sets[PHOTOS].items[0].genus;
    desk.app.seen.remove("point 0");
    desk.click(desk.at(&format!("group {genus}")));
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
    assert!(desk.app.state.item().work.complete());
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
            let items = desk.app.state.sets[PHOTOS].items.iter();
            items.map(|i| i.work.clone()).collect::<Vec<_>>()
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
    assert_eq!(desk.app.state.set().selected, 3);
    assert_eq!(desk.app.state.sets[PHOTOS].items[0].work.placed(), 17);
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
    desk.drag(desk.at("mark 4"), vec2(0.0, -2000.0));
    assert_eq!(desk.mark(4)[1], 0.0);
    desk.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(desk.mark(4)[1], 0.0);
}

#[test]
fn up_and_down_keep_to_the_column() {
    let mut desk = Desk::new(Screen::Library);
    desk.click(desk.at("cell 3"));
    let column = desk.at("cell 3").x;
    for key in [[Key::ArrowDown; 6], [Key::ArrowUp; 6]].concat() {
        desk.key(key, Modifiers::NONE);
        desk.frames(12);
        let now = desk.app.state.set().selected;
        let x = desk.at(&format!("cell {now}")).x;
        // Shorter rows end before it.
        assert!(x < column + 1.0, "{now} at {x}, not {column}");
    }
    assert_eq!(desk.app.state.set().selected, 3);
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
    let dir = std::env::temp_dir().join(format!("modan3-egui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory for the test");
    let corners = |far: f64| {
        let far = format!("{far:e}");
        format!("v 5 5 5\nv {far} 5 5\nv 5 {far} 5\nv 5 5 {far}\n")
    };
    let sides = "f 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";
    for (words, expected) in [
        (corners(6.0) + sides, None),
        (corners(6.0), Some("면이 하나도 없습니다")),
        (corners(5.0) + sides, Some("크기가 0")),
        (corners(1e200) + sides, Some("크기가 0")),
        (corners(6.0) + "f 1 2 9\n", Some("없는 꼭짓점")),
        ("v 1 2\n".to_owned(), Some("1번째 줄")),
    ] {
        let path = dir.join("stone.obj");
        std::fs::write(&path, &words).expect("the file of the test");
        let options = crate::read_options([path.display().to_string()].into_iter());
        let notice = options.notice;
        assert_eq!(notice.is_none(), expected.is_none(), "{words}: {notice:?}");
        let notice = notice.unwrap_or_default();
        assert!(notice.contains(expected.unwrap_or("")), "{words}: {notice}");
    }
    std::fs::remove_dir_all(&dir).expect("the directory of the test");
}
