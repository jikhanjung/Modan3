//! Other sets take the place of those on the screen: nothing that the user does is cut off by it
//! or ends up in the wrong ones.

use eframe::egui::{Event, Key, Modifiers, Pos2, vec2};
use modan3_study::{Change, Field};

use super::{Desk, Folder, button, modan2_library, press, small_set};
use crate::state::{Screen, Tool};

const NONE: Modifiers = Modifiers::NONE;

impl Desk {
    /// Imports a library until it only has to be taken over. The user goes on with his work.
    fn import(&mut self, database: std::path::PathBuf) {
        self.app.import.import(&self.ctx, database);
        self.app.import.disturb(self.time);
        for _ in 0..2000 {
            if self.app.import.outcome_is_there() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the import never ended");
    }

    /// The user does nothing for so many seconds.
    fn rest(&mut self, seconds: f64) {
        self.time += seconds;
        self.frame(Vec::new());
    }

    fn names(&self) -> Vec<String> {
        let entries = self.app.state.set().entries.iter();
        entries.map(|e| e.name.clone()).collect()
    }
}

#[test]
fn a_column_is_typed_to_its_end_before_other_sets_come() {
    let folder = Folder::new("column");
    let mut desk = super::saving::table(&folder);
    let old = desk.app.state.set().id;
    desk.click(desk.at("name 0"));
    desk.import(modan2_library());
    for k in 0..5 {
        for event in [Event::Text(format!("neu {k}")), press(Key::Enter, NONE)] {
            // He looks at his paper before each of them.
            desk.rest(0.9);
            desk.frame(vec![event]);
        }
        assert_eq!(desk.app.state.set().id, old, "{k}");
        assert_eq!(desk.app.state.set().entries[k].name, format!("neu {k}"));
    }
    // The last one is not finished when he stops.
    desk.write("neu 5");
    desk.rest(1.5);
    assert_eq!(desk.app.state.set().id, old);
    desk.rest(1.0);
    assert!(!desk.app.import.running() && desk.app.state.set().id != old);
    desk.frames(1);
    assert!(desk.says("고친 것이 있는 지난 자료는 따로 두었습니다."));

    // He goes on without looking up, at once or later.
    let names = desk.names();
    for wait in [0.0, 5.0] {
        desk.rest(wait);
        for k in 6..9 {
            desk.write(&format!("neu {k}"));
            desk.key(Key::Enter, NONE);
            desk.key(Key::ArrowDown, NONE);
            desk.key(Key::Delete, NONE);
        }
        assert_eq!(desk.names(), names);
        assert!(desk.app.library.cells.hand().is_none());
        assert!(!desk.app.state.can_take_back(false));
    }
    desk.click(desk.at("name 1"));
    desk.write("anders");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.names()[1], "anders");

    // What was typed for the others is there.
    desk.until("it is counted", |d| d.says("따로 둔 자료 1개"));
    desk.click(desk.at("kept"));
    desk.key(Key::Enter, NONE);
    desk.until("it is opened", |d| !d.app.import.running());
    desk.frames(2);
    let now = desk.names();
    assert_eq!(now[..6], [0, 1, 2, 3, 4, 5].map(|k| format!("neu {k}")));
}

#[test]
fn it_is_told_that_the_text_in_hand_was_put_aside() {
    let folder = Folder::new("in hand");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    desk.app.library.table = true;
    desk.frames(2);
    desk.click(desk.at("note 1"));
    // The only change.
    desk.write("zweiter");
    desk.import(modan2_library());
    desk.wait_for_library();
    assert!(desk.says("고친 것이 있는 지난 자료는 따로 두었습니다."));
    desk.until("it is counted", |d| d.says("따로 둔 자료 1개"));
}

#[test]
fn a_drag_ends_before_other_sets_come_and_no_press_goes_to_them() {
    let folder = Folder::new("drag");
    let mut desk = small_set(&folder, 5, true, false);
    desk.app.state.screen = Screen::Landmarks;
    desk.app.state.tool = Tool::Select;
    desk.frames(2);
    let old = desk.app.state.set().id;
    let before = desk.mark(2);
    let from = desk.map().to([before[0], before[1]]);
    desk.frame(vec![Event::PointerMoved(from)]);
    desk.button(from, true);
    desk.import(modan2_library());
    for k in 1..=10 {
        // Also if he holds it still for long.
        desk.time += 1.0;
        desk.frame(vec![Event::PointerMoved(from + vec2(3.0 * k as f32, 0.0))]);
        assert_eq!(desk.app.state.set().id, old);
    }
    let to = from + vec2(30.0, 0.0);
    desk.button(to, false);
    let moved = desk.mark(2);
    assert!(moved[0] > before[0] && desk.app.state.set().id == old);
    desk.rest(0.5);
    desk.click(from + vec2(0.0, 60.0));
    assert_eq!(desk.app.state.set().id, old);
    desk.rest(2.0);
    assert_ne!(desk.app.state.set().id, old);

    // The next one was meant for the old specimen, and its end comes much later.
    desk.app.state.choose_set(0);
    desk.app.state.tool = Tool::Landmark;
    desk.app.state.mark = Some(0);
    desk.frames(1);
    let kept = desk.kept();
    let at = desk.app.seen["canvas"].center();
    desk.frame(vec![Event::PointerMoved(at)]);
    desk.button(at, true);
    desk.rest(3.0);
    desk.button(at + vec2(20.0, 20.0), false);
    // So were the keys.
    for key in [Key::ArrowLeft, Key::Delete, Key::Backspace] {
        desk.key(key, NONE);
    }
    assert_eq!(desk.kept(), kept);
    // From the next press on all is as usual.
    desk.key(Key::Escape, NONE);
    desk.app.state.mark = Some(0);
    desk.key(Key::Delete, NONE);
    assert_ne!(desk.kept(), kept);
    desk.end();
}

/// He has begun something a moment after the change, and believes that a cell is in his hand now.
#[test]
fn whoever_was_not_heard_writes_nothing() {
    let folder = Folder::new("not heard");
    let mut desk = super::saving::table(&folder);
    for begun in [None, Some(Key::Enter), Some(Key::F2), Some(Key::ArrowDown)] {
        desk.key(Key::Escape, NONE);
        desk.key(Key::Escape, NONE);
        assert!(desk.app.library.cells.hand().is_none());
        let old = desk.app.state.set().id;
        desk.import(modan2_library());
        desk.rest(2.5);
        assert_ne!(desk.app.state.set().id, old);
        desk.rest(0.1);
        let names = desk.names();
        let at = desk.at("name 1");
        if let Some(key) = begun {
            desk.key(key, NONE);
        } else {
            desk.frame(vec![Event::PointerMoved(at)]);
            desk.button(at, true);
            desk.button(at, false);
        }
        for k in 0..4 {
            desk.rest(0.4);
            desk.write(&format!("neu {k}"));
            desk.key(Key::Enter, NONE);
        }
        assert_eq!(desk.names(), names, "{begun:?}");
        assert!(desk.app.library.cells.hand().is_none());
        // From the next press on all is as usual.
        desk.click(desk.at("name 1"));
        desk.write("anders");
        desk.key(Key::Enter, NONE);
        assert_eq!(desk.names()[1], "anders");
    }
}

#[test]
fn an_import_that_fails_leaves_the_text_in_hand_alone() {
    let folder = Folder::new("fails");
    let mut desk = super::saving::table(&folder);
    desk.click(desk.at("note 1"));
    desk.write("halb");
    desk.import(folder.file("missing.db"));
    // Nobody has to wait for that.
    desk.frames(2);
    assert!(!desk.app.import.running() && desk.app.import.problem().is_some());
    assert!(desk.app.library.cells.writing());
    desk.write(" und halb");
    desk.key(Key::Enter, NONE);
    let text = desk.app.state.set().text(1, Field::Note);
    assert_eq!(text, "halb und halb");
}

/// Whoever asks for a copy with a click has nothing else in his hands.
#[test]
fn a_copy_that_was_put_aside_comes_at_once() {
    let folder = Folder::new("at once");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    desk.change(Change::fill("erster", &[0], &[Field::Note]));
    desk.import(modan2_library());
    desk.wait_for_library();
    desk.until("it is counted", |d| d.says("따로 둔 자료 1개"));
    desk.click(desk.at("kept"));
    let time = desk.time;
    desk.click(desk.at("open kept 0"));
    while desk.app.import.running() {
        std::thread::sleep(std::time::Duration::from_millis(100));
        desk.frames(1);
    }
    assert!(desk.time - time < 1.0 + 40.0 * 0.05, "{}", desk.time - time);
    assert_eq!(desk.app.state.set().text(0, Field::Note), "erster");
}

/// Letters that nobody takes are not written over the cell that the next key takes in hand.
#[test]
fn letters_before_a_cell_is_in_hand_are_lost() {
    let folder = Folder::new("letters");
    let mut desk = super::saving::table(&folder);
    desk.key(Key::Escape, NONE);
    desk.key(Key::Escape, NONE);
    let text = |words: &str| Event::Text(words.to_owned());
    let names = desk.names();
    for key in [Key::Enter, Key::F2, Key::ArrowDown] {
        assert!(desk.app.library.cells.hand().is_none());
        let events = [text("a"), text("b"), Event::Paste("c".to_owned())];
        desk.frame([&events[..], &[press(key, NONE)]].concat());
        desk.frames(3);
        assert!(desk.app.library.cells.hand().is_some());
        assert!(!desk.app.library.cells.writing());
        desk.key(Key::Escape, NONE);
        assert_eq!(desk.names(), names);
    }
    // What comes after it is for that cell, and for the one below.
    let [enter, down] = [Key::Enter, Key::ArrowDown].map(|k| press(k, NONE));
    let all = [
        text("x"),
        enter.clone(),
        text("neu"),
        enter,
        text("auch"),
        down,
    ];
    desk.frame(all.to_vec());
    desk.frames(6);
    let selected = desk.names();
    assert_eq!(selected[..2], ["neu", "auch"]);
    assert_eq!(selected[2..], names[2..]);
    // A field that is pressed in the same frame takes what comes after it.
    desk.key(Key::Escape, NONE);
    desk.key(Key::Escape, NONE);
    let search: Pos2 = desk.at("search");
    desk.frame(vec![Event::PointerMoved(search)]);
    let [down, up] = [true, false].map(|p| button(search, p, NONE));
    desk.frame(vec![text("a"), down, up, text("auch")]);
    desk.frames(3);
    assert!(desk.says("auch") && !desk.says("S3"), "it is searched for");
}
