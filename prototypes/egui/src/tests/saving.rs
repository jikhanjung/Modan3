//! What is changed is there again, wherever the program ends, and nothing is changed where it
//! must not be.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{
    Event, ImeEvent, Key, Modifiers, Pos2, RawInput, Rect, ViewportCommand, ViewportId, vec2,
};
use modan3_core::library::Library;
use modan3_study::{Change, ELSEWHERE, ELSEWHERE_SHORT, Field, Mark, Shelf, UNSAVED};

use super::{Desk, Folder, PHOTOS, button, modan2_library, press, small_set};
use crate::Options;
use crate::self_test::contents;
use crate::state::{Screen, Tool};

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::COMMAND;

impl Desk {
    /// Everything of the chosen set that is kept.
    pub fn kept(&self) -> String {
        contents(&self.app)
    }

    pub fn change(&mut self, change: Change) {
        let set = self.app.state.set().id;
        let done = self.app.change(set, change).expect("it can be done");
        assert!(done.is_some());
        self.frames(2);
    }

    /// Waits until this is so.
    pub fn until(&mut self, what: &str, is: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !is(self) {
            assert!(start.elapsed() < Duration::from_secs(20), "never: {what}");
            std::thread::sleep(Duration::from_millis(10));
            self.app.seen.clear();
            self.frames(1);
        }
    }

    /// Ends the program, as when the user logs out.
    pub fn end(mut self) {
        self.app.finish();
    }

    /// Presses the button of the window that closes it.
    fn close(&mut self) {
        self.closing = true;
        self.frame(Vec::new());
    }

    fn asks(&self) -> bool {
        self.says(UNSAVED)
    }
}

/// A letter that is not finished yet.
fn composing(word: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: word.to_owned(),
        active_range_chars: None,
    })
}

/// The window that opens after that, or beside it.
fn next(folder: &Folder) -> Desk {
    let options = Options {
        shelf: Some(Shelf::at(folder.file("shelf"))),
        ..Options::default()
    };
    let mut desk = Desk::with(Screen::Library, options);
    desk.wait_for_library();
    assert_eq!(desk.app.state.imported(), 1);
    assert_eq!(desk.app.state.set, 0);
    desk
}

/// A small library of its own with two variables, in the table.
pub fn table(folder: &Folder) -> Desk {
    let mut desk = small_set(folder, 5, true, false);
    for name in ["산지", "지층"] {
        desk.change(Change::Add(name.to_owned()));
    }
    let some = [Field::Value(0), Field::Value(1)];
    desk.change(Change::fill("태백", &[0, 1, 2, 3], &some));
    desk.app.library.table = true;
    desk.frames(2);
    desk
}

/// Takes the folder of the copy away, so that nothing can be saved, or brings it back.
#[cfg(unix)]
fn take_away(folder: &Folder, away: bool) {
    let shelf = folder.file("shelf");
    let copy = std::fs::read_dir(&shelf).expect("the shelf");
    let mut copy = copy.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let copy = copy.next().expect("there is a copy");
    let (here, there) = (shelf.join("copy-1"), shelf.join("elsewhere"));
    let to = if away { there } else { here };
    std::fs::rename(copy, to).expect("nobody holds it");
}

#[test]
fn everything_that_is_changed_is_there_again() {
    let folder = Folder::new("round");
    let mut desk = table(&folder);
    desk.click(desk.at("note 2"));
    desk.write("왼쪽 부서짐");
    desk.key(Key::Enter, NONE);
    desk.click(desk.at("name 1"));
    desk.write("Neu 1");
    desk.key(Key::Tab, NONE);
    desk.write("영월");
    desk.key(Key::Enter, NONE);
    desk.change(Change::Paste(vec![modan3_study::Cell {
        entry: 4,
        field: Field::Note,
        text: "eins\nzwei\n".to_owned(),
    }]));
    let (variable, name) = (1, "새 이름".to_owned());
    desk.change(Change::Rename { variable, name });
    desk.change(Change::Add("weg".to_owned()));
    desk.key(Key::Escape, NONE);
    desk.click(desk.at("undo"));

    desk.app.state.screen = Screen::Landmarks;
    desk.app.state.choose(0);
    desk.frames(2);
    // With the pointer, by keys, as numbers, and with the buttons.
    let map = desk.map();
    let [x, y, _] = desk.mark(2);
    desk.drag(map.to([x, y]), vec2(23.0, -17.0));
    desk.key(Key::ArrowLeft, Modifiers::SHIFT);
    desk.click(desk.at("field y"));
    desk.key(Key::A, CTRL);
    desk.write("12.3456789");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.mark(2)[1], 12.3456789);
    let moved = desk.mark(2);
    desk.app.state.choose(1);
    desk.app.state.remove_mark(0);
    desk.app.state.set_absent(0, true);
    desk.app.state.choose(2);
    desk.app.state.remove_mark(4);
    desk.frames(2);
    let stepper = desk.app.seen["stepper 0"];
    desk.click(stepper.right_center() - vec2(14.0, 0.0));
    desk.click(stepper.right_center() - vec2(14.0, 0.0));
    assert_eq!(desk.app.state.semi(0), 12);
    // One point of the curve, and one more that is taken back.
    desk.app.state.tool = Tool::Curve;
    desk.app.state.choose(3);
    desk.frames(2);
    let line = desk.app.state.item().traces[0].clone();
    let map = desk.map();
    desk.drag(map.to(line[1]), vec2(0.0, 31.0));
    assert_ne!(desk.app.state.item().traces[0], line);
    let once = desk.kept();
    desk.drag(map.to(line[3]), vec2(0.0, 31.0));
    assert_ne!(desk.kept(), once);
    desk.key(Key::Z, CTRL);
    assert_eq!(desk.kept(), once);
    desk.end();

    let mut desk = next(&folder);
    assert_eq!(desk.kept(), once);
    let set = desk.app.state.set();
    assert_eq!(set.text(4, Field::Note), "eins\nzwei\n");
    assert_eq!(set.text(1, Field::Name), "Neu 1");
    assert_eq!(set.entries[0].landmarks[2], Mark::At(moved));
    assert_eq!(set.entries[1].landmarks[0], Mark::Absent);
    assert_eq!(set.entries[2].landmarks[4], Mark::Open);
    assert_eq!(desk.app.state.semi(0), 12);
    // The lists of what can be taken back begin anew.
    assert!(!desk.app.state.can_undo() && !desk.app.state.can_take_back(false));
    // Nothing changed it by being opened.
    desk.frames(3);
    desk.end();
    assert_eq!(next(&folder).kept(), once);
}

/// Something that the user does, with a name for it.
type Way = (&'static str, fn(&mut Desk));

#[test]
fn a_library_that_another_window_changes_is_only_shown() {
    let folder = Folder::new("second");
    let mut first = table(&folder);
    // One that could be placed.
    first.app.state.remove_mark(3);
    first.until("everything is saved", |d| {
        d.app.import.shelf().and_then(Shelf::unsaved).is_none()
    });
    let mut desk = next(&folder);
    let before = desk.kept();
    assert!(desk.app.state.fixed());
    assert!(desk.says("그 창을 닫고 이 창을 다시 열면 여기서 고칠 수 있습니다."));
    let refuses = |desk: &mut Desk, (way, act): Way| {
        for size in [vec2(1100.0, 700.0), vec2(1440.0, 900.0)] {
            desk.size = size;
            desk.frames(2);
            assert!(!desk.says(ELSEWHERE_SHORT) && !desk.texts().any(|t| t == ELSEWHERE));
            act(desk);
            let words = [ELSEWHERE, ELSEWHERE_SHORT];
            let told = desk.texts().filter(|t| words.contains(t)).count();
            assert_eq!(told, 1, "{way} at {size:?}");
            assert_eq!(desk.kept(), before, "{way}");
            assert!(!desk.app.library.cells.writing(), "{way}");
            let taken = desk.app.state.can_undo() || desk.app.state.can_take_back(false);
            assert!(!taken, "{way}");
            // The reason goes with the next key.
            desk.key(Key::F9, NONE);
            assert!(!desk.texts().any(|t| words.contains(&t)), "{way}");
        }
    };

    desk.app.library.table = true;
    desk.frames(2);
    let cells: [Way; 9] = [
        ("a letter", |d| d.write("x")),
        ("a composed letter", |d| d.frame(vec![composing("ㅎ")])),
        ("a word of the input method", |d| {
            d.frame(vec![Event::Ime(ImeEvent::Commit("한".to_owned()))]);
        }),
        ("enter", |d| d.key(Key::Enter, NONE)),
        ("f2", |d| d.key(Key::F2, NONE)),
        ("delete", |d| d.key(Key::Delete, NONE)),
        ("cut", |d| d.frame(vec![Event::Cut])),
        ("paste", |d| d.frame(vec![Event::Paste("a\tb".to_owned())])),
        ("a second click", |d| d.click(d.at("value 0 1"))),
    ];
    desk.click(desk.at("value 0 1"));
    for way in cells {
        refuses(&mut desk, way);
    }
    assert_eq!(desk.copied, None);
    desk.frame(vec![Event::Copy]);
    assert_eq!(desk.copied.as_deref(), Some("태백"));
    // One can still go about and choose several.
    desk.key(Key::ArrowDown, Modifiers::SHIFT);
    desk.frame(vec![Event::Copy]);
    assert_eq!(desk.copied.as_deref(), Some("태백\n태백"));
    desk.key(Key::Escape, NONE);
    desk.key(Key::Escape, NONE);

    // Everything in the list of the variables, which opens.
    let list: [Way; 6] = [
        ("the name of a variable", |d| {
            d.click(d.at("name of variable 0"));
        }),
        ("a new variable", |d| d.click(d.at("new variable"))),
        ("adding it", |d| d.click(d.at("add variable"))),
        ("moving one", |d| d.click(d.at("아래로 0"))),
        ("moving it back", |d| d.click(d.at("위로 1"))),
        ("taking one away", |d| d.click(d.at("지우기 0"))),
    ];
    desk.click(desk.at("variables"));
    assert!(desk.says(ELSEWHERE));
    desk.key(Key::F9, NONE);
    for way in list {
        refuses(&mut desk, way);
        assert!(!desk.ctx.text_edit_focused(), "{}", way.0);
    }
    desk.key(Key::Escape, NONE);
    refuses(&mut desk, ("a heading", |d| d.click(d.at("heading 0"))));
    desk.key(Key::Escape, NONE);

    // Beside the sheet the reason stands below the fact.
    desk.app.library.table = false;
    desk.frames(2);
    let facts: [Way; 3] = [
        ("a fact", |d| d.click(d.at("fact 0"))),
        ("the note", |d| d.click(d.at("fact note"))),
        ("a letter for a fact", |d| d.write("x")),
    ];
    for way in facts {
        refuses(&mut desk, way);
    }
    desk.click(desk.at("fact 0"));
    let fact = desk.app.seen["fact 0"];
    let why = [ELSEWHERE, ELSEWHERE_SHORT];
    let place = desk.texts().find(|t| why.contains(t)).map(str::to_owned);
    let place = desk.written(&place.expect("it says why"));
    assert!((fact.bottom()..fact.bottom() + 40.0).contains(&place.y));
    desk.key(Key::Escape, NONE);

    desk.app.state.screen = Screen::Landmarks;
    desk.app.state.choose(0);
    desk.app.state.mark = Some(3);
    desk.frames(2);
    fn dot(d: &Desk, m: usize) -> Pos2 {
        let [x, y, _] = d.mark(m);
        d.map().to([x, y])
    }
    let marks: [Way; 8] = [
        ("placing", |d| {
            d.app.state.tool = Tool::Landmark;
            d.click(dot(d, 1) + vec2(40.0, 40.0));
        }),
        ("saying that it is not there", |d| {
            d.app.state.mark = Some(3);
            d.frames(1);
            d.click(d.written("없는 점으로 두기"));
        }),
        ("dragging", |d| d.drag(dot(d, 1), vec2(30.0, 10.0))),
        ("an arrow", |d| d.key(Key::ArrowUp, NONE)),
        ("erasing with a key", |d| d.key(Key::Delete, NONE)),
        ("erasing with the button", |d| d.click(d.written("지우기"))),
        ("a coordinate", |d| d.click(d.at("field x"))),
        ("the number of semi-landmarks", |d| {
            let stepper = d.app.seen["stepper 0"];
            d.click(stepper.right_center() - vec2(14.0, 0.0));
        }),
    ];
    for way in marks {
        refuses(&mut desk, way);
        assert!(!desk.ctx.text_edit_focused(), "{}", way.0);
    }
    assert_eq!(desk.app.state.mark, Some(1), "it can be chosen");
    refuses(
        &mut desk,
        ("dragging a point of a curve", |d| {
            d.app.state.tool = Tool::Curve;
            let point = d.app.state.item().traces[0][1];
            d.drag(d.map().to(point), vec2(30.0, 10.0));
        }),
    );
    assert!(!desk.app.seen.contains_key("saving"));

    // The example is not kept anywhere and can be changed here as well.
    desk.app.state.choose_set(1 + PHOTOS);
    desk.app.state.screen = Screen::Library;
    desk.app.library.table = true;
    desk.frames(3);
    desk.click(desk.at("value 0 1"));
    desk.write("Neu");
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.app.state.set().text(1, Field::Value(0)), "Neu");
    assert!(desk.says("저장하지 않는 자료"));
    desk.end();
    first.end();
    // Nobody else is there any more.
    let desk = next(&folder);
    assert_eq!(desk.kept(), before);
    assert!(!desk.app.state.fixed());
}

#[test]
fn the_state_stands_beside_undo_and_the_name_never_moves() {
    let folder = Folder::new("state");
    let mut desk = small_set(&folder, 5, true, false);
    desk.app.state.screen = Screen::Landmarks;
    desk.size = vec2(1100.0, 700.0);
    desk.app.seen.clear();
    desk.frames(2);
    assert!(!desk.app.seen.contains_key("saving"), "nothing was changed");
    let state = "저장됨";
    // Then it is left out before anything of the name is.
    let mut seen = [0; 2];
    for letters in 1..60 {
        let name = format!("S{}", "x".repeat(letters));
        desk.app.state.sets[0].entries[0].name = name.clone();
        desk.frames(2);
        let whole = desk.says(&name);
        let places = |d: &Desk| -> Vec<Rect> {
            let bar = d.shapes.iter().filter_map(|s| match &s.shape {
                eframe::egui::Shape::Text(t) => Some((t, t.visual_bounding_rect())),
                _ => None,
            });
            let bar = bar.filter(|(t, r)| r.bottom() < 48.0 && t.galley.text() != state);
            bar.map(|b| b.1).collect()
        };
        let before = places(&desk);
        desk.app.state.move_mark(0, [letters as f64, 2.0, 0.0]);
        desk.app.seen.clear();
        desk.frames(2);
        let shown = desk.app.seen.contains_key("saving");
        assert_eq!(places(&desk), before, "{letters}");
        assert!(whole || !shown, "{letters}");
        assert_eq!(shown, desk.says(state));
        seen[usize::from(shown)] += 1;
        desk.app.state.undo();
        desk.check_words();
    }
    assert!(seen[0] > 0 && seen[1] > 5, "{seen:?}");
    for screen in [Screen::Library, Screen::Space] {
        desk.app.state.screen = screen;
        desk.app.seen.clear();
        desk.frames(2);
        assert_eq!(desk.says(state), screen == Screen::Library);
    }
    desk.app.state.choose_set(1 + PHOTOS);
    desk.app.state.screen = Screen::Library;
    desk.frames(2);
    assert!(desk.says("저장하지 않는 자료"));
}

#[cfg(unix)]
#[test]
fn a_failure_is_told_but_never_during_a_drag() {
    let folder = Folder::new("trouble");
    let mut desk = small_set(&folder, 5, true, false);
    desk.app.notice = Some("Etwas anderes".to_owned());
    desk.app.state.screen = Screen::Landmarks;
    desk.frames(2);
    assert!(desk.says("Etwas anderes"));
    desk.click(desk.at("close notice"));
    assert!(!desk.says("Etwas anderes"));
    let trouble = "고친 것을 저장하지 못했습니다.";
    let canvas = |desk: &Desk| desk.app.seen["canvas"];
    let all = canvas(&desk);
    take_away(&folder, true);
    let from = desk.map().to([desk.mark(1)[0], desk.mark(1)[1]]);
    desk.frame(vec![Event::PointerMoved(from)]);
    desk.frame(vec![button(from, true, NONE)]);
    let start = Instant::now();
    let mut far = 0.0;
    // A second until it is tried, and one more before it is told.
    while start.elapsed() < Duration::from_secs(3) {
        far += 1.0;
        desk.frame(vec![Event::PointerMoved(from + vec2(far % 50.0, 0.0))]);
        assert_eq!(canvas(&desk), all);
        assert!(!desk.says(trouble));
        std::thread::sleep(Duration::from_millis(20));
    }
    // It would be told by now.
    let shelf = desk.app.import.shelf().expect("it has one").clone();
    assert!(shelf.trouble().is_some());
    assert!(desk.says("저장하지 못함"));
    desk.frame(vec![button(from, false, NONE)]);
    assert_eq!(canvas(&desk), all);
    let moved = desk.mark(1);
    desk.app.notice = Some("Etwas anderes".to_owned());
    desk.frames(2);
    assert!(desk.says(trouble) && desk.says("자료가 있는 폴더를 찾을 수 없습니다."));
    assert!(canvas(&desk).top() > all.top());
    assert!(!desk.says("Etwas anderes"));
    desk.check_words();
    // It cannot be closed.
    desk.app.seen.clear();
    desk.frames(1);
    assert!(!desk.app.seen.contains_key("close notice"));
    take_away(&folder, false);
    shelf.retry();
    desk.until("the notice goes", |d| !d.says(trouble));
    assert!(desk.says("Etwas anderes") && desk.says("저장됨"));
    desk.end();
    let desk = next(&folder);
    assert_eq!(desk.mark(1), moved);
}

/// Text that is being written, and whether it has gone in.
type Text = (&'static str, fn(&mut Desk), fn(&Desk) -> bool);

const TEXTS: [Text; 6] = [
    (
        "a cell",
        |d| {
            d.click(d.at("value 0 1"));
            d.write("삼척");
        },
        |d| d.app.state.set().text(1, Field::Value(0)) == "삼척",
    ),
    (
        "a letter that is being composed",
        |d| {
            d.click(d.at("value 0 1"));
            d.frame(vec![composing("ㅎ")]);
            d.frame(vec![composing("하")]);
        },
        |d| d.app.state.set().text(1, Field::Value(0)) == "하",
    ),
    (
        "a fact",
        |d| {
            d.app.library.table = false;
            d.frames(2);
            d.click(d.at("fact note"));
            d.write("삼척");
        },
        |d| d.app.state.set().text(0, Field::Note) == "삼척",
    ),
    (
        "the name of a variable",
        |d| {
            d.click(d.at("heading 1"));
            d.write("삼척");
        },
        |d| d.app.state.set().variables[1].name == "삼척",
    ),
    (
        "a new variable",
        |d| {
            d.click(d.at("variables"));
            d.write("삼척");
        },
        |d| (d.app.state.set().variables.get(2)).is_some_and(|v| v.name == "삼척"),
    ),
    (
        "a coordinate",
        |d| {
            d.app.state.screen = Screen::Landmarks;
            d.app.state.mark = Some(2);
            d.frames(2);
            d.click(d.at("field x"));
            d.key(Key::A, CTRL);
            d.write("77.125");
        },
        |d| d.mark(2)[0] == 77.125,
    ),
];

#[test]
fn what_is_being_written_goes_in_before_the_window_closes() {
    for (n, (what, write, is_in)) in TEXTS.into_iter().enumerate() {
        for way in ["asked", "at once", "hidden"] {
            let folder = Folder::new(&format!("closing-{n}-{way}"));
            let mut desk = table(&folder);
            write(&mut desk);
            assert!(!is_in(&desk), "{what}");
            match way {
                "asked" => {
                    desk.close();
                    assert!(!desk.closed && desk.commands.contains(&ViewportCommand::CancelClose));
                    let start = Instant::now();
                    desk.until("it is closed", |d| d.closed);
                    // A slow disk may take longer than usual.
                    assert!(start.elapsed() < Duration::from_secs(3), "{what}");
                    assert!(!desk.asks());
                }
                // Nobody is asked when the user logs out.
                "at once" => {}
                // A minimized window gets no frame, and perhaps none after it was called back.
                _ => {
                    let window = |closing: bool| {
                        let mut input = RawInput::default();
                        let root = input.viewports.entry(ViewportId::ROOT).or_default();
                        root.minimized = Some(true);
                        if closing {
                            root.events.push(eframe::egui::ViewportEvent::Close);
                        }
                        input
                    };
                    let mut commands = Vec::new();
                    for k in 0..200 {
                        let app = &mut desk.app;
                        let out = (desk.ctx)
                            .run_logic(&window(k == 0), |ctx| app.follow_closing(ctx))
                            .viewport_commands;
                        commands.extend(out.into_values().flatten());
                        if commands.contains(&ViewportCommand::Close) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    for wanted in [
                        ViewportCommand::CancelClose,
                        ViewportCommand::Minimized(false),
                        ViewportCommand::Close,
                    ] {
                        assert!(commands.contains(&wanted), "{what}: {wanted:?}");
                    }
                }
            }
            desk.end();
            let mut desk = next(&folder);
            desk.app.library.table = true;
            desk.app.state.choose(0);
            assert!(is_in(&desk), "{what}, {way}");
        }
    }
}

/// Every row waits for the one before to be taken in.
#[test]
fn several_rows_typed_just_before_the_end_all_go_in() {
    let folder = Folder::new("rows");
    let mut desk = table(&folder);
    desk.click(desk.at("value 0 1"));
    let rows = ["v0", "v1", "v2"].map(|v| [Event::Text(v.to_owned()), press(Key::Enter, NONE)]);
    desk.closing = true;
    desk.frame(rows.concat());
    // Another one while it is on its way.
    desk.frame(vec![Event::Text("v3".to_owned()), press(Key::Enter, NONE)]);
    desk.until("it is closed", |d| d.closed);
    assert!(!desk.asks());
    desk.end();
    let desk = next(&folder);
    let set = desk.app.state.set();
    let now = [0, 1, 2, 3, 4].map(|e| set.text(e, Field::Value(0)));
    assert_eq!(now, ["태백", "v0", "v1", "v2", "v3"]);
}

#[test]
fn ctrl_and_s_put_in_what_is_being_written() {
    for (n, (what, write, is_in)) in TEXTS.into_iter().enumerate() {
        let folder = Folder::new(&format!("ctrl-s-{n}"));
        let mut desk = table(&folder);
        write(&mut desk);
        assert!(!is_in(&desk), "{what}");
        let cell = desk.app.library.cells.hand().is_some();
        desk.key(Key::S, CTRL);
        assert!(is_in(&desk), "{what}");
        // The cell is still in hand, and the field has the keyboard.
        assert_eq!(desk.app.library.cells.hand().is_some(), cell, "{what}");
        assert!(!desk.app.library.cells.writing(), "{what}");
        assert!(desk.ctx.memory(|m| m.focused().is_some()), "{what}");
        let kept = desk.kept();
        desk.key(Key::S, CTRL);
        assert_eq!(desk.kept(), kept, "{what}");
        assert!(!desk.app.library.cells.writing(), "{what}");
    }
}

#[test]
fn what_is_typed_before_ctrl_and_s_goes_in_and_what_comes_after_it_does_not() {
    let folder = Folder::new("order");
    let mut desk = table(&folder);
    desk.click(desk.at("value 0 1"));
    desk.frame(vec![
        Event::Text("vor".to_owned()),
        press(Key::S, CTRL),
        Event::Text("nach".to_owned()),
    ]);
    assert_eq!(desk.app.state.set().text(1, Field::Value(0)), "vor");
    desk.frames(2);
    assert!(desk.app.library.cells.writing());
    desk.key(Key::Enter, NONE);
    assert_eq!(desk.app.state.set().text(1, Field::Value(0)), "nach");
}

#[test]
fn a_name_that_is_refused_stays_in_its_field_after_ctrl_and_s() {
    let folder = Folder::new("refused");
    let mut desk = table(&folder);
    desk.click(desk.at("variables"));
    desk.write("산지");
    desk.key(Key::S, CTRL);
    assert_eq!(desk.app.state.set().variables.len(), 2);
    assert!(desk.says("같은 이름의 변수가 이미 있습니다."));
    desk.write(" 2");
    desk.key(Key::S, CTRL);
    let set = desk.app.state.set();
    assert_eq!(
        set.variables.last().map(|v| v.name.as_str()),
        Some("산지 2")
    );
}

#[test]
fn a_coordinate_goes_to_the_landmark_it_was_typed_for() {
    let folder = Folder::new("typed");
    let mut desk = small_set(&folder, 5, true, false);
    desk.app.state.screen = Screen::Landmarks;
    desk.app.state.mark = Some(2);
    desk.frames(2);
    let other = desk.app.state.sets[0].entries[1].landmarks.clone();
    let type_in = |desk: &mut Desk, words: &str| {
        desk.click(desk.at("field x"));
        desk.key(Key::A, CTRL);
        desk.write(words);
    };
    // A press on another landmark, so short that it comes whole in one frame.
    type_in(&mut desk, "51.5");
    let there = desk.map().to([desk.mark(3)[0], desk.mark(3)[1]]);
    let third = desk.mark(3);
    let (down, up) = (button(there, true, NONE), button(there, false, NONE));
    desk.frame(vec![Event::PointerMoved(there)]);
    desk.frame(vec![down, up]);
    assert_eq!((desk.app.state.mark, desk.mark(3)), (Some(3), third));
    assert_eq!(desk.mark(2)[0], 51.5);
    desk.app.state.mark = Some(2);
    desk.frames(2);
    // The keyboard is taken away before the field is drawn.
    type_in(&mut desk, "61.5");
    desk.ctx.memory_mut(|m| m.stop_text_input());
    desk.frames(1);
    assert_eq!(desk.mark(2)[0], 61.5);
    // Escape gives it up.
    type_in(&mut desk, "71.5");
    desk.key(Key::Escape, NONE);
    assert_eq!(desk.mark(2)[0], 61.5);
    // What chooses another specimen in the meantime must not take it along.
    type_in(&mut desk, "81.5");
    desk.app.state.choose(1);
    desk.app.state.mark = Some(2);
    desk.frames(2);
    assert_eq!(desk.app.state.item().landmarks, other);
}

#[cfg(unix)]
#[test]
fn the_window_asks_before_anything_is_lost() {
    let folder = Folder::new("question");
    let mut desk = table(&folder);
    take_away(&folder, true);
    desk.click(desk.at("value 0 1"));
    desk.write("삼척");
    desk.close();
    let start = Instant::now();
    desk.until("it asks", Desk::asks);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(desk.says("자료가 있는 폴더를 찾을 수 없습니다."));
    assert_eq!(desk.app.state.set().text(1, Field::Value(0)), "삼척");
    // Another press on the button of the window changes nothing.
    desk.close();
    desk.frames(2);
    assert!(desk.asks() && !desk.closed);
    // The keys are for the question, and nothing below it is pressed.
    let before = desk.kept();
    for key in [Key::ArrowDown, Key::Delete, Key::Enter, Key::F2] {
        desk.key(key, NONE);
    }
    desk.write("x");
    desk.click(desk.at("value 1 2"));
    assert!(desk.asks() && desk.app.library.cells.hand().is_none());
    assert_eq!(desk.kept(), before);
    for size in [vec2(1100.0, 700.0), vec2(1440.0, 900.0)] {
        desk.size = size;
        desk.frames(2);
        assert!(desk.asks());
    }
    // Back with Escape or with the button.
    desk.key(Key::Escape, NONE);
    assert!(!desk.asks() && !desk.closed);
    desk.close();
    desk.until("it asks again", Desk::asks);
    desk.click(desk.at("go back"));
    assert!(!desk.asks() && !desk.closed);
    desk.click(desk.at("value 0 2"));
    desk.write("영월");
    desk.close();
    desk.until("it asks once more", Desk::asks);
    // It closes by itself as soon as everything is saved.
    take_away(&folder, false);
    desk.click(desk.at("try again"));
    desk.until("it is closed", |d| d.closed);
    desk.end();
    let mut desk = next(&folder);
    let text = |desk: &Desk, entry| desk.app.state.set().text(entry, Field::Value(0)).to_owned();
    assert_eq!([1, 2].map(|e| text(&desk, e)), ["삼척", "영월"]);

    // What cannot be saved is given up only if the user says so.
    desk.app.library.table = true;
    desk.frames(2);
    take_away(&folder, true);
    desk.click(desk.at("value 0 1"));
    desk.write("weg");
    desk.close();
    desk.until("it asks", Desk::asks);
    desk.click(desk.at("close anyway"));
    let start = Instant::now();
    desk.until("it is closed", |d| d.closed);
    desk.end();
    assert!(start.elapsed() < Duration::from_secs(5));
    take_away(&folder, false);
    assert_eq!(text(&next(&folder), 1), "삼척");
}

/// The disk may only have been away for a moment.
#[cfg(unix)]
#[test]
fn a_photograph_is_there_again_when_its_folder_is() {
    let folder = Folder::new("photo");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.wait_for_library();
    let entries = desk.app.state.set().entries.iter();
    let photo = entries.clone().position(|e| e.picture.is_some());
    let photo = photo.expect("a photograph");
    let other = (0..entries.len()).find(|i| *i != photo).expect("another");
    desk.app.state.choose(other);
    desk.app.state.screen = Screen::Landmarks;
    desk.frames(2);
    take_away(&folder, true);
    desk.make_pictures();
    desk.app.state.choose(photo);
    let why = "사진을 열지 못했습니다. 파일이 없습니다.";
    desk.until("it is missing", |d| d.says(why));
    take_away(&folder, false);
    desk.frames(5);
    assert!(desk.says(why), "nobody has looked again");
    // Somebody comes back to the window, or to the specimen.
    for back in [true, false] {
        if back {
            desk.frame(vec![Event::WindowFocused(true)]);
        } else {
            take_away(&folder, true);
            desk.app.pictures = crate::pictures::Pictures::new(
                &desk.ctx,
                desk.app.state.sets.iter().map(|s| s.id).collect(),
            );
            desk.until("it is missing", |d| d.says(why));
            take_away(&folder, false);
            desk.app.state.choose(other);
            desk.frames(2);
            desk.app.state.choose(photo);
        }
        desk.frames(1);
        desk.until("it is there", |d| {
            !d.says(why) && d.app.pictures.waiting() == 0
        });
        let set = desk.app.state.set().clone();
        let shown = desk.app.pictures.whole(&set, photo, 100.0);
        assert!(shown.ready().is_some());
    }
}

#[test]
fn a_copy_that_was_put_aside_can_be_opened_again() {
    let folder = Folder::new("aside");
    let mut desk = Desk::with(Screen::Library, folder.options(&modan2_library()));
    desk.size = vec2(1100.0, 700.0);
    desk.wait_for_library();
    assert!(!desk.app.seen.contains_key("kept"));
    let note = |desk: &Desk, entry| desk.app.state.set().text(entry, Field::Note).to_owned();
    let before = [0, 1].map(|e| note(&desk, e));
    desk.change(Change::fill("erster", &[0], &[Field::Note]));
    let import = |desk: &mut Desk| {
        desk.app.import.import(&desk.ctx, modan2_library());
        desk.app.seen.clear();
        desk.frames(1);
        assert!(!desk.app.seen.contains_key("kept"), "not during an import");
        desk.wait_for_library();
    };
    // In hand when the others come.
    desk.app.library.table = true;
    desk.frames(2);
    desk.click(desk.at("note 1"));
    desk.write("zweiter");
    import(&mut desk);
    assert_eq!([0, 1].map(|e| note(&desk, e)), before);
    assert!(desk.says("고친 것이 있는 지난 자료는 따로 두었습니다."));
    desk.until("it is counted", |d| d.says("따로 둔 자료 1개"));
    desk.check_words();
    // Escape closes the list, and so does a press elsewhere.
    for away in [true, false] {
        desk.click(desk.at("kept"));
        assert!(desk.says("조금 전에 고침") && desk.says("등 자료 2개, 표본 7개"));
        if away {
            desk.key(Key::Escape, NONE);
        } else {
            desk.click(desk.app.seen["specimens"].center());
        }
        desk.frames(2);
        assert!(!desk.says("조금 전에 고침"));
    }
    desk.click(desk.at("kept"));
    // The first of them has the keyboard.
    desk.key(Key::Enter, NONE);
    desk.until("it is opened", |d| !d.app.import.running());
    desk.frames(2);
    assert_eq!(desk.app.import.problem(), None);
    assert_eq!([0, 1].map(|e| note(&desk, e)), ["erster", "zweiter"]);
    // Nothing was changed in the other one, so it is gone.
    desk.until("it is gone", |d| !d.app.seen.contains_key("kept"));
    assert!(!desk.says("가져왔습니다"));

    // More than there is room for, with names that are too long.
    for k in 0..10 {
        desk.change(Change::fill(&format!("Nr. {k}"), &[2], &[Field::Note]));
        import(&mut desk);
    }
    // They are looked through beside the window.
    desk.until("all are counted", |d| d.says("따로 둔 자료 10개"));
    desk.click(desk.at("kept"));
    desk.check_window_of_list();
    desk.go_through_list();
    desk.end();
}

#[test]
fn what_could_never_be_saved_is_told_until_the_notice_is_closed() {
    let folder = Folder::new("left out");
    let mut desk = table(&folder);
    desk.until("everything is saved", |d| {
        d.app.import.shelf().and_then(Shelf::unsaved).is_none()
    });
    // Something else than this program has taken a specimen away.
    let copy = folder.file("shelf").join("copy-1");
    let mut other = Library::open(&copy).expect("a library");
    let set = other.datasets().expect("its sets")[0].id;
    let third = other.specimens(set).expect("its specimens")[2].id;
    other.remove_specimens(&[third]).expect("it is there");
    drop(other);
    desk.change(Change::fill("weg", &[2], &[Field::Note]));
    let why = "고친 것 1건은 저장할 수 없어 뺐습니다.";
    desk.until("it is told", |d| d.says(why));
    desk.check_words();
    desk.app.notice = Some("Etwas anderes".to_owned());
    desk.click(desk.at("close notice"));
    desk.frames(1);
    assert!(!desk.says(why) && desk.says("Etwas anderes"));
    desk.click(desk.at("close notice"));
    desk.frames(1);
    assert!(!desk.says("Etwas anderes"));
}

#[test]
fn the_start_tells_of_later_changes_in_a_copy_that_was_put_aside() {
    let folder = Folder::new("newer");
    let told = "고친 것이 있는 지난 자료는 따로 두었습니다.";
    let start = |library: Option<PathBuf>| {
        let shelf = Some(Shelf::at(folder.file("shelf")));
        let options = Options {
            shelf,
            database: library,
            ..Options::default()
        };
        let mut desk = Desk::with(Screen::Library, options);
        desk.size = vec2(1100.0, 700.0);
        desk.wait_for_library();
        desk.frames(2);
        desk
    };
    let mut first = start(Some(modan2_library()));
    first.change(Change::fill("vorher", &[0], &[Field::Note]));
    start(Some(modan2_library())).end();
    // Times of files can be the same if they are only a few milliseconds apart.
    std::thread::sleep(Duration::from_millis(50));
    first.change(Change::fill("danach", &[0], &[Field::Note]));
    first.end();
    let mut desk = start(None);
    assert!(desk.says(told), "{:?}", desk.texts().collect::<Vec<_>>());
    desk.until("it is counted", |d| d.says("따로 둔 자료 1개"));
    desk.check_words();
    desk.click(desk.at("kept"));
    desk.key(Key::Enter, NONE);
    desk.until("it is opened", |d| !d.app.import.running());
    desk.frames(2);
    assert_eq!(desk.app.state.set().text(0, Field::Note), "danach");
    assert!(!desk.says(told));
}

impl Desk {
    /// That the open list lies in the window.
    fn check_window_of_list(&self) {
        let window = Rect::from_min_size(Pos2::ZERO, self.size);
        let rows = (0..8).map(|k| self.app.seen[&format!("open kept {k}")]);
        assert!(rows.into_iter().all(|r| window.contains_rect(r)));
    }

    /// That the button which has the keyboard can always be seen, and that the bar takes no press
    /// that is meant for a button.
    fn go_through_list(&mut self) {
        // The button of the first row stands 12 below its upper edge, and 8.5 rows are seen.
        let top = self.app.seen["open kept 0"].top() - 12.0;
        let list = Rect::everything_below(top).with_max_y(top + 8.5 * 52.0);
        let steps = [(NONE, 1..10), (Modifiers::SHIFT, 0..9)];
        for (modifiers, rows) in steps {
            let rows: Vec<usize> = rows.collect();
            let back = modifiers.shift;
            for k in if back {
                rows.into_iter().rev().collect()
            } else {
                rows
            } {
                self.key(Key::Tab, modifiers);
                self.frames(20);
                let own = self.app.seen[&format!("open kept {k}")];
                let id = self.ctx.memory(|m| m.focused()).expect("a button");
                let focused = self.ctx.read_response(id).expect("it is drawn").rect;
                assert!((focused.center() - own.center()).length() < 1.0, "{k}");
                assert!(list.contains_rect(own), "{k}: {own:?} in {list:?}");
            }
        }
        assert!(!self.app.import.running());
        // Where the bar would be if it lay on the edge of the buttons.
        let edge = self.app.seen["open kept 3"].right_center();
        self.click(edge - vec2(6.0, 0.0));
        self.until("it is opened", |d| !d.app.import.running());
        self.frames(2);
        assert_eq!(self.app.import.problem(), None);
        assert_eq!(self.app.state.set().text(2, Field::Note), "Nr. 6");
    }
}
